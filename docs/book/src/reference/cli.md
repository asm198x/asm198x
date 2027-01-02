# The command line

`asm198x` assembles retro-CPU source to a flat binary, disassembles one back, or
reformats source in place. One binary, no runtime dependencies, the same
interface on macOS, Linux and Windows.

This page is the reference. `asm198x --help` gives the same information in one
screen.

## Installing

```sh
brew install asm198x/tap/asm198x
```

Installer scripts, platform archives and the reason `cargo install` will not
find it are on [Install](../install.md).

## Operations

The operation is a subcommand:

```
asm198x [asm|disasm|fmt] [options] <input>
```

`dialects` and `version` are queries rather than operations: they take no input
and answer immediately.

**Assembling is the default**, so a bare invocation assembles and `asm` is the
explicit spelling:

```sh
asm198x prog.asm -o prog.bin           # assemble
asm198x asm prog.asm -o prog.bin       # identical
asm198x disasm prog.bin                # disassemble to stdout
asm198x fmt prog.asm                   # reformat, to stdout
asm198x --version                      # which build is this
```

> Before v0.0.12 the operations were the `--disasm` and `--fmt` flags. Those are
> withdrawn; using one now tells you the subcommand to use instead.

### `asm` — assemble

```
asm198x [asm] [--dialect <name>] [--cpu <target>] [-I <dir>]... <input> [-o <out.bin>]
```

Reads one source file and writes a flat binary. With no `-o`, the output takes
the input's name with a `.bin` extension.

For lwasm, `--timestamp <seconds>` supplies the UTC date for `dtb` (six bytes)
and `dts` (24 bytes of English text). The CLI uses `SOURCE_DATE_EPOCH` when
the flag is absent. The value is signed Unix seconds with a UTC year from
1900 through 2155. A date directive needs one of these inputs when assembly
reaches it.

For SjASMPlus, the same option and variable set `__DATE__` (`"2000-02-29"`) and
`__TIME__` (`"01:02:03"`). With neither given, they take the computer's local
date and time, as SjASMPlus does, so a program that uses them assembles to
different bytes each time. Set one of the two for a repeatable build.

### `disasm` — disassemble

```
asm198x disasm [-d <dialect>] [--cpu <target>] [--org <addr>] <input.bin>
```

Writes a linear listing to stdout. The decoder follows `--cpu`, or the default
CPU of `--dialect` when no target is given; see [Targets](#targets) for compatible
selections. With neither option, the default is the 6502. See
[Dialects](#dialects) for the implemented front-ends and aliases.
`--org` sets the address of the first byte, which changes how branch operands
render.

<!-- sample: acme, file: fill.a -->
```asm
* = $c000
        lda #$51
        rts
```

Assembled and read back with `asm198x disasm -d acme --org 0xc000 fill.a.bin`:

<!-- output: fill.a, disasm --org 0xc000 -->
```asm
        *= $C000
        LDA #$51
        RTS
```

The origin is not in the binary — a flat binary is bytes and nothing else — so
`--org` is how you tell the disassembler where they were meant to live. Leave it
out and the same bytes read as if they sat at `$0000`.

For a 68000 binary `branch.bin` containing bytes `60 02`, this command places the
branch at `$10000`:

```sh
asm198x disasm --dialect vasm --org 0x10000 branch.bin
```

Its listing is:

```text
    bra.s $10004
```

For code/data ranges, labels and source verified by reassembly, use the separate
opt-in [recovery workflow](#verified-recovery).

### `fmt` — reformat

```
asm198x fmt [-d <dialect>] [--cpu <target>] <input.asm> [-o <out.asm>]
```

Canonical layout: labels at column 0, operations indented, own-line comments on
their own lines. **Comments and operand spelling are preserved verbatim** — the
formatter canonicalises layout, never the text of an operation. Formatting is
idempotent, and formatted source reassembles to the same bytes.

Writes to **stdout** unless `-o` is given; it never rewrites the input in place.
To format a file over itself, write to a new path and move it.

Choose the source syntax with `--dialect`, or its initial CPU with `--cpu`, using
the same [dialect and target guidance](#dialects). For the ACME `fill.a` example
above:

```sh
asm198x fmt --dialect acme fill.a -o formatted.a
asm198x --dialect acme formatted.a -o formatted.bin
```

The rebuilt binary contains the same `A9 51 60` bytes as the original source.

<!-- sample: pasmonext, file: border.asm -->
```asm
; Set the border colour.
start:  ld a,1
    out ($fe),a
        ret
```

`asm198x fmt -d pasmonext --cpu z80 border.asm` writes:

<!-- output: border.asm, fmt -->
```asm
; Set the border colour.
start:  ld a,1
        out ($fe),a
        ret
```

The operations line up at column 9 and the label stays on its line. The
PasmoNext and ca65 formatters come from Lang198x's front ends: they
never add, remove or reorder lines, keep each label as written, and leave the
comment untouched, including its wording and its position above the code. A
trailing comment starts at column 33.

### `dialects` — list what `--dialect` accepts

```
asm198x dialects              # the table below, as text
asm198x dialects --markdown   # the same table as markdown, on stdout
```

The `--markdown` form is what generates this page's dialect table, so the two
cannot disagree. It writes to stdout to be redirected; everything informational
goes to stderr.

### `version` — report the build

```
asm198x --version        # also -V, or `asm198x version`
```

Prints `asm198x v<version>` — the same `v`-prefixed spelling the site, the
docs and the release tags use. The version is compiled in from the crate
version, so it names the build you are holding.

Added after v0.0.12. Earlier binaries answer none of the three spellings, so if
`asm198x --version` reports an unknown flag, you are on v0.0.12 or older.

## Options

| Option | Applies to | Meaning |
|---|---|---|
| `-o`, `--output <path>` | asm, fmt | Output path. `asm` defaults to the input with a `.bin` extension; `fmt` writes to stdout |
| `-d`, `--dialect <name>` | all | Source syntax — see *Dialects* |
| `--cpu`, `--target <name>` | all | CPU target where a dialect serves more than one (`z80`, `z80n`, or any CPU ca65 names); with no `--dialect`, names a chip directly — see *Targets* |
| `-I <dir>` | asm | Add an include-search directory. Repeatable; **order is search order** |
| `--equ NAME=VALUE` | asm (pasmonext) | Define a command-line constant before conditional assembly. Repeatable; matches Pasmo's spelling |
| `--spaces`, `-spaces` | asm, fmt (vasm) | Allow spaces within operands. By default, an unquoted space ends the operand field, except immediately after a separating comma |
| `--org <addr>` | disasm | Address of the first byte |
| `--machine <name>` | asm (tms9900, cp1610, vasm) | Add the machine's memory wait states to cycle figures and budgets: `ti-99-4a` with `tms9900`, `intellivision` with `cp1610`, `amiga500` or `amiga500-any-dma` with `vasm --exe` — see *Cycles in the listing* |
| `--message-format <human\|json>` | asm | `human` (default) or a machine-readable result plus diagnostics on stdout |
| `-h`, `--help` | — | This surface, in one screen |

### Output containers

By default `asm` writes a flat binary. These wrap it for a machine's loader:

| Option | Produces | Requires |
|---|---|---|
| `--sna` | Spectrum 48K snapshot | Z80 dialect; `end <addr>` for the entry point; code at or above `$4000`, since below that is ROM |
| `--prg` | C64 program (2-byte load address prepended) | acme |
| `--gb-rom` | Game Boy cartridge ROM, linked as plain `rgblink` (ROM0 is `$0000-$3FFF`) and finished as `rgbfix -v -p 0xFF` | rgbasm |
| `--gb-rom --tiny` | The same, linked as `rgblink -t`: one unbanked 32 KiB ROM, ROM0 to `$7FFF` | rgbasm |
| `--exe`, `--hunkexe` | Amiga hunk executable | vasm |

### Debug artifacts

| Option | Writes | Default path |
|---|---|---|
| `--debug[=path]` | Debug198x NDJSON sidecar | input + `.debug198x` |
| `--sym[=path]` | Sorted `name = $hex` symbol table | input + `.sym` |
| `--listing[=path]` | Address / bytes / cycles / source rows, with per-label cycle totals | input + `.lst` |
| `--listing-json[=path]` | The same per-line and per-label data as JSON | input + `.lst.json` |
| `--map[=path]` | Memory map: used/free per area of the active layout | input + `.map` |

Available on the flat dialects, plus the ca65 and vasm linked paths for
`--debug` and `--sym`. They describe an assembly, so combining them with `fmt`
or `disasm` is an error rather than a silent no-op.

Use `--sym-format=vice` with `--sym` for a VICE monitor label file (default
extension `.vs`), or `--sym-format=nocash` for Game Boy bank:address labels
(default extension `.sym`):

```sh
asm198x --dialect acme --sym --sym-format=vice program.asm
asm198x --dialect rgbasm --sym --sym-format=nocash game.asm
```

Both formats export address labels, not constants. VICE requires resolved
16-bit, unbanked locations; the Game Boy format requires captured RGBASM bank
metadata. Unsupported names and locations are errors, not silently omitted
symbols. `--sym-format=native` is the default and preserves the original
symbol table. `--sym=path` overrides the filename for any format.

### `share` — one CPU's labels for another's program

```
asm198x share --machine mega-drive --to 68000 --prefix z80_ sound.debug198x -o sound.inc
```

Some machines have two CPUs that share memory but see it at different
addresses. `share` reads the debug sidecar of one CPU's program and writes an
include file that defines its labels at the addresses the other CPU sees. A
Mega Drive sound program's `mailbox`, at `$1F00` to the Z80, becomes:

```
z80_mailbox	equ	$A01F00
```

Build the program for the shared memory first, then include both its labels
and its code in the other one:

```sh
asm198x --dialect pasmonext --cpu z80 sound.asm -o sound.bin --debug
asm198x share --machine mega-drive --to 68000 --prefix z80_ sound.debug198x -o sound.inc
asm198x --dialect vasm game.s -o game.bin
```

The include file is ordinary source, so other 68000 assemblers can read it too.

- **Machines:** the Mega Drive is the only one so far.
- **Left out:** constants, because the sidecar doesn't say which are addresses,
  and local labels.
- **Out of reach:** a label outside the shared memory gets a warning and is left
  out. If none of the labels is in shared memory, `share` stops with an error.
- **Too big:** the program's own bytes must all lie in the shared memory, 8 KB on
  the Mega Drive. If any don't, `share` stops and names the source line.
- **Holding the bus:** `share` only gives addresses. On the Mega Drive, the 68000
  must still hold the Z80's bus before it uses them.

### `convert` — dialect conversion

```
asm198x convert --from pasmonext --to sjasmplus --cpu z80 game.asm -o game.sjasm
```

Reads source in one dialect of a CPU and re-emits it in another, through the
source-preserving AST — labels, names, and structure survive; this is source
migration, not disassembly. The conversion is **self-verifying**: output is
written only when assembling the input under the source dialect and the
output under the target dialect produce byte-identical images, so a
conversion is correct by construction or it is a reported error naming what
diverged — never silent plausible output. Both ends are real reference
dialects; nothing is invented.

The converter reads one self-contained PasmoNext source file and writes
SjASMPlus source. It accepts the same CPU targets and defaults as assembly
from PasmoNext. It does not resolve `INCLUDE` or `INCBIN`
files, even when they exist beside the input. Inline included source and replace
binary inclusions with data directives before converting. Ordinary assembly
resolves these files. Comments ride along, and
macros are preserved where both dialect verifiers accept the resulting source.
PasmoNext closes `REPT` with
`ENDM`, which sjasmplus refuses — the converter rewrites the repetition
closer to `ENDR` and leaves a macro's `ENDM` alone.

### Project linker configurations (ca65)

```
asm198x --dialect ca65 -C project.cfg game.s -o game.nes
```

`-C` hands the ca65 path a project's own ld65 configuration instead of the
built-in curriculum layout. The reader is bounded to the shapes real projects
use — `MEMORY` (`start`, `size`, `type`, `file`, `fill`, `fillval`, `bank`) and
`SEGMENTS` (`load`, `type`, `align`, `start`) — and refuses anything outside
that bound by name rather than linking wrong. Placement follows ld65's rule:
segments fill their memory area in declaration order, `align` rounds up,
`start` pins, and a segment with neither lands directly after whatever its
area already holds. An area is written to the output unless it says
`file = ""`, and each has its own `fillval`, 0 if it gives none. Without `-C`
nothing changes: the curriculum default applies exactly as before.

On the 65816 an area can start in any bank, so a SNES or Apple IIGS program
gives each bank its real address:

```
MEMORY {
    BANK0: start = $008000, size = $8000, fill = yes, bank = 0;
    BANK1: start = $018000, size = $8000, fill = yes, bank = 1;
}
SEGMENTS {
    CODE:  load = BANK0, type = ro;
    CODE1: load = BANK1, type = ro;
}
```

```
asm198x --dialect ca65 --cpu 65816 -C banks.cfg game.s -o game.bin
```

As in ca65, a segment's labels have two-byte addresses unless the source says
`.segment "CODE1": far`. `jsr label` and `lda label` then use the low word, and
reach the bank the code or the data bank register is in. `jsl label`, `jml
label`, `lda f:label`, `^label` and `.faraddr label` use all 24 bits.

### Cycles in the listing

Where the instruction spec carries validated cycle data (6502, Z80, SM83, TMS9900,
6809, CP1610, Z8000, and their relatives), the listing annotates each
instruction with its cost from that spec: one number when the cost is fixed,
`min/max` when a page-cross or branch-taken extra makes it a range. A tail
sums each label's straight-line span — the instructions from the label to the
next label, in address order; it is static cost, not execution. For native
section listings, that order follows physical bytes within the source segment:
ca65 `.org` and `.reloc` change logical addresses without splitting a routine's
total. Different source segments keep separate totals. A CPU whose
spec has no cycle data yet says `no cycle data (backfill pending)` instead of
inventing figures, and a dialect that pre-encodes some instructions marks its
figures as lower bounds.

The lwasm 6809 dialect resolves indexed and stack costs from the emitted
operand bytes. RTI shows `6/15`, since its cost depends on the saved state;
SYNC and CWAI show `>=4` and `>=20`, since they may wait indefinitely.
A label containing either wait has no finite maximum. JSON listings express
that as `"max": null`; complete timing coverage does not imply a finite cost.
Undocumented instructions keep timing unknown and make coverage partial.

The JSON result's computed-instruction cycle records carry authoritative
`bounds: {"min": ..., "max": ...}`. When `bounds` is present, consumers use it
instead of adding the legacy `base`, `page_cross`, and `branch_taken` fields.
Rust consumers can call `CycleRec::range()` for either record shape.
These are nominal processor cycles; external stalls and called routines or
interrupt handlers are outside the straight-line account.

The TMS9900's figures are its own clock cycles, from TI's data manual. A
TMS9900 machine adds wait states to each memory access, and `--machine`
counts them, pricing each access where it lands. On the TI-99/4A, console ROM
and scratchpad RAM take no wait states; expansion RAM and the VDP take exactly
4, through the console's 8-bit interface; sound, speech, GROM and cartridge
space take at least 4, since those devices can stretch an access.

- An instruction's own words are priced at the addresses they are fetched
  from.
- A symbolic operand, `@addr`, is priced at its address.
- Workspace registers are priced where the workspace is, when the program
  says: from an `LWPI` earlier in the same label's span, or from an assertion
  on the label (below). A label starts unknown, since a routine can be
  entered from anywhere, and so does code after `BLWP`, `XOP`, `RTWP` or `X`,
  which switch to a workspace the assembler cannot see.
- Anything else (an operand reached through a register, a context switch's
  new workspace, or an unknown workspace) can take anything from the
  machine's fewest wait states to its most.

To say which workspace a routine is entered with, assert it beside the
routine:

```asm
main:   mov  r1,r2
; asm198x: workspace(main) = $8300
```

Then `MOV R1,R2` in expansion RAM is exactly 18: 14 cycles, 4 for its fetch,
and none for its three register accesses in scratchpad RAM. Without the
assertion, or an `LWPI`, it reads `>=18`. A budget holds only when every
access in the routine is bounded. The listing's tail says `spec plus
ti-99-4a wait states`, and a JSON listing carries `"machine"`. The bytes do
not change.

A workspace assertion is your word, not something the assembler proves. It
can see one way into the routine: code that runs straight on into the label.
When that code set the workspace with `LWPI` and the assertion disagrees,
assembly fails. Every other way in (a jump, a call, an interrupt vector) is
taken on trust. So every figure that rests on an assertion says so: the
listing's tail reads `main ($A000)  2 bytes, 18 cycles, assuming workspace
$8300`, and the label's JSON entry carries `"assumes": {"workspace": 33536}`.
Asserting two different workspaces for one label is an error.

The CP1610's figures are CPU cycles from General Instrument's manual. `SDBD`
is 4, and the instruction after it reads two bytes of data, so `SDBD` then
`MVII` is 4 and 10. When a label sits between them, a jump can reach the
instruction without the `SDBD`, so it shows `8/10`. The manual gives no cost
for `SDBD` before an instruction that reads no data, so that instruction has
no figure and the listing says its figures are lower bounds.

`--machine intellivision` adds the Intellivision's wait cycles, and there are
none: both of Mattel's logic boards tie the CPU's wait input high, so no
memory, cartridge or add-on can stretch an access. The figures are the same,
and the listing names the machine. They still leave out the STIC taking the
bus to fetch display rows, 13 or 14 times a frame. The CPU hands the bus over
between instructions, so that time falls between instructions, outside any
one routine's count. A routine that must fit in a frame needs that time
budgeted on top.

The Z8000's figures are clock cycles from Zilog's *Z8000 CPU Technical
Manual*: nonsegmented for `--dialect z8000`, and segmented for `--dialect
z8001`, with the long address offsets asl emits. Costs that depend on data keep their
range: `DIVL` is `30/744` (a zero divisor stops early), `JP cc` and `RET cc`
are taken or not, and `MULTL` depends on the multiplier's 1 bits. A block
repeat such as `LDIR` is `11 + 9n` for its run-time count of 1 to 65,536
elements, so it shows `20/589835`. `HALT` waits for an interrupt, so it has
no maximum. A shift by a count the source states gives one figure. The figures leave out WAIT-line cycles, which a slow memory or device
adds, and the transactions of the CPU's own refresh controller; no machine in
the family prices those yet.

### The memory map

`--map` reports each memory area of the active layout — capacity, units used,
units free, and the largest contiguous free run, which a pinned segment
(VECTORS at `$FFFA`) can make smaller than the free total suggests. On the
ca65 path the areas are the linker configuration's (the curriculum default,
or a `-C` config); a flat dialect reports its one implicit area, the 64K
address space, or all 16M for a 65816 program that runs past 64K. The same accounting rides the JSON listing and the JSON
result as `areas`. The figures measure the program against the layout — what
a *booted machine* actually leaves free is hardware fact, and arrives with
the reference work that records it.

### Budgets

A comment of one of these forms

```asm
; asm198x: cycles(irq) <= 224
; asm198x: free(PRG) >= $1000
; asm198x: workspace(irq) = $8300
```

is an assertion the assembler acts on. `cycles` holds a routine's
straight-line worst case under a ceiling, counting every conditional extra;
`free` holds a memory area's headroom above a floor. Assembly **fails** when
a budget is broken, naming what was required and what is actual. `workspace`
is different: it declares the TMS9900 workspace a routine is entered with, for
`--machine` figures, and the assembler checks it only against code that runs
straight into the routine (see *Cycles in the listing*). The line is
an ordinary comment to every reference assembler, so the source still
assembles byte-identically elsewhere; only asm198x acts on it. Because it is
an assertion, a malformed spelling, an unknown label or area, or a cycles
budget on a CPU without cycle data is an error rather than a silently
ignored comment. A cycle budget also refuses a routine containing an unbounded
wait: a minimum cost cannot prove a ceiling. RTI budgets use its 15-cycle
maximum.

The native ca65 linker checks cycle budgets too, with either its default NES
layout or a project configuration. A routine ends at the next greater labelled
offset **in its own segment**; equal offsets in other segments do not mix.
Data and reservations carry no execution cost. Includes and macro expansions
count the instructions they emit. Native ca65 listings group emitted source
records by segment, with cycle columns and per-label totals. Segment headings
distinguish CPU bases from file offsets; CHR offsets are section-relative, not
CPU addresses. Header metadata and address-only reservations have no source
rows. Repeated includes and macro expansions list each emitted instance.

The ca65 JSON result carries `section_debug`: each entry composes a Debug198x
`section`, an optional `file_offset`, and the existing `debug` record with
section-relative offsets. The JSON listing carries a `sections` table and
section-qualified lines and labels; an unavailable CPU address is `null`.
Flat results and listings retain their existing shape.

The native vasm path checks cycle budgets with the 68000's figures from
section 8 of Motorola's user's manual. They are clock periods with no wait
states. Where the manual gives only a maximum (`DIVU`, `DIVS`, and `BCHG`,
`BCLR` or `BSET` on a data register), the minimum is the instruction's bus
cycles at four clock periods each. The JSON result carries each
instruction's figures in `section_debug`.

vasm listings are grouped by section too. An instruction whose time depends on
its data or on a branch shows `min/max`. An Amiga hunk or an Atari ST segment
has no address until it is loaded, so its rows give section-relative offsets,
and its heading gives the place of its bytes in the file. BSS rows have no
bytes. With `--machine`, the listing opens with the configuration the figures
assume, and the JSON listing carries it as `"machine"`.

`--machine amiga500` adds an Amiga 500's wait states, with Commodore's A590
for fast RAM, and needs `--exe`: a hunk executable says which memory each
section loads into (`code_c` chip RAM, `code_f` fast RAM, and an untyped
section either), and a flat binary does not. The 68000 shares chip RAM, the
`$C00000` memory and the custom registers with the display, the blitter and
the Copper, which can lock it out with no documented limit. So `amiga500`
assumes a quiet bus: at most four low-resolution bitplanes, and the blitter
and the Copper taking no slots. Then each chip-bus access waits 0 to 3
clocks: one to come into step with the slots, and one two-clock slot lost to
DMA, since the *Hardware Reference Manual*'s Figure 6-9 never gives DMA two
slots in a row. A590 fast RAM waits 0 or 1. Every assembly prints the
assumption. `amiga500-any-dma` drops it: chip-bus accesses then have no upper
bound, so only a routine whose code and data are in fast RAM can pass a
budget. Accesses to the CIAs, the ROM and anything else have no upper bound
in either.

An access is priced at the memory its address names: a label's section, or
an absolute address's region (`$DFF180` is a custom register). Through an
address register, or on the stack, the assembler cannot see where it goes,
so it could be anywhere, unless the routine says where its data lives:

```text
; asm198x: data(copy) = chip
```

`data(<label>)` takes `chip`, `fast` or `slow`, and covers the label and its
local labels (`.loop`), up to the next global label. The stack counts as
data. Without the assertion such a routine has no finite worst case. The
assembler does not split an instruction's bus cycles between fetches and
data, so each is priced across the memory of both.

When memory areas with different `bank` numbers share addresses, the sidecar
gives each section in them a `space` with its bank as the `page`, and no `base`.
Its offsets count from the start of the window the bank is switched into, and
`slot` numbers that window by its size: 16K banks at `$8000` are in slot 2. An
area whose addresses no other bank uses keeps its `base`. The JSON result and
the listing give every section its CPU address, as before.

The sidecar format is specified in
[`debug198x.md`](https://github.com/asm198x/docs/blob/main/debug198x.md) and is frozen
at v1.

## Dialects

`--dialect` selects the **source syntax**, not the CPU. Each front-end matches
an existing assembler, so pick the assembler the source was written for.

The full table — every dialect, what its syntax is for, and every spelling
accepted — is on its own page: [Dialects](dialects.md). It is generated from the
binary, so it cannot fall behind what `--dialect` does.

### Targets

`--cpu` picks a CPU where a dialect serves more than one. For the Z80 dialects
that is `z80` for plain Z80 or `z80n` for Spectrum Next. PasmoNext defaults
to `z80n` and SjASMPlus defaults to `z80`. For ca65, `--cpu` sets the CPU a
program starts on.
Use `--dialect pasmonext --cpu z80` for plain Z80: PasmoNext itself always
takes the Z80N's instructions, and Asm198x refuses them for a Z80 target as its
own check. `pasmo` means Julian Albo's Pasmo, which Asm198x does not assemble
yet; for now it still works as `pasmonext --cpu z80`, with a warning on stderr,
and a later release refuses it. An explicit `--cpu` overrides either default.

`--cpu` also names a chip **directly** when no `--dialect` is given, so
`asm198x --cpu 6809 prog.asm` is lwasm syntax and `--cpu 6502` is ACME's. Any
name from the dialect table works there. With both given, `--dialect` chooses
the syntax and `--cpu` the target.

Unknown CPU names and incompatible CPU/dialect pairs fail before producing any
output files, including with `--message-format=json`. `--target` is a synonym
for `--cpu`; names are case-insensitive.

The table below lists **initial CLI targets**. Dialect aliases from the
[Dialect table](dialects.md) also work in the first column. For compatibility,
`--cpu` accepts those same names and aliases as shorthand for their default CPU
(for example, `--cpu nes` means 6502 and `--cpu pasmonext` means Z80N).

| CLI dialect | Default CPU | Accepted CLI CPUs |
|---|---|---|
| `acme` | `6502` | `6502` |
| `ca65` | `6502` | `6502`, `6502x`, `6502dtv`, `65sc02`, `65c02`, `w65c02`, `65ce02`, `4510`, `45gs02`, `huc6280`, `m740`, `65816`, `sweet16` |
| `65816` | `65816` | `65816` |
| `huc6280` | `huc6280` | `huc6280` |
| `vasm` | `68000` | `68000` |
| `lwasm` | `6809` | `6809` |
| `rgbasm` | `sm83` | `sm83` |
| `pasmonext` | `z80n` | `z80`, `z80n` |
| `sjasmplus` | `z80` | `z80`, `z80n` |
| `8080` | `8080` | `8080` |
| `6800` | `6800` | `6800` |
| `1802` | `1802` | `1802` |
| `8048` | `8048` | `8048` |
| `8035` | `8035` | `8035` |
| `scmp` | `scmp` | `scmp` |
| `f8` | `f8` | `f8` |
| `2650` | `2650` | `2650` |
| `tms7000` | `tms7000` | `tms7000` |
| `pdp11` | `pdp11` | `pdp11` |
| `tms9900` | `tms9900` | `tms9900` |
| `cp1610` | `cp1610` | `cp1610` |
| `z8000` | `z8000` | `z8000` |
| `z8001` | `z8001` | `z8001` |

`next` is also accepted for Z80N. The `8048` row includes its ROM-equipped
aliases; the `8035` row includes the ROM-less 8039/8040 aliases. These two groups
are distinct CLI targets.

These choices set the frontend's initial ISA. Source-level CPU directives retain
their lexical meaning: for example, ACME `!cpu 65816` can enable instructions
later in the source even with `--cpu 6502`. That does not make
`--dialect acme --cpu 65816` a supported CLI combination.

`--dialect ca65` starts on any CPU ca65 V2.19 names, as `ca65 --cpu` does, and
the source can still change CPU with `.setcpu` and the `.P*` commands. The
program is linked as any ca65 program is: under `-C`'s configuration, or the
NES curriculum's layout without one. A CPU only ca65 assembles, such as `m740`
or `sweet16`, selects ca65 with no `--dialect`. `--dialect 65816` and
`--dialect huc6280` are different: they write a flat binary with no linker. Add
`-C` to `--dialect 65816` and it links, as `--dialect ca65 --cpu 65816` does.
The `.debug198x` header names the CPU the program starts on. `disasm` under
ca65 writes source for the CPU named, beginning with `.setcpu`, that assembles
back to the same bytes. An instruction ca65 does not know on that CPU, such as
the DTV's `DCP` or the M740's `MUL`, is written as `.byte` with the instruction
in a comment.

## Exit status and diagnostics

`0` on success, non-zero on failure. A diagnostic carries a severity, a
message, a `(file, line, column)` span and a code. The human form prints what it
knows — `asm198x: file:line:col: error: message`, dropping the column where the
parse did not record one — and the full record is on the
`--message-format=json` path.

Use `asm198x --explain <code>` for a longer explanation of a diagnostic.
The [diagnostic reference](diagnostics.md) carries the same text as the binary.
Codes are assigned at error sites without renumbering existing ones;
`AssemblyError` remains the catch-all for sites not yet classified. JSON
consumers should allow for new code names instead of parsing message wording.

**stdout carries output; stderr carries everything else.** `disasm` and `fmt`
write their result to stdout, `asm` writes bytes to a file, and the summary line
and diagnostics go to stderr, so a pipeline gets the artifact and nothing else.

`--message-format=json` is the exception: it puts a machine-readable result on
stdout — bytes, symbols and the full diagnostic list — for a build script or an
editor. The human form stays on stderr.

JSON reporting still writes explicitly requested files: CLI output options,
source-named images and symbol lists, and source artifacts such as `SAVEBIN`,
`CSPECTMAP` and `LABELSLIST`. SAVE artifacts use the output directory, or
`--outprefix` when supplied, just as in human mode. Each successful artifact
write appears in the JSON result's `warnings` array with `kind: "Note"` and its
resolved destination; these informational notes are not advisory warnings.
`bytes` remains the assembled machine code. A plain JSON query with no output
request writes no file. A failed write returns a non-zero exit status; files
written earlier in that invocation can remain.

Use `--no-save` to skip files requested by source directives in either mode.
JSON still includes the requested names and artifact bytes. Explicit CLI
outputs and normal human-mode defaults still apply. To inspect the result
without writing assembly outputs, use `--message-format=json --no-save`
without output options.

SjASMPlus `SAVENEX` produces a separate NEX executable from
`DEVICE ZXSPECTRUMNEXT` memory, with every command SjASMPlus 1.24.0 has. The
file is V1.2, or V1.3 when `OPEN` asks for file version 3 or a command needs
it. `BANK` and `AUTO` save memory as it stands when that line is reached, and
`CLOSE`, or the end of the program, finishes the file. The library describes it
as an artifact with format `nex`, while `bytes` continues to hold the raw
assembled code.

The checksum `SAVENEX CFG3` asks for is the one SjASMPlus writes. It is not
right for the finished file, so Asm198x warns about it.

Artifact destinations are checked against source files, the primary image and
sidecars before writing. This includes existing hard links and symbolic links.
Repeated artifact names are written in source order, as in the reference.


<!-- sample: acme, file: fill.a, refuses: The number does not fit in 8 bits -->
```asm
* = $c000
        !byte $1234
```

That source is refused, and `--message-format=json` reports it like this. The
payload is one line on the wire; it is shown indented here:

<!-- output: fill.a, json -->
```json
[
  {
    "span": {
      "file": 0,
      "line": 2,
      "col": 15,
      "expansion_frames": [],
      "path": "fill.a"
    },
    "code": "AssemblyError",
    "severity": "Error",
    "message": "The number does not fit in 8 bits",
    "fix": null
  }
]
```

`file` is a file id; v1 assembles a single file, so it is always `0`. A `col` of
`0` means the raising site knew no column — treat the span as the whole line.
`expansion_frames` records the expansions a location came through, innermost
first, and stays empty until a dialect expands macros. `fix` carries a suggested
edit where one is available: a `description`, plus a `replacement` when the fix
is a concrete piece of text to apply at the span.

### Verified recovery

`asm198x disasm --recover -d acme --org 0x2000 --code 0x2000:0x2014 input.bin -o recovered.a`
produces ACME source only after a byte-identical rebuild. `--code START:END`
and `--data START:END` are repeatable half-open CPU address ranges. Unmarked
bytes remain data; data ranges override code. `--label ADDRESS:NAME` supplies
a name, and direct control-flow targets inside the image receive generated
labels. `-o` must name a new file; omit it for stdout.

Use `-d acme` or `--cpu 6502` for the 6502. Use `-d pasmonext`, `--cpu z80` or
`--cpu z80n` for the Z80, which gives PasmoNext source. With none of them, the
CPU is the sidecar's if there is one, and the 6502 if not.

`--prg` reads a C64 program, `--sna` a 48K Spectrum snapshot, and `--tap` a
Spectrum tape. Each gives the load address and the CPU. `--file N` chooses from a
tape with several machine code files. `--org` overrides the address. [Open a
`.prg`, tape or snapshot](../guide/reading-a-binary.md#open-a-prg-tape-or-snapshot)
has examples.

`--sidecar program.debug198x` uses the names in the program's debug sidecar, and
takes the load address from it when you leave out `--org`. Inside `--code`
ranges, bytes that no statement wrote and statements that aren't one whole
instruction stay data. [Use a program's own
names](../guide/reading-a-binary.md#use-a-programs-own-names) covers names
the output dialect can't read, clashes and constants.

The [worked recovery example](../guide/reading-a-binary.md#recover-name-and-change-a-program)
shows how to identify a table, recover a subroutine, and change one instruction.
