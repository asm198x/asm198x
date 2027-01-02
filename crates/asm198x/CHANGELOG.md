# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.0.131](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.130...asm198x-v0.0.131) - 2027-01-02

### Added

- **`--dialect 65816` takes a linker configuration.** `-C project.cfg` links the
  program in banks, as `--dialect ca65 --cpu 65816` already did. Without `-C` it
  still writes a flat binary ([#610](https://github.com/asm198x/asm198x/issues/610)).
- **vasm source can use decimal numbers.** `dc.s`, `dc.d` and `dc.x` write them in the 68881's three formats, and `fequ` names one. `dc.x` works in 53 bits, as vasm does on Apple silicon, and warns when a number needs more ([#1402](https://github.com/asm198x/asm198x/pull/1402)).
- **More vasm words for larger 68000 programs.** `cargs` names a routine's stack arguments, `pushsection` and `popsection` visit another section and come back, and `inline` … `einline` gives a block local labels of its own. `rorg` fills up to a distance into the section, `odd` pads to an odd address, and `ifmacrod` and `ifmacrond` ask whether a macro exists. `if1`, `if2`, `near`, `far` and `module` are read as vasm reads them ([#1402](https://github.com/asm198x/asm198x/pull/1402)).
- **68000 listings.** `--listing` and `--listing-json` now work with vasm source, for a flat binary, an Amiga executable and an Atari ST program. Each section shows its bytes, its source and the clock periods each instruction takes, with totals for each label. An instruction whose time depends on its data shows the least and the most, as in `4/140` for `divu d1,d0` ([#1404](https://github.com/asm198x/asm198x/pull/1404)).

### Fixed

- **65816 code can use its own labels in any bank.** In a segment linked above
  `$FFFF`, `jsr label`, `jmp label`, `lda label` and the other two-byte operands
  were refused as out of range. They now take the low word of the address, as
  ca65 and ld65 make them ([#610](https://github.com/asm198x/asm198x/issues/610)).
- **A `far` label no longer slips into two bytes.** `.word label` and
  `lda label` were accepted for a label in a `far` segment that landed below
  `$10000`. They are now refused wherever it lands, as ca65 refuses them. Write
  `.loword(label)` for the low word, or `f:label` for all three bytes ([#610](https://github.com/asm198x/asm198x/issues/610)).
- **`.bank` has its argument's address size.** `lda .bank(label)` gave the
  two-byte instruction for a label in a `far` segment, where ca65 gives the
  three-byte one ([#610](https://github.com/asm198x/asm198x/issues/610)).
- **A flat 65816 program can be longer than 64K.** `--dialect 65816` stopped at
  64K, though the CPU has 24-bit addresses ([#610](https://github.com/asm198x/asm198x/issues/610)).
- **Running past the end of memory is reported once.** The same error was
  printed 100 times.
- **65816 source can declare `far` names.** `.export`, `.import` and `.global`
  take `name: far`, as ca65 does, so a program can name code and data in another
  bank ([#610](https://github.com/asm198x/asm198x/issues/610)).
- **`jml (address)` assembles**, as another way to write `jml [address]`
  ([#610](https://github.com/asm198x/asm198x/issues/610)).
- **Segment sizes ca65 refuses are refused.** `.segment "X": far` needs the
  65816, and `dp` and `long` are not sizes on any CPU
  ([#610](https://github.com/asm198x/asm198x/issues/610)).

## [0.0.130](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.129...asm198x-v0.0.130) - 2026-12-29

### Added

- **vasm source can switch the optimiser, comment out blocks and lay out structures.** `opt o-` and `opt o+` turn vasm's optimiser off and on from that line, and `rem` … `erem` skips everything between them. `offset 4` gives the labels after it their distances from 4 and writes nothing until the next section. A shift by one can leave the one out, as in `lsl d1`, and `cmp (a0)+,(a1)+` is `cmpm`. vasm turns `asl d3` into `add d3,d0`, so we write that too, with a warning. Options we don't implement are refused by name ([#1399](https://github.com/asm198x/asm198x/pull/1399)).

## [0.0.129](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.128...asm198x-v0.0.129) - 2026-12-29

### Added

- **More of ACME's language assembles.** Decimals, lists, longer strings, functions such as
  `sin()` and `len()`, `@cheap` labels, macros that use themselves, `?` in names, one-line
  blocks, `else if`, `!break`, `!ct` with a table file, and 16-bit values on the 65816 all give
  the bytes that ACME 0.97 gives. The 210 programs that differed from ACME now match it.
  ([#1393](https://github.com/asm198x/asm198x/pull/1393))
- **ACME source does not have to be UTF-8.** Like ACME, the assembler copies a string's bytes as
  they are in the file ([#1393](https://github.com/asm198x/asm198x/pull/1393)).
- **Debug198x source maps for browser Z80 projects** let an editor send the
  assembled image and its source map to an emulator from the same build
  ([#1397](https://github.com/asm198x/asm198x/pull/1397)).
- **vasm source can name its registers and leave a macro early.** `equr` names a register and `reg` (or `equrl`) a `movem` list, `mexit` leaves the macro it is in, and `incdir` adds a folder to look for included files in. `blk`, `db`, `dw`, `dl`, `comment`, `machine 68000` and `mc68000` work too ([#1394](https://github.com/asm198x/asm198x/pull/1394)).

### Changed

- **Source that ACME 0.97 refuses is refused here too.** Most of it will be `asl a`, which has
  to be `asl`: ACME reads the `a` as a symbol. A backslash in a string or file name starts an
  escape, so a Windows path needs `\\` or `/`. The errors and warnings for ACME source also have
  new wording, so check any script that looks for the old text. `asm198x fmt` and `convert`
  still read ACME source as before, and refuse some of what now assembles.
  ([#1393](https://github.com/asm198x/asm198x/pull/1393))

### Fixed

- **Three programs that gave wrong bytes without an error are right:** `!text "a\nb"`,
  `16 >>> 1` and `!text "a" + "b"`
  ([#1393](https://github.com/asm198x/asm198x/pull/1393)).
- **68000 instructions with a size the 68000 doesn't have are refused, not assembled as another size.** `mulu.l` came out as `mulu.w`, `lea.w` as `lea.l`, and `.s` as `.b` on anything but a branch. vasm refuses them all, so source that used one was already broken there ([#1398](https://github.com/asm198x/asm198x/pull/1398)).

## [0.0.128](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.127...asm198x-v0.0.128) - 2026-12-29

### Added

- **`NARG` in 68000 macros**, vasm's count of the arguments the current macro
  was given. It is -1 outside a macro
  ([#1390](https://github.com/asm198x/asm198x/pull/1390)).

### Fixed

- **Comments after 68000 instructions that take no operands**, such as
  `rts back to the caller`, are now ignored, as vasm ignores them. They were
  refused before ([#1390](https://github.com/asm198x/asm198x/pull/1390)).

## [0.0.127](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.126...asm198x-v0.0.127) - 2026-12-29

### Changed

- **`<>` is refused in 68000 source**, because vasm refuses it. Write `!=`
  ([#1387](https://github.com/asm198x/asm198x/pull/1387)).

### Fixed

- **PasmoNext source with something left over after an operand,** in `add hl,a` and the ZX
  Spectrum Next's `push` with a number, now assembles with a warning, as in PasmoNext 0.1.3. It
  comes with `lang198x-z80-asm` 0.3.76
  ([#1385](https://github.com/asm198x/asm198x/pull/1385)).
- **68000 arithmetic is signed and 32 bits wide**, as it is in vasm.
  `$ffffffff>>4`, `$80000000/32` and `$80000000<4` silently gave different
  values before. `dc.b $ffffffff` and `org -4096` are now accepted, and code
  placed above `$80000000` gets the short jumps and branches vasm gives it
  ([#1387](https://github.com/asm198x/asm198x/pull/1387)).
- **`=` and `!=` bind looser than `<` and `>`** in 68000 source, so `9=6<3`
  means `9=(6<3)`, as in vasm
  ([#1387](https://github.com/asm198x/asm198x/pull/1387)).
- **Remainders in 68000 source**: `13%6` and `13//6`
  ([#1387](https://github.com/asm198x/asm198x/pull/1387)).

### Performance

- **Large blocks of space in Z80 source,** such as `ds 32768,$FF`, no longer build an
  expression for every byte
  ([#1385](https://github.com/asm198x/asm198x/pull/1385)).

## [0.0.126](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.125...asm198x-v0.0.126) - 2026-12-29

### Changed

- **`asm198x share` stops when a program is too big** for the memory it shares,
  8 KB on the Mega Drive, and names the source line that goes past the end
  ([#1380](https://github.com/asm198x/asm198x/pull/1380)).

### Fixed

- **vasm expressions and directives.** `~`, `||` and `&&` now follow vasm's
  rules. Invalid section types and `cnop` operands that depend on layout now
  produce errors ([#1379](https://github.com/asm198x/asm198x/pull/1379)).

## [0.0.125](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.124...asm198x-v0.0.125) - 2026-12-29

### Fixed

- **vasm quoted data.** `dc` now follows vasm's recovery rules for quoted
  operands with trailing garbage or a missing closing quote. It emits the
  recovered bytes and reports the problem
  ([#1377](https://github.com/asm198x/asm198x/pull/1377)).

## [0.0.124](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.123...asm198x-v0.0.124) - 2026-12-29

### Added

- **`asm198x share`**, or `share_symbols`, lets a program for one processor use
  the labels of a program for another. It reads the debug file of a Mega
  Drive's Z80 program and writes an include file with its labels at the
  addresses the 68000 sees. The file is ordinary source, so other assemblers
  can read it too. The Mega Drive is the only machine so far
  ([#1375](https://github.com/asm198x/asm198x/pull/1375)).

### Fixed

- **vasm operand spacing.** An unquoted space now ends an operand field as it
  does in vasm. Asm198x warns if the text it skips looks like part of an
  expression. Use `-spaces` to allow whitespace inside operands
  ([#1373](https://github.com/asm198x/asm198x/pull/1373)).
- **A change of processor in an asl-style source** is now an error. Asm198x
  ignored `cpu` lines, so after a switch from an 8080 to a 6800, everything was
  still encoded for the 8080 with no warning. A source that names a processor
  other than the one it's assembled for stops too. Other names for the same
  family, such as `cpu 8085` in 8080 source, still work
  ([#1374](https://github.com/asm198x/asm198x/pull/1374)).
- **`asm198x fmt` keeps `cpu` lines** in asl-style sources, where it used to
  delete them ([#1374](https://github.com/asm198x/asm198x/pull/1374)).

## [0.0.123](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.122...asm198x-v0.0.123) - 2026-12-28

### Added

- **Atari ST programs** with `--tos`, or `assemble_vasm_tos_files`. The file is
  relocatable, so TOS can load it anywhere, and it matches
  `vasmm68k_mot -Ftos -nosym`. Every section of a type joins one text, data or
  bss segment, and PC-relative code can reach all three. Asm198x also warns
  about addresses TOS cannot fix up, which vasm writes without comment
  ([#1368](https://github.com/asm198x/asm198x/pull/1368)).
- **`text`, `cseg` and `dseg`** open a code or data section in the vasm
  dialect, as vasm's do ([#1368](https://github.com/asm198x/asm198x/pull/1368)).

### Fixed

- **Quoted text in the vasm dialect** follows vasm. Single quotes now work
  for text, as in `dc.b 'Hello',0`. A doubled quote stands for one, and a
  backslash is an ordinary character. Outside a `dc.b`, up to four characters
  make one number: `dc.w "AB"` used to write two words, and now writes one
  ([#1368](https://github.com/asm198x/asm198x/pull/1368)).
- **Amiga executables** now match vasm in three rare cases: a `dc.l *` when
  several sections use `*`, a `dcb.l` of the distance between two sections, and
  an address stored in a bss section. Data in a bss section now gets a warning,
  because the program will not hold it
  ([#1368](https://github.com/asm198x/asm198x/pull/1368)).
- **`dc.b` and `dc.w` refuse a value too big for them**, as vasm does. Asm198x
  used to drop the high bits without saying so
  ([#1368](https://github.com/asm198x/asm198x/pull/1368)).

## [0.0.122](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.121...asm198x-v0.0.122) - 2026-12-25

### Fixed

- **`DS 0` at the very end of memory** in SjASMPlus source now takes the
  address from `$10000` back to 0, as SjASMPlus does. Before, `$` and any label
  after it were out by `$10000`, and with a `DEVICE` open the next byte was
  refused. Blocks filled by their own bytes, such as `DS 1,5`, and empty blocks
  in structures did the same
  ([#1363](https://github.com/asm198x/asm198x/pull/1363)).
- **`x @EQU 5` and `x @DEFL 5`** are refused, as in SjASMPlus.

## [0.0.121](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.120...asm198x-v0.0.121) - 2026-12-25

### Added

- **`__DATE__` and `__TIME__` in SjASMPlus source** give the local date and
  time, as SjASMPlus does. `--timestamp <seconds>` or `SOURCE_DATE_EPOCH` sets
  them in UTC instead, for a build that gives the same bytes every time
  ([#1360](https://github.com/asm198x/asm198x/pull/1360)).

## [0.0.120](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.119...asm198x-v0.0.120) - 2026-12-24

### Added

- **SjASMPlus's warning switches.** `OPT -Wno-out0` turns a named warning off
  for the rest of the program, `-Wout0` turns it back on, and `-Wall` and
  `-Wno-all` set them all. Two that start off can be turned on: `rdlow`, for
  `ld a,(5)`, and `decimalz`, for `1.0`. `; nexstack-ok` now silences
  `SAVENEX`'s stack warning as well
  ([#1357](https://github.com/asm198x/asm198x/pull/1357)).
- **SjASMPlus's `OPT --syntax=i`.** Instructions, directives and registers
  then count in any mix of capitals and small letters, such as `Ld Hl,5`
  ([#1357](https://github.com/asm198x/asm198x/pull/1357)).
- **The R800's multiplies in SjASMPlus source.** `mulub a,b` and
  `muluw hl,bc` now assemble; they were always refused
  ([#1357](https://github.com/asm198x/asm198x/pull/1357)).

## [0.0.119](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.118...asm198x-v0.0.119) - 2026-12-24

### Added

- **The rest of SjASMPlus's `SAVENEX`.** `CFG`, `CFG3`, `BAR`, `BANK`,
  `COPPER`, `PALETTE`, `SCREEN` and `CLOSE` with files to add now work, so a
  ZX Spectrum Next program can have a loading screen, from memory or a BMP
  picture. `CFG3`'s checksum matches SjASMPlus's, which is wrong for the
  finished file, so it comes with a warning.
  ([#1354](https://github.com/asm198x/asm198x/pull/1354))

## [0.0.118](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.117...asm198x-v0.0.118) - 2026-12-24

### Fixed

- **SjASMPlus `label+1:` and `label+*:`.** A label written this way points inside the instruction after it, for code that changes itself. `asm198x` ignored the offset and gave the instruction's own address, with no warning, so the program changed the wrong byte. ([#1351](https://github.com/asm198x/asm198x/pull/1351))
- **SjASMPlus includes from inside an included file.** They are now looked for in the `-I` folders too, and then, as SjASMPlus does, in the folder you run `asm198x` from. ([#1351](https://github.com/asm198x/asm198x/pull/1351))
- **SjASMPlus labels named after a condition,** such as `m`, `p` or `z`, work as values: `ld hl,m`. ([#1351](https://github.com/asm198x/asm198x/pull/1351))
- **SjASMPlus `HEX`** takes bytes with spaces between them, `hex 20 50 49`. A **`DEFARRAY`** index may use a macro's argument with a name after it. ([#1351](https://github.com/asm198x/asm198x/pull/1351))

## [0.0.117](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.116...asm198x-v0.0.117) - 2026-12-24

### Added

- **SjASMPlus `BINARY` and `INSERT`.** Both are other names for `INCBIN`. ([#1349](https://github.com/asm198x/asm198x/pull/1349))
- **SjASMPlus `INCTRD`.** It includes a file, or part of one, from a TR-DOS disk image. ([#1349](https://github.com/asm198x/asm198x/pull/1349))
- **SjASMPlus `SAVEHOB`.** It writes part of memory as a Hobeta file, a TR-DOS file kept with its header. ([#1349](https://github.com/asm198x/asm198x/pull/1349))
- **SjASMPlus `ENCODING`.** After `ENCODING "dos"`, text saved as Windows-1251 is changed to DOS-866, until `ENCODING "win"`. ([#1349](https://github.com/asm198x/asm198x/pull/1349))

## [0.0.116](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.115...asm198x-v0.0.116) - 2026-12-24

### Added

- **SjASMPlus `EXPORT`.** It lists labels and their values in a file named after the source file, with `.exp` for its extension. SjASMPlus's warning about that name is given too. ([#1346](https://github.com/asm198x/asm198x/pull/1346))
- **SjASMPlus `HEXOUT` and `HEXEND`.** They write what is assembled as an Intel HEX file. As in SjASMPlus, when a line runs into the next page under `MMU` with `n`, the first byte there has the address just past the slot. ([#1346](https://github.com/asm198x/asm198x/pull/1346))
- **SjASMPlus `INCHOB`.** It includes the data of a Hobeta file, without the header. ([#1346](https://github.com/asm198x/asm198x/pull/1346))

## [0.0.115](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.114...asm198x-v0.0.115) - 2026-12-24

### Added

- **SjASMPlus `OPT --dirbol`.** Directives may start in column 0, except `END`, which stays a label there. ([#1342](https://github.com/asm198x/asm198x/pull/1342))
- **SjASMPlus `OPT --syntax=s`.** Defines and macro arguments replace only whole names, not the parts between underscores. ([#1342](https://github.com/asm198x/asm198x/pull/1342))
- **SjASMPlus breakpoint files.** `BPLIST` writes the breakpoints `SETBREAKPOINT` or `SETBP` sets to a file for Unreal, ZEsarUX, MAME or Fuse. ([#1342](https://github.com/asm198x/asm198x/pull/1342))
- **SjASMPlus `SAVETAP` of the whole machine.** `SAVETAP "file"[,start]` puts a whole ZX Spectrum on a tape behind a loader, for every Spectrum device from 48K up. It was refused. The loaders are SjASMPlus's, under the notice in `LICENSE-SJASMPLUS`. ([#1342](https://github.com/asm198x/asm198x/pull/1342))
- **More of SjASMPlus's Lua calls.** A script can set `sj.current_address`, read `sj.pass`, and call `sj.get_page_at()` without an address. `sj.get_define` and `sj.insert_define` take a missing name, and `sj.insert_define` takes every name SjASMPlus does. ([#1342](https://github.com/asm198x/asm198x/pull/1342))
- **SjASMPlus `DEFDEVICE`.** A program can define a device of its own, with its slot size, its pages and the page each slot starts with. It was refused. ([#1342](https://github.com/asm198x/asm198x/pull/1342))
- **SjASMPlus `EQU value,page`**, which gives a label its page, `SETBRK` and `CLRBRK` for the CSpect emulator, and the conditions `S` and `NS` after `JP` and `CALL`. ([#1342](https://github.com/asm198x/asm198x/pull/1342))

### Fixed

- **SjASMPlus labels after `!`.** `!name:` defined the label but also made it the one that later `.local` names go under, so `name.local` could be refused. The `!` now does what it does in SjASMPlus, and leaves that label alone. ([#1342](https://github.com/asm198x/asm198x/pull/1342))
- **SjASMPlus `MMU` with `n`.** Bytes written to a slot before `MMU` filled it and moved on could go to the wrong page, so `SAVEBIN` and the other save commands could write wrong bytes. The mapping no longer carries over from one pass to the next. ([#1342](https://github.com/asm198x/asm198x/pull/1342))
- **SjASMPlus labels that look like registers.** `Hl`, `Bc` or `Nz` is a label: SjASMPlus reads a register or condition only in capitals or in small letters. `ld hl,Hl` was assembled, without a warning, as if it named the register. ([#1342](https://github.com/asm198x/asm198x/pull/1342))
- **SjASMPlus `RET S` and `RET NS`.** They were assembled as a plain `RET`, without a warning. They are now `RET M` and `RET P`, as SjASMPlus has them. ([#1342](https://github.com/asm198x/asm198x/pull/1342))

## [0.0.114](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.113...asm198x-v0.0.114) - 2026-12-24

### Added

- **SjASMPlus `TEXT` members.** A structure's `TEXT` member takes default bytes in braces, and an instance can give its own. ([#1339](https://github.com/asm198x/asm198x/pull/1339))
- **SjASMPlus words with `@`.** An instruction or directive with `@` before it, such as `@djnz`, is used even where a macro has its name. ([#1339](https://github.com/asm198x/asm198x/pull/1339))

## [0.0.113](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.112...asm198x-v0.0.113) - 2026-12-24

### Added

- **More SjASMPlus tape commands.** `EMPTYTAP` works, and so do `SAVETAP`'s `NUMBERS`, `CHARS` and `HEADLESS` blocks and the values after a block's length. ([#1336](https://github.com/asm198x/asm198x/pull/1336))

### Fixed

- **SjASMPlus tapes of more than one block.** A second `SAVETAP` to the same file now adds to it. It replaced the first block with no warning. ([#1336](https://github.com/asm198x/asm198x/pull/1336))

## [0.0.112](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.111...asm198x-v0.0.112) - 2026-12-24

### Fixed

- **SjASMPlus lines before the first `ORG`.** They are now at address 0 on. They were treated as already at the `ORG`'s address, so `$` and `ALIGN` were wrong there, and a device's memory got their bytes in the wrong place. ([#1332](https://github.com/asm198x/asm198x/pull/1332))
- **SjASMPlus labels that move in the last pass.** A line above such a label now has the label's earlier value, as in SjASMPlus. ([#1332](https://github.com/asm198x/asm198x/pull/1332))
- **SjASMPlus `__FILE__` and `__BASE_FILE__`.** They now give the file's name, not `<source>`. ([#1332](https://github.com/asm198x/asm198x/pull/1332))
- **SjASMPlus `__LINE__` and `__COUNTER__` in Lua scripts.** A script now reads their values, and each line it gives has the number of the line it was given from. ([#1332](https://github.com/asm198x/asm198x/pull/1332))

## [0.0.111](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.110...asm198x-v0.0.111) - 2026-12-24

### Fixed

- **SjASMPlus `IFUSED` and `IFNUSED`.** They always answered that a label was not used, so the code behind `IFUSED` was left out without a warning. They now answer as SjASMPlus does. ([#1328](https://github.com/asm198x/asm198x/pull/1328))
- **SjASMPlus padding in device memory.** Structure and `ALIGN` padding with no fill byte now leaves the memory as it was, instead of writing zeros over it. ([#1328](https://github.com/asm198x/asm198x/pull/1328))
- **SjASMPlus `$` at the end of memory.** After the byte at $FFFF, `$` is now $10000 with a device, so a size worked out from it is right. ([#1328](https://github.com/asm198x/asm198x/pull/1328))

## [0.0.110](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.109...asm198x-v0.0.110) - 2026-12-24

### Added

- **SjASMPlus `EMPTYTRD` and `SAVETRD`.** They write TR-DOS disks for the ZX
  Spectrum: `EMPTYTRD` makes an empty one, and `SAVETRD` adds a file to it,
  replaces one or adds to the end of one. The disks match SjASMPlus 1.24.0's
  byte for byte. The program has to make the disk itself; adding to one from
  outside it is an error
  ([#1326](https://github.com/asm198x/asm198x/pull/1326)).

## [0.0.109](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.108...asm198x-v0.0.109) - 2026-12-24

### Added

- **SjASMPlus `SAVECPCSNA`.** It writes a CPC 464 or 6128 device's memory as a
  snapshot an emulator can load, and matches SjASMPlus 1.24.0's files byte for
  byte. A comma with no start address after it is an error, where SjASMPlus
  writes no file and reports success
  ([#1321](https://github.com/asm198x/asm198x/pull/1321)).
- **SjASMPlus `SAVECDT`.** It writes Amstrad CPC tape files, in all five forms:
  `FULL`, `EMPTY`, `BASIC`, `CODE` and `HEADLESS`. `FULL` makes a tape that
  sets the screen up, loads the whole program and runs it. The tapes match
  SjASMPlus 1.24.0's byte for byte, and `FULL` carries its loader, whose notice
  is in `LICENSE-SJASMPLUS`. Two things it accepts are errors here: a `FULL`
  screen mode other than 0, 1 or 2, which makes a tape that can't run, and
  adding to a tape file the program did not start itself
  ([#1323](https://github.com/asm198x/asm198x/pull/1323)).
- **Debug files for bank-switched ca65 programs.** When a `-C` configuration
  gives several banks the same address, `--debug` now says which bank each
  routine and source line is in, so a debugger can tell them apart. Those
  sections have no fixed address in the file any more: a debugger places them
  where the bank is switched in
  ([#1325](https://github.com/asm198x/asm198x/pull/1325)).

### Fixed

- **Names on SjASMPlus tapes.** `SAVETAP` now writes a name that isn't UTF-8
  with the bytes it has in the source, as SjASMPlus does. It used to put four
  wrong bytes on the tape for each such character
  ([#1323](https://github.com/asm198x/asm198x/pull/1323)).
- **ca65 configurations: `file` and `fillval`.** A memory area with no `file`
  was left out of the output without a word, so such a program linked to an
  empty file. It is now written, as ld65 does. Areas can also have different
  `fillval`s, which was refused
  ([#1325](https://github.com/asm198x/asm198x/pull/1325)).

## [0.0.108](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.107...asm198x-v0.0.108) - 2026-12-24

### Added

- **SjASMPlus `SAVEDEV` and `SAVE3DOS`.** `SAVEDEV` writes any span of a
  device's pages, whichever are mapped in. `SAVE3DOS` writes a Spectrum +3 disk
  file: a program, an array or CODE, with its header. Both save the memory as
  it stands at their line, and match SjASMPlus 1.24.0's files byte for byte
  ([#1318](https://github.com/asm198x/asm198x/pull/1318)).
- **SjASMPlus `SAVEAMSDOS`.** It writes a span of memory as an Amstrad CPC disk
  file, with its AMSDOS header, start address and file type. The files match
  SjASMPlus 1.24.0's byte for byte
  ([#1320](https://github.com/asm198x/asm198x/pull/1320)).

## [0.0.107](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.106...asm198x-v0.0.107) - 2026-12-24

### Changed

- **SjASMPlus `SAVESNA`.** Snapshots are now laid out by Format198x, and the
  files are the same as before. One case is now refused: page 10, 13 or another
  page above 7 at $C000 that a 128K snapshot would mistake for bank 2 or 5.
  SjASMPlus writes a file that contradicts itself
  ([#1315](https://github.com/asm198x/asm198x/pull/1315)).

### Removed

- **Intel Mac packages.** 0.0.106 is the
  [last version with one](https://github.com/asm198x/asm198x/releases/tag/asm198x-v0.0.106).
  macOS 27 no longer runs on Intel, and the 198x family supports the latest
  three versions of macOS on Apple silicon. Older versions stay available, and
  you can still try building from source
  ([#1314](https://github.com/asm198x/asm198x/pull/1314)).

### Security

- **The macOS binary is signed and notarised.** It carries a Developer ID
  signature, and Apple has checked it, so macOS can tell where a downloaded
  copy came from. Homebrew and the installer script work as before
  ([#1314](https://github.com/asm198x/asm198x/pull/1314)).

## [0.0.106](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.105...asm198x-v0.0.106) - 2026-12-24

### Fixed

- **SjASMPlus source that is not UTF-8.** A file saved in Latin-1 or a code
  page now assembles, and each byte in a string stays the byte that was in the
  file, as in SjASMPlus. One `©` in a comment was enough to have the file
  refused. `assemble_sjasmplus_bytes` and `assemble_sjasmplus_next_bytes` take
  a program as bytes ([#1312](https://github.com/asm198x/asm198x/pull/1312)).

## [0.0.105](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.104...asm198x-v0.0.105) - 2026-12-23

### Added

- **SjASMPlus programs that can be loaded anywhere.** `RELOCATE_START`,
  `RELOCATE_END` and `RELOCATE_TABLE` now work, with `HIGH`, `NOREL`,
  `relocate_count` and `relocate_size`. The table lists each address a loader
  must correct, and values it could not correct get SjASMPlus's warnings
  ([#1309](https://github.com/asm198x/asm198x/pull/1309)).

### Fixed

- **Local names in SjASMPlus assignments.** `next equ .loop` now finds the
  `.loop` of the label before `next`, as SjASMPlus does. It was refused. `=`,
  `DEFL` and the address in `name STRUCT = .loop` are fixed too
  ([#1309](https://github.com/asm198x/asm198x/pull/1309)).
- **`__WARNINGS__` in SjASMPlus source.** It was always 0. It now counts the
  warnings given so far, apart from those `asm198x` gives only once a line's
  bytes are written, such as for a value too big for its byte
  ([#1309](https://github.com/asm198x/asm198x/pull/1309)).

## [0.0.104](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.103...asm198x-v0.0.104) - 2026-12-23

### Added

- **`{address}` and `{b address}` read the device's memory back in SjASMPlus
  source,** as the lines before have left it ([#1305](https://github.com/asm198x/asm198x/pull/1305)).

### Fixed

- **`sj.get_byte` and `sj.get_word` see `DEVICE`'s RAMTOP and memory that `MMU`
  runs on into.** They no longer slow down as a program grows ([#1305](https://github.com/asm198x/asm198x/pull/1305)).
- **A program with very many labels, or a long loop that reassigns a name, no
  longer spends most of its time adding up cycles** ([#1307](https://github.com/asm198x/asm198x/pull/1307)).
- **`jp hl`, `jp ix` and `jp iy` assemble in SjASMPlus source,** and a jump may
  go to a label named like a register, as in `call b` or `jr nz,hl` ([#1307](https://github.com/asm198x/asm198x/pull/1307)).

## [0.0.103](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.102...asm198x-v0.0.103) - 2026-12-23

### Added

- **SjASMPlus source can save a Spectrum snapshot with `SAVESNA`,** for the 48K
  machine and those with 128K or more. The start address is the command's own or
  `END`'s. Unlike SjASMPlus, a comma with no address after it is an error, not a
  snapshot silently left unwritten ([#1301](https://github.com/asm198x/asm198x/pull/1301)).
- **`SIZEOF(label)` works in SjASMPlus source.** It gives the bytes from a label
  to the next at its level, or a structure's size. `::` and `:.:` stop the
  count early, as do `ORG` and `MODULE` ([#1303](https://github.com/asm198x/asm198x/pull/1303)).

### Fixed

- **`DEVICE`'s RAMTOP is no longer ignored in SjASMPlus source.** It sets where a
  Spectrum's stack starts and the system variables that point there, and -1
  leaves the memory blank, so files saved from it now match SjASMPlus's.
- **A device named in small letters is new each time SjASMPlus source opens it,**
  and one in capitals is as it was left, pages included, as in SjASMPlus.
  Both kept their memory before ([#1301](https://github.com/asm198x/asm198x/pull/1301)).

## [0.0.102](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.101...asm198x-v0.0.102) - 2026-12-23

### Added

- **SjASMPlus source can use `DISP`.** Code between `DISP address` and `ENT`
  is assembled for that address and placed where it stands, for routines that
  are copied before they run. `PHASE`, `TEXTAREA` and their ends work too, and
  so do the `$$`, `$$$` and `$$$$` forms, which give a memory page or a
  physical address
  ([#1295](https://github.com/asm198x/asm198x/pull/1295)).
- **SjASMPlus source can name its output files as it goes.** Bytes after
  `OUTPUT "file"` go to that file until `OUTEND` or the next `OUTPUT`. `SIZE`
  pads the file, `FPOS` moves about in it, and `TAPOUT` and `TAPEND` add a tape
  block to a file the program has written. Adding to a file that was there
  before is not supported yet, and is refused
  ([#1298](https://github.com/asm198x/asm198x/pull/1298)).
- **SjASMPlus source can map memory with `MMU`.** `MMU 6,20` puts page 20 in
  slot 6, `MMU 0 3,4` fills a range of slots, and a third value sets the
  address. The `e`, `w` and `n` options say what happens when code runs past
  the end of a slot: `n` carries on in the next page, so data can be longer
  than one. `ORG address,page` works too
  ([#1299](https://github.com/asm198x/asm198x/pull/1299)).

## [0.0.101](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.100...asm198x-v0.0.101) - 2026-12-23

### Changed

- **SjASMPlus source is now read by Lang198x's front end,** which follows
  SjASMPlus 1.24.0. `WHILE`, `UNDEFINE`, `DEFARRAY`, `IFUSED`, `OPT push`,
  `OPT --syntax=f`, `out (c),0`, `abs`, `pair`, `exist`, `norel` and `u16` now
  assemble, and so do the Next's instructions after `DEVICE ZXSPECTRUMNEXT`.
  Warnings and errors use SjASMPlus's own words, and an error in a macro is
  reported at the line of its body. Pairs of operands make an instruction each,
  as in `ld b,4,c,6`
  ([#1291](https://github.com/asm198x/asm198x/pull/1291)).

### Fixed

- `--listing` shows the lines of included files again for SjASMPlus and
  PasmoNext source
  ([#1291](https://github.com/asm198x/asm198x/pull/1291)).

## [0.0.100](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.99...asm198x-v0.0.100) - 2026-12-23

### Added

- **`assemble_sjasmplus_lang198x` runs `LUA` and `INCLUDELUA`,** through
  lang198x-z80-asm 0.3.42, in builds with the `lua` feature. A script runs in
  the middle of the pass, so what it reads after `_pc` has moved on, as in
  SjASMPlus 1.24.0. The 15 recorded Lua verdicts now go through the migration
  gate, which still has no differences, and 105 more programs recorded from
  1.24.0 are compared on their printed lines and warnings too. The `asm198x`
  command still uses the older path, whose Lua is unchanged
  ([#1287](https://github.com/asm198x/asm198x/pull/1287)).

### Fixed

- **`pasmonext` reads `#$12` as the number 12h,** as PasmoNext 0.1.3 does, so
  source with a `$` after the `#`, such as `jp c,#$1234` or `nextreg #$12,a`,
  assembles. It was refused with "'#' is not allowed here"
  ([#1286](https://github.com/asm198x/asm198x/pull/1286)).
- **`pasmonext` ignores operands after the Next's `add hl,a`,** as PasmoNext
  0.1.3 does, and warns that it has: `add hl,a,b` is `add hl,a`
  ([#1286](https://github.com/asm198x/asm198x/pull/1286)).
- `SAVETAP` now warns when a block is too long for a tape, over 65,533 bytes.
  The file is still the one SjASMPlus writes, but it does not load. A length
  over `$FFFF` is refused, as in SjASMPlus
  ([#1288](https://github.com/asm198x/asm198x/pull/1288)).

## [0.0.99](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.98...asm198x-v0.0.99) - 2026-12-22

### Changed

- The vasm dialect now refuses a macro called above its definition, defined
  only in an untaken branch, or defined inside a `rept`, as vasm does
  ([#1282](https://github.com/asm198x/asm198x/pull/1282)).
- The lwasm and rgbasm dialects now refuse a macro that is called above its
  definition, defined twice, or defined only in an untaken branch, as lwasm and
  rgbasm do.
  ([#1284](https://github.com/asm198x/asm198x/pull/1284))

### Fixed

- **vasm macros work across an `include`, and always use the right definition.**
  A macro file included at the top of a program now works, as does a macro
  called from an included file. A macro defined twice, or once in each branch
  of an `if`, used to assemble as its last definition wherever it was called,
  with no warning. Check any program that does either
  ([#1282](https://github.com/asm198x/asm198x/pull/1282)).
- **vasm conditionals skip what they don't take.** An untaken branch can hold
  text that wouldn't assemble, or `include` a file that isn't there, and an
  included file or a macro can open or close a conditional
  ([#1282](https://github.com/asm198x/asm198x/pull/1282)).
- **lwasm and rgbasm macros work across an include, and always use the right
  definition.** String symbols cross an include too. A macro defined once in
  each branch of a conditional used to assemble as its last definition, with
  no warning. Check any program that does that.
  ([#1284](https://github.com/asm198x/asm198x/pull/1284))
- **lwasm and rgbasm skip what a conditional doesn't take.** An untaken branch
  can hold text that wouldn't assemble, or include a file that isn't there.
  ([#1284](https://github.com/asm198x/asm198x/pull/1284))
- lwasm's `end` now stops the read, a second `else` turns the branch round
  again, and `ifdef` sees a label, as in lwasm 4.25.
  ([#1284](https://github.com/asm198x/asm198x/pull/1284))

## [0.0.98](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.97...asm198x-v0.0.98) - 2026-12-21

### Added

- Assemble fixed-address 68000 flat binaries with a leading vasm `org`
  directive, including Atari ST boot-disk code
  ([#1277](https://github.com/asm198x/asm198x/pull/1277)).

### Fixed

- Use expressions such as `N*SIZE` in vasm structure and frame offsets when
  the constants are defined earlier in the source
  ([#1279](https://github.com/asm198x/asm198x/pull/1279)).

## [0.0.97](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.96...asm198x-v0.0.97) - 2026-12-21

### Fixed

- **vasm operands with parenthesised expressions.** Absolute operands such as
  `lea lab+3*(4+5),a1` and `lea lab+(3*(4+5)),a1` and displacements starting with
  a bracketed expression such as `lea (A-B)*4(a1),a1` now assemble as vasm does.
  The operand parser previously matched the first `(` against the last `)`
  instead of balancing parentheses, so grouped sub-expressions were mistaken for
  addressing-mode syntax
  ([#1267](https://github.com/asm198x/asm198x/issues/1267),
  [#1258](https://github.com/asm198x/asm198x/issues/1258)).
- **vasm `==` and `!=`.** The vasm dialect now reads `==` and `!=` as equal
  and not equal, in a condition such as `if A==2` and in any expression, as
  vasmm68k_mot does. Previously both failed with `expected a value`.
- **vasm `set` directive.** `set` now defines a rebindable assembly-time symbol
  that can be redefined by later `set` lines (including inside `rept` and with
  self-references such as `A set A-1`), while still refusing collisions with
  labels and `equ`. Previously `set` was unrecognised, so a second assignment
  failed with `label redefined`
  ([#1259](https://github.com/asm198x/asm198x/issues/1259)).
- **vasm macro arguments.** A call now splits its arguments as vasmm68k_mot
  does: an argument in angle brackets passes what is inside, so
  `P <(a1,d0.w)>` works; a comma inside parentheses no longer splits, so
  `P (a1,d0.w),d5` passes two arguments; a space that does not follow a comma
  ends the list; and a trailing comma adds nothing. In a macro body, `\#` gives
  the number of arguments, and an escape vasm gives no meaning loses its
  backslash, so `"\n"` is `"n"`
  ([#1256](https://github.com/asm198x/asm198x/issues/1256)).
- **`fmt` no longer changes a vasm program by moving a label.** The vasm
  formatter now keeps a label on the line of an instruction, `even`, `cnop` or
  `align`, with the operation at column 9 (`e:      rts`). vasm pads before
  these, and a label on the same line takes the address after the padding, so
  moving it to a line of its own changed its value whenever the location
  counter was odd ([#1238](https://github.com/asm198x/asm198x/issues/1238)).
- **68000 `cnop` now matches vasm’s label addresses and fill bytes.**
  A label on the directive takes the aligned address before the offset.
  In code, only whole NOPs at even addresses fill the space after that
  label. Data sections use zeros. This fixes different bytes and symbol
  values for the same source ([#1276](https://github.com/asm198x/asm198x/pull/1276)).

## [0.0.96](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.95...asm198x-v0.0.96) - 2026-12-16

### Fixed

- **vasm macro arguments inside other text.** `\1` to `\9` are now replaced
  wherever they appear in a macro, as vasm does: in an index (`(a1,\1.w)`), a
  size (`move.\1`), a number, a label or a string. They were only replaced when
  they stood alone. Most other uses were refused, but `dc.b "\1"` assembled to
  the characters `\1` instead of the argument

## [0.0.95](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.94...asm198x-v0.0.95) - 2026-12-15

### Performance

- **PasmoNext memory no longer grows with the lines a repeat runs.** Each
  pass now keeps a map of the addresses it wrote instead of a copy of every
  statement that wrote them, so a source whose nested `REPT`s run ten million
  lines stops at the line limit in under 5 MB instead of about 3.5 GB. Output
  is unchanged ([#1252](https://github.com/asm198x/asm198x/pull/1252)).

## [0.0.94](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.93...asm198x-v0.0.94) - 2026-12-14

### Fixed

- `asm198x --dialect vasm --exe` now reports an illegal relocation for
  shifted or masked Amiga Hunk addresses that the loader cannot fix up
  ([#1248](https://github.com/asm198x/asm198x/pull/1248)).

## [0.0.93](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.92...asm198x-v0.0.93) - 2026-12-11

### Fixed

- **vasm hunk executables relocate every address they store.** The
  immediate of `addi`, `subi`, `cmpi`, `andi`, `ori` and `eori` (so
  `cmp.l #label,var` and `add.l #label,var`) and every copy of a
  `dcb.l label` now get a RELOC32 entry. Before, they held an unrelocated
  in-hunk offset at run time. A label in a field a hunk cannot relocate,
  such as `cmp.w #label,var`, `dc.w label` or a branch into another hunk,
  is now refused, as vasm refuses it, instead of assembling to a wrong
  value ([#1237](https://github.com/asm198x/asm198x/pull/1237)).

## [0.0.92](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.91...asm198x-v0.0.92) - 2026-12-05

### Fixed

- **vasm branch diagnostics** report multiple out-of-range branches in one assembly, so you can fix them together. ([#1230](https://github.com/asm198x/asm198x/pull/1230))

## [0.0.91](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.90...asm198x-v0.0.91) - 2026-12-05

### Fixed

- **`assemble_sjasmplus_lang198x` reads names in a condition or repeat
  count as any line reads them,** through lang198x-z80-asm 0.3.38: a
  module's names, a local label and a temporary label reference such as
  `1_b` or `1_f` now resolve in `IF`, `DUP` and the other lines the
  runner evaluates, as SjASMPlus 1.24.0 resolves them
  ([#1224](https://github.com/asm198x/asm198x/pull/1224)).
- vasm `include` and `incbin` now find paths relative to the working
  directory, so projects can build from their root without adding `-I .`.
  Both directives then search the top-level source directory and the `-I`
  paths in order. ([#1228](https://github.com/asm198x/asm198x/pull/1228))

## [0.0.90](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.89...asm198x-v0.0.90) - 2026-12-04

### Added

- Assemble lwasm's `dtb` and `dts` with a reproducible UTC timestamp from `--timestamp` or `SOURCE_DATE_EPOCH`.

### Fixed

- Match ca65 V2.19's location counter in 65CE02 and HuC6280 bit branches, and in the supported M740 bit-branch forms.
- **`assemble_sjasmplus_lang198x` warns of an `ORG` jump only when asked
  for `--raw` output,** through a new `raw` argument, as SjASMPlus 1.24.0
  warns only while an output file is open. Without it, a program with
  several `ORG`s gives no warning, and under `OPT --syntax=w` it assembles
  rather than being refused ([#1220](https://github.com/asm198x/asm198x/pull/1220)).

## [0.0.89](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.88...asm198x-v0.0.89) - 2026-12-04

### Added

- **`assemble_sjasmplus_lang198x` honours SjASMPlus's `OPT --syntax=w`,**
  through lang198x-z80-asm 0.3.37: a warning given where it is on refuses
  the program with the warning's text, as SjASMPlus 1.24.0 does, its own
  warnings and the assembler's alike, unless `-ok` silences it first. With
  that, every SjASMPlus verdict and fixture the migration gate replays
  matches on the Lang198x path, and its list of differences is empty
  ([#1215](https://github.com/asm198x/asm198x/pull/1215)).

### Changed

- **`assemble_sjasmplus_lang198x` counts addresses past $FFFF** as
  SjASMPlus 1.24.0 does without a device: labels go on to $10000 and
  beyond, the bytes go on in the output, and the first byte written there
  warns `RAM limit exceeded`. It also sets a lone `DEVICE` before the last
  pass, as SjASMPlus does, gives `[sldswap]`, `[noramtop]`, `[devramtop]`,
  the `DG` warnings once an assembly, and "Temporary label has different
  address", through lang198x-z80-asm 0.3.36
  ([#1214](https://github.com/asm198x/asm198x/pull/1214)).

## [0.0.88](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.87...asm198x-v0.0.88) - 2026-12-04

### Added

- **`assemble_sjasmplus_lang198x` gives SjASMPlus 1.24.0's warnings from
  its runner and its passes,** through lang198x-z80-asm 0.3.34: `OPT pop`
  with nothing pushed, `UNDEFINE` of an unknown name, `ENDM` ending a
  repeat, an empty macro argument, a backslash in an `INCLUDE`, a module
  left open, too-wide structure defaults, `[fwdref]` for a condition
  reaching forward, `[fileorg]` for an `ORG` that skips output, and a label
  whose last-pass value moved, each placed and worded as SjASMPlus does
  ([#1212](https://github.com/asm198x/asm198x/pull/1212)).

## [0.0.87](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.86...asm198x-v0.0.87) - 2026-12-04

### Changed

- **`assemble_sjasmplus_lang198x` reads more of SjASMPlus 1.24.0,**
  through lang198x-z80-asm 0.3.29: `out (c),0`, `ORG` outside 16 bits,
  `ABS`, `U16`, `NOREL`, `PAIR`, `EXIST`, `?name`, operator words that need
  a break after them, and numbers with a decimal part. It gives SjASMPlus's
  `[opkeyword]` and `[backslash]` warnings, lets `-ok` in a comment silence
  a named one, and writes a `\` in a file name as `/`. The default
  SjASMPlus path is frozen and still refuses nine of these forms; the
  differential corpus records them as gaps
  ([#1209](https://github.com/asm198x/asm198x/pull/1209)).

## [0.0.86](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.85...asm198x-v0.0.86) - 2026-12-03

### Added

- **SjASMPlus's NEX V1.3 files.** `SAVENEX OPEN` with file version 3 now
  writes a V1.3 file, as SjASMPlus 1.24.0 does, where Asm198x refused it
  as not implemented. With `OPEN`, `CORE`, `AUTO` and `CLOSE`, a V1.3 file
  differs from V1.2 only in its version and the offset of its first bank;
  the checksum comes with `SAVENEX CFG3`, which is not written yet
  ([#1205](https://github.com/asm198x/asm198x/pull/1205)).

### Fixed

- Accept ASL's TMS9900 symbolic operands such as `BL @R1` and `JMP @label`.
- Accept ASL's TMS7000 immediate, register-file, peripheral and direct-address spellings, including `#R18`, `@P18` and `STA 03412H`.
- Assemble bare SC/MP jump and memory targets as PC-relative addresses, including labels, with ASL's displacement and page limits.
- Reject RGBDS `LDH` operands that resolve outside `$FF00`–`$FFFF`, including addresses resolved during section placement.
- Match RGBDS 1.0.4's wrapped `JR` targets and signed stack displacement truncation warnings.
- Match ASL's Z8000 validation for duplicate flag and interrupt operands,
  shift or rotate counts with two `#` prefixes, and `R1` as the count in
  block translate instructions.
- Reject negative ACME addresses when the operand leaves more than one addressing width available, as native ACME does.
- Accept `#` before 6809 branch targets and match lwasm's 16-bit truncation of long branches, immediates and explicitly sized memory operands.
- Reject 68000 immediates, quick counts, trap vectors and absolute short addresses outside the ranges vasm accepts.
- Accept vasm octal literals and warn when a parenthesised suffix follows a complete immediate expression.
- Reject unreachable RCA 1802 and Intel 8048 page branches and out-of-range 1802 long branch addresses, as native ASL does.
- Reject invalid F8, Signetics 2650 and TMS7000 branch addresses and match native ASL's 2650 page wrapping.
- Match native ASL's range checks for 6800 addresses and offsets, SC/MP pointer displacements, TMS9900 control words, and Z8000 addresses and I/O ports.
- Match native ca65 on 65816 near addresses, constant address sizes and SWEET16 SET checks. Preserve and warn about native ca65's far indexed 45GS02 Q encodings.

## [0.0.85](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.84...asm198x-v0.0.85) - 2026-12-03

### Fixed

- **PDP-11:** `@(Rn)` now assembles as `@0(Rn)`, with the same zero
  displacement word as ASL ([#1155](https://github.com/asm198x/asm198x/issues/1155)).
- **The browser assemblers now ship with every release.** `@asm198x/z80`,
  `@asm198x/mos6502` and `@asm198x/web` stayed at 0.4.0 on npm from October
  while twelve releases went by, because their version had to be raised by
  hand. Each release now publishes all three at a version that follows it:
  this one publishes 0.4.85
  ([#1181](https://github.com/asm198x/asm198x/pull/1181)).

## [0.0.84](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.83...asm198x-v0.0.84) - 2026-12-03

### Changed

- **`pasmo` and `pasmonext` now assemble what PasmoNext 0.1.3 assembles,
  bugs included,** under 198x's new decision to copy the reference
  ([#1172](https://github.com/asm198x/asm198x/pull/1172)). Each line
  PasmoNext reads other than as written now gets PasmoNext's bytes, with a
  warning saying what it does. Before, these lines were refused:
  - miscompiles such as `sbc hl,1234h` (the Next's `ADD HL,nn`) and
    `ld h,ixh` (`LD IXH,IXH`);
  - the Next's `push nn`, written low byte first;
  - text PasmoNext never reads, as in `org 5 junk` or after `ENDM`;
  - `ret:`, `HEX 0ABh` and a name's `$`, so `ab$c` is `ac`.

  Across passes, a byte an earlier pass wrote where the last pass writes
  nothing stays in the program. A name only an earlier pass defined keeps
  that pass's value. `RB` without `RSSET` ends in PasmoNext's phase error.
  The one exception is `HEX` with a pair that does not start with a hex
  digit, where PasmoNext writes a byte it never set; that line is still
  refused.
- **The `ca65` dialect now gives ca65 V2.19's bytes where ca65 goes against
  the CPU or its manual,** under 198x's new decision to copy the reference
  ([#1176](https://github.com/asm198x/asm198x/pull/1176)). Each such line
  now gets ca65's bytes, with a warning saying what ca65 does:
  - a bare `cop` is `$02`;
  - on the M740, `INC A` and `DEC A` are `$1A` and `$3A`;
  - on the M740, `LDM` lays the address first;
  - on the M740, a bit branch on A lands a byte early.

  The M740's `FST` and `SLW` now assemble, as `$E2` and `$C2`. `scrcode`
  follows cc65's own packages, so `scrcode 1+1` in `cbm` is `$02`.
  `.exitmacro` inside a `.repeat` lets the repeat finish first. Only
  `sprintf-raw-flags` is still a difference, because ca65's result there
  depends on memory it never sets.
- **`pasmo` now means Julian Albo's Pasmo, and a later release refuses it
  until Asm198x assembles that tool.** It used to name PasmoNext 0.1.3 for a
  plain Z80, a mode PasmoNext does not have: PasmoNext always takes the
  Z80N's instructions. `pasmo` still assembles as before, and its warning now
  names the replacement, `--dialect pasmonext --cpu z80`, which assembles
  the same bytes ([#1180](https://github.com/asm198x/asm198x/pull/1180)).

### Fixed

- **vasm:** Immediate operands can contain a quoted comma, as in
  `move.b #',',(a3)+`. Branches also accept scoped local labels named
  `.w` and `.l` ([#1171](https://github.com/asm198x/asm198x/pull/1171)).
- Match ASL's Z8000 operand syntax for memory-first `EX` and `EXB`, and allow
  an `LDM` count without a leading `#`
  ([#1179](https://github.com/asm198x/asm198x/pull/1179)).

## [0.0.83](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.82...asm198x-v0.0.83) - 2026-12-02

### Added

- **The whole Z8000:** every form asl assembles is now byte-identical on both
  the Z8002 and the segmented Z8001, and the disassembler reads each one back
  instead of printing `word` data. That adds the dynamic shifts `SDA`/`SDL`
  with their byte and long forms, `LDM`, `DAB`, `LDAR` and `TESTL`
  ([#1133](https://github.com/asm198x/asm198x/pull/1133)); loads and stores
  through a base register, `ld r1,r2(#4)` and `ld r1,r2(r3)`, for `LD`, `LDB`,
  `LDL` and `LDA` ([#1131](https://github.com/asm198x/asm198x/issues/1131));
  and immediates loaded into or compared with memory, `ld @r1,#5` and
  `cpb 1234h(r1),#5` ([#1142](https://github.com/asm198x/asm198x/issues/1142)).
  Completeness is checked against every form in Zilog's manual and against
  MAME's opcode table, in isa198x's tests.

### Fixed

- **`$` is the location counter** in the 8080, 1802, 8048, SC/MP, F8, 2650,
  TMS7000, TMS9900 and Z8000 dialects, as it is in asl: `jr $`, `lxi h,$+3`.
  These dialects used to read `*` there instead and refused `$`, so source
  written for asl failed. `*` where a value starts is now refused, as asl
  refuses it, and still multiplies after a value. The 6800, PDP-11 and CP1610
  keep `*`, which is what asl uses on those chips
  ([#1132](https://github.com/asm198x/asm198x/issues/1132)).
- **Z8000 refuses R0 as a pointer or index, and byte immediates out of
  range,** as asl does. Both used to assemble to the wrong instruction
  without a warning. A zero in the mode field selects the immediate or
  direct mode, so `ld r1,@r0` came out as an immediate load missing its
  immediate, and `ld r1,1234h(r0)` as `ld r1,1234h`. A byte immediate was
  masked rather than checked, so `addb rl1,#100h` became `#0`.

## [0.0.82](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.81...asm198x-v0.0.82) - 2026-12-02

SjASMPlus source can now be read by Lang198x's front end, on a second path
that nothing reaches by default. It is measured against every SjASMPlus
verdict, and what it does not match yet is listed until it can replace the
current reader.

### Added

- **A second path for SjASMPlus source, through Lang198x's front end.**
  `lang198x-z80-asm` 0.3.10 reads the source, expanding macros, defines,
  conditionals and repeats as SjASMPlus 1.24.0 does, and a new walk runs
  SjASMPlus's three passes over the lines it hands over. Only the hidden
  `assemble_sjasmplus_lang198x` reaches it; `assemble_sjasmplus`, the CLI and
  the web shell still use the current reader. A gate checks it against 3,278
  cases, every SjASMPlus verdict and twelve recorded fixture suites, and
  names the 1,761 it does not match yet, so each step towards the switch
  shows what it fixed. All 829 form and 200 fuzz verdicts already match
  ([#1130](https://github.com/asm198x/asm198x/pull/1130)).

## [0.0.81](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.80...asm198x-v0.0.81) - 2026-12-01

Three more CPUs get cycle counts: the CP1610, the Z8000 and the 68000.
`--machine` prices them on the Intellivision and the Amiga 500, and prices
each TMS9900 access on a TI-99/4A where it lands. Cycle figures above 255
are kept, which changes the cycle-record types.

### Added

- **TMS9900 accesses priced where they land.** With `--machine ti-99-4a`,
  each access is now charged for the memory it reaches: an instruction's
  words at their fetch addresses, workspace registers at the workspace, and a
  symbolic operand at its address. `LWPI` sets the workspace for the code
  after it, and `; asm198x: workspace(<label>) = <addr>` declares the one a
  routine is entered with. An access the assembler cannot place still takes
  the machine's whole range, so a figure can be too high but never too low
  ([#1113](https://github.com/asm198x/asm198x/pull/1113)).
- **CP1610 cycle counts**, from General Instrument's 1975 user's manual:
  `MOVR R0,R1` is 6, `MVI` 10, a branch 7 or 9. `SDBD` carries into the next
  instruction, and a label between them gives a range. `--machine
  intellivision` names the machine and adds nothing: both of Mattel's logic
  boards tie the CPU's wait input high. The STIC's display fetches fall
  between instructions, outside any routine's count
  ([#1122](https://github.com/asm198x/asm198x/pull/1122)).
- **Z8000 cycle counts** for all 420 forms in Zilog's 1983 technical manual,
  segmented figures for the Z8001: `LDIR` is `20/589835` and `DIVL`
  `30/744`. A budget over `HALT` is refused, since it has no worst case
  ([#1124](https://github.com/asm198x/asm198x/pull/1124)).
- **68000 cycle counts on the vasm path**, from section 8 of Motorola's
  user's manual. Ten figures differ from the page: seven misprints settled by
  MAME's microcode-generated core and the manual's own neighbouring rows, two
  `MOVEM` read counts settled by the manual's arithmetic, and
  `BTST Dn,#<data>`, which the manual leaves out, taken from MAME. Costs that
  depend on data keep their range: a branch is 8–10, `MULU` 38 + 2n plus its
  operand, and `DIVU` from its bus cycles up to 140. `cycles(label) <=`
  budgets are checked, and the JSON result carries each instruction's figures
  in `section_debug`; vasm has no listing yet
  ([#1126](https://github.com/asm198x/asm198x/pull/1126)).
- **`--machine amiga500`** adds an Amiga 500's wait states to those figures,
  with Commodore's A590 for fast RAM, and needs `--exe`. It assumes a quiet
  bus (at most four low-resolution bitplanes, blitter and Copper idle) and
  says so on every assembly: a chip-RAM access then waits 0 to 3 clocks, from
  the *Hardware Reference Manual*'s slot allocation, and fast RAM 0 or 1.
  `amiga500-any-dma` drops the assumption, leaving chip RAM open-ended.
  Sections are priced by the memory they load into (`code_c`, `code_f`), and
  `; asm198x: data(<label>) = chip|fast|slow` says where a routine's
  register-indirect and stack accesses go
  ([#1127](https://github.com/asm198x/asm198x/pull/1127)).

### Changed

- **Cycle records are `u32`.** `CycleBounds.min`/`.max` and
  `CycleRec.base`/`.page_cross`/`.branch_taken` were `u8`, which Z8000
  figures overflow. JSON output is unchanged, and machine-priced TMS9900 and
  CP1610 totals above 255 are no longer dropped. This breaks Rust code that
  builds or matches those fields as `u8`
  ([#1124](https://github.com/asm198x/asm198x/pull/1124)).

### Fixed

- **vasm budgets are checked.** The vasm path used to ignore
  `; asm198x: cycles(<label>) <=` in silence, so any budget passed
  ([#1126](https://github.com/asm198x/asm198x/pull/1126)).
- **SjASMPlus** assembles `DEFL` and `=` assignments, including the compact
  form, in source order across passes
  ([#1121](https://github.com/asm198x/asm198x/pull/1121)). Its empty-string
  warnings quote the statement from the literal on, as SjASMPlus 1.24.0 does
  ([#1120](https://github.com/asm198x/asm198x/pull/1120)), and a truncation
  warning gives the original value and the one kept, in hexadecimal
  ([#1125](https://github.com/asm198x/asm198x/pull/1125)).
- **ACME** assembles MEGA65 45GS02 instructions after `!cpu m65`, including
  `CPQ` and the bracketed indirect forms, matching ACME 0.97 on all 75
  prefixed forms ([#1114](https://github.com/asm198x/asm198x/pull/1114)).

## [0.0.80](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.79...asm198x-v0.0.80) - 2026-11-30

TMS9900 code gets cycle counts, including a TI-99/4A's memory wait states
when you ask for them, and three more Z80-family instructions assemble.

### Added

- **TMS9900 cycle counts.** Listings and `cycles(label) <=` budgets now
  cover TMS9900 code, using TI's own timing table and its address-modification
  tables. Costs that depend on data keep their range: jumps are 8–10 cycles,
  `ABS` 12–14, `DIV` 16–124 and a shift by `R0` 22–52. `X` runs an instruction
  chosen at run time, so a budget over code that uses it cannot be proven and
  says so. The bytes are unchanged
  ([#1106](https://github.com/asm198x/asm198x/pull/1106)).
- **`--machine ti-99-4a`** adds the machine's memory wait states to those
  figures, from TI's 1983 technical data. Each instruction word is charged for
  the memory it is fetched from, so `LWPI` costs 10 cycles in console ROM and
  at least 18 in a cartridge. Workspace and operand accesses can land anywhere,
  and some devices stretch an access without limit, so most figures read as a
  minimum (`>=14`), and a budget holds only where every access is bounded.
  Without `--machine`, figures are the CPU's own cycles, as before. An unknown
  machine, or one with a different CPU, is refused with what to use instead
  ([#1111](https://github.com/asm198x/asm198x/pull/1111)).
- **Z80:** `SLL (IX+d)` and `SLL (IY+d)` assemble, and the Spectrum Next's
  `JP (C)` assembles for the Z80N. PasmoNext 0.1.3 and SjASMPlus 1.24.0 give
  the same bytes (isa198x 0.1.14,
  [#1106](https://github.com/asm198x/asm198x/pull/1106)).

### Fixed

- The error for a cycle budget that has no finite worst case no longer
  contains a run of stray spaces
  ([#1106](https://github.com/asm198x/asm198x/pull/1106)).

## [0.0.79](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.78...asm198x-v0.0.79) - 2026-11-30

ACME finds included files where ACME does, `--no-save` keeps a source from
writing files of its own, and SjASMPlus reports two warnings it was missing.

### Added

- **`--no-save`** skips the files a source asks to write: SjASMPlus
  `SAVEBIN`-style artifacts, ACME's `!to` and `!symbollist`, and vasm's
  `output`. Output you ask for on the command line is still written, and so
  is the usual `program.bin` in human mode. With `--message-format=json` and
  no output options, nothing is written, and the JSON still lists each
  requested file and its bytes
  ([#1094](https://github.com/asm198x/asm198x/pull/1094)).

### Changed

- **ACME: `!source` and `!binary` look in the working directory, then each
  `-I` directory in order**, as ACME 0.97 does. They used to look beside the
  file that included them first. If you assemble from outside your project's
  folder, pass that folder with `-I`. Errors still name the including file
  and line ([#1097](https://github.com/asm198x/asm198x/pull/1097)).
- **`asm198x-ir` has its own repository**, [`asm198x/ir`](https://github.com/asm198x/ir),
  and version, starting at 0.1.0, and is no longer published from here. If
  you use it alongside the `asm198x` library, require `asm198x-ir = "0.1"`.
  The CLI is unaffected ([#1107](https://github.com/asm198x/asm198x/pull/1107)).

### Fixed

- **SjASMPlus:** empty quoted values and packed strings longer than 32 bits
  now warn as SjASMPlus 1.24.0 does, in both human and JSON output, with the
  included file and line. An empty value used as a number gets both of
  SjASMPlus's warnings. The bytes are unchanged
  ([#1096](https://github.com/asm198x/asm198x/pull/1096)).
- **ca65:** a cycle budget accepts a scoped label written as the listing
  shows it, such as `cycles(outer::routine) <= 2`. Malformed and unknown
  names still fail ([#1093](https://github.com/asm198x/asm198x/pull/1093)).

## [0.0.78](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.77...asm198x-v0.0.78) - 2026-11-30

PasmoNext becomes one dialect with a CPU choice, and lwasm and RGBASM each
match their reference assembler in one more place.

### Changed

- **PasmoNext is one dialect, `pasmonext`, and the CPU is chosen with
  `--cpu`** ([#1100](https://github.com/asm198x/asm198x/pull/1100)). Before,
  `pasmo` and `pasmonext` were listed as two dialects that differed only in
  their default target. `pasmonext` still defaults to the Z80N; pass
  `--cpu z80` for plain Z80, including when converting to SjASMPlus. `pasmo`
  still works and still defaults to plain Z80, but now prints a deprecation
  warning on stderr, so machine-readable stdout is unaffected. `.debug198x`
  sidecars name the dialect `pasmonext` where they said `pasmo`. CLI help and
  the book use the new name.

### Fixed

- **lwasm:** a quoted `';'` no longer starts a comment, and a quoted `','` no
  longer splits a data list, including inside parentheses. A real comment
  after an `FCC`, `FCN` or `FCS` string still ends the line. The public Rachel
  Dragon 32 client, which stopped at `src/input.asm:90`, now builds to
  lwasm 4.25's exact bytes
  ([#1092](https://github.com/asm198x/asm198x/pull/1092)).
- **RGBASM:** the 17 SM83 register and condition names (`A B C D E H L AF BC
  DE HL SP HLD HLI NZ Z NC`, in any case) are rejected as labels, as
  RGBDS 1.0.4 rejects them. The error points at the original line in an
  included file. Local labels, and names that only contain one of these
  words, are unaffected
  ([#1090](https://github.com/asm198x/asm198x/pull/1090)).

## [0.0.77](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.76...asm198x-v0.0.77) - 2026-11-07

### Fixed

- **ca65:** resolve long forward-alias chains without exhausting the process
  stack. The existing 501-name native fixture now assembles on a 1 MiB stack;
  circular aliases still reject.
- **ACME:** keep absolute addressing for a symbol first read before its
  definition, including later uses after its value is known, as ACME 0.97
  does. Both remaining BBC Micro sprite patterns now produce ACME's bytes.
- **RGBASM:** write CPU addresses for labels and source lines in `--sym`,
  `--debug` and listings. These outputs previously used section offsets,
  so tools consuming them could point at the wrong address.

## [0.0.76](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.75...asm198x-v0.0.76) - 2026-11-06

The vasm dialect now writes the bytes vasm itself writes, and two ca65
functions match ca65.

### Changed

- **vasm: 68000 source is optimised exactly as `vasmm68k_mot` 2.0f optimises
  it by default** ([#1059](https://github.com/asm198x/asm198x/pull/1059)).
  Absolute addresses shorten to `abs.w`, same-section labels are reached
  PC-relative, `jmp`/`jsr` become `bra`/`bsr`, and the `moveq`, `movem`, `lea`,
  `add`/`sub`, `cmp` and `asl` rewrites apply, all as vasm's manual and backend
  define them. Branches size the way vasm's pass loop sizes them, and only
  absolute values are optimised, so a small section offset no longer turns
  `add.l #label,d0` into `addq`. The same source can give different bytes from
  0.0.75; they are now vasm's. All 442 Amiga sources in Code198x's pattern
  library build to vasm's hunk executable, where 103 did before.

### Fixed

- **vasm:** a label before any `section` opens vasm's default section, `ds`
  takes a forward count, an `equ` of a forward label is relocated, and `*` in
  `dc` and `dcb` reads the address vasm reads
  ([#1059](https://github.com/asm198x/asm198x/pull/1059)).
- **ca65: `.sprintf` formats as ca65 does, not as C's `printf` does**
  ([#1056](https://github.com/asm198x/asm198x/pull/1056), through
  lang198x-ca65 0.0.34). `%x` is signed, `+` and a space mark unsigned
  conversions, `%#x` of 0 is `0x0`, and `%s` and `%c` pad on the right.
- **ca65:** `.mid` with a start below 0 or above 100 starts at 0, as ca65
  does, so `.mid(200, 1, {7})` gives `07`
  ([#1058](https://github.com/asm198x/asm198x/pull/1058), through
  lang198x-ca65 0.0.35).
- **Release binaries for Apple Silicon build on `macos-15`**
  ([#1055](https://github.com/asm198x/asm198x/pull/1055)). GitHub retired the
  `macos-14` runner, which cancelled the first 0.0.75 release build.

### Documentation

- **The book's comparison figures now include Code198x's pattern library**
  ([#972](https://github.com/asm198x/asm198x/pull/972)): 2,047 sources on 30
  machines, each with a verdict from its machine's reference assembler. Two
  BBC Micro sources still differ from ACME and are listed on the divergences
  page under [#968](https://github.com/asm198x/asm198x/issues/968).

## [0.0.75](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.74...asm198x-v0.0.75) - 2026-11-06

This release matches three reference assemblers more closely, including
refusing source they refuse. Two of the changes can stop source that 0.0.74
built: see *Changed*.

### Changed

- **ACME: Force Bits choose an operand's width before its value does**
  ([#1051](https://github.com/asm198x/asm198x/pull/1051)). A literal written
  with leading zeros (`$0070`, `%0000000001110000`, `&0160`), any symbol
  defined from one, and the `+1`/`+2`/`+3` postfixes set the addressing width
  as ACME 0.97 does, through symbols and expressions. `<`, `>` and `^` force
  eight bits. So `NR = $0070` then `lda NR` now gives `AD 70 00`, as in ACME,
  where 0.0.74 wrote `A5 70`. Source that ACME refuses as "Number out of range",
  such as `(NR),y` with a 16-bit force, is refused too.
- **Game Boy: `--gb-rom` links as plain `rgblink` does** (breaking,
  [#1053](https://github.com/asm198x/asm198x/pull/1053)). A ROM0 section must
  fit `$0000`–`$3FFF` and a ROMX section `$4000`–`$7FFF`, refused with
  rgblink's own messages. A program laid out as one flat 32 KB ROM0 now needs
  `--tiny`.

### Added

- **`--tiny`** links a Game Boy ROM as `rgblink -t` does: one flat 32 KB ROM,
  with gaps padded with `$00`
  ([#1053](https://github.com/asm198x/asm198x/pull/1053)).
- **ACME literals and postfixes:** `&` octal, `0x` and `0b` literals, the `^`
  bank-byte operator, and `+1`/`+2`/`+3` postfixes on mnemonics and symbol
  definitions ([#1051](https://github.com/asm198x/asm198x/pull/1051)).

### Fixed

- **pasmo and pasmonext:** an instruction or directive followed by a colon,
  such as `halt:`, is refused as PasmoNext refuses it. Before, it assembled to
  nothing ([#1050](https://github.com/asm198x/asm198x/pull/1050), through
  lang198x-z80-asm 0.2.6).
- **rgbasm:** equal-sized floating ROM0 sections are placed in rgblink's order,
  and a program that stops before the header at `$0150` is finished as
  rgblink and rgbfix finish it
  ([#1053](https://github.com/asm198x/asm198x/pull/1053)).

## [0.0.74](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.73...asm198x-v0.0.74) - 2026-11-03

### Added

- *(ca65)* read source files as bytes, as ca65 does
- *(ca65)* follow org_per_seg, merge_scopes and far scopes in the walk
- *(ca65)* join lines under .linecont and c_comments
- *(ca65)* read the nine token features
- *(ca65)* read names under .case off and .localchar
- *(ca65)* size a .proc's name by its size, and check one-byte addresses
- *(ca65)* resolve .bank from the link config's bank attributes
- *(ca65)* ca65's macro packages and CPU_ constants in the walk
- *(ca65)* follow ca65's .dbg file table and scopes
- *(ca65)* keep ca65's character map, and record the new verdicts
- *(disasm)* disassemble every CPU ca65 knows
- *(cli)* start a ca65 program on the CPU --cpu names
- *(ca65)* assemble the 65816 through the walk, and delete the old readers
- *(ca65)* assemble and format the HuC6280 through the walk
- *(ca65)* format ca65 source with Lang198x's formatter
- *(ca65)* assemble the 4510 in the walk, and check branch distances
- *(ca65)* carry on past errors in the engine, and stop at .fatal
- *(ca65)* report every error, as ca65 does
- *(ca65)* read records in the walk
- *(ca65)* know the distance between two labels in the walk
- *(ca65)* keep ca65's CPU stack and check its settings in the walk
- *(ca65)* follow ca65 on `.reloc`, `.org` across segments and macro lines
- *(ca65)* let the walk's equates read names defined further on
- *(ca65)* warn in the walk as ca65 and ld65 do
- *(ca65)* give the walk's link a debug record by segment

### Dependencies

- *(deps)* take lang198x-ca65 0.0.33 for reading source as bytes
- *(deps)* take lang198x-ca65 0.0.32 for its meaning features
- *(deps)* take lang198x-ca65 0.0.31 for its parsing features
- *(deps)* take lang198x-ca65 0.0.30 for its joining settings
- *(deps)* take lang198x-ca65 0.0.29 for its token features
- *(deps)* take lang198x-ca65 0.0.27
- *(deps)* take lang198x-ca65 0.0.26
- *(deps)* take lang198x-ca65 0.0.25
- *(deps)* take lang198x-ca65 0.0.24
- *(deps)* take lang198x-ca65 0.0.23
- *(deps)* take isa198x-disasm 0.1.11
- *(deps)* take lang198x-ca65 0.0.22 and isa198x 0.1.10
- *(deps)* take lang198x-ca65 0.0.21 and isa198x 0.1.9
- *(deps)* take lang198x-ca65 0.0.20 and isa198x 0.1.8
- *(deps)* take lang198x-ca65 0.0.19

### Fixed

- *(ca65)* name a cheap local as a member of its label
- *(ca65)* count a token function's uses from where it sits on the line
- *(ca65)* read SWEET 16 with its own instructions
- *(ca65)* refuse the walk's unimplemented words as the surface declares
- *(ca65)* report where ca65 does in the walk
- *(ca65)* circles, fills and late names in the walk as ca65 V2.19 has them
- *(ca65)* follow ca65 V2.19 in the walk on the gaps the switch found
- *(ca65)* let an import in a scope hide a name further out
- *(ca65)* refuse one-byte data that does not fit, as ca65 does

## [0.0.73](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.72...asm198x-v0.0.73) - 2026-10-27

### Added

- read ca65's included files in the walk
- pass ca65's messages and assertions on through the walk
- keep ca65's imports and exports in the walk
- answer ca65's functions of tokens and symbols in the walk
- place ca65 segments in the walk, and build the NES curriculum
- keep ca65 scopes in the walk over Lang198x's front end
- walk ca65 programs over Lang198x's ca65 front end
- sjasmplus fake instructions, index-half spellings and sli
- format pasmo and pasmonext source with Lang198x's formatter
- make the walk the default path for pasmo and pasmonext
- run PasmoNext's third pass in the walk
- take PasmoNext's --bracket and --w8080 on the walk's path
- keep the Next's banks and SAVEBIN in the walk
- give PasmoNext's warnings and MESSAGE lines on the walk's path
- keep PasmoNext's structures and reserve counter in the walk
- take PasmoNext's --nocase, --equ and --alocal on the walk's path
- keep PasmoNext's scopes in the walk over Lang198x's front end
- assemble PasmoNext through Lang198x's front end, as a second path

### Fixed

- give the ca65 readers ca65's two arithmetic levels
- read unary plus, := and a spaced label colon in ca65
- read the sjasmplus syntax the 1.24.0 probes found missing
- reject PasmoNext's dropped block-end text on the walk's path
- name PasmoNext's bugs as deviations in the walk's gate, not copies
- check the curriculum's PasmoNext verdicts on the second path in CI

## [0.0.72](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.71...asm198x-v0.0.72) - 2026-10-23

The boundary between the dialect front ends and the assembler back end now
ships as its own crate, [`asm198x-ir`](https://crates.io/crates/asm198x-ir).
`asm198x` still re-exports everything it moved, at the same paths, so existing
imports keep working. ([#934](https://github.com/asm198x/asm198x/pull/934), [#935](https://github.com/asm198x/asm198x/pull/935))

### Added

- SjASMPlus writes native NEX V1.2 files for the ZX Spectrum Next.
  ([#743](https://github.com/asm198x/asm198x/pull/743))

### Fixed

- ca65 macros, repeats and text functions now capture, bind and expand tokens
  as ca65 does: generated and end labels, register names, character tokens,
  include order and UTF-8 bodies survive expansion, and repeats stop when the
  source ends. ([#767](https://github.com/asm198x/asm198x/pull/767), [#769](https://github.com/asm198x/asm198x/pull/769), [#772](https://github.com/asm198x/asm198x/pull/772),
  [#777](https://github.com/asm198x/asm198x/pull/777), [#790](https://github.com/asm198x/asm198x/pull/790), [#894](https://github.com/asm198x/asm198x/pull/894))
- ca65 scopes, labels and constants follow native rules, including cheap
  locals, exports inside named scopes, aliases, enums and record fields.
  ([#763](https://github.com/asm198x/asm198x/pull/763), [#780](https://github.com/asm198x/asm198x/pull/780), [#783](https://github.com/asm198x/asm198x/pull/783), [#787](https://github.com/asm198x/asm198x/pull/787),
  [#789](https://github.com/asm198x/asm198x/pull/789), [#792](https://github.com/asm198x/asm198x/pull/792), [#793](https://github.com/asm198x/asm198x/pull/793), [#799](https://github.com/asm198x/asm198x/pull/799),
  [#804](https://github.com/asm198x/asm198x/pull/804), [#805](https://github.com/asm198x/asm198x/pull/805), [#811](https://github.com/asm198x/asm198x/pull/811), [#816](https://github.com/asm198x/asm198x/pull/816))
- ca65 numbers and strings accept native forms, such as hexadecimal suffixes,
  and reject what ca65 rejects: oversized numbers, malformed literals, and
  out-of-range origins and far addresses. Invalid empty calls are refused
  instead of crashing. ([#818](https://github.com/asm198x/asm198x/pull/818), [#823](https://github.com/asm198x/asm198x/pull/823), [#831](https://github.com/asm198x/asm198x/pull/831),
  [#929](https://github.com/asm198x/asm198x/pull/929))
- ca65 4510 and 65816 code assembles as ca65 does, including 4510 bit branches
  and word pushes, address-size overrides and 65816 address words.
  ([#746](https://github.com/asm198x/asm198x/pull/746), [#750](https://github.com/asm198x/asm198x/pull/750), [#752](https://github.com/asm198x/asm198x/pull/752), [#753](https://github.com/asm198x/asm198x/pull/753))
- ca65 segments keep their counters across segment changes, BSS writes no file
  bytes and reports initialised data, and debug records keep logical
  addresses. ([#808](https://github.com/asm198x/asm198x/pull/808), [#809](https://github.com/asm198x/asm198x/pull/809), [#824](https://github.com/asm198x/asm198x/pull/824), [#828](https://github.com/asm198x/asm198x/pull/828))
- Formatting ca65 source keeps the whole file without running its directives,
  and HuC6280 formatting keeps macro templates. ([#859](https://github.com/asm198x/asm198x/pull/859),
  [#905](https://github.com/asm198x/asm198x/pull/905))
- SjASMPlus keeps a local label after `ENDS` under the last ordinary label, as
  SjASMPlus 1.24 does. ([#945](https://github.com/asm198x/asm198x/pull/945))
- SjASMPlus resolves derived forward constants across passes, honours
  `DISPLAY` formats, expands `DEFINE` names inside numbers, evaluates signed
  remainders and accepts digit separators. ([#732](https://github.com/asm198x/asm198x/pull/732), [#736](https://github.com/asm198x/asm198x/pull/736),
  [#738](https://github.com/asm198x/asm198x/pull/738), [#740](https://github.com/asm198x/asm198x/pull/740), [#744](https://github.com/asm198x/asm198x/pull/744))
- SjASMPlus and Pasmo quoted literals keep their native boundaries: packed
  single quotes assemble, and malformed triple apostrophes are rejected.
  ([#858](https://github.com/asm198x/asm198x/pull/858))
- ACME leaves `!skip` regions at either end of the output unwritten, as
  current ACME does. Debug addresses stay correct after a trimmed leading gap,
  and `!initmem` no longer lengthens the output. ([#943](https://github.com/asm198x/asm198x/pull/943))
- RGBDS `MUL`, `DIV`, `ROUND` and `TZCOUNT` produce the same values as
  RGBDS. ([#935](https://github.com/asm198x/asm198x/pull/935))

## [0.0.71](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.70...asm198x-v0.0.71) - 2026-10-16

### Fixed

- ca65 configurations with unfilled MEMORY areas now emit their used file extents, preserving internal gaps and CPU addresses without appending unused capacity. Filled empty areas and omitted `.res`/`.align` fill bytes also follow native ld65 output. ([#723](https://github.com/asm198x/asm198x/pull/723))
- SjASMPlus logical expressions now work consistently in ASSERT, EQU, data and IF, with native comparison precedence, -1/zero truth values and eager operand evaluation. ([#726](https://github.com/asm198x/asm198x/pull/726))
- SjASMPlus shifts now use signed 32-bit operands and intermediate results with native count masking, so expressions such as `1<<32` and `(1<<31)>>31` emit the correct bytes. Oversized numeric literals are rejected. ([#727](https://github.com/asm198x/asm198x/pull/727))
- Native ecosystem audit uploads now require the complete report, process logs and generated tables, so a partial upload cannot look like a complete capture. ([#729](https://github.com/asm198x/asm198x/pull/729))

## [0.0.70](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.69...asm198x-v0.0.70) - 2026-10-16

### Fixed

- Pasmo programs that cross `$FFFF`, including negative `DEFS` counts, now
  produce the native wrapped memory image with correct labels, entry points
  and debug addresses. Tape output rejects images that cannot fit a block
  before replacing an existing file. ([#710](https://github.com/asm198x/asm198x/pull/710))
- SjASMPlus accepts uppercase and lowercase word expression operators with its
  native precedence and logical `NOT`, while preserving Pasmo's distinct rules.
  ([#711](https://github.com/asm198x/asm198x/pull/711))
- SjASMPlus double-quoted data decodes native backslash escapes and preserves
  escaped delimiters, packed word/wide values and marked or terminated strings.
  Formatting retains the same bytes; malformed input preserves prior output.
  ([#713](https://github.com/asm198x/asm198x/pull/713))

## [0.0.69](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.68...asm198x-v0.0.69) - 2026-10-16

Native archive publication for 0.0.68 was stopped after finding the regression
below. This release also includes its Pasmo arithmetic and ca65 layout fixes.

### Fixed

- Supplied ca65 linker layouts now skip absent segments, including their pinned
  starts and alignment. Explicitly selecting an empty segment still reserves its
  position, as ld65 does. The built-in NROM vector reservation is preserved.
  ([#705](https://github.com/asm198x/asm198x/pull/705))

## [0.0.68](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.67...asm198x-v0.0.68) - 2026-10-16

### Fixed

- Pasmo and PasmoNext now apply native 16-bit arithmetic before enclosing
  operations, so overflow, division, comparisons and shift counts produce the
  same bytes as the reference assembler. Native operator spellings and signed
  index displacements retain their dialect rules.
  ([#701](https://github.com/asm198x/asm198x/pull/701))
- A supplied ca65 linker layout can use its full declared memory area without
  inheriting NROM's vector limit. Real segment overlaps and ROM/RAM overflow
  fail against the active layout before bytes can be truncated. Default NROM
  vector-overlap diagnostics remain helpful.
  ([#703](https://github.com/asm198x/asm198x/pull/703))

## [0.0.67](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.66...asm198x-v0.0.67) - 2026-10-16

### Fixed

- Preserve quoted comment delimiters in SjASMPlus source, semicolons in Pasmo
  strings and character literals in Z80 data lists. These values no longer lose
  source text while parsing comments or splitting operands.
  ([#697](https://github.com/asm198x/asm198x/pull/697), [#691](https://github.com/asm198x/asm198x/pull/691), [#694](https://github.com/asm198x/asm198x/pull/694))
- Keep Pasmo repetition blocks inside macro bodies until the macro is expanded.
  ([#689](https://github.com/asm198x/asm198x/pull/689))
- Explain that dialect conversion works on one source file and cannot resolve
  include files or other external inputs.
  ([#692](https://github.com/asm198x/asm198x/pull/692))
- Accept 68000 disassembly origins above 16 bits while retaining address-range
  checks for narrower CPUs. Reject output-file, container and assembly-only
  options that ordinary disassembly previously ignored, before reading input.
  Ordinary listings still go to standard output.
  ([#683](https://github.com/asm198x/asm198x/pull/683), [#682](https://github.com/asm198x/asm198x/pull/682))
- Describe the implemented multi-CPU assembler, disassembler and formatter
  coverage in package metadata, CLI help and the reference guide.
  ([#676](https://github.com/asm198x/asm198x/pull/676), [#685](https://github.com/asm198x/asm198x/pull/685))

### Changed

- Require release packaging to use the committed Cargo.lock unchanged. Each
  native archive comes with an unsigned receipt binding its source commit, lock,
  target, producer run and archive/executable hashes. Candidate qualification
  rejects missing or conflicting proof before publication. These receipts do
  not establish the compiled dependency/features graph or a signing identity.
  ([#684](https://github.com/asm198x/asm198x/pull/684))

- Require 24 archive qualification cases on all five native targets, including
  the recent disassembly, conversion and quoted-data fixes.
  ([#680](https://github.com/asm198x/asm198x/pull/680))
- Reject SjASMPlus string escapes that require unsupported decoding rather than
  emitting incorrect bytes. Full native escape compatibility remains tracked
  in [#696](https://github.com/asm198x/asm198x/issues/696).
  ([#697](https://github.com/asm198x/asm198x/pull/697))

## [0.0.66](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.65...asm198x-v0.0.66) - 2026-10-15

### Fixed

- Protect source and binary inputs when a primary image or sidecar names the same file through a path alias, symlink or hard link. Reject conflicting sidecar destinations before writing. ([#654](https://github.com/asm198x/asm198x/pull/654), [#655](https://github.com/asm198x/asm198x/pull/655), [#671](https://github.com/asm198x/asm198x/pull/671))
- Preserve the previous image when a requested sidecar or SAVE destination fails preflight validation. ([#646](https://github.com/asm198x/asm198x/pull/646))
- Return file I/O failures as JSON diagnostics and write requested memory maps in JSON mode. ([#648](https://github.com/asm198x/asm198x/pull/648), [#653](https://github.com/asm198x/asm198x/pull/653))
- Reject unknown or incompatible `--cpu` selections instead of silently assembling for the dialect's default CPU. ([#665](https://github.com/asm198x/asm198x/pull/665))
- Keep Pasmo diagnostics, listings and debug records on their original source lines when `--equ` supplies constants. ([#660](https://github.com/asm198x/asm198x/pull/660))
- Preserve comments on ACME block delimiters and SjASMPlus repetition delimiters during formatting. Reject assembly-only container, linker, prefix and origin options under `fmt` before opening its destination. ([#661](https://github.com/asm198x/asm198x/pull/661), [#662](https://github.com/asm198x/asm198x/pull/662), [#664](https://github.com/asm198x/asm198x/pull/664))
- Locate invalid device page and slot diagnostics at the statement that caused them. ([#649](https://github.com/asm198x/asm198x/pull/649))
- Install and import the actual published `@asm198x/z80@0.4.0` package in the npm instructions, including Node's WASM initialization. ([#669](https://github.com/asm198x/asm198x/pull/669))

### Changed

- Require the candidate archives to pass 16 behavioral and identity checks on native Windows x86-64, macOS ARM64/x86-64 and Linux ARM64/x86-64 before GitHub hosting and Homebrew publication. Missing, failed, cancelled or skipped qualification blocks hosting; corruption controls prove the gate can reject bad archives and output. ([#672](https://github.com/asm198x/asm198x/pull/672))

## [0.0.65](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.64...asm198x-v0.0.65) - 2026-10-14

### Fixed

- Pasmo and PasmoNext accept `AND`, `OR`, `XOR` and `NOT` in expressions,
  with native operator precedence. Bitwise and boolean results remain unsigned
  16-bit values when another expression, `IF` or `DEFS` uses them, so nested
  conditions and fill expressions match the reference assembler.
  ([#638](https://github.com/asm198x/asm198x/pull/638))
- Pasmo `DEFS`/`DS` use the low 16 bits of the final reserve count before
  allocating bytes and advancing labels. For example, `defs -65535,$a5`
  emits one byte and `defs 65536` emits none.
  ([#636](https://github.com/asm198x/asm198x/pull/636))

## [0.0.64](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.63...asm198x-v0.0.64) - 2026-10-14

### Fixed

- Pasmo and PasmoNext now accept the optional fill byte in `DEFS`/`DS` and
  the live `$` location counter in their length expressions. Existing source
  such as `defs $8040-$,0` assembles unchanged, with reference-checked fill
  bytes and formatter round trips.
  ([#630](https://github.com/asm198x/asm198x/pull/630))

## [0.0.63](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.62...asm198x-v0.0.63) - 2026-10-13

### Fixed

- JSON assembly now writes source-requested SAVE and symbol-map files rather
  than only describing them. The files follow the same output-directory and
  `--outprefix` rules as human reporting; successful writes appear as
  informational notes in the JSON result. Human output also honors SAVE
  requests when a CLI container such as `--tapbas` is selected.
  ([#626](https://github.com/asm198x/asm198x/pull/626))

## [0.0.62](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.61...asm198x-v0.0.62) - 2026-10-13

### Fixed

- JSON assembly now writes the files requested by ACME `!to` and
  `!symbollist`, and vasm `output`, instead of returning success without
  creating them. Source-relative paths, native framing and CLI overrides
  match human reporting. Plain JSON queries still create no file.
  ([#624](https://github.com/asm198x/asm198x/pull/624))

## [0.0.61](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.60...asm198x-v0.0.61) - 2026-10-13

### Fixed

- Write native TAP, TZX, SNA and PRG images when JSON reporting is enabled.
  Previously these container switches could write raw machine code to the image
  file and report success. Invalid container inputs now fail before writing;
  the JSON result continues to report the assembled machine code.
  ([#620](https://github.com/asm198x/asm198x/pull/620))

## [0.0.60](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.59...asm198x-v0.0.60) - 2026-10-10

### Fixed

- preserve ACME CPU selection and live PC conditions ([#605](https://github.com/asm198x/asm198x/pull/605))

## [0.0.59](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.58...asm198x-v0.0.59) - 2026-10-07

### Added

- Install native ARM64 Linux archives and Homebrew packages, alongside the
  existing x86-64 Linux and macOS packages. Native Linux installation checks
  verify the formula's checksum and assemble a program before updating the tap.
  ([#604](https://github.com/asm198x/asm198x/pull/604))

- Recover raw 6502 binaries as labelled ACME source with `disasm --recover`.
  Mark code and data ranges, name addresses, and rebuild byte-identically
  before any source is written. The included palette example walks from a
  binary through recovered loop/subroutine labels to an intentional edit.
  ([#597](https://github.com/asm198x/asm198x/pull/597))

- Show 6809 cycle costs in lwasm listings and enforce straight-line cycle
  budgets using shared Isa198x timing metadata. Indexed and stack costs follow
  the emitted operands; RTI retains its 6–15-cycle range. SYNC and CWAI have
  no finite maximum, so their listings show lower bounds and their budgets
  are refused. JSON computed-instruction records expose explicit `bounds`;
  consumers should use those when present, or `CycleRec::range()` in Rust.
  `CycleRec` is now non-exhaustive; Rust callers that constructed it with a
  struct literal must migrate. Older serialized records remain readable.
  ([#595](https://github.com/asm198x/asm198x/pull/595))

## [0.0.58](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.57...asm198x-v0.0.58) - 2026-09-06

### Added

- *(ca65)* expose section-aware listings and timing records ([#593](https://github.com/asm198x/asm198x/pull/593))
- *(ca65)* enforce section-aware cycle budgets ([#592](https://github.com/asm198x/asm198x/pull/592))
- add pinned setup action and cargo-binstall metadata ([#591](https://github.com/asm198x/asm198x/pull/591))
- explain diagnostic codes from shared documentation ([#590](https://github.com/asm198x/asm198x/pull/590))
- *(sjasmplus)* export CSpect and UnrealSpeccy symbol maps ([#589](https://github.com/asm198x/asm198x/pull/589))
- export VICE and Game Boy symbols ([#587](https://github.com/asm198x/asm198x/pull/587))
- preserve paged symbol placement for exports
- embed sandboxed SjASMPlus Lua 5.4 ([#584](https://github.com/asm198x/asm198x/pull/584))
- *(sjasmplus)* add IFN conditionals ([#583](https://github.com/asm198x/asm198x/pull/583))
- *(web)* assemble named projects and targets ([#581](https://github.com/asm198x/asm198x/pull/581))
- *(sjasmplus)* replay device memory for SAVECPR ([#578](https://github.com/asm198x/asm198x/pull/578))

### Fixed

- *(sjasmplus)* preserve native device mappings and memory ([#588](https://github.com/asm198x/asm198x/pull/588))
- *(rgbasm)* preserve bank identity and section placement ([#586](https://github.com/asm198x/asm198x/pull/586))
- *(sjasmplus)* support backward location counters ([#580](https://github.com/asm198x/asm198x/pull/580))
- *(sjasmplus)* seed every device memory model ([#579](https://github.com/asm198x/asm198x/pull/579))
- *(sjasmplus)* resolve temporary numeric labels ([#577](https://github.com/asm198x/asm198x/pull/577))
- *(acme)* evaluate star in fill counts ([#576](https://github.com/asm198x/asm198x/pull/576))
- *(z80)* stop assembly at END ([#574](https://github.com/asm198x/asm198x/pull/574))

### Added

- Run SjASMPlus Lua 5.4 table generators with persistent globals, three-pass
  execution, immediate assembler callbacks, and live banked-memory reads
  (#532). Native releases include the sandbox; Rust libraries opt in with
  `lua`, while WebAssembly retains an explicit feature-unavailable diagnostic.
- Add SjASMPlus `IFN` as the negated expression conditional, with the same
  dotted, case-sensitive, lazy, and forward-reference behaviour as `IF` (#582).
- Give the WebAssembly shell named in-memory projects, Z80/Z80N target
  selection, and byte-identical vasm Hunk executable output (#573).
- Replay sjasmplus emissions through live `DEVICE`/`SLOT`/`PAGE` mappings and
  implement source-ordered `SAVECPR` cartridge artifacts (#563).
- Seed every sjasmplus device family correctly and let `SAVEBIN` read
  unwritten live memory, including the ROM-derived classic Spectrum state
  (#318).

### Fixed

- **SjASMPlus can move its location counter backwards.**
  ([#537](https://github.com/asm198x/asm198x/issues/537))
  Backward `ORG` and negative `DS`/`DEFS`/`BLOCK` now move the logical address
  without seeking in the append-only raw output. Negative reserves wrap at 16
  bits and retain the reference's `Negative BLOCK?` advisory; device-memory
  writes land at the rewound address and remain last-write-wins.
- **SjASMPlus temporary numeric labels resolve in jump targets.**
  ([#559](https://github.com/asm198x/asm198x/issues/559))
  Repeatable decimal labels can be reached with `F` and `B` suffixes from
  `JR`, `JP`, `DJNZ`, and `CALL`, choosing the nearest definition in textual
  order across includes and macro expansions. The contextual spelling leaves
  binary literals elsewhere unchanged, and temporary definitions do not
  re-anchor dotted locals. SpecNext Invaders now advances to its next genuine
  boundary, logical `&&` in an `ASSERT` expression.
- **ACME `*` works in `!fill` count expressions.**
  ([#555](https://github.com/asm198x/asm198x/issues/555))
  The current program counter can now size padding, including the idiomatic
  `!fill target - *, value` form used to extend a cartridge image to its
  vector table. Its existing meanings in data, instruction operands, and
  symbol assignments remain unchanged.
- **Z80 `END` now stops the whole assembly.**
  ([#554](https://github.com/asm198x/asm198x/issues/554))
  Pasmo and sjasmplus stop before every line after a live `END`, including
  when it is reached through an include or macro expansion. Sjasmplus's
  dotted `.end` spelling behaves identically, while an `END` in an untaken
  conditional remains inert. An optional entry-point expression is still
  recorded for snapshot output.

## [0.0.57](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.56...asm198x-v0.0.57) - 2026-09-02

### Added

- **The assembler runs in the browser.**
  ([#565](https://github.com/asm198x/asm198x/pull/565))
  A new `crates/asm198x-web` wraps the library in `wasm-bindgen` glue:
  `assemble(dialect, source)` returns the same JSON the CLI prints with
  `--message-format=json`, `listing()` the `--listing` text, and
  `dialects()` the dialect table. Every dialect is in one 1.4 MB module
  (490 KB over the wire). The site's playground at
  [asm198x.github.io/playground/](https://asm198x.github.io/playground/)
  is built from this release, so what runs in the tab is what this entry
  describes. One file per run for now; multi-file input, `--cpu`, and
  vasm's `--exe` are deferred ([#573](https://github.com/asm198x/asm198x/issues/573)).
- **sjasmplus macros are visible across files, from their definition on.**
  ([#558](https://github.com/asm198x/asm198x/pull/558))
  Macros now register and expand live during the evaluation walk, in one
  namespace spanning the whole assembly, instead of a per-file pre-pass.
  A macro defined in an include is usable by its includer and every later
  file; one defined in the includer is usable inside a later include. The
  same change closes three single-file divergences: an invocation above
  its definition, a definition inside an untaken `IF`, and a duplicate
  name now error as SjASMPlus 1.21.0 errors, where they used to assemble.
  Nine cross-file shapes probed against the reference, all matching.
- **sjasmplus `STRUCT` instances take initialiser lists.**
  ([#550](https://github.com/asm198x/asm198x/pull/550),
  [#556](https://github.com/asm198x/asm198x/pull/556))
  `label Name { v0, v1, … }` — or the same list without braces — fills the
  members in declaration order at each member's width; an empty slot or a
  short list keeps the default, a `DS` member takes no slot, and values may
  reach forward. Lists span lines, one value per line with comments, and an
  embedded structure takes a nested `{ … }` group. The reader follows the
  reference's model, reconstructed from 34 probes against SjASMPlus 1.21.0:
  a line end ends a value, a comma is only consumed on the same line, and
  an unclosed brace at end of source is `closing } missing`. Too many
  values is refused as the reference refuses it.
- **sjasmplus: column 0 is always the label column.**
  ([#553](https://github.com/asm198x/asm198x/pull/553))
  A mnemonic or directive starting in column 0 is a label, as in the
  reference: `.end ld (x),a` under `top` defines `top.end` and assembles
  the load. pasmo keeps its behaviour — PasmoNext assembles a column-0
  `nop` as the instruction, and was probed to confirm it.
- **sjasmplus: a lone operand on `ADD`/`ADC`/`SBC` is the accumulator form.**
  ([#549](https://github.com/asm198x/asm198x/pull/549))
  `add (hl)` reads as `add a,(hl)`, the mirror of the existing `sub a,b` →
  `sub b` normalisation. Only the one-operand case: `add hl,de` and the
  16-bit forms are untouched, and a lone `hl` is still an error. pasmo
  rejects the spelling and continues to.
- **sjasmplus accepts `DEVICE AMSTRADCPCPLUS`.**
  ([#562](https://github.com/asm198x/asm198x/pull/562))
  The fourteenth device in SjASMPlus 1.21.0: 32 pages of 16 KB in four
  slots — the count follows the largest cartridge `SAVECPR` accepts, not
  the 6128's RAM. `SAVECPR` itself is still refused by name; it waits on a
  memory image the engine does not yet keep
  ([#563](https://github.com/asm198x/asm198x/issues/563)).

### Fixed

- **sjasmplus `DS`/`DEFS`/`BLOCK` counts resolve across the passes.**
  ([#534](https://github.com/asm198x/asm198x/pull/534))
  A count that reaches forward — an `EQU` below it, a label the count
  itself moves, a `STRUCT` member sized by a later constant — now settles
  over the three passes the way conditions do, warning where the reference
  warns. A never-defined symbol in a count or a condition is now an error
  on the last pass, as in the reference, where an `IF` on one used to
  assemble with an advisory. A negative count is refused naming the
  reference's behaviour: this engine cannot move the origin backwards.
- **Macro expansion notes name the file.**
  ([#560](https://github.com/asm198x/asm198x/pull/560))
  `in expansion of macro …` under an error read `defined at line 1,
  invoked at line 3` even when the macro lived in an included file. It now
  reads `defined at bad.asm:1, invoked at p10.asm:3`, in acme and
  sjasmplus alike, matching what the JSON output already reported.
- **The reference suites no longer share scratch files.**
  ([#561](https://github.com/asm198x/asm198x/pull/561))
  Concurrent runs — worktrees, agents, CI beside a developer — wrote the
  same fixed temp paths and overwrote each other between the write and
  the reference tool's read, reporting phantom mismatches and, in the
  differential, recording false verdicts. Each run now gets its own
  directory, keyed by suite and process, removed when it finishes.

## [0.0.56](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.55...asm198x-v0.0.56) - 2026-09-01

### Added

- **sjasmplus structures: `STRUCT` … `ENDS`.**
  ([#529](https://github.com/asm198x/asm198x/pull/529))
  A structure binds its total size and every member's offset — embedded
  structures flatten to dotted paths (`InvaderBullet.hitboxScreenSpace.x0`)
  — and each name resolves like any symbol, forward references included.
  Member spellings `BYTE`/`DB`, `WORD`/`DW`, `D24`, `DWORD`, and `DS`, with
  or without initialisers and labels; `label Name` lays the defaults down
  and binds the instance and each member to its address. A structure
  defined under a `MODULE` takes its prefix, and re-anchors the locals
  that follow it. Every accepted shape is probe-pinned against SjASMPlus
  1.21.0 and byte-identical in the recorded differential; the refusals —
  a stray `ENDS`, an unclosed `STRUCT`, a statement inside a body, a
  duplicate member — error as the reference errors. The pinned SpecNext
  Invaders corpus advances past its structures to its next genuine
  boundary, a forward `DS` length ([#528](https://github.com/asm198x/asm198x/issues/528)).
- **ca65 reads a chosen branch lazily.**
  ([#524](https://github.com/asm198x/asm198x/pull/524))
  The assembly parse now reads structure eagerly and meaning lazily: a
  selected branch's lines are read at the moment the projection sweep
  reaches them, under the text environment in force there. So
  `.define`/`.undefine` work inside conditionals and repetitions — a
  `.repeat` body may define, use, and undefine per iteration — a taken
  branch's definition flows to the rest of the source, and an untaken
  branch touches nothing at all: no definitions, no constants, no
  cheap-local rescoping, and its `.include` target is never opened.
  Probing also matched three edges to the reference: redefining a live
  text symbol errors, `.undefine` of an unknown name errors, and
  `.ifdef` of a live text symbol substitutes its argument like any other
  use. All probe-pinned against ca65 V2.18, byte-identical across the
  curriculum and a six-behaviour differential.

## [0.0.55](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.54...asm198x-v0.0.55) - 2026-09-01

### Added

- **Dialect conversion, self-verified.**
  ([#517](https://github.com/asm198x/asm198x/pull/517))
  `asm198x convert --from pasmo --to sjasmplus prog.asm` reads pasmo source
  and re-emits it as sjasmplus through the source-preserving AST — labels,
  names, comments, and structure survive, so the output is source, not a
  disassembly. Output is written **only** when assembling the input under
  pasmo and the output under sjasmplus produce byte-identical images; a
  conversion that cannot prove itself is a reported error naming the first
  divergence. The structural rewrite worth knowing: pasmo closes `REPT`
  with `ENDM` — the same word that closes a macro — and the converter
  rewrites the repetition's closer to `ENDR` from the block structure while
  leaving a macro's `ENDM` alone. Every eligible single-file source in the
  Spectrum curriculum (226 of 226) converts verified.
- **Project linker configurations for ca65.**
  ([#515](https://github.com/asm198x/asm198x/pull/515))
  `-C project.cfg` hands the ca65 path a project's own ld65 configuration
  instead of the built-in curriculum layout. The reader is bounded to the
  shapes real projects use — `MEMORY` and `SEGMENTS` with their placement
  attributes — refusing anything outside the bound by name; segments
  without a `start` place sequentially after their area-mates, exactly as
  ld65 places them. The pinned `bbbradsmith/NES-ca65-example` builds
  byte-identically to ca65 2.18 + ld65 with its own unmodified config.
  Without `-C`, nothing changes.
- **The memory map, and space budgets.**
  ([#520](https://github.com/asm198x/asm198x/pull/520))
  `--map` reports each memory area of the active layout — capacity, units
  used, units free, and the largest contiguous free run, which a pinned
  `VECTORS` can make smaller than the free total suggests — with the
  segments placed in it; flat dialects report their one implicit area, the
  64K address space. The same figures ride the JSON listing and the JSON
  result. `; asm198x: free(PRG) >= $1000` joins `cycles()` as a
  build-failing assertion: assembly fails when an area's headroom drops
  below the floor, naming the requirement and the actuals. Budgets are now
  also checked on the ca65 path, where a `cycles()` assertion errors
  honestly (that driver captures no cycle data yet) instead of being
  silently ignored.

### Fixed

- **`AreaUsage` and `SegmentUsage` are exported.**
  ([#522](https://github.com/asm198x/asm198x/pull/522))
  Both types appear in public fields (`Assembly.areas`,
  `AssemblyResult.areas`) but were not re-exported from the crate root, so
  a consumer receiving `.areas` could not name the type it holds — and the
  intra-doc link on those fields failed the Docs gate.

## [0.0.54](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.53...asm198x-v0.0.54) - 2026-09-01

### Added

- **Cycle-honest listings, and cycle budgets that fail the build.**
  ([#507](https://github.com/asm198x/asm198x/pull/507)) Where the instruction
  spec carries validated cycle data — the 6502, Z80, SM83 and their relatives —
  `--listing` now annotates each instruction with its cost from that spec: one
  number when fixed, `4/5` when a page-cross or branch-taken extra makes it a
  range, never a collapsed figure. A tail totals each label's straight-line
  span, and `--listing-json` carries the same data for tools. On top of that,
  `; asm198x: cycles(irq) <= 224` asserts a routine's worst case and **fails
  the assemble** when the budget is exceeded, naming the routine, the budget,
  and the actual cost — the raster programmer's contract, checked like a test.
  Reference assemblers read the line as the comment it is, so the source still
  assembles byte-identically elsewhere. A CPU whose spec has no cycle data yet
  says `no cycle data (backfill pending)` instead of inventing figures.
- **ACME switches CPU targets mid-source.** `!cpu` selects the instruction set
  lexically ([#466](https://github.com/asm198x/asm198x/pull/466)), and the
  targets it can name grew across the 6502 family: the 6510
  ([#467](https://github.com/asm198x/asm198x/pull/467)), the CMOS, Rockwell and
  WDC 65C02 variants, the C64DTV2, and the 65CE02 and 4502
  ([#472](https://github.com/asm198x/asm198x/pull/472)).
- **SjASMPlus source options.** `OPT --syntax=abfw`, `OPT --zxnext`, and
  `OPT --zxnext=cspect` now carry their lexical parser and target state into
  following source and includes, including CSpect's `BREAK` and `EXIT` fake
  instructions ([#474](https://github.com/asm198x/asm198x/pull/474)). This
  clears SpecNext Invaders' first corpus boundary.
- **SjASMPlus SLD comment selection.** `SLDOPT COMMENT` accepts and validates
  the source-level-debug keyword list
  ([#476](https://github.com/asm198x/asm198x/pull/476)). Native probes
  establish that it changes only SjASMPlus's optional `.sld` sidecar, so it is
  explicitly inert for Asm198x's machine output and Debug198x contract.
- **Z80 expression complements.** SjASMPlus and Pasmo expressions now accept
  unary `~` with native two's-complement semantics, including composition and
  the reference assemblers' existing truncation at byte/word output widths
  ([#478](https://github.com/asm198x/asm198x/pull/478)).

### Fixed

- **ca65 text definitions travel through includes.** `.define`/`.undefine`
  state threads across ordinary source and nested includes
  ([#480](https://github.com/asm198x/asm198x/pull/480)); a definition inside a
  deferred conditional branch is refused with an explicit diagnostic rather
  than silently misassembled, until it is implemented at the projection layer.
- **ACME live macros behave like ACME's.** A label on a live macro call binds
  ([#460](https://github.com/asm198x/asm198x/pull/460)), anonymous labels
  survive expansion ([#462](https://github.com/asm198x/asm198x/pull/462)),
  nested live calls scope correctly
  ([#464](https://github.com/asm198x/asm198x/pull/464)), and macros are shared
  across source files ([#456](https://github.com/asm198x/asm198x/pull/456)).
  `%` parses as modulo ([#459](https://github.com/asm198x/asm198x/pull/459)),
  and a program that moves `*` backwards places its discontiguous regions the
  way ACME does ([#465](https://github.com/asm198x/asm198x/pull/465)).
- **rgbasm rounds out its Game Boy surface.** ROM images match `rgbfix`'s
  header finalisation ([#451](https://github.com/asm198x/asm198x/pull/451))
  and banks pad completely
  ([#450](https://github.com/asm198x/asm198x/pull/450)); floating RAM sections
  place ([#448](https://github.com/asm198x/asm198x/pull/448)); and the
  expression and data surface gains definedness queries
  ([#446](https://github.com/asm198x/asm198x/pull/446)), operandless storage
  ([#444](https://github.com/asm198x/asm198x/pull/444)), graphics literals
  ([#442](https://github.com/asm198x/asm198x/pull/442)), `STARTOF`
  ([#440](https://github.com/asm198x/asm198x/pull/440)), `DS` counts resolved
  at the current location
  ([#438](https://github.com/asm198x/asm198x/pull/438)), `RS` offset counters
  ([#436](https://github.com/asm198x/asm198x/pull/436)), and numeric digit
  separators ([#432](https://github.com/asm198x/asm198x/pull/432)).
- **vasm accepts the unsigned condition aliases**
  ([#452](https://github.com/asm198x/asm198x/pull/452)).

## [0.0.53](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.52...asm198x-v0.0.53) - 2026-08-29

### Fixed

- *(rgbasm)* match RGBLINK cartridge layout ([#423](https://github.com/asm198x/asm198x/pull/423))

## [0.0.52](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.51...asm198x-v0.0.52) - 2026-08-29

### Fixed

- **Repeated vasm sections.** Reopening a named section now resumes its
  existing hunk, matching vasm's layout and relocation semantics for modular
  Amiga programs instead of emitting one hunk per declaration.

## [0.0.51](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.50...asm198x-v0.0.51) - 2026-08-29

### Added

- **Pasmo command-line constants.** Repeatable `--equ NAME=VALUE` definitions
  are available before conditional assembly, so one source tree can build
  multiple Pasmo and PasmoNext targets without wrapper source files.

## [0.0.50](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.49...asm198x-v0.0.50) - 2026-08-29

### Fixed

- **Z80 index-register halves.** Pasmo and PasmoNext now accept the IXH, IXL,
  IYH, and IYL forms supplied by Isa198x, including Rachel's `ld ixl,a`.

## [0.0.49](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.48...asm198x-v0.0.49) - 2026-08-29

### Fixed

- **ACME colon-separated statements.** ACME source may now place multiple
  statements on one physical line, including a label before or after a `:`;
  colons inside quoted literals remain literal data.

## [0.0.48](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.47...asm198x-v0.0.48) - 2026-08-29

### Fixed

- **vasm source termination.** The Motorola-syntax assembler now accepts
  `end`, including its optional ignored operand, and stops the whole source
  stream when the directive is reached—even from inside an included file.

## [0.0.47](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.46...asm198x-v0.0.47) - 2026-08-29

### Fixed

- **vasm semicolon character literals.** A semicolon inside a quoted character
  or string literal no longer begins a comment, so operands such as
  `move.b #';',(a0)+` assemble as vasm does.

## [0.0.46](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.45...asm198x-v0.0.46) - 2026-08-29

### Added

- **Shared ASL character translation.** All twelve ASL-syntax CPU front ends
  now accept `charset source,replacement`; mappings apply to strings and
  character literals, accumulate across included source, and reset to the
  identity table with a bare `charset`, matching ASL 1.42.

## [0.0.45](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.44...asm198x-v0.0.45) - 2026-08-29

### Added

- **Shared ASL enumerations.** All twelve ASL-syntax CPU front ends now accept
  `enum` lists. Members start at zero, explicit assignments reset the running
  value, later assignments may use earlier members, and each new directive
  starts a fresh sequence; the resulting constants are included in symbol and
  Debug198x output.

## [0.0.44](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.43...asm198x-v0.0.44) - 2026-08-29

### Added

- **Shared ASL input radix.** All twelve ASL-syntax CPU front ends now accept
  `radix 2` through `radix 36`. The selected base applies to unadorned numeric
  tokens, constants, instruction operands, and included source; changes made
  inside an include remain live when assembly returns to its caller.

## [0.0.43](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.42...asm198x-v0.0.43) - 2026-08-29

### Added

- **Shared ASL phased addresses.** All twelve ASL-syntax CPU front ends now
  accept nested `phase`/`dephase` regions, so labels and PC-relative operands
  use the claimed address while emitted bytes remain at their real location.
  Edge cases match asl 1.42: an unmatched `dephase` is inert, and a phase may
  remain open at end of source.

## [0.0.42](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.41...asm198x-v0.0.42) - 2026-08-29

### Added

- **Shared ASL alignment.** All twelve ASL-syntax CPU front ends now accept
  `align boundary[,fill]`, including non-power-of-two boundaries. The default
  `$FF` holes match `asl` plus `p2bin`; custom fill values occupy one target
  address unit, including full 16-bit decles on the word-addressed CP-1600.

## [0.0.41](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.40...asm198x-v0.0.41) - 2026-08-29

### Added

- **lwasm OS-9 modules.** `mod` emits and checksums the four- or six-field
  module header, establishes module-relative address zero, `os9` emits the
  system-call sequence, and `emod` closes the module with OS-9's CRC-24. The
  complete module is byte-identical to lwtools 4.25's OS-9 output.

## [0.0.40](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.39...asm198x-v0.0.40) - 2026-08-29

### Fixed

- *(lwasm)* warn for pass conditionals

### Added

- **lwasm string symbols and generated source.** `setstr` now defines and
  redefines general-string values, `%(name)` interpolates them where lwtools
  does, `includestr` assembles the constructed source lazily, and all twelve
  `ifstr` comparison forms are available. Generated source in an untaken
  conditional is never parsed.

- **Pasmo projects can include source files.** `include "file"` now uses the
  same loader-backed, requester-relative project model as the other multi-file
  dialects. Nested includes share constants and labels with their includer,
  preserve per-file diagnostics, and are loaded only in taken conditional
  branches.

## [0.0.39](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.38...asm198x-v0.0.39) - 2026-08-29

### Fixed

- *(ca65)* discard errors in dead branches ([#385](https://github.com/asm198x/asm198x/pull/385))
- *(ca65)* accept labels on block heads ([#384](https://github.com/asm198x/asm198x/pull/384))

## [0.0.38](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.37...asm198x-v0.0.38) - 2026-08-28

### Fixed

- *(lwasm)* match direct-page and reserved-region layout

## [0.0.37](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.36...asm198x-v0.0.37) - 2026-08-28

### Changed

- Publish the `asm198x` crate to crates.io for the first time. The executable
  ISA specs and shared disassemblers have graduated with their history to the
  neutral Isa198x project as `isa198x` and `isa198x-disasm` 0.1.0. Asm198x now
  consumes those registry releases instead of owning their source, and Emu198x
  can version the same shared layer without raw commit pins.

## [0.0.36](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.35...asm198x-v0.0.36) - 2026-08-28

Two Spectrum tape targets, and one crate leaves the workspace. `--tap` and
`--tzx` complete the tier-one Spectrum outputs alongside `.sna`, and
`debug198x` — the debug-info format Asm198x writes and Emu198x reads — now
comes from crates.io rather than from this repository.

### Added

- **Spectrum `.tap` and `.tzx`, with pasmo's auto-run BASIC loader.** `--tap`,
  `--tapbas`, `--tzx` and `--tzxbas` produce output byte-identical to PasmoNext
  v0.1.3. Two behaviours are worth knowing before scripting them: the tape
  block name is **the output path as given**, clipped to ten characters and
  space-padded — `sub/o.tap` names the block `sub/o.tap`, slash and extension
  included — and the loader's `RANDOMIZE USR` line is written only when the
  source has an `end` directive, so a source without one loads and stops. The
  `.tzx` files are version 1.13, which is pasmo's.
  ([#369](https://github.com/asm198x/asm198x/pull/369))

### Changed

- **`debug198x` is a published crate rather than a workspace member.** The
  debug-info format is the contract between Asm198x and Emu198x, and it now
  lives at [debug198x/debug198x](https://github.com/debug198x/debug198x) and on
  [crates.io](https://crates.io/crates/debug198x). Emu198x had been pinning
  three crates out of this repository at two raw revisions; `debug198x = "0.1"`
  replaces that arrangement for one of them. Its released versions restart at
  **0.1.0**, because the old 0.0.x numbers were this workspace's lockstep
  version and said nothing about the format. Nothing about the emitted sidecar
  changes — the full suite passes unchanged against the published crate — and
  the spec moved with the code, so `decisions/debug198x-format.md` is now in
  the new repository.
  ([#372](https://github.com/asm198x/asm198x/pull/372))

- **The toolchain tracks Rust 1.98.0**, up from a 1.95.0 pin that had been
  inherited by copying a sibling repository rather than chosen. One new lint
  had a single site in the workspace. Both compilers give the same 1223
  passing tests.
  ([#362](https://github.com/asm198x/asm198x/pull/362))

### Fixed

- **The 6809 dialect said indexed addressing was unsupported. It works.** Three
  comments claimed it, one of them on a public entry point that ships to
  docs.rs — so someone evaluating the crate for 6809 work read that it could
  not assemble most real 6809 code, indexed being the 6809's characteristic
  mode. The same header called the register-list operations `tfr`, `exg`,
  `pshs` and `puls` "the next increment", and those work too. All of it is
  byte-identical against `lwasm --6809 --raw`. What is genuinely outstanding on
  lwasm is ten directives, and the replacement comments point at
  `cargo xtask surface` for that rather than restating a list that can go stale
  the way these three did.
  ([#364](https://github.com/asm198x/asm198x/pull/364))

- **27 rustdoc warnings, four of them broken links on the first page a reader
  lands on.** `asm198x`'s crate-level architecture paragraph links to `engine`,
  `Dialect` and `dialects` to explain the engine ↔ dialect ↔ spec seam; all
  three are private, so docs.rs rendered them as plain text with no sign a link
  was intended. `sna_48k` named a type that has never existed. CI now builds
  the crate documentation with `-D warnings`, which is the part that stops the
  count growing unseen again.
  ([#366](https://github.com/asm198x/asm198x/pull/366))

## [0.0.35](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.34...asm198x-v0.0.35) - 2026-08-27

The release where the references' string features stopped being a gap. ca65 and
rgbasm both express whole idioms through text the assembler builds *before* it
parses — `STRFMT`, `.sprintf`, `.concat`, `.ident`, `.match` — and none of it
existed here. It does now, and as a source pre-pass rather than a second type in
the expression language, which is a decision with a record behind it. 364
outstanding reference words to **238**: ca65 alone goes from 78 to 24.

### Added

- **Strings are a source pre-pass, not a second type in the expression
  language.** An expression evaluates to an `i64`, and continues to. The
  references' string features are resolved before the parse, in the shape macro
  expansion already used: symbols are collected, functions are folded to the
  text they produce, and the ordinary parse reads a string literal or a number
  as it always would. The alternative — a string type in the expression tree —
  would make every dialect's evaluation two-typed and still could not answer
  ca65's token-list functions, which compare things that are neither number nor
  string. The one case a pre-pass cannot reach is a string function applied to a
  label's address; ca65 refuses that itself, and rgbasm's version of it is
  refused here by name rather than answered wrongly.
  ([#350](https://github.com/asm198x/asm198x/pull/350))

- **rgbasm's string vocabulary — thirteen words.** `EQUS`, `STRCAT`, `STRUPR`,
  `STRLWR`, `STRSUB`, `STRSLICE`, `STRLEN`, `STRCMP`, `STRFIND`, `STRIN`,
  `STRRIN`, `STRRPL` and `STRFMT`. The index conventions are the part worth
  knowing: `STRSUB` is 1-based and takes a *length*, `STRSLICE` is 0-based and
  takes an *end*, `STRFIND` answers a 0-based index or `-1`, and `STRIN`
  answers a 1-based one or `0`. `STRFMT` is printf's shape and not printf's
  rules — `%#x` writes `$ff`, `%#f` appends `q16` as a suffix, `%f` reads its
  argument as a raw Q16.16 value, and the flags come in a fixed order, so `%+#x`
  assembles where `%#+x` does not.
  ([#351](https://github.com/asm198x/asm198x/pull/351),
  [#353](https://github.com/asm198x/asm198x/pull/353))

- **ca65's string vocabulary — `.concat`, `.string`, `.ident`, `.sprintf`.**
  `.string` stringifies its argument's *token* rather than its value: with
  `N = 7`, `.string(N)` is `"N"`. `.ident` builds a name from text and resolves
  it like any other, forward references included. `.sprintf` is C's shape with
  ca65's own departures — `%x` is signed where `%X` is not, so the two disagree
  about a negative value; `%s` and `%c` pad on the right by default and on the
  left with `-`, the reverse of every other conversion; and `#` on `%x` shows
  its prefix even for zero. All 135 measured cases are in the test.
  ([#354](https://github.com/asm198x/asm198x/pull/354),
  [#357](https://github.com/asm198x/asm198x/pull/357))

- **ca65's token lists — `.match`, `.xmatch`, `.tcount`, `.blank`, `.left`,
  `.mid`, `.right`.** A token list is unevaluated source, so these answer over
  what is *written*. `.match` asks what each token **is** and `.xmatch` asks
  what it **says**: `.match({1},{2})` is 1 and `.xmatch({1},{2})` is 0, while
  `.match({a},{b})` is 0 because `a` is the accumulator and `b` is a name. The
  register set follows the CPU, which is observable — `.match({s},{q})` is 1 for
  a 6502 and 0 for a 65816, where `s` is the stack register.
  ([#359](https://github.com/asm198x/asm198x/pull/359))

- **ca65's four remaining predicates — `.const`, `.ismnem`, `.paramcount`,
  `.definedmacro`.** `.const` answers 0 for a constant defined *below* the line,
  which is what a pass walking in source order sees anyway, and errors for a
  name defined nowhere, which is what ca65 does rather than answering 0.
  `.ismnem` follows the CPU. `.paramcount` counts the **call site** and not the
  declared parameters, so a macro with two of them called with one answers 1.
  `.definedmacro` is answered above the line that asks — for a line inside a
  body, the line the macro was invoked on.
  ([#360](https://github.com/asm198x/asm198x/pull/360),
  [#361](https://github.com/asm198x/asm198x/pull/361))

- **rgbasm's fixed-point arithmetic.** Q16.16 literals with an optional `q`
  precision suffix, `MUL`, `DIV`, `FMOD`, `FLOOR`, `CEIL`, `ROUND`, `TZCOUNT`,
  `HIGH`, `LOW` and `dl`. Only the operations whose answers are exactly defined;
  the transcendental ones remain a named gap rather than an approximation.
  ([#343](https://github.com/asm198x/asm198x/pull/343))

- **vasm goes from 87 outstanding words to 53.** The listing controls, and the
  two that say something — `printt` and `printv`. Seven more conditional heads
  (`ifb`, `ifnb`, `ifc`, `ifnc`, `ifmi`, `ifpl`, `elseif`), where `elseif` reads
  its argument and ignores it. The offset counters, which turn out to be two
  rather than one: `rs` and `so` share a counter and `fo` counts down.
  ([#345](https://github.com/asm198x/asm198x/pull/345),
  [#347](https://github.com/asm198x/asm198x/pull/347),
  [#349](https://github.com/asm198x/asm198x/pull/349))

- **sjasmplus's sixteen data directives beyond the shared set.** The `dc`/`dz`
  string forms, the wide and graphic byte spellings, and the marked variants —
  where `dc` marks the last character of each *string*, not of the whole list.
  ([#348](https://github.com/asm198x/asm198x/pull/348))

- **ca65's structure, reference and listing vocabulary.** `.proc` and `.scope`,
  with names inside them qualified as ca65 qualifies them. The record types
  `.struct`, `.union`, `.enum`, `.tag` and `.sizeof`. `.ref`/`.referenced` and
  the two conditionals over them, where a use in a branch the assembler never
  took does not count. `.org`, `.reloc` and `.end` — `.org` moves the *address*
  and not the bytes. The processor words, with the processors we do not assemble
  named as the gap rather than silently accepted. And the eight words that
  address the listing rather than the bytes.
  ([#334](https://github.com/asm198x/asm198x/pull/334),
  [#338](https://github.com/asm198x/asm198x/pull/338),
  [#339](https://github.com/asm198x/asm198x/pull/339),
  [#340](https://github.com/asm198x/asm198x/pull/340),
  [#341](https://github.com/asm198x/asm198x/pull/341),
  [#342](https://github.com/asm198x/asm198x/pull/342))

### Fixed

- **A fixed-point literal truncated where rgbasm rounds.** `0.1` assembled to
  `$1999` against rgbasm's `$199A`, and `0.3` to `$4CCC` against `$4CCD`. The
  test that should have caught it pinned `3.7` as `$3B333` and read that as
  evidence of truncation — but `242483.2` rounds *down*, so both rules agree
  there, and the one probe that would have told them apart was never asked.
  ([#352](https://github.com/asm198x/asm198x/pull/352))

- **The formatter turned an else-if chain into source the assembler refused.**
  A leg is stored as a conditional nested in the else branch, and it came back
  out flat only for `.elseif`; rgbasm spells it `ELIF`, so its chains were
  re-emitted as `ELSE` followed by `ELIF`. The closer was the same bug's other
  half: the author writes one, the walk gives it to the innermost leg, and the
  outer block then derived `ENDIF` — which rgbasm refuses outright. With that
  honest, vasm's `elif` was no longer blocked and landed alongside it.
  ([#355](https://github.com/asm198x/asm198x/pull/355))

- **rgbasm's formatter was never checked, and could not format the text
  layer.** The invariant that says `fmt` must read what `asm` reads walks a list
  of dialects, and rgbasm was missing from it — so eight probes assembled and
  would not format with nothing to say so. All eight now do, and the ledger of
  known formatter gaps stays empty over one more dialect.
  ([#356](https://github.com/asm198x/asm198x/pull/356))

### Assurance

- **85 fuzz programs the 6809 corpus had never held.** Seeded differential
  programs recorded against lwasm, so the fuzzer's findings are replayable on a
  machine with no reference tools installed rather than re-derived each run.
  ([#344](https://github.com/asm198x/asm198x/pull/344))

## [0.0.34](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.33...asm198x-v0.0.34) - 2026-08-26

The release where source compatibility stopped being a claim about a few
dialects and started being measured against all six references. 476 words the
installed reference assemblers accept and asm198x did not are now 364; ACME
reaches **zero**. And an assembler can now write the files a source asks for
besides the machine code — including a Spectrum tape image.

### Added

- **A source can name the files it wants written.** ACME's `!to`, vasm's
  `output`, sjasmplus's `SAVEBIN` and `SAVETAP` all state an output file in the
  source rather than on the command line, and each is now honoured. `SAVETAP`
  writes a real `.tap`: the tape image the Spectrum's ROM loader reads, built on
  `format198x-sinclair-zx-spectrum-tap`, a crate graduated out of the emulator
  into Format198x and published so anything can read one.
  ([#319](https://github.com/asm198x/asm198x/pull/319),
  [#320](https://github.com/asm198x/asm198x/pull/320),
  [#321](https://github.com/asm198x/asm198x/pull/321))

- **ACME assembles what ACME assembles.** Every word ACME 0.97 accepts is
  accepted here: the conversion tables `!ct`/`!convtab`, the endian data family
  `!be16` through `!le32`, the condition loops `!while`/`!do`, the second
  location counter `!pseudopc`, `!xor` and `!scrxor`, `!addr`, `!skip`,
  `!initmem`, `!as`, `!rs`, `!eof`, `!fi`, `!raw`, `!hex`, `!symbollist` and
  `!cpu 6502`. 31 outstanding words to none.
  ([#289](https://github.com/asm198x/asm198x/pull/289) through
  [#303](https://github.com/asm198x/asm198x/pull/303))

- **lwasm goes from 53 outstanding words to 10.** The block and string data
  forms, the listing controls, `warning`/`msg`, `setdp` (which emits the offset
  within the page), `phase`/`dephase`, `set` and plain `if` on a redefinable
  symbol, `incl`/`lib`/`reorg`, `struct`/`endstruct`/`ends`, and the
  `pragma`/`opt`/`ifpragma`/`ifopt` family across 22 switches. The words it
  still refuses, it refuses by name and says why.
  ([#304](https://github.com/asm198x/asm198x/pull/304) through
  [#312](https://github.com/asm198x/asm198x/pull/312))

- **ca65 goes from 113 to 78.** Its operator vocabulary in both spellings —
  `&&` and `.and` are one operator, and the keyword now lands on its symbol
  twin's token rather than getting a second, nearly-right precedence. The
  plural byte extractors `.lobytes`/`.hibytes`/`.bankbytes`/`.faraddr`. Nine
  conditional heads beyond `.if`: `.ifblank`, `.ifconst` and the `.ifpNN` CPU
  tests, where `.ifconst` follows ca65's own rule that a difference of two
  labels in one segment is constant and a label alone is not.
  ([#323](https://github.com/asm198x/asm198x/pull/323),
  [#324](https://github.com/asm198x/asm198x/pull/324),
  [#326](https://github.com/asm198x/asm198x/pull/326),
  [#330](https://github.com/asm198x/asm198x/pull/330))

### Fixed

- **A data list split inside a function call.** `.word .max($100, $200), $3`
  was read as three items rather than two, because the operand splitter counted
  commas without counting parentheses. Anything passing a two-argument function
  in a data list assembled wrongly or was refused.
  ([#322](https://github.com/asm198x/asm198x/pull/322))

- **A value's range came from its width rather than its dialect.** The engine
  held one hardcoded answer — `-128..=0xFF` for a byte, `0..=0xFFFF` for a word
  — where the references disagree on two counts: ca65 refuses a negative value
  a byte directive would take elsewhere, and lwasm, vasm, rgbasm, pasmo and
  sjasmplus truncate a value out of range where acme and the asl-backed
  dialects call it an error. Probed at the corners across all seven.
  ([#291](https://github.com/asm198x/asm198x/pull/291))

- **ACME's retired spellings read as our gap.** Words ACME itself removed were
  declared unimplemented, which put them on the wrong side of the ledger: they
  are the reference's refusal, not ours.
  ([#288](https://github.com/asm198x/asm198x/pull/288))

### Assurance

None of this changes what the assembler does. It changes what is proven, and
what a wrong claim costs.

- **Every 68000 form is arbitrated against vasm.** All 838 rows of the
  specification, encoded and compared against the reference's own bytes.
  ([#284](https://github.com/asm198x/asm198x/pull/284))

- **Form coverage counted verdicts, not forms.** A form arbitrated by two
  versions of one tool counted twice, so a 68000 sweep under both installed
  vasm builds published "Form coverage: 1676/838 (200.0%)". It counts distinct
  forms now, keyed on the form's label rather than its source text — two forms
  can share source, since an assembler that canonicalises `move.w d1,a2` to
  `movea.w d1,a2` writes one line for both.
  ([#331](https://github.com/asm198x/asm198x/pull/331))

- **A version claim in the source has to name a version that was recorded.**
  Prose here cites reference-tool behaviour by version constantly, and nothing
  checked those citations against the corpus that observed them.
  ([#317](https://github.com/asm198x/asm198x/pull/317))

- **The ledger's pinned curriculum date is checked against the commit it
  names.** The revision itself is a CI checkout ref and cannot drift unseen;
  the date beside it was hand-maintained and checked by nothing.
  ([#286](https://github.com/asm198x/asm198x/pull/286))

- **The parity goal is written down, with a register of deferrals.** Every word
  a reference accepts and asm198x does not is either outstanding or deferred
  with a stated reason, and a deferral with no record is treated as a backlog
  item wearing a decision's clothes.
  ([#313](https://github.com/asm198x/asm198x/pull/313))

## [0.0.33](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.32...asm198x-v0.0.33) - 2026-08-25

Three changes to what asm198x accepts or emits, and a body of work behind them
proving the rest of it right. If you assemble Z8000 source, **this release
changes your output** — see the first entry.

### Fixed

- **`LDB Rbd, #data` assembled to four bytes where the reference produces two.**
  The Z8000 has two encodings for a byte immediate loaded into a register, and
  the CPU manual settles which to write: "although two formats exist for
  `LDB R, IM` the assembler always uses the short format". asm198x wrote the
  long one, and could not read the short one back at all — a binary built by
  `asl` disassembled to a `word` directive where the instruction should be. It
  now writes the short form and reads both. Because this is a size change and
  not only an encoding choice, anything position-dependent after an `LDB #`
  moves.
  ([#254](https://github.com/asm198x/asm198x/pull/254),
  [#252](https://github.com/asm198x/asm198x/issues/252))

- **A replay mismatch on a sweep chunk printed the byte vectors and nothing
  else.** The largest chunk is 4,096 instructions, so a single failure was
  around 147,000 characters that never said which instruction moved. It now
  names the first differing byte, the source line and the instruction there.
  ([#269](https://github.com/asm198x/asm198x/pull/269),
  [#268](https://github.com/asm198x/asm198x/issues/268))

### Added

- **The 6809 accepts `reset`, `rhf` and `hcf`.** `lwasm --6809` assembles all
  three, so source using them is no longer refused; the bytes match, `3E 14 14`.
  The disassembler never writes them, and that asymmetry is deliberate: `$14`
  is `SEXW` on the Hitachi 6309, so `fcb $14` is the reading that holds whichever
  part produced the byte, while `hcf` would assert both the part and that the
  byte was meant as code. Neither opcode has a defined result, so no working
  program contains one on purpose.
  ([#257](https://github.com/asm198x/asm198x/pull/257),
  [#233](https://github.com/asm198x/asm198x/issues/233))

### Changed

- **vasm's `xref`, `import` and `nref` are accepted when the name is defined.**
  vasm 2.0b refused them in binary output from both directions at once, so no
  program satisfied them and asm198x refused them too. 2.0f accepts them, which
  is the same rule as the seven visibility words beside them. Matching the
  reference means this changes with the reference.
  ([#282](https://github.com/asm198x/asm198x/pull/282))

### Assurance

None of this changes what the assembler does. It changes how much of it is
proven against a real reference assembler rather than asserted.

- **The Z8000 and Z8001 go from nothing to every row.** Both now arbitrate all
  271 rows of their specification against `asl` — encoding a representative
  instance of each row, disassembling it, and comparing the reference's bytes.
  The previous attempt placed 42 and was abandoned. The 6809, PDP-11, TMS9900
  and CP-1610 gained the same audit; eighteen of twenty CPUs now arbitrate every
  row they declare, and the two that do not say in the repository why.
  ([#242](https://github.com/asm198x/asm198x/pull/242) through
  [#259](https://github.com/asm198x/asm198x/pull/259))

- **A conformance ledger is published with the documentation**, generated from
  the corpus and held to it on every pull request, so a release cannot carry one
  that has stopped being true. It names the release, the corpus hash, the pinned
  curriculum revision, and per CPU the arbiter, its version and what it proved.
  ([#266](https://github.com/asm198x/asm198x/pull/266))

- **Arbitration coverage is governed rather than reported.** A shortfall states
  its size and its reason, a CPU that arbitrates nothing cannot merge, and a
  release will not tag while any shortfall is still owed.
  ([#261](https://github.com/asm198x/asm198x/pull/261),
  [#262](https://github.com/asm198x/asm198x/pull/262),
  [#263](https://github.com/asm198x/asm198x/pull/263))

## [0.0.32](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.31...asm198x-v0.0.32) - 2026-08-24

Two correctness fixes, both bigger than the issues that reported them. If you
assemble CP-1600 source, **this release changes your output** — see below.

### Fixed

- **The CP-1600 `byte` directive emitted the wrong bytes, and said nothing.**
  asl's `BYTE` takes a **16-bit** operand and emits its two bytes low-first, one
  byte per decle: `byte x'1234'` is the decle pair `0034 0012`, and `byte 1` is
  `0001 0000`. asm198x read the operand as 8 bits and packed one raw byte per
  item, so `byte 1,2,3` produced three bytes where asl writes six decles. Any
  CP-1600 program with a `byte` table was building a different image from the
  one asl builds. It now matches, byte for byte.

  The issue behind this suspected `byte` and `binclude` of disagreeing with each
  other. They never did — asl's listing shows one rule, one byte per decle, and
  only `byte` was misread.
  ([#235](https://github.com/asm198x/asm198x/pull/235),
  [#227](https://github.com/asm198x/asm198x/issues/227))

- **Nine 6809 instructions were missing**, and lwasm-syntax source using any of
  them was refused outright: `adca`, `adcb`, `sbca`, `sbcb`, `bita`, `bitb`,
  `cmpd`, `cmpy` and `cwai`. Add and subtract with carry, bit test, the two
  16-bit compares and wait-for-interrupt — `bita` and `cmpd` appear in ordinary
  6809 source. All four addressing modes each, 33 forms, every encoding read
  from lwasm and cross-checked against Motorola's 1981 programming manual.
  ([#232](https://github.com/asm198x/asm198x/pull/232),
  [#225](https://github.com/asm198x/asm198x/issues/225))

### Changed

- **Five CP-1600 spellings are no longer accepted: `db`, `dc.b`, `data`, `dw`
  and `dc.w`.** asl has none of them on this chip — each is an unknown
  instruction there — so source using them was never valid CP-1600 asl source,
  and asm198x accepting them meant a program that built here failed against the
  tool it claims compatibility with. If your source uses them, replace them with
  `byte` and `word`.
  ([#235](https://github.com/asm198x/asm198x/pull/235))

- **A CP-1600 `byte` statement with a string or character operand now warns.**
  asl drops the whole statement — `byte 1,"AB"` emits nothing, the `1`
  included — and reports neither an error nor a warning. The bytes are
  unchanged and still match asl exactly; asm198x now tells you the statement
  produced nothing, and that the numeric operands beside the text went with it.
  ([#237](https://github.com/asm198x/asm198x/pull/237))

## [0.0.31](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.30...asm198x-v0.0.31) - 2026-08-24

The release that closes four directive families across every reference at once —
diagnostics, assertions, comparisons and symbol visibility — and rebuilds
placement so the dialects with sections stop hand-rolling their own. Source that
uses any of these assembles now where it was refused before.

### Added

- **Comparison operators in expressions**, in all seven dialects that have them.
  Two facts here are per-dialect data, not a shared rule: **true is `$FF` in
  vasm, sjasmplus and pasmo and `1` in ca65, acme, rgbasm and lwasm** — `dc.b
  2=2` is `$FF` and `.byte 2=2` is `$01` from the same source shape — and the
  accepted spellings differ, with sjasmplus refusing `<>`, pasmo refusing both
  `==` and `<>`, and lwasm refusing `=`, `<=` and `>=`. Each was probed against
  the tool rather than read from a manual.
  ([#231](https://github.com/asm198x/asm198x/pull/231),
  [#229](https://github.com/asm198x/asm198x/issues/229),
  [#230](https://github.com/asm198x/asm198x/issues/230))

- **Assertions**: sjasmplus `ASSERT`, vasm `assert`, rgbasm `ASSERT` and
  `STATIC_ASSERT`, ca65 `.assert`. They fold after the symbols resolve, because
  an assertion **reaches forward** — `ASSERT fin-beg` above both labels is the
  point of having one. ca65's takes an action operand, so `warning` assembles
  anyway and `error` does not.
  ([#231](https://github.com/asm198x/asm198x/pull/231))

- **Directives that say something**: vasm `echo`, rgbasm `PRINT`/`PRINTLN`,
  sjasmplus `DISPLAY`, ca65 `.out` for text; acme `!error`/`!serious`/`!warn`,
  lwasm `error`, rgbasm `FAIL`/`WARN`, ca65 `.warning`/`.error`/`.fatal` for
  diagnostics. Print-style output arrives as a new `WarningKind::Note` rather
  than as a warning — it is not a complaint — and each reference's own radix is
  used, so a value reads `5` under vasm, `$5` under rgbasm and `0x0005` under
  sjasmplus.
  ([#231](https://github.com/asm198x/asm198x/pull/231))

- **Symbol visibility across every reference.** In a fused assemble-and-link
  these are checks rather than no-ops, and accepting them silently would take
  source the reference refuses: ca65 `.export`/`.exportzp` and vasm
  `xdef`/`public`/`global`/`export`/`entry`/`weak`/`extrn`/`comm` require the
  name be defined; ca65 `.import`/`.importzp` require that it is not; ca65
  `.global`/`.globalzp`/`.autoimport`, vasm `local`/`idnt` and rgbasm `EXPORT`
  ask nothing. `.export name := expr` defines the name it exports, and the `zp`
  spellings warn for a label outside the zero page but never for a constant.
  ([#231](https://github.com/asm198x/asm198x/pull/231))

- **sjasmplus's `DEVICE`, `PAGE` and `SLOT`.** Thirteen devices with their real
  page and slot bounds, and the write check that comes with them — which is on
  the 64K address space rather than on total memory, so a program that overruns
  `$FFFF` is refused even on a device with 8MB of pages. Two pages written at
  one address **concatenate** rather than colliding.
  ([#231](https://github.com/asm198x/asm198x/pull/231))

- **ca65 expression functions**: `.lobyte`, `.hibyte`, `.bankbyte`, `.loword`,
  `.hiword`, `.max`, `.min`, `.strlen`, `.strat`, and `.defined`/`.def`.
  `.defined` is answered **in source order** — 0 above the definition and 1
  below — while rgbasm's `BANK()` is answered after the whole program is read,
  because it reaches forward. Opposite treatments, and a careless test passes
  either way.
  ([#231](https://github.com/asm198x/asm198x/pull/231))

- **Alignment and padding**: ca65 `.align`, sjasmplus `ALIGN`, vasm
  `align`/`cnop`, and ACME's pad-to-a-stated-boundary, which is not the
  alignment ACME already had. vasm's operand is an **exponent** — `align 2` is a
  four-byte boundary — and its `cnop` pads with whole `NOP` words where one
  fits.
  ([#231](https://github.com/asm198x/asm198x/pull/231))

- **Segment shorthands** for the two dialects that have segments: ca65's
  `.code`/`.zeropage`/`.bss` place as their spelled-out segments, and
  `.pushseg`/`.popseg` restore the segment a reservation interrupted.
  ([#231](https://github.com/asm198x/asm198x/pull/231))

- **The directives each reference has that asm198x does not** are now declared
  rather than absent, so they are refused as real directives with a diagnostic
  saying the gap is ours — not as unknown words, which sends a reader with valid
  source looking for a typo. Ninety-seven for ca65, thirty-three for rgbasm, and
  the remaining four references swept the same way.
  ([#222](https://github.com/asm198x/asm198x/pull/222),
  [#223](https://github.com/asm198x/asm198x/pull/223),
  [#224](https://github.com/asm198x/asm198x/pull/224))

- **sjasmplus takes the optional leading dot on every directive**, so `.db` and
  `db` are one word to it and to us.
  ([#221](https://github.com/asm198x/asm198x/pull/221))

### Fixed

- **`equ` was capped at 24 bits in every dialect, and three references allow
  more.** ca65, vasm and rgbasm all take a 32-bit constant, and pasmo turns out
  to be the only reference that bounds one at all. Each dialect now states its
  own range.
  ([#228](https://github.com/asm198x/asm198x/issues/228))

- **Nine 6809 instructions were being reported as directives** by lwasm's
  declared surface. An instruction declared a directive points the reader at the
  wrong layer.
  ([#226](https://github.com/asm198x/asm198x/pull/226))

- **`xtask surface` counted a wider target as a gap**, and two concurrent runs
  corrupted each other's probe files — one run reported 386 words where the true
  figure was 538. Each run now gets its own scratch directory.
  ([#219](https://github.com/asm198x/asm198x/pull/219),
  [#231](https://github.com/asm198x/asm198x/pull/231))

### Changed

- **A word the reference itself refuses now says so.** `lwasm export` is
  `Only supported for object target`; vasm's `xref`, `import` and `nref` cannot
  be satisfied in binary output at all; ca65's `.forceimport` is unresolvable
  either way. These used to be refused with "the source is valid and the gap is
  ours", which is wrong in both halves and sends a reader off to wait for a
  feature that is never coming. They are no longer counted as outstanding work.
  ([#231](https://github.com/asm198x/asm198x/pull/231))

- **Placement is one implementation.** The NES ROM, a Game Boy bank, a sjasmplus
  page and a flat program's single section are laid out by the same code, where
  ca65 and vasm previously each hand-rolled a pass. `Warning` gains a `kind`
  field, additively.
  ([#231](https://github.com/asm198x/asm198x/pull/231))

## [0.0.30](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.29...asm198x-v0.0.30) - 2026-08-23

### Fixed

- **Nineteen `asl` directives that used to be refused as unknown mnemonics are
  now answered properly.** Five change nothing and are accepted and dropped —
  `outradix`, `message`, `warning`, `prtinit`, `shared`. Fourteen change what
  the source *means*, and are refused with a diagnostic that says the source is
  valid and the gap is ours rather than that the word does not exist:
  `relaxed`, `radix`, `phase`/`dephase`, `align`, `enum`, `charset`, `segment`,
  `save`/`restore`, `expect`/`endexpect`, `assume`, `function`.

  The distinction is the point. `relaxed on` makes `db 012` emit ten instead of
  twelve, so sweeping it into an ignore list would assemble a different program
  and report success. Each of the nineteen was probed against asl on five chips
  before being classified.
  ([#215](https://github.com/asm198x/asm198x/pull/215))

- **`supmode` is now accepted on the TMS9900**, which asl takes it on and we did
  not. ([#215](https://github.com/asm198x/asm198x/pull/215))

- **CP1610 listings speak strict asl.** `asm198x disasm` emitted Intel `0FFFFH`
  hex for the chip and opened each listing with `relaxed on` to make asl accept
  it. Strict `cpu CP-1600` takes its own `x'FFFF'` form and nothing else, so
  that is what listings use now — and the assembler reads it, wherever it comes
  from. ([#218](https://github.com/asm198x/asm198x/pull/218))

### Added

- **`cargo xtask supersede --cpu <CPU> --suite <suite>`** retires verdicts by
  scope rather than by divergence tag. Changing a generated listing strands
  every recorded fact keyed on the text it used to emit — those facts stay true
  and stop being about source the project produces — and there was no way to
  retire them. Maintainers only; the corpus stays append-only either way.
  ([#218](https://github.com/asm198x/asm198x/pull/218))

## [0.0.29](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.28...asm198x-v0.0.29) - 2026-08-23

### Fixed

- **Source that eight reference assemblers accept and this one refused now
  assembles.** Six of those refusals are closed in this release, and the
  differential suite's ledger of known gaps is **empty** for the first time —
  every snippet in it now matches its reference byte for byte.

  - **sjasmplus** takes `:` between statements, as hand-written Spectrum source
    does — `ld a,1 : ld b,2`. A label's own colon, `::`, a colon in a string or
    a comment all stay put.
    ([#210](https://github.com/asm198x/asm198x/pull/210))
  - **sjasmplus** resolves a condition against a symbol defined further down the
    file, across the same three passes the reference runs — and raises the same
    two warnings, including when the passes never settle.
    ([#211](https://github.com/asm198x/asm198x/pull/211))
  - **sjasmplus** takes the name-first `name MACRO` spelling as well as
    `MACRO name`. ([#207](https://github.com/asm198x/asm198x/pull/207))
  - **acme** takes `<`, `>` and `<>` in `!if`, and a one-character string
    wherever it wants a number — `!byte "a"`, `lda #"a"`.
    ([#207](https://github.com/asm198x/asm198x/pull/207))

- **acme sized a backward zero-page label as absolute** — `lda lbl` after
  `lbl` at $00 emitted `AD 00 00` where acme emits `A5 00`. Wrong size and
  wrong byte count, on source with nothing unusual in it. The only one of these
  that changed bytes rather than refusing to assemble.
  ([#207](https://github.com/asm198x/asm198x/pull/207))

- **vasm accepted a name defined twice**, where vasm itself refuses the
  program. That is the worst direction to differ in: an accidental collision
  got a working binary here and a build failure there.
  ([#209](https://github.com/asm198x/asm198x/pull/209))

- **Three advisories the references raise are no longer silent** — sjasmplus on
  a module left open at end of file, acme on an instruction that came out wider
  than it needed to be, and vasm answering `unknown instruction` for a mnemonic
  it knows. Matching a reference's bytes without its warnings was only half of
  matching it. ([#213](https://github.com/asm198x/asm198x/pull/213))

### Added

- **`cargo xtask surface` reports how much of each reference's own vocabulary
  this assembler takes.** It asks the tool: harvest the words in its binary,
  offer each one back to it, and whatever it does not call unknown is
  vocabulary. The existing coverage metric measures against *our* spec, so a
  form we never wrote down is invisible to it — this one cannot be, and it
  found the first thing it fixed. Needs the reference tools installed.
  ([#212](https://github.com/asm198x/asm198x/pull/212))

## [0.0.28](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.27...asm198x-v0.0.28) - 2026-08-23

### Added

- **sjasmplus source using `MODULE` now assembles.** A module prefixes the names
  defined inside it, `@` escapes to the global scope, nesting concatenates, and
  `EQU` is scoped while macros and `DEFINE`s are not — which is how a Spectrum
  project keeps two libraries from colliding. Resolution matches the reference
  exactly, including the part that is easy to get wrong: a name inside a module
  has two candidates, the fully-qualified one and the bare global one, and
  nothing in between. An inner module does not see an outer one's unqualified
  names. Twelve snippets are arbitrated byte-for-byte against SjASMPlus 1.21.0.
  ([#206](https://github.com/asm198x/asm198x/pull/206))

  One difference from the reference, which changes no bytes: it warns on a
  module left open at end of file and assembles anyway. asm198x accepts it
  silently.

  This was the last of the three items in the macro stage. Macros, repetition
  and modules are now all present in every dialect whose reference has them.

### Fixed

- **An error raised inside a macro expansion now says which macro it came
  from.** Two things were dropping the defined-at/invoked-at chain: parse-time
  errors lost it in every dialect, because the frames were only attached to an
  error that already carried a source span, and vasm lost it everywhere,
  because its errors are raised after the tree has been projected to its own
  layout form. Both now print what the other dialects already printed:

  ```text
  asm198x: v.asm:4: error: unknown instruction `FROBNICATE`
  in expansion of macro `bad` invoked at line 4
  ```

  Nested expansions list the whole chain, outermost last.
  ([#203](https://github.com/asm198x/asm198x/pull/203))

## [0.0.27](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.26...asm198x-v0.0.27) - 2026-08-23

### Added

- **Every dialect now assembles the macros, conditionals and repetition its own
  reference has.** This release finishes that: lwasm, vasm and rgbasm were the
  last three, and the table is complete.

  | dialect | macros | conditionals | repetition |
  |---|---|---|---|
  | acme | yes | yes | yes |
  | ca65 | yes | yes | yes |
  | lwasm | yes | **new** | the reference has none |
  | pasmo | yes | yes | yes |
  | rgbasm | **new** | **new** | **new** |
  | sjasmplus | yes | yes | yes |
  | vasm | yes | **new** | **new** |

  If you have been keeping a project on the real assembler because asm198x
  refused a `!if`, an `ifne`, a `REPT` or a `MACRO`, that reason is gone.
  ([#196](https://github.com/asm198x/asm198x/pull/196),
  [#198](https://github.com/asm198x/asm198x/pull/198),
  [#201](https://github.com/asm198x/asm198x/pull/201),
  [#202](https://github.com/asm198x/asm198x/pull/202))

- **Each dialect keeps its own spellings, including the ones that look like
  mistakes.** vasm takes `ifd`/`ifnd` and rejects `ifdef`; rgbasm takes `ELIF`
  and `ENDC` and rejects `ELSEIF` and `ENDIF`; lwasm takes `endc` *and* `endif`
  and compares each of `ifne`/`ifeq`/`ifgt`/`ifge`/`iflt`/`ifle` against zero.
  Every one of those was measured against the tool rather than read from a
  manual, and a spelling a reference refuses is refused here too.

- **Loop variables behave as each reference defines them**, which is four
  different things: acme's `!for` counts from 1 and survives the block, ca65's
  `.repeat` counts from 0 and stops existing at `.endrepeat`, vasm's `REPTN` is
  implicit and reads **-1** outside any `rept`, and rgbasm's `REPT` has none.

### Fixed

- **`fmt` rewrote a conditional's closing keyword.** It rendered every
  keyword-style closer as `ENDIF`, so lwasm's `endc` came back as `endif` —
  harmless there, since lwasm takes both — and rgbasm's `ENDC` came back as
  `ENDIF`, which **rgbasm does not accept**. Formatting an rgbasm file with a
  conditional in it produced source that would not assemble. The closer is now
  the word you wrote. ([#202](https://github.com/asm198x/asm198x/pull/202))

### Changed

- **rgbasm joined the differential corpus.** It had never been in it: the probe
  harness knew rgbasm's name but had no arm to assemble with, so every rgbasm
  probe was skipped and the suite stayed green while checking nothing. Wiring
  it up published the gap, then this release closed it.
  ([#200](https://github.com/asm198x/asm198x/pull/200))

## [0.0.26](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.25...asm198x-v0.0.26) - 2026-08-23

### Added

- **ca65 assembles conditionals and repetition.** `.if` / `.ifdef` / `.ifndef`
  / `.elseif` / `.else` / `.endif`, and `.repeat n[, var]` / `.endrepeat`, in
  any case. Real ca65 has had all of them since forever and asm198x answered
  `unsupported directive`, so a NES project using any of them did not build.
  The loop variable counts from **0** and stops existing at `.endrepeat`, both
  matching ca65 — and a condition inside the body can read it.
  ([#193](https://github.com/asm198x/asm198x/pull/193))
- **acme assembles `!for`.** Both spellings: `!for i, n` counts 1 to `n`, and
  `!for i, a, b` runs inclusive from `a` to `b` — **counting down** when `b` is
  below `a`, which is what acme does and is simple to get wrong.
  ([#190](https://github.com/asm198x/asm198x/pull/190))

### Fixed

- **A ca65 label may be indented.** `        start: dex` is legal ca65 and
  asm198x refused it with `unknown instruction \`START:\``, because two of the
  three ca65 front-ends required a label at column 0. In ca65 the *colon* makes
  a label and the column is irrelevant.

  It also made `fmt` unsafe, not just strict, which is how it was found:
  indenting a macro body is correct ca65 layout, so the formatter moved a
  body's label off column 0 and produced a file the same parser then refused.
  If you have formatted ca65 source containing a macro whose body defines a
  label, it is worth rebuilding.
  ([#188](https://github.com/asm198x/asm198x/pull/188))

### Changed

- **A dialect now gets a construct when its reference has one.** Conditional
  assembly used to be adopted per dialect only when something concrete demanded
  it. Measuring the gaps ended that: of the ten missing across macros,
  conditionals and repetition, **nine were features the reference already had
  and asm198x had never implemented** — so the rule was holding back
  compatibility work, not speculation. What stays gated is the reverse: giving
  a dialect something its reference does **not** have, which would accept
  source the real tool rejects.
  ([#190](https://github.com/asm198x/asm198x/pull/190))

## [0.0.25](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.24...asm198x-v0.0.25) - 2026-08-22

### Fixed

- **`fmt` deleted the body of every repetition block.** On sjasmplus source, a
  `DUP` or `REPT` block came back as its head alone — the body and the closer
  were dropped, silently, exit 0. Three lines in, one out. The guide describes
  `fmt` as safe to run over a project you have not read and shows you how to
  move the result over your original, so this is worth checking for if you have
  formatted sjasmplus source with a loop in it. Now rendered in full, with the
  closer kept exactly as you spelled it — `EDUP` stays `EDUP`, `endr` stays
  lowercase. ([#187](https://github.com/asm198x/asm198x/pull/187))
- **A diagnostic no longer names a directive your assembler does not have.**
  pasmo's "must be a constant here" suggested `DEFINE`, which is sjasmplus's;
  an unclosed pasmo repetition was reported as a missing `EDUP`, which is also
  sjasmplus's. Each message now comes from the dialect you are assembling.
  ([#187](https://github.com/asm198x/asm198x/pull/187))
- **`include` in pasmo said your source was wrong when it was not.** Real pasmo
  assembles it and we do not implement it, and refusing it as an unknown
  mnemonic sent readers to check their own file. It now says the spelling is
  recognised and unimplemented, which is a different thing and the one you can
  act on. The same pass gave every dialect one wording for a word it does not
  know. ([#181](https://github.com/asm198x/asm198x/pull/181))

### Added

- **Every dialect formats a file with macros in it.** ca65, vasm, lwasm, pasmo
  and acme would each assemble a file and then refuse to lay it out — 35 source
  files in the test corpus were in that state. A macro definition is now copied
  through exactly as written, its own indentation kept, because a body is a
  template rather than code: a parameter is not an operand, and a line of one
  may not be a whole instruction until the macro is called.
  ([#184](https://github.com/asm198x/asm198x/pull/184),
  [#183](https://github.com/asm198x/asm198x/pull/183))
- **pasmo: conditional assembly and repetition.** `IF` / `ELSE` / `ENDIF` and
  `REPT n` … `ENDM`, in any case, with the count folding against the constants
  above it. Both were in real pasmo and answered `unknown instruction` here.
  Only the spellings pasmo actually has: `IFDEF`, `IFNDEF`, `ELSEIF`, `ENDC`,
  the dotted forms, `DUP` and `ENDR` are all sjasmplus's, and all still
  refused. ([#187](https://github.com/asm198x/asm198x/pull/187))

### Changed

- The formatting guide now says what happens to a macro — the definition comes
  back with your indentation rather than the canonical one — and pasmo's dialect
  page lists its new `if`/`else`/`endif` and `rept` spellings. That page is the
  list the parser reads, so a spelling on it is one the assembler accepts and a
  spelling missing from it is one it refuses.
  ([#187](https://github.com/asm198x/asm198x/pull/187),
  [#184](https://github.com/asm198x/asm198x/pull/184))

## [0.0.24](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.23...asm198x-v0.0.24) - 2026-08-22

### Added

- **The documentation is searchable again.** mdBook carried search and its
  withdrawal left none. The index is generated from the pages themselves, so
  every mnemonic on all twenty-one CPU pages is findable with the line that
  describes it — searching `SBC` reaches the 6502, HuC6280, 65C816, SM83 and
  Z80 sections directly. Headings rather than full text, which is also what
  answers a prose question: "Where a relative include is looked for" beats
  every page that happens to use the word.
  ([#179](https://github.com/asm198x/asm198x/pull/179))
- Every dialect's macro and conditional vocabulary is declared, so a generated
  matrix shows which dialects have macros, repetition and conditional assembly
  rather than only the directives that reach the operation parser. Probing for
  it corrected a long-standing assumption: `equ` is part of the label grammar,
  not a directive. ([#178](https://github.com/asm198x/asm198x/pull/178))

### Changed

- `sha2` 0.10 → 0.11. Test and tooling only; the shipped binary does not link
  it and its output is unchanged.
  ([#151](https://github.com/asm198x/asm198x/pull/151))

## [0.0.23](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.22...asm198x-v0.0.23) - 2026-08-21

### Added

- Four guide pages, covering the things the options table names and nothing
  explained: **projects in more than one file**, **when assembling is not the
  last step**, **keeping source tidy** and **reading a binary back**.
  ([#168](https://github.com/asm198x/asm198x/pull/168),
  [#170](https://github.com/asm198x/asm198x/pull/170),
  [#172](https://github.com/asm198x/asm198x/pull/172))
- A relative `include` resolves against a different directory depending on the
  dialect — the including file's own, that plus each enclosing includer's, or
  the root input's — each pinned against its own reference assembler. That was
  true before and stated nowhere. The table is generated from
  `asm198x::includes::resolution()`, a new public accessor that most dialects
  answer straight off the semantics their multi-file walk runs on.
  ([#168](https://github.com/asm198x/asm198x/pull/168))
- Every listing, diagnostic and formatted example on the new pages is compared
  against what the binary prints, so a page cannot describe output the tool no
  longer produces. ([#172](https://github.com/asm198x/asm198x/pull/172))

### Fixed

- *Why asm198x* understated two capabilities by most of their coverage. It said
  `fmt` handled seven CPU families and not the 6502, and that `disasm` read
  6502 and Z80. Both cover **every dialect**. A test now runs each operation for
  every name `--dialect` accepts, so the claim fails the build if it stops being
  true. ([#171](https://github.com/asm198x/asm198x/pull/171))

## [0.0.22](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.21...asm198x-v0.0.22) - 2026-08-21

### Added

- Every dialect's directive vocabulary is now **declared data the parser
  dispatches from**, so a spelling the declaration does not carry cannot be
  accepted. Twenty-one dialects, with a test proving each declared spelling is
  recognised and each undeclared one refused.
  ([#162](https://github.com/asm198x/asm198x/pull/162),
  [#163](https://github.com/asm198x/asm198x/pull/163),
  [#164](https://github.com/asm198x/asm198x/pull/164),
  [#165](https://github.com/asm198x/asm198x/pull/165))
- The multi-file table on *Moving a project across* is generated from those
  declarations. It covers every dialect rather than five, and shows pasmo's
  missing `include` as the one gap.
  ([#165](https://github.com/asm198x/asm198x/pull/165))
- `fmt` and `disasm` have worked examples on the command-line page — both were
  described in prose and never shown. Formatting turns out to move a label onto
  its own line. ([#167](https://github.com/asm198x/asm198x/pull/167))

### Fixed

- The `--message-format=json` example on the command-line page reported column
  13 where the assembler reports 15, and had no source sample it was the output
  of. Every output block in the book — diagnostics, JSON, formatted listings and
  disassembly — is now compared against what the binary prints.
  ([#167](https://github.com/asm198x/asm198x/pull/167))
- The evidence figures on *Why asm198x* had drifted: 5,637 recorded verdicts
  against a corpus holding 5,625 live ones, and "nine differences" where nine is
  the number of recorded cases across six tracked differences. They are counted
  from the corpus now. ([#166](https://github.com/asm198x/asm198x/pull/166))

### Changed

- The introduction is orientation rather than a second pitch, now that *Why
  asm198x* carries the argument.
  ([#166](https://github.com/asm198x/asm198x/pull/166))

## [0.0.21](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.20...asm198x-v0.0.21) - 2026-08-21

### Added

- `Where we differ` — every known difference from the reference assemblers,
  generated from the verdict corpus. Six tracked differences across nine
  recorded cases. ([#158](https://github.com/asm198x/asm198x/pull/158))
- `Why asm198x` — what adopting it costs and what arrives with it, with each
  capability's scope stated. ([#158](https://github.com/asm198x/asm198x/pull/158))

## [0.0.20](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.19...asm198x-v0.0.20) - 2026-08-21

### Added

- A quickstart and an install page. The quickstart assembles one program for
  the C64, the Spectrum and the Amiga, showing that only `--dialect` and the
  output flag change between them. All three are assembled by CI with the real
  binary. ([#154](https://github.com/asm198x/asm198x/pull/154))

### Changed

- `The command line` keeps a one-line Homebrew command and points at the new
  install page for platforms, archives and the crates.io note.

## [0.0.19](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.18...asm198x-v0.0.19) - 2026-08-21

### Other

- *(docs)* lay the pages out at the URLs they are published at ([#153](https://github.com/asm198x/asm198x/pull/153))

## [0.0.18](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.17...asm198x-v0.0.18) - 2026-08-21

### Changed

- The documentation is published as part of <https://asm198x.github.io> rather
  than as a separate book behind `/docs/`. mdBook is withdrawn; the pages
  themselves are unchanged and still live in this repository, beside the code
  they describe. ([#148](https://github.com/asm198x/asm198x/pull/148))

## [0.0.17](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.16...asm198x-v0.0.17) - 2026-08-21

### Fixed

- *(isa)* list the C64 on the 6502 page, and derive the parity figures ([#146](https://github.com/asm198x/asm198x/pull/146))

## [0.0.16](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.15...asm198x-v0.0.16) - 2026-08-20

### Fixed

- *(vasm)* order hunk relocations the way vasm does, and check four times as much curriculum ([#144](https://github.com/asm198x/asm198x/pull/144))

## [0.0.15](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.14...asm198x-v0.0.15) - 2026-08-20

### Added

- *(cli)* prefix the reported version with v

## [0.0.14](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.13...asm198x-v0.0.14) - 2026-08-20

### Added

- *(docs)* assemble every book sample with the real binary (#61 R2) ([#134](https://github.com/asm198x/asm198x/pull/134))

## [0.0.13](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.12...asm198x-v0.0.13) - 2026-08-19

### Added

- *(cli)* generate the dialect list from one table (#93 follow-on) ([#131](https://github.com/asm198x/asm198x/pull/131))
- *(acme)* assemble brace-delimited macros with arity overloads ([#93](https://github.com/asm198x/asm198x/pull/93)) ([#129](https://github.com/asm198x/asm198x/pull/129))
- *(lwasm,vasm)* assemble positional-parameter macros ([#93](https://github.com/asm198x/asm198x/pull/93)) ([#127](https://github.com/asm198x/asm198x/pull/127))
- *(ca65)* assemble .macro/.endmacro with .local-scoped labels ([#93](https://github.com/asm198x/asm198x/pull/93)) ([#125](https://github.com/asm198x/asm198x/pull/125))
- *(pasmo)* assemble MACRO/ENDM with LOCAL-scoped labels ([#93](https://github.com/asm198x/asm198x/pull/93)) ([#123](https://github.com/asm198x/asm198x/pull/123))
- *(sjasmplus)* say which macro a failing line came out of ([#122](https://github.com/asm198x/asm198x/pull/122))
- *(sjasmplus)* repeat a block with DUP/EDUP and REPT/ENDR ([#121](https://github.com/asm198x/asm198x/pull/121))
- *(sjasmplus)* let macros invoke macros, and refuse to crash on recursion ([#120](https://github.com/asm198x/asm198x/pull/120))
- *(sjasmplus)* scope a macro's local labels to its expansion ([#119](https://github.com/asm198x/asm198x/pull/119))
- *(sjasmplus)* assemble macros, matching the reference byte for byte ([#118](https://github.com/asm198x/asm198x/pull/118))
- *(xtask)* measure how much of the spec the corpus actually arbitrates ([#114](https://github.com/asm198x/asm198x/pull/114))
- *(verdict-corpus)* cover the 68000 sweep by tagging what we know diverges ([#112](https://github.com/asm198x/asm198x/pull/112))
- *(verdict-corpus)* chunk the opcode sweep by mnemonic, and record it ([#111](https://github.com/asm198x/asm198x/pull/111))
- *(verdict-corpus)* record the curriculum, and give CI the source to check it ([#109](https://github.com/asm198x/asm198x/pull/109))
- *(verdict-corpus)* record both fuzzers, and name what they scope out ([#108](https://github.com/asm198x/asm198x/pull/108))
- *(verdict-corpus)* record the differential probes, gaps included ([#107](https://github.com/asm198x/asm198x/pull/107))
- *(verdict-corpus)* record the form audit, and replay it without the tools ([#106](https://github.com/asm198x/asm198x/pull/106))
- *(verdict-corpus)* record what the reference assemblers actually did ([#103](https://github.com/asm198x/asm198x/pull/103))
- *(cli)* answer --version, -V, and `version` ([#97](https://github.com/asm198x/asm198x/pull/97))

### Fixed

- *(macros)* let a label sit in front of a macro invocation ([#93](https://github.com/asm198x/asm198x/pull/93)) ([#124](https://github.com/asm198x/asm198x/pull/124))
- *(asl)* let a leading gap move the load address, not pad the image ([#102](https://github.com/asm198x/asm198x/pull/102))

### Other

- *(differential)* record what the references do with macros ([#117](https://github.com/asm198x/asm198x/pull/117))
- *(support)* capture which reference tool arbitrated, and which build ([#105](https://github.com/asm198x/asm198x/pull/105))
- *(conformance)* tell a reference's refusal from its absence ([#104](https://github.com/asm198x/asm198x/pull/104))
- *(differential)* repoint the sjasmplus gaps at their real issues ([#100](https://github.com/asm198x/asm198x/pull/100))

## [0.0.12](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.11...asm198x-v0.0.12) - 2026-08-19

### Added

- *(dist)* ship shell and PowerShell installers
- *(dist)* publish a Homebrew formula to asm198x/homebrew-tap
- *(cli)* [**breaking**] make the operation a subcommand

### Fixed

- *(cli)* say where `fmt` sent its output

### Other

- Merge pull request #91 from asm198x/link-leading-gap-issue
- *(dialect)* point the leading-gap note at its issue

## [0.0.11](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.10...asm198x-v0.0.11) - 2026-08-18

### Fixed

- *(asl)* align the ignore lists with what asl actually accepts

## [0.0.10](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.9...asm198x-v0.0.10) - 2026-08-18

### Added

- *(sjasmplus)* adopt ELSEIF chains and the dotted conditional spellings
- *(debug198x)* let a section state the page it lives in

### Fixed

- *(asl)* reserve space the way asl and p2bin do, not as zeros
- *(debug198x)* [**breaking**] carry unknown space shapes, and withdraw `bank`
- *(debug198x)* document the page as the join key, and prove it

### Other

- *(debug198x)* record leg 3's verdict against the fixture's claims
- *(debug198x)* state the banked fixture's claims for the leg-3 cross-check
- Merge pull request #72 from asm198x/debug198x-section-space

## [0.0.9](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.8...asm198x-v0.0.9) - 2026-07-10

### Added

- *(debug)* multi-file debug artifacts - per-file line records, spliced listings, and the fixture families
- *(conditionals)* sjasmplus adopts the shared CondEval walk - IF/IFDEF/IFNDEF/ELSE/ENDIF plus textual DEFINE
- *(locals)* ACME !zone scoping becomes real; the z80/rgbasm qualifiers consolidate onto the shared AST helper
- *(vasm)* include and incbin through the 68000 multipass path, byte-identical to vasm
- *(ca65-nes)* .include and .incbin through the assemble+link path, ROM-identical to ca65+ld65
- *(asl)* INCLUDE and BINCLUDE across all twelve asl-syntax chips, byte-identical to asl
- *(rgbasm,lwasm)* include and incbin for the Game Boy and 6809 dialects, byte-identical to their references
- *(ca65-flat)* .include and .incbin for the 65816 and HuC6280 dialects, byte-identical to ca65
- *(acme)* !src and !bin land through the evaluation walk, byte-identical to acme
- *(incbin)* binary inclusion lands for the z80 family, byte-identical to sjasmplus and pasmo
- *(include)* INCLUDE lands end-to-end, proven byte-identical on sjasmplus
- *(source)* the multi-file foundation - loader seam, FileId table, file:line:col rendering

### Fixed

- *(vasm)* support `!` as bitwise-OR and relocate `dc.l <label>` data
- *(review)* apply the nine validated findings from the multi-agent + cross-model review

### Other

- collapse collapsible_if in vasm dc.l reloc path
- Merge pull request #68 from asm198x/feat/language-surface
- *(source)* resolve includes before reading - a shared header is read once, not once per inclusion

## [0.0.8](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.7...asm198x-v0.0.8) - 2026-07-06

### Added

- *(debug)* emit the debug record from the vasm hunk path (U5)
- *(debug)* emit the debug record from the ca65 NES path (U4)
- *(debug)* emit the .debug198x sidecar, --sym, and --listing (U3)
- *(contract)* point diagnostics at the operand column (U3)
- version the core contract + record its freeze governance (U5)
- add --message-format=json to the CLI (core-contract U4)
- route NES ca65 (assemble+link) through the semantic AST
- route vasm (68000) assembly through the semantic AST
- give vasm (68000) an AST front-end for the --fmt formatter
- route Z8000 assembly through the semantic AST
- route CP1610 assembly through the semantic AST
- route TMS9900 assembly through the semantic AST
- route PDP-11 assembly through the semantic AST
- route ca65 HuC6280 assembly through the semantic AST
- route ca65 65816 assembly through the semantic AST
- *(tms7000)* route the TMS7000 dialect through the AST (0b straggler)
- *(2650)* route the Signetics 2650 dialect through the AST (0b straggler)
- *(f8)* route the Fairchild F8 dialect through the AST (0b straggler)
- *(8048)* route the MCS-48 dialect through the AST (0b straggler)
- *(contract)* rustc-shaped diagnostics on one shared span (U2)
- *(contract)* unify assembly output into one AssemblyResult (U1)
- *(ast)* idea 4 — ACME assembles by evaluating the conditional AST
- *(ast)* ACME/6502 formatter — canonical reflow with conditional blocks
- *(ast)* promote the conditional-block representation into the shared AST (idea 4)
- *(ast)* U6 — migrate the 6809 onto the AST (first computed-operand CPU)
- *(ast)* U6 — migrate rgbasm (Game Boy SM83) onto the AST
- *(ast)* U6 — migrate the National SC/MP onto the AST (fixed-slot)
- *(ast)* U6 — migrate the RCA CDP1802 onto the AST (fixed-slot)
- *(ast)* U6 — migrate the Motorola 6800 onto the AST (fixed-slot)
- *(ast)* U6 — migrate the Intel 8080 onto the AST (first fixed-slot CPU)
- *(ast)* U6 foundation — total lowering, retire the U1 spike
- *(ast)* U5 — asm198x fmt, the AST emit proof (AE7)
- *(ast)* U4 — carry Z80 comments as AST trivia
- *(ast)* U3 — route the Z80 front-end through the semantic AST
- *(ast)* U2 — the source-preserving semantic AST types
- *(dbg198x)* capture debug info in the engine (U2)

### Fixed

- *(review)* fmt round-trip bugs + restore the clippy gate

### Other

- *(debug)* the format decision record + CP1610 fixture (U7 — plan complete)
- *(debug)* the conformance fixture corpus (U6)
- rename the dbg198x crate to debug198x
- *(ast)* extract the shared conditional evaluator (CondEval)
- *(ast)* drop unused import in the U1 spike
- *(ast)* U1 validation spike — the neutral-AST gate

## [0.0.7](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.6...asm198x-v0.0.7) - 2026-07-03

### Added

- *(cp1610)* add SDBD double-byte immediate — completes the CPU (increment 6) ([#58](https://github.com/asm198x/asm198x/pull/58))
- *(cp1610)* add JUMP/JSR and word-addressing (increment 5) ([#57](https://github.com/asm198x/asm198x/pull/57))
- *(cp1610)* add memory / immediate addressing modes (increment 4) ([#56](https://github.com/asm198x/asm198x/pull/56))
- *(cp1610)* add relative branch group (increment 3) ([#54](https://github.com/asm198x/asm198x/pull/54))
- *(cp1610)* add shift / rotate group (increment 2) ([#53](https://github.com/asm198x/asm198x/pull/53))
- *(cp1610)* add GI CP1610 register/implied groups (increment 1) ([#52](https://github.com/asm198x/asm198x/pull/52))
- *(z8000)* add segmented Z8001 target (increment 12) ([#51](https://github.com/asm198x/asm198x/pull/51))
- *(z8000)* cleanup — TCC/LDK/RLDB/RRDB/LDR (complete Z8002 ISA)
- *(z8000)* increment 11 — CPU control / status group
- *(z8000)* increment 10 — privileged I/O group
- *(z8000)* increment 9 — block/string repeat group
- *(z8000)* increment 8 — multiply/divide (MULT/MULTL/DIV/DIVL)
- *(z8000)* increment 7 — bit ops (BIT/SET/RES, static and dynamic)
- *(z8000)* increment 6 — shifts/rotates/sign-extends
- *(z8000)* increment 5 — stack ops (PUSH/POP/PUSHL/POPL)
- *(z8000)* increment 4 — single-operand ALU (CLR/COM/NEG/TEST/TSET/INC/DEC)
- *(z8000)* increment 3 — program control (JP/CALL/JR/RET/DJNZ/CALR)
- *(z8000)* increment 2 — long ops, exchange, load address
- *(z8000)* increment 1 — the dyadic arithmetic/logic/load family
- add TI TMS9900 — Wave C, the TI-99/4A CPU
- add DEC PDP-11 — Wave B, the family's first 16-bit CPU

## [0.0.6](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.5...asm198x-v0.0.6) - 2026-07-02

### Added

- add TI TMS7000 — Wave B, the family's largest single CPU
- *(2650)* range-check relative/page-zero/absolute operands like asl
- add Signetics 2650 — Wave B, four addressing modes via the seam
- add ROM-less MCS-48 kin (8035/8039/8040) as an 8048 variant
- add Fairchild F8 (3850) — Wave B, offset-byte-relative branches
- add National SC/MP (INS8060) — Wave B, pointer+displacement addressing
- add Intel 8048 (MCS-48) — first Wave-B CPU, three tools one chip
- add RCA CDP1802 (COSMAC) — ninth CPU, zero engine changes
- add the Motorola 6800 (roadmap Wave A)
- add the Intel 8080 (Wave A of the CPU-coverage roadmap)
- *(asm)* accept rgbasm `@` current-PC symbol (#8 follow-up)
- *(asm)* rgbasm (Game Boy SM83) assemble dialect ([#8](https://github.com/asm198x/asm198x/pull/8))
- *(isa,disasm)* add the SM83 (Game Boy) spec + disassembler ([#8](https://github.com/asm198x/asm198x/pull/8))
- *(asm)* HuC6280 assembler + disassembler dialect (#9 phase 3)
- *(z80)* truncate out-of-range byte immediates; warning channel in the engine
- *(vasm)* warn (not error) on out-of-range immediates, matching vasm
- *(acme)* add the !set reassignable variable
- *(acme)* add the !align directive
- *(c64)* emit .prg output (--prg)
- *(spectrum)* emit 48K .sna snapshots (--sna)
- *(ca65-816)* add .dword/.dbyt/.asciiz; mark #26 differential gaps closed
- *(asm)* non-fatal warning channel; warn on out-of-range CCR/SR immediate
- *(ca65)* support anonymous labels (: / :- / :+)
- *(acme)* accept the !pet and !zone directives
- *(sjasmplus)* accept the byte directive (a db alias)
- *(lwasm)* add fill, zmb, and fqb directives
- *(ca65)* add .dword, .dbyt, and .asciiz directives
- *(isa)* add 6809 andcc/orcc/cmpu/cmps/swi2/swi3 and 65816 rtl

### Fixed

- *(ci)* clear the clippy errors breaking the Clippy job
- *(ca65)* clearer error for a segment outside the NES config
- *(acme)* correct operator precedence; add ^ power and XOR/EOR keyword
- *(acme)* require an explicit origin before code or data
- *(z80)* fold a constant-expression ds/defs count
- *(vasm)* assemble eor/and/or with an immediate operand
- *(vasm)* parse absolute-address size suffixes .w/.l
- *(z80)* accept radix number formats (0x, h/b/o/q suffix, # prefix)
- *(z80n)* accept mul operands (mul d,e / mul de)
- *(vasm)* accept adda/suba/cmpa mnemonics
- *(vasm)* parse new-style parenthesised 68k effective addresses
- *(dialects)* parse bitwise & shift operators in expressions
- *(z80n)* encode PUSH nn immediate big-endian

### Other

- *(differential)* note the ledger is gap-free, silence dead `gap`
- *(differential)* cover the Z80N extension ISA vs sjasmplus
- add source-direction differential audit (reference accepts, we reject)

## [0.0.5](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.4...asm198x-v0.0.5) - 2026-06-04

### Added

- *(68000)* add MOVEP — base-68000 ISA now complete
- *(68000)* add CCR/SR/USP moves and immediate-to-CCR/SR
- *(68000)* add TRAP, MOVEA, and EXG
- *(68000)* add ADDX/SUBX/ABCD/SBCD/CMPM (extended + BCD arithmetic)

### Other

- apply cargo fmt
- *(conformance)* extend the differential fuzzer to 6809 and 68000

## [0.0.4](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.3...asm198x-v0.0.4) - 2026-06-03

### Added

- *(65816)* spec-driven disassembler with m/x width tracking
- *(65816)* block moves, cop/wdm, bank-byte operator, 24-bit symbols
- *(65816)* native-mode core as a ca65 target extension of the 6502
- *(6809)* indexed addressing, register ops, fcc, and the disassembler
- *(6809)* add lwasm 6809 assembler over a computed-operand engine seam
- *(68000)* spec-driven disassembler
- *(68000)* bitwise/shift operators, indexed addressing, label(pc) — Stage 3 complete
- *(68000)* Amiga hunk-executable output (Stage 3, single-section)
- *(68000)* rewrite cmp #0,<ea> to tst <ea>
- *(68000)* drop zero d16(An) displacement to (An)
- *(68000)* convert add/sub #d16,An to lea for word size too
- *(68000)* ADDI/SUBI/CMPI and the add#d16,An->lea optimization
- *(68000)* Stage 2 optimizer — PC-relative, branch relaxation, addq/subq
- *(68000)* local-label scoping, ADDA/SUBA/CMPA, deferred ds/dcb counts
- *(68000)* shifts, bit ops, movem, and .s short branches
- *(68000)* add the regular instruction families
- *(68000)* field-based encoder foundation (vasm mot syntax)
- *(6502)* honor ACME hex-width sizing; full-binary disasm round-trip
- *(6502)* add spec-driven 6502 disassembler
- *(6502)* add ca65 dialect + bounded NES linker
- *(6502)* ACME text directives + constant-folded !fill
- *(6502)* ACME conditional assembly + value-based zero-page selection
- *(6502)* support ACME anonymous -/+ labels
- *(6502)* add ACME dialect front-end (foundation)
- *(z80)* add location counter and sjasmplus local-label scoping
- *(asm198x)* add the sjasmplus dialect over a shared Z80 syntax core
- add Z80N (Spectrum Next) opcodes, gated by target not dialect
- *(asm198x)* add a spec-driven Z80 disassembler
- complete the Z80 with the DD/FD (IX/IY) prefix group
- *(asm198x)* add vanilla pasmo as a first-class Z80 dialect
- *(asm198x)* resolve BIT/SET/RES bit numbers and defb strings in pasmonext
- *(asm198x)* expression arithmetic and IM operand resolution
- *(asm198x)* add the pasmo Z80 dialect front-end

### Fixed

- *(68000)* render PC-relative EA as a resolved target (closes the last gap)
- *(68000)* harden the disassembler/spec, enabling the conformance sweep
- *(68000)* correct branch relaxation fixpoint; complete Stage 2 flat-binary parity
- *(68000)* relax bare branches to short, not just explicit .s
- *(asm198x)* emit operands by their declared width

### Other

- rustfmt the workspace (unblocks the CI fmt check)
- *(conformance)* sweep-based audit for the non-form specs (6809)
- *(conformance)* spec-opcode audit + differential fuzzer vs the real tools
- collapse the four Expr evaluators into one shared core
- *(68000)* wire vasm byte-identity into the curriculum harness
- extract the disassembler into the dependency-free isa-disasm crate
- *(68000)* div_ceil and a Reloc type alias (clippy)
- rewrite README + correct disasm round-trip note; fix example
- format the workspace with rustfmt (1.95.0 toolchain)
- *(asm198x)* add opt-in curriculum byte-identity harness
- *(asm198x)* document flat-vs-linked split; refresh stale crate docs
- *(6502)* dedup shared acme/ca65 lexical helpers into the core
- *(6502)* extract shared dialects::mos6502 core
- *(6502)* retire generic placeholder, route 6502 to ACME
- *(asm198x)* name the Z80 dialect PasmoNext
- *(asm198x)* split engine, dialect, and spec into a three-way seam

## [0.0.3](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.2...asm198x-v0.0.3) - 2026-06-02

### Fixed

- Give the `isa` path dependency an explicit version requirement so
  `cargo package` succeeds. release-plz runs `cargo package` to compute the
  release diff; a path dependency without a version requirement fails it, which
  blocked release automation. Local builds still resolve `isa` via the path.

### Other

- Enable `git_only` so release-plz reads the previous version from the git tag
  rather than the (unused, `publish = false`) crates.io registry.

## [0.0.2](https://github.com/asm198x/asm198x/compare/asm198x-v0.0.1...asm198x-v0.0.2) - 2026-06-01

### Added

- Two-pass 6502 assembler — a library plus the `asm198x` CLI — built on the
  `isa` instruction-set spec. This first slice covers the common addressing
  modes, labels, the `<`/`>` byte-select operators, and the `.org` / `.byte` /
  `.word` directives. The 6502 dialect is an early subset; ca65 compatibility
  (arithmetic expressions, the full directive set, segments, macros) is still to
  come — see `decisions/syntax-stance.md`.
