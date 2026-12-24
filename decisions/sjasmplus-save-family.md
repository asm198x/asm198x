# Decision: the sjasmplus `SAVE*` family, word by word

**Status:** Active. Binding for Asm198x (accepted 2026-09-01). Refines the
"`save*` family" row of the deferral register in
[`reference-parity-goal.md`](reference-parity-goal.md) into one entry per word,
under the mechanism and the canon rule
[`multi-artifact-output.md`](multi-artifact-output.md) already settles.

**Date:** 2026-09-01. Amended 2026-12-24: `SAVESNA` is done, the formats now held
are recorded, and `SAVECDT FULL` carries SjASMPlus's loader.

## The decision

1. **Every word is accepted.** `multi-artifact-output.md` accepts the family;
   nothing here narrows that. What this record adds is the basis each word
   waits on, so the register names a fact rather than "the same".
2. **A word lands when its layout has an upstream.** The container's byte
   layout must be held in `reference/` or `syntheses/` before the serialiser is
   written, and the serialiser cites it. sjasmplus's own output is the
   *verdict* the differential checks against, never the source the layout is
   taken from.
3. **A community standard held in the library is an upstream.** `formats.md`
   already carries the TZX specification at role `community-standard`, and
   `SAVETAP` cites it. A layout resting on community material that the library
   holds (Spectrumpedia's SNA coverage) is citable, with the front matter's
   provenance warning carried into the serialiser's doc comment. A layout the
   library holds nothing for is not, and the word waits for acquisition.
4. **Until it lands, a word is refused by name, with its basis.** The message
   says which fact is missing and points here, as `SAVEBIN` does for a span
   that reaches outside what the source assembled
   ([#318](https://github.com/asm198x/asm198x/issues/318)).
5. **Device gates are the reference's, verbatim.** Each word is refused
   outside the devices sjasmplus accepts it in, with sjasmplus's message.

## The words

Every row was probed against sjasmplus 1.21.0 on 2026-09-01; the syntax and
device columns are what the binary answered, not what its documentation says.

| Word | Syntax as probed | Device gate | Container | Upstream | Waits on |
|---|---|---|---|---|---|
| `SAVEBIN` | `"file",start[,length]` | any device | raw span | — | **done** (#316, #318), including unwritten device memory |
| `SAVETAP` | `"file",kind,…`, a block of `BASIC`, `CODE`, `NUMBERS`, `CHARS` or `HEADLESS` added to the file | Spectrum devices | TAP | the TAP file format (ZX Spectrum FAQ wiki, "TAP format"), via `format198x-sinclair-zx-spectrum-tap` | **done** for the kinded forms, with `EMPTYTAP`, and for `"file"[,start]`, the whole machine behind a loader (below) |
| `SAVE3DOS` | `"file",start,length` | any device | span with a 128-byte +3DOS header | Amstrad, *ZX Spectrum +3 Manual*, Part 27, "Guide to +3DOS" (the +3DOS header record) | **done**, with the header written by `format198x-amstrad-cpc-dsk`; it also takes `[,type[,w2[,w3]]]` |
| `SAVEAMSDOS` | `"file",start,length[,entry[,type]]` | any device | span with a 128-byte AMSDOS header | Marco Vieth, *CPCemu documentation* v1.6 beta (2001), section 7.7.3, AMSDOS header, which gives the checksum — community | **done**, with the header written by `format198x-amstrad-cpc-dsk` |
| `SAVEDEV` | `"file",startPage,startOffset,length` | any device | raw device pages, no container | the device model (`docs/sjasmplus-device-model.md`) | **done** |
| `SAVESNA` | `"file"[,start]` | `ZXSPECTRUM48` / `ZXSPECTRUM128` only (`[SAVESNA] Device must be ZXSPECTRUM48 or ZXSPECTRUM128.`) | 48K SNA (27-byte header + 49,152) or 128K SNA | *Spectrumpedia* volume 2 (snapshot formats) — community material only, per rule 3 | **done**, laid out by `format198x-sinclair-zx-spectrum-sna`; a page above 7 whose low three bits are 2 or 5 is refused at $C000, because the snapshot would contradict itself |
| `SAVECPCSNA` | `"file"[,start]`; `[SAVECPCSNA] No start address defined` without one | `AMSTRADCPC464` / `AMSTRADCPC6128` only | CPC SNA (256-byte header + 65,536) | Marco Vieth, *CPCemu documentation* v1.6 beta (2001), section 7.7.2, snapshot files — community | **done**, laid out by `format198x-amstrad-cpc-sna`; a comma with no start after it is refused, where SjASMPlus writes nothing and says nothing |
| `SAVEHOB` | `"file","hobname",start[,length]` | any device | Hobeta (17-byte header, data padded to sectors: 273 bytes for a 1-byte span) | *comp.sys.sinclair ZX Spectrum FAQ: File Formats* (2 May 2000), "Hobeta" — community; its table's offsets disagree with its field sizes, and the sizes are the ones that add up to 17 | **done**, with the header written by `format198x-sinclair-zx-spectrum-trd` |
| `SAVETRD` | `"image",[\|&]"name.C",start,length[,autostart[,length without variables]]`; the image must already exist (`Error opening file`), which `EMPTYTRD` creates | any device | file appended to a TR-DOS disk image | the Sinclair Wiki's TR-DOS filesystem page, via `format198x-sinclair-zx-spectrum-trd` — community | **done**, with `EMPTYTRD`. The crate keeps the directory and the free space; Asm198x has SjASMPlus's rules for a name already there. A disk the program did not write is refused |
| `SAVECDT` | `FULL\|EMPTY\|BASIC\|CODE\|HEADLESS "file","name",start,length` | `AMSTRADCPC464` / `AMSTRADCPC6128` only | CDT (TZX with CPC block usage) | Amstrad, *CPC464 Firmware* (1984), sections 8.1 to 8.4, via `format198x-amstrad-cpc-cassette`; the TZX 1.20 specification, via `format198x-tzx` | **done**, all five forms; a screen mode past 2, and adding to a tape the program did not start, are refused. See "The `SAVECDT FULL` and `SAVETAP` loaders" |
| `SAVECPR` | `"file",size` with size 1–32 in 16 KiB units (`only a size from 1 (16KiB) to 32 (512KiB) is allowed`) | `AMSTRADCPCPLUS` only | CPR (RIFF `AMS!` cartridge: 16,404 bytes for one bank) | the project's reference notes on CPC formats (unpublished) §CPR — community | **done** (#563); the device itself landed with #538, and an empty Plus cartridge is all zeros, so #318 does not apply |
| `SAVENEX` | `OPEN\|CORE\|CFG\|CFG3\|BAR\|PALETTE\|SCREEN\|COPPER\|BANK\|AUTO\|CLOSE …` — a stateful builder across several lines | `ZXSPECTRUMNEXT` only | NEX | Jim Bagley's `.nexload` v18 (2024), and the SpecNext Wiki's NEX pages — community, via `format198x-specnext-zx-spectrum-next-nex` | **done**, under [`sjasmplus-savenex.md`](sjasmplus-savenex.md) |

Words beside the family that share its basis and land with it: `EMPTYTRD`
(with `SAVETRD`), `EMPTYTAP`/`TAPOUT`/`TAPEND` (with the TAP serialiser
already held), `INCHOB`/`INCTRD` (readers of the same two layouts). All are
**done**; the TR-DOS crate finds `INCTRD`'s file on the disk.

## The order

Ordered by what is already held, not by demand:

1. `SAVE3DOS` — done.
2. `SAVEDEV`, `SAVESNA`, `SAVECPCSNA` — done, on the routed device memory from
   #563 and its initial contents from #318. `SAVECPR` landed with #563.
3. `SAVECDT`, `SAVETRD` and `EMPTYTRD` — done.
4. `SAVEHOB` and `SAVEAMSDOS` — done, once a source for each header was held.
5. `SAVENEX` — done, once a source was held, under
   [`sjasmplus-savenex.md`](sjasmplus-savenex.md).

## The `SAVECDT FULL` and `SAVETAP` loaders

`SAVECDT FULL` puts a machine-code loader on the tape, one for the CPC 464 and
one for the 6128. The loader is a program, not a file layout, so rule 2 does
not cover it, and matching SjASMPlus means writing the same bytes. Asm198x
carries SjASMPlus's two loaders, with the copyright and permission notice from
the file they come from. They stay in a file of their own under that notice,
whatever licence the crate around them has, and the notice ships with the
published crate and the binaries. The file is
`crates/asm198x/src/cdt_loader.rs`, which also holds the BASIC program that
starts them, and `LICENSE-SJASMPLUS` is the copy that goes in the archives and
the npm packages.

`SAVETAP "file"[,start]` does the same for a ZX Spectrum, with one loader for
the 48K, one for the 128K and one for the larger machines. They follow the same
rule, in `crates/asm198x/src/tape_loaders.rs`. The largest holds a memory
driver SjASMPlus credits to Pawel/RS and Creator, and the credit stays with it.

The alternative was to refuse `FULL` and add only the other four forms, which
would have kept third-party code out but left the word unfinished.

## Why not transcribe the layouts from the reference's output

Each of these formats is read by Emu198x, mastered by Build198x and identified
by Cat198x. A layout worked out from sjasmplus's bytes would be a fourth,
private reading of a shared fact, and would drift from the others without
anyone noticing. `multi-artifact-output.md` § "The formats are the family's"
binds this; it is restated here only because the temptation is per-word — each
one looks small enough to do at the keyboard.

## Drift triggers

- "sjasmplus writes N bytes, so the header is N bytes" — that is transcription.
- "we can zero-fill the snapshot and fix it later" — #318 says the right answer
  is not zeros; a snapshot with the wrong system variables loads and misbehaves.
- "SAVENEX is just another save word" — it is eleven sub-commands with
  state between them.
- "page N is the section `PAGE N` opened" — it is not. The section orders the
  raw output; the page holds whatever was written at an address routed to it,
  under whichever `SLOT`/`PAGE` mapping was in force at the time (#563).
