# When assembling is not the last step

Most dialects here produce a flat binary at one origin: you name a file, you get
its bytes. Two do not, because the real toolchain does not either — and in both
cases `asm198x` performs the step that would otherwise need a second tool.

## NES: ca65 assembles, ld65 links

`ca65` emits object files. A `.nes` ROM is what `ld65` makes of them, using a
config that says where each segment lives. Assembling alone gets you nothing you
can run.

So the ca65 front-end assembles **and links**, in one pass, and hands back the
finished ROM:

<!-- sample: ca65, file: game.s -->
```asm
.segment "CODE"
reset:
        sei
        cld
        ldx #$ff
        txs
loop:   jmp loop

.segment "VECTORS"
        .word reset
        .word reset
        .word reset
```

<!-- output: game.s, output -->
```text
assembled + linked 40976 byte(s) -> game.s.bin
```

40,976 bytes every time: a 16-byte iNES header, 32K of PRG and 8K of CHR, filled
with `$00`. The segments land where the NROM layout puts them — `CODE` at
`$8000`, `VECTORS` at `$FFFA`, `ZEROPAGE` at `$00`, with `OAM` and `BSS`
occupying RAM rather than the file.

**That is the layout you get without asking.** A project with its own ld65
configuration passes it with `-C`, and its segments go where that says. There is
still no object-file format here: the program is assembled and linked in memory.

What this buys you is that the ROM is comparable: it is checked byte-for-byte
against real `ca65 + ld65` output, which a hand-rolled layout could not be. The
figures are on [Why asm198x](../why.md).

### Bank-switched cartridges

A larger cartridge gives several banks the same address and switches between
them. The configuration has a memory area for each bank. On a UxROM board, the
switched banks start at `$8000` and the last one is fixed at `$C000`:

```text
MEMORY {
    HEADER: start = $0000, size = $0010, fill = yes;
    BANK0:  start = $8000, size = $4000, fill = yes, fillval = $FF, bank = 0;
    BANK1:  start = $8000, size = $4000, fill = yes, fillval = $FF, bank = 1;
    FIXED:  start = $C000, size = $4000, fill = yes, fillval = $FF, bank = 2;
}
```

The areas go into the ROM in that order. `.bank(label)` gives the `bank` of the
area a label is in, so the code that switches banks doesn't need the number
written out: `ldy #<.bank(draw)`. A program too big for its bank is an error.

Two banks at `$8000` mean one address has two meanings, so the `--debug` file
says which bank each routine is in. A debugger can then show the right source
line for whichever bank is switched in.

## Amiga: hunks, and who chooses the addresses

`--exe` writes an AmigaDOS hunk executable rather than a flat binary:

```sh
asm198x --dialect vasm --exe demo.s -o demo.exe
```

That is the loadable file: a hunk header, a hunk per section, and the reloc32
tables that go with them — matching `vasmm68k_mot -Fhunkexe -kick1hunks` for
everything the AmigaDOS loader consumes. vasm's optional debug symbol table is
not emitted.

**Hunks are relocatable, and this is the part that changes how you write code.**
An executable carries no load address; AmigaDOS decides where each hunk goes at
load time and rewrites the 32-bit references in the reloc32 tables to match. Two
consequences:

- An absolute reference to a label in another section becomes a relocation, so
  the loader can fix it up. That is automatic and costs you nothing.
- A PC-relative reference cannot, because the distance between two hunks is not
  known until they are loaded. PC-relative addressing is therefore used only
  **within** a section.

The debug sidecar follows the same logic: symbols are recorded as
`(section, offset)` with no base address, because there is no address to record
until something loads the file.

## Atari ST: one program, three segments

`--tos` writes a program the ST's desktop can run:

```sh
asm198x --dialect vasm --tos hello.s -o hello.prg
```

[`examples/atari-st/hello.s`](https://github.com/asm198x/asm198x/blob/main/examples/atari-st/hello.s)
is a small one to try. The file matches `vasmm68k_mot -Ftos -nosym`: a header,
the text and data, and a list of the addresses to fix up. It runs on any 68000
ST, under any version of TOS, since the file format has not changed. The
instructions are 68000 only.

Like a hunk executable, the program carries no load address. TOS puts it where
there is room and fixes up each 32-bit address in the list. Three things differ
from the Amiga:

- **There are only three segments: text, data and bss.** Every `section` of a
  type joins the same one, whatever its name. An untyped `section text` takes
  its type from its name. Amiga memory types such as `data_c` are ignored.
- **The segments load one after another**, so the distances between them are
  known. PC-relative code can reach a label in any segment, and `dc.w
  label-here` can store a distance when `here` is in the same segment as the
  `dc`.
- **The file name matters.** The desktop runs `.PRG` as a GEM program, `.TOS`
  as a text one and `.TTP` as a text one that asks for parameters. Without
  `-o`, you get `.prg`.

`org` is an error here, because TOS chooses the address.

TOS cannot fix up an address at the very start of the text, at an odd address,
or an unlucky odd distance after the last one. vasm writes those programs
without comment. Asm198x writes the same bytes and warns you.

## What `--prg` and `--sna` are not

Those two are containers, not link steps. A `.prg` is the flat binary with a
two-byte load address in front of it; a `.sna` is the flat binary sitting at its
own origin inside a snapshot of a 48K Spectrum's memory and registers, which is
why it needs an `end` directive to say where execution starts.

Neither resolves a reference or moves a byte relative to another: your code
assembles to the same bytes with the flag as without it. The distinction matters
when you are deciding which flag to reach for — `--prg` and `--sna` wrap what
you already have, `--exe`, `--tos` and the ca65 path build something you did not.

## Debug artifacts on the linked paths

`--debug` and `--sym` work on both, and describe what the linker produced —
hunks for the Amiga, laid-out segments for the NES — rather than the flat
assembly they came from. `--listing` is a flat-dialect artifact; combining any
of them with `fmt` or `disasm` is an error rather than a silent no-op.
