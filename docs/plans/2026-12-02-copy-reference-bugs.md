# Plan: copy the reference assemblers' bugs

**Status:** Agreed 2026-12-02 with Steve.
**Carries out:** the umbrella's
[`reference-behaviour-is-copied.md`](https://github.com/stevehill1981/198x/blob/main/decisions/reference-behaviour-is-copied.md),
which supersedes `reference-bugs-are-fixed-not-copied.md`.

## What changes

Every deviation kept under the old record is undone, except where the
reference's own result is not fixed. Source the reference accepts is
accepted, with the reference's bytes. Each copied bug is recorded as a quirk
on the lowered line and gives an Asm198x warning naming what the reference
does. A gate that named a deviation holds the reference's verdict instead.

What stays a deviation:

- `sprintf-raw-flags` (ca65): ca65 V2.19 reads uninitialised memory, so its
  result is not fixed.
- `canonicalisation-68000-*`: about our own disassemble-and-reassemble round
  trip, not a reference's behaviour.

## Inventory, 2026-12-02

**z80-asm, PasmoNext 0.1.3's instructions** (`lower/instruction.rs`, `Bug`;
`lower/instruction/tests.rs`, `SWEPT_DEVIATIONS` and `REJECTED_BUGS`). 693 of
the 280,371 swept lines deviate:

| What PasmoNext does | Swept lines |
|---|---|
| `sbc hl,a` and `adc hl,a` as `ADD HL,A` | 4 |
| `sbc hl,nn`, `add ix,nn` and the like as `ADD HL,nn` | 36 |
| `ld de,sp` and the like as `LD HL,SP` | 4 |
| the `LD I` forms it assembles as something else | 16 |
| indexed-half forms with no displacement byte | 100 |
| everything after `push`'s value ignored | 495 |
| the word after `ret` ignored | 30 |
| the Next's `push nn` low byte first | 8 |

The 8080 warning (`--w8080`) is in the same step: PasmoNext warns about the
8080's own `OUT (n),A` and not about the Next's `JP (C)`
(`WARNING_DEVIATIONS`, five swept lines).

**z80-asm, PasmoNext 0.1.3's lines and directives**, measured as programs in
Asm198x's `tests/pasmonext_measured.rs` (`PROGRAMS_DEVIATING`, 35 programs):

- dropped text: `org 5 junk`, `ret:`, and text after `ELSE`, `ENDIF` and
  `ENDM` (the expander's `check_bare`);
- `$` in names: PasmoNext's `stripdollar` reads `ab$c` as `ac` and `ab$` as
  `a`;
- `RB`, `RW`, `RSSET`, `STACK` and `STRUCT`: junk after the operand, a
  symbol or expression read as something else, and `db 1,` in a structure
  counted as two bytes;
- `HEX`: a garbage byte for a pair that is not hex, nothing for `0ABh`, and
  text after the word dropped;
- `SAVEBIN`: a line skipped or nothing saved, and text after the size
  dropped;
- six pass programs: PasmoNext keeps a byte an earlier pass wrote at an
  address the last pass no longer writes, and reads a label only pass 1
  defined as pass 1's value.

**lang198x-ca65:** `.exitmacro` inside a `.repeat` inside a macro. ca65
V2.19 finishes the repeat first (`00 01 02 09`); the front end leaves both
(`expand/expander.rs`, `expand/tests/repeats.rs`).

**Asm198x's ca65 dialect** (the ledger, `docs/book/src/divergences.md`):

- `cop-signature`: ca65 writes a lone `$02` for `COP` with no operand;
- `m740-inc-dec-a`, `m740-ldm-order` and `m740-bit-branch-a`: Asm198x
  follows the 740 family manual where ca65 V2.19 differs (19 cases);
- `scrcode-cbm-expression`: Asm198x's `cbm` package works out the screen
  code from the whole expression, where cc65's own package does not.

**Asm198x's PasmoNext forms:** `conformance.rs`, the `PUSH nn` divergence
(asm198x#984).

## Steps

Each step lands through its own pull request, and each changes a gate from
naming a deviation to holding the reference's verdict.

1. **z80-asm: PasmoNext's instructions.** Lowering assembles each of the 693
   swept lines and the `REJECTED_BUGS` lines as PasmoNext does. Each kind is
   a quirk, carrying the warning. `SWEPT_DEVIATIONS` and its bracket twin
   become empty, so the sweep holds all 280,371 lines to PasmoNext's bytes.
   New quirk kinds must stay unit variants of `Quirk`, or go in `Warning`;
   `cargo semver-checks` against the last release must pass. The 8080
   warning copies PasmoNext's two mistakes.
2. **z80-asm: PasmoNext's lines and directives.** The expander and directive
   lowering copy each bug in the second list, with a quirk and warning each.
   Verified first by measuring each program on PasmoNext 0.1.3 in z80-asm's
   own tests.
3. **Asm198x: take the z80-asm release.** `PROGRAMS_DEVIATING` empties as
   each program matches. The walk keeps the bytes an earlier pass wrote, for
   the six pass programs. `conformance.rs` drops the `PUSH nn` divergence.
   `decisions/pasmonext-walk.md` and `decisions/reference-parity-goal.md`
   point at the new record.
4. **lang198x-ca65:** `.exitmacro` copies ca65 V2.19.
5. **Asm198x's ca65 dialect:** `COP`, the three M740 cases and `scrcode`
   copy ca65 V2.19 and cc65's own package, each closed with
   `cargo xtask close-divergence`. The ledger then lists only
   `sprintf-raw-flags` and the 68000 canonicalisations.
6. **Records and docs:** the book's divergence prose, z80-asm's PasmoNext
   plan, and Lang198x's ca65 plan say the bugs are copied.

## Verification

- Every gate that named a deviation holds the reference's recorded verdict,
  and the recorded verdicts themselves do not change.
- Each copied bug gives its warning, checked in the crate that gives it.
- Curriculum replays are unchanged: no curriculum program hit any of these
  bugs on 2026-10-25, and the replay will show any that does now.
