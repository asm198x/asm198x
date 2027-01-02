# Reading a binary back

`asm198x disasm` decodes bytes using the CPU selected by `--dialect`.
For raw 6502 and Z80 images, `disasm --recover` adds code/data regions, labels,
and a rebuild check before it writes ACME or PasmoNext source.

## A worked example

<!-- sample: acme, file: fill.a -->
```asm
* = $c000
screen = $0400
fill:
        lda #$51
        ldx #$00
loop:   sta screen,x
        inx
        bne loop
        rts
```

Assembled, then read back with `asm198x disasm -d acme --org 0xc000 fill.a.bin`:

<!-- output: fill.a, disasm --org 0xc000 -->
```asm
        *= $C000
        LDA #$51
        LDX #$00
        STA $0400,X
        INX
        BNE $C004
        RTS
```

Labels and symbol names are gone, because they were never in the file — `screen`
and `loop` lived in the assembler, not in the bytes. What survives is what the
CPU sees.

## `--org` is not cosmetic

A flat binary is bytes and nothing else: it carries no record of where it was
meant to live. `--org` supplies that, and it changes what the listing says:

<!-- output: fill.a, disasm -->
```asm
        *= $0000
        LDA #$51
        LDX #$00
        STA $0400,X
        INX
        BNE $0004
        RTS
```

The instructions are identical — the same bytes decode the same way — but the
`BNE` target moved. A branch encodes a **relative** displacement, so its printed
destination depends entirely on where you say the code starts. Read a C64
program at `$0000` and every branch target in it is wrong by `$C000`.

Absolute operands do not move: `STA $0400,X` reads the same either way, because
`$0400` is in the instruction. It is the relative ones that need you to be
right.

## Bytes that are not instructions

Data does not announce itself. The disassembler decodes what it can and emits
the rest as data, in the dialect's syntax:

<!-- sample: acme, file: mixed.a -->
```asm
* = $c000
        lda #$51
        !byte $ff
        !byte $02
        rts
```

<!-- output: mixed.a, disasm --org 0xc000 -->
```asm
        *= $C000
        LDA #$51
        !byte $FF
        !byte $02
        RTS
```

`$FF` is not a 6502 opcode, so it comes out as `!byte`. That is a disassembly
rather than a failure — but it is also the tell that you are reading a table, a
sprite or a string as though it were code. If a run of `!byte` appears where you
expected instructions, the origin is probably right and the *boundary* is wrong.

## It reassembles

For this program, feeding the listing back to the assembler produces the
byte-for-byte original:

```sh
asm198x --dialect acme fill.a -o original.bin
asm198x disasm --dialect acme --org 0xc000 original.bin > back.a
asm198x --dialect acme back.a -o again.bin
cmp original.bin again.bin && echo identical
```

The same round trip runs in the conformance suite against the reference
assemblers, which is where the disassembler's correctness is established — see
[Why asm198x](../why.md).

## Recover, name, and change a program

Want to see the edit run? The [C64 raster-bar walkthrough](https://github.com/asm198x/asm198x/blob/main/examples/recovery/C64.md)
takes a 38-byte program through recovery, an identical rebuild, and a one-byte
colour change, then runs both versions in Emu198x. It includes PRG packaging
and a script for capturing the result without a window.

The repository includes a [28-byte palette-copy program](https://github.com/asm198x/asm198x/blob/main/examples/recovery/palette.a).
Its loop loads eight bytes from a table, calls a subroutine that XORs each
with a mask, and stores them in a buffer at `$0400`. The code occupies
`$2000` through `$2013`; the palette occupies `$2014` through `$201B`.

Build the binary, then recover it with the boundaries you know:

```sh
asm198x -d acme examples/recovery/palette.a -o original.bin
asm198x disasm --recover -d acme --org 0x2000 \
  --code 0x2000:0x201c --data 0x2014:0x201c \
  --label 0x2014:palette --label 0x0400:buffer \
  original.bin -o recovered.a
asm198x -d acme recovered.a -o rebuilt.bin
cmp original.bin rebuilt.bin
```

Ranges use CPU addresses, with an exclusive end. `--data` overrides `--code`,
so the palette stays data even though the code range covered the whole file.
You can instead mark only `--code 0x2000:0x2014`: everything unmarked stays
data. Code and data options are repeatable; their order does not change the
map. Without any code range, the output is entirely data.

The backward branch becomes `BNE l_2002`, and the call becomes `JSR l_200e`.
The table reference becomes `LDA palette,X`. You can give generated addresses
more meaningful names with another `--label ADDRESS:NAME`; names outside the
image, such as `buffer`, become constants. Names must be unique ASCII
identifiers: letters or underscores first, then letters, digits or underscores.

Recovery formats the source through the shared ACME formatter, assembles it,
and checks every byte and the origin before returning it. The `cmp` command
shows the same check independently. Byte identity proves the rebuild; it does
not prove which bytes the original author intended as instructions.

Now copy `recovered.a` to `changed.a`, change `EOR #$00` to `EOR #$0F`, and
assemble it. The low four bits of each copied palette byte will be inverted.
The rebuilt program differs at exactly one file offset, 15: the immediate
mask. You have a named source program you can alter, rather than only a dump.

`-o` must name a new file, so repeating recovery cannot erase your edits.
Omit it to write verified source to stdout. Unknown or truncated instructions
stay as `!byte` data. A label that splits an instruction also makes those
bytes data, with a comment explaining the overlap. Branches wrapping the
16-bit address boundary are retained as bytes with their decoded instruction
in a comment. Low absolute addresses keep their numeric spelling where a
symbol could change the instruction width.

This mode accepts raw images for the base 6502, which it writes as ACME source,
and for the Z80, which it writes as [PasmoNext
source](#recover-a-spectrum-program). Supply the address at which the first byte
belongs. It also opens [C64 and Spectrum
files](#open-a-prg-tape-or-snapshot), which say it for you. Other output dialects and banked images are
not supported. Direct targets inside the image get labels; indirect jump destinations
are not guessed, and a target in a data region does not turn it into code.

## Use a program's own names

If you have the program's `.debug198x` sidecar, recovery can use the names its
author chose. Asm198x writes one when you assemble with `--debug`. Here is a
short program with a table and an instruction that the program changes:

<!-- sample: acme, file: flash.a -->
```asm
* = $c000
border = $d020
start:  ldx #$03
.loop:  lda colours,x
shade = * + 1
        eor #$00
        sta border
        inc shade
        dex
        bpl .loop
        rts
colours:
        !byte $02, $05, $06, $00
```

Recover it with `--sidecar`:

```sh
asm198x -d acme --debug=flash.debug198x flash.a -o flash.bin
asm198x disasm --recover --sidecar flash.debug198x \
  --code 0xc000:0xc015 flash.bin -o recovered.a
```

```asm
; Recovered 6502 source (ACME). Unmarked bytes are data.
; Names come from the program's Debug198x sidecar.
border = $D020

        *= $C000
start:
        LDX #$03
_loop:   ; `.loop` in the sidecar
        LDA colours,X
l_c005:
shade = l_c005 + 1
        EOR #$00
        STA border
        INC shade
        DEX
        BPL _loop
        RTS
colours:
        !byte $02, $05, $06, $00
```

The sidecar also gives the load address, so you can leave out `--org` unless
the program was linked in several sections.

**You still say where the code is.** The sidecar records which bytes each
statement wrote. It doesn't record whether the statement was an instruction.
Inside your `--code` ranges, recovery starts afresh at each statement. Bytes
that no statement wrote stay data, and so does any statement that isn't exactly
one whole instruction. You can therefore mark the whole program as code and
most tables will stay tables. A short data statement that happens to look like
one instruction, such as `!byte $60`, still comes out as that instruction. Add
`--data` for it. Without `--code`, every byte is data, with its names.

Some names can't be used as they stand:

- **A name the output dialect can't read** is respelled, with the original in a comment. Other
  characters become `_`, and a word such as `nop` gets a `_` after it.
- **Two addresses with one name** both keep a label. The first keeps the name
  and the next gets `_2`. Your own `--label` names come first, and replace the
  sidecar's names at the same address.
- **Two names at one address** both keep a label. Calls and jumps use the first
  one, which usually names the whole routine. Branches and data accesses use
  the last, which usually names the loop or the variable.
- **A name inside an instruction** is defined from the instruction's label, as
  `shade` is here, so it still moves with the code when you edit.
- **A constant** is a number, and the sidecar doesn't say which ones are
  addresses. Recovery uses a constant's name for an operand only when the
  instruction reads, writes or jumps to that address and no other constant has
  the same value. All the others are defined at the top for you to use.
- **A name in paged memory**, or with a value over 16 bits, has no one address
  here. Recovery lists these at the top.

Recovery refuses a sidecar for another CPU, or one whose addresses don't fit
the binary. It can't tell that a sidecar is from an older build of the same
length, so build the two together.

## Recover a Spectrum program

Z80 programs work the same way, and come back as PasmoNext source. Meteor Storm
is a complete 48K Spectrum game from the [Code198x
samples](https://github.com/code198x/code-samples/tree/main/sinclair-zx-spectrum/assembly/meteor-storm),
so you can recover it and check the result against the real source. In its
`checkpoints/loading-screen` folder:

```sh
asm198x -d pasmonext --cpu z80 --debug=meteor.debug198x \
  meteor-storm.asm -o meteor.bin
asm198x disasm --recover --sidecar meteor.debug198x \
  --code 0x8000:0x8982 meteor.bin -o recovered.asm
asm198x -d pasmonext --cpu z80 recovered.asm -o rebuilt.bin
cmp meteor.bin rebuilt.bin
```

The whole game is 11,757 bytes. Its code ends at `$8982`, and everything after
that is text, variables and pictures. This is its interrupt routine as
recovered:

```asm
interrupt:
        PUSH AF
        LD A,(frames)
        INC A
        LD (frames),A
        POP AF
        EI
        RETI
```

If you don't know where the code ends, mark the whole file with
`--code 0x8000:0xaded`. All the instructions are still right, and so are the
pictures. But 34 of the 2,138 data statements also read as instructions, and
most of them are variables that start at 0, which is `NOP`. Variables sit
together, so they are easy to spot and mark with `--data`.

Three things differ from the 6502:

- **16-bit numbers take names too.** `LD HL,nn` loads an address as often as it
  loads a number, and the bytes don't say which. Recovery uses a name whenever
  the value equals a named address, except below `$0100`. Check before you move
  code around, because a number can match by chance.
- **`RST` keeps its number.** Its target gets a label if it is inside the image.
- **The Spectrum Next's extra instructions** are decoded with `--cpu z80n`, or
  with `-d pasmonext` and no `--cpu` or sidecar. With `--cpu z80` they stay data.

Arithmetic on names is lost on either CPU. `LD DE,buffer+1` comes back as a
number, and so does an address in a table. If you insert code, those numbers
still point at the old place.

## Open a `.prg`, tape or snapshot

Programs usually come in a file that says where they load. Name the kind of
file, and recovery takes the address and the CPU from it:

```sh
asm198x disasm --recover --prg --code 0xc000:0xc011 flash.prg -o recovered.a
asm198x disasm --recover --tap --code 0x8000:0x8982 game.tap -o recovered.asm
asm198x disasm --recover --sna --code 0x8000:0x8982 game.sna -o recovered.asm
```

- **`--prg`** reads a C64 program. The first two bytes are its load address.
- **`--tap`** reads a Spectrum tape. If it holds several machine code files,
  recovery lists them and you choose one with `--file N`. Code with no standard
  header, as on many commercial tapes, has no address on the tape, so it isn't
  offered. A file the ROM couldn't load is refused.
- **`--sna`** reads a 48K Spectrum snapshot. The source covers all of RAM, from
  `$4000` to `$FFFF`, and the report says where the snapshot resumes. 128K
  snapshots are refused, since their memory is paged.

You still mark the code, and `--sidecar` and `--label` work as before. Recovery
checks the program's bytes. The rest of the file isn't part of the source: a
tape's BASIC loader, or a snapshot's registers. To build a C64 program again, use
`--prg`. To build a Spectrum tape or snapshot, add an `END` line with the
start address, then use `--tapbas` or `--sna`.

## Picking the CPU

The ordinary `disasm` command selects the CPU through `--dialect` or `--cpu`.
The verified `--recover` mode writes ACME source for the base 6502 and
PasmoNext source for the Z80. It takes the CPU from `--dialect` or `--cpu`, then
from the kind of file, then from the sidecar, and otherwise assumes the 6502. It refuses other dialects
instead of writing source under the wrong name.
