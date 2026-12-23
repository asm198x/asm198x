#!/usr/bin/env python3
"""Record what SjASMPlus 1.24.0 does with small `LUA` programs.

Run from the repository root with SjASMPlus 1.24.0 on the PATH. It rewrites
crates/asm198x/tests/fixtures/sjasmplus-lua.json, which
crates/asm198x/tests/sjasmplus_lua_lang198x.rs holds the Lang198x path to.
"""

import hashlib
import json
import re
import shutil
import subprocess
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

FIXTURE = Path("crates/asm198x/tests/fixtures/sjasmplus-lua.json")
VERSION = "v1.24.0"
ARGV = ["sjasmplus", "--nologo", "--raw=o.bin", "input.asm"]

# Files each program may include.
FILES = {
    'inc.lua': 'function emit() sj.add_byte(7) end\n',
    'emit.lua': "print('p1') sj.add_byte(1)\n",
    'bad.lua': "x=1\nerror('oops')\n",
    'syn.lua': 'x=1\nif then\n',
    'cnt.lua': 'cnt=(cnt or 0)+1\n',
    'sub/a.lua': "print('sub a')\n",
    'sub/m.asm': ' includelua "a.lua"\n',
    'a.lua': "print('root a')\n",
    'x.asm': ' db 6\n',
}

CASES = {
    'getbyte-nodev': ' db 5\n lua allpass\n sj.add_byte(sj.get_byte(0)+1)\n endlua\n',
    'getbyte-passes': " device zxspectrum48\n org 0x8000\n db 5\n lua allpass\n print('v',sj.get_byte(0x8000))\n endlua\n",
    'getword-edge': ' device zxspectrum48\n org 0x8000\n lua\n print(sj.get_word(0xffff), sj.get_byte(-1), sj.get_byte(65536))\n endlua\n',
    'error-pass1': " lua pass1\n sj.error('bad','v')\n endlua\n db 1\n",
    'error-pass3': " lua\n sj.error('bad','v')\n print('after')\n endlua\n db 1\n",
    'warning-all': " lua allpass\n sj.warning('w','v')\n endlua\n db 1\n",
    'warning-p1': " lua pass1\n sj.warning('w')\n endlua\n db 1\n",
    'exit0': ' db 1\n lua\n sj.exit(0)\n endlua\n db 2\n',
    'exit-p1': " db 1\n lua pass1\n sj.exit(3,'x')\n endlua\n db 2\n",
    'lua-error-p1': " lua pass1\n error('boom')\n endlua\n db 1\n",
    'calc-forward': " lua allpass\n print(_c('later'), _c('later+1'))\n endlua\nlater: db 1\n",
    'calc-missing-p1': " lua pass1\n print(_c('missing'))\n endlua\n db 1\n",
    'calc-missing-p3': " lua\n print(_c('missing'))\n endlua\n db 1\n",
    'calc-trailing': " lua\n print(_c('1 2'))\n endlua\n db 1\n",
    'calc-bad': " lua allpass\n print(_c('1+'))\n endlua\n db 1\n",
    'calc-empty': " lua\n print(_c(''))\n endlua\n db 1\n",
    'calc-big': " lua\n print(_c('$ffffffff'), _c('-1'), _c('$+2'))\n endlua\n db 1\n",
    'calc-local': "m1: nop\n.l: nop\n lua allpass\n print(_c('.l'),_c('m1.l'),sj.get_label('.l'),sj.get_label('m1.l'))\n endlua\n",
    'calc-define': " define V 7\n lua\n print(_c('V+1'))\n endlua\n",
    'calc-macroarg': " macro m x\n lua\n print(_c('x+1'))\n _pc('db x')\n endlua\n endm\n m 4\n",
    'calc-templabel': "1: nop\n lua\n print(_c('1B'), _c('1b'))\n endlua\n1 nop\n",
    'getlabel-forward': " lua allpass\n print(sj.get_label('later'))\n endlua\nlater: db 1\n",
    'getlabel-missing-p1': " lua pass1\n print(sj.get_label('missing'))\n endlua\n db 1\n",
    'getlabel-missing-p3': " lua\n print(sj.get_label('missing'))\n endlua\n db 1\n",
    'getlabel-missing-all': " lua allpass\n print(sj.get_label('missing'))\n endlua\n db 1\n",
    'getlabel-invalid': " lua\n print(sj.get_label('1x'))\n endlua\n db 1\n",
    'getlabel-define': " define foo 5\nbar equ 9\n lua\n print(sj.get_label('bar'))\n endlua\n",
    'getlabel-global': " module a\nx equ 1\n endmodule\nx equ 2\n module a\n lua\n print(sj.get_label('x'),sj.get_label('@x'),sj.get_label('a.x'))\n endlua\n endmodule\n",
    'insert-dup': "foo equ 1\n lua allpass\n print(sj.insert_label('foo',2),sj.get_label('foo'))\n endlua\n db foo\n",
    'insert-twice': " lua allpass\n print(sj.insert_label('foo',2),sj.insert_label('foo',3))\n endlua\n db foo\n",
    'insert-invalid': " lua allpass\n print(sj.insert_label('1x',2))\n endlua\n db 1\n",
    'insert-p1-p2': " lua pass1\n print(sj.insert_label('foo',2))\n endlua\n lua pass2\n print(sj.insert_label('foo',3))\n endlua\n lua pass3\n print(sj.insert_label('foo',4))\n endlua\n db foo\n",
    'insert-define': " define foo bar\n lua allpass\n print(sj.insert_label('foo',2))\n endlua\n ifdef foo\n endif\n lua\n print(sj.get_label('foo'),sj.get_label('bar'))\n endlua\n",
    'insert-scope': " lua allpass\n sj.insert_label('foo',2)\n endlua\n.x db 1\n db foo.x\n",
    'insert-equ-then': " lua allpass\n sj.insert_label('foo',2)\n endlua\nfoo equ 2\n db foo\n",
    'insert-neg': " lua allpass\n sj.insert_label('foo',-1)\n print(sj.get_label('foo'))\n endlua\n dw foo\n",
    'insdef-invalid': " lua\n print(sj.insert_define('1x','2'),sj.get_define('1x'))\n endlua\n",
    'insdef-nil': " lua\n print(sj.insert_define('q'),sj.get_define('q'),sj.get_define('nope'))\n endlua\n",
    'counts': " lua\n sj.warning('a')\n print(sj.warning_count, sj.error_count, sj.current_address)\n endlua\n",
    'curaddr': " org 0x1234\n lua allpass\n print(sj.current_address)\n _pc('nop')\n print(sj.current_address)\n endlua\n",
    'curaddr-over': ' org 0xffff\n db 1,2,3\n lua\n print(sj.current_address)\n endlua\n',
    'addbyte-range': ' lua allpass\n sj.add_byte(300)\n sj.add_byte(-1)\n sj.add_word(70000)\n endlua\n',
    'addbyte-float': ' lua allpass\n sj.add_byte(3.0)\n endlua\n',
    'addbyte-frac': ' lua allpass\n sj.add_byte(3.7)\n endlua\n',
    'addbyte-str': " lua allpass\n sj.add_byte('12')\n endlua\n",
    'dev-get': " lua allpass\n print(sj.get_device(), sj.set_device('zxspectrum48'), sj.get_device())\n endlua\n",
    'dev-bad': " device zxspectrum48\n lua allpass\n print(sj.set_device('nosuch'), sj.get_device())\n endlua\n db 1\n",
    'dev-ramtop': " lua allpass\n print(sj.set_device('zxspectrum48',0x5fff))\n endlua\n db 1\n",
    'dev-nil': ' device zxspectrum48\n lua allpass\n print(sj.set_device(), sj.get_device())\n endlua\n db 1\n',
    'slot': ' device zxspectrum128\n lua allpass\n print(sj.set_slot(1),sj.set_page(5),sj.get_page_at(0x4000),sj.set_slot(9),sj.set_slot(0x8000),sj.set_page(99),sj.get_page_at(0x4000),sj.get_page_at(0xc000),sj.get_page_at(-1),sj.get_page_at(65536))\n endlua\n db 1\n',
    'slot-nodev': ' lua allpass\n print(sj.set_slot(1),sj.set_page(5),sj.get_page_at(0x4000))\n endlua\n db 1\n',
    'modules': " module a\n module b\n lua\n print('['..sj.get_modules()..']')\n endlua\n endmodule\n endmodule\n lua\n print('['..sj.get_modules()..']')\n endlua\n",
    'luamc-pl': " lua\n _pl('foo: nop')\n endlua\n",
    'luamc-label': " lua\n _pl('foo: equ 1')\n endlua\n",
    'luamc-p1': " lua pass1\n _pc('nop')\n endlua\n db 1\n",
    'luamc-macro': " macro q\n db 1\n endm\n lua\n _pc('q')\n endlua\n",
    'pc-err-continue': " lua allpass\n _pc('zork')\n print('on')\n endlua\n db 1\n",
    'pc-err-p1': " lua pass1\n _pc('zork')\n endlua\n db 1\n",
    'pc-end': " lua allpass\n _pc('end')\n sj.add_byte(1)\n endlua\n db 2\n",
    'pc-multi': " lua allpass\n _pc('nop : halt')\n endlua\n",
    'pl-newline': " lua allpass\n _pc('nop\\n halt')\n endlua\n",
    'nested': " macro q\n lua allpass\n sj.add_byte(4)\n endlua\n endm\n lua allpass\n _pc('q')\n sj.add_byte(5)\n endlua\n",
    'fileexists': " lua\n print(sj.file_exists('inc.lua'),sj.file_exists('zz'))\n endlua\n",
    'inclua': ' includelua "inc.lua"\n lua allpass\n emit()\n endlua\n',
    'inclua-emit': ' includelua "emit.lua"\n db 9\n',
    'inclua-missing': ' includelua "zz.lua"\n db 9\n',
    'inclua-bare': ' includelua inc.lua\n lua allpass\n emit()\n endlua\n',
    'inclua-angle': ' includelua <inc.lua>\n lua allpass\n emit()\n endlua\n',
    'inclua-trail': ' includelua "inc.lua" junk\n db 9\n',
    'inclua-comment': ' includelua "inc.lua" ; ok\n db 9\n',
    'inclua-label': 'foo: includelua "inc.lua"\n db foo+9\n',
    'inclua-err': ' includelua "bad.lua"\n db 9\n',
    'inclua-define': ' define N "inc.lua"\n includelua N\n lua allpass\n emit()\n endlua\n',
    'inclua-path': ' includelua "sub/a.lua"\n db 9\n',
    'inclua-sub': ' include "sub/m.asm"\n db 9\n',
    'inclua-if0': ' if 0\n includelua "zz.lua"\n endif\n db 9\n',
    'inclua-macro': ' macro q\n includelua "inc.lua"\n endm\n q\n lua allpass\n emit()\n endlua\n',
    'inclua-count': ' includelua "cnt.lua"\n includelua "cnt.lua"\n lua allpass\n sj.add_byte(cnt)\n endlua\n',
    'inclua-empty': ' includelua\n db 1\n',
    'inclua-syntax': ' includelua "syn.lua"\n db 9\n',
    'inclua-dot': ' .includelua "inc.lua"\n lua allpass\n emit()\n endlua\n',
    'inclua-warnmc': ' includelua "emit.lua"\n',
    'sine-like': ' lua allpass\n for i=0,3 do sj.add_byte(math.floor(math.sin(i)*100)&255) end\n endlua\n',
    'calc-after-pc': " org 100\n lua allpass\n _pc('nop')\n sj.add_byte(_c('$'))\n _pc('nop')\n sj.add_byte(_c('$'))\n endlua\n",
    'label-in-allpass': " lua allpass\n _pl('foo: nop')\n sj.add_byte(sj.get_label('foo'))\n endlua\n dw foo\n",
    'print-line': " nop\n lua allpass\n\n print('a',nil,true,1.5)\n endlua\n",
    'ds-after-insert': " lua pass1\n sj.insert_label('n',3)\n endlua\n ds n,7\n",
    'org-in-lua': " db 1\n lua allpass\n _pc('org 0x8000')\n endlua\n dw $\n",
    'if-on-lua-define': " lua allpass\n sj.insert_define('YES','1')\n endlua\n ifdef YES\n db 1\n else\n db 2\n endif\n",
    'macro-from-lua': " macro q a,b\n db a,b\n.l jr .l\n endm\n lua allpass\n for i=1,3 do _pc('q '..i..','..i*2) end\n endlua\n",
    'read-back': " device zxspectrum48\n org 0x8000\nst: ld hl,later\n db 1,2,3\n lua allpass\n local s=0 for a=sj.get_label('st'),sj.current_address-1 do s=s+sj.get_byte(a) end\n sj.add_byte(s)\n endlua\nlater: nop\n",
    'strict': " opt --syntax=w\n lua allpass\n sj.warning('w')\n endlua\n db 1\n",
    'strict-luamc': " opt --syntax=w\n lua\n _pc('nop')\n endlua\n",
    'after-end': ' db 1\n end\n lua allpass\n sj.add_byte(1)\n endlua\n',
    'warn-in-injected': " lua allpass\n _pc('ld a,300')\n endlua\n",
    'include-from-lua': ' lua allpass\n _pc(\'include "x.asm"\')\n endlua\n',
    'incbin-from-lua': ' lua allpass\n _pc(\'incbin "x.asm",0,3\')\n endlua\n',
    'temp-from-lua': "1: nop\n lua allpass\n _pl('1: nop')\n _pc('dw 1B')\n endlua\n dw 1B\n",
    'pages-128': " device zxspectrum128\n lua allpass\n sj.set_slot(3)\n for p=0,2 do sj.set_page(p) _pc('org 0xc000') sj.add_byte(p+10) end\n sj.set_page(1)\n sj.add_byte(sj.get_byte(0xc000))\n endlua\n",
    'ramtop-kept': " lua allpass\n sj.set_device('zxspectrum48',0x5fff)\n print(sj.get_page_at(0),sj.get_page_at(0xffff))\n endlua\n db 1\n",
    'defl': " lua allpass\n _pl('n = 3')\n _pl('n = n+1')\n sj.add_byte(sj.get_label('n'))\n endlua\n",
    'next': " device zxspectrumnext\n lua allpass\n _pc('swapnib')\n print(sj.get_page_at(0xe000))\n endlua\n",
    'unknown-sj': ' lua\n print(sj.nothing)\n endlua\n',
    'add-word-neg': ' lua allpass\n sj.add_word(-2)\n endlua\n',
    'in-repeat': " dup 3,i\n lua allpass\n sj.add_byte(_c('i')*2)\n endlua\n edup\n",
}

WARNING = re.compile(r"(.+?)\((\d+)\): warning(?:\[\w+\])?: (.*)")


def run(item):
    """Assemble one program in a folder of its own."""
    name, source = item
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        for path, text in {**FILES, "input.asm": source}.items():
            (root / path).parent.mkdir(exist_ok=True)
            (root / path).write_text(text)
        done = subprocess.run(
            ARGV, cwd=root, capture_output=True, text=True, timeout=10, check=False
        )
        raw = root / "o.bin"
        # A refused program may leave part of its output behind.
        written = raw.read_bytes().hex() if done.returncode == 0 and raw.exists() else ""
    found = [WARNING.match(line) for line in done.stderr.splitlines()]
    return {
        "name": name,
        "source": source,
        "exit": done.returncode,
        "hex": written,
        "prints": done.stdout.splitlines(),
        "warnings": [f"{m[1]}:{m[2]}: {m[3]}" for m in found if m],
    }


def main():
    tool = shutil.which("sjasmplus")
    version = subprocess.run([tool, "--version"], capture_output=True, text=True, check=True)
    banner = (version.stdout + version.stderr).splitlines()[0]
    assert VERSION in banner, banner
    with ThreadPoolExecutor(6) as pool:
        cases = list(pool.map(run, CASES.items()))
    facts = {
        "version": banner,
        "sha256": hashlib.sha256(Path(tool).read_bytes()).hexdigest(),
        "argv": ARGV,
        "text_files": FILES,
        "cases": cases,
    }
    FIXTURE.write_text(json.dumps(facts, indent=1) + "\n")
    print(f"{len(cases)} cases")


if __name__ == "__main__":
    main()
