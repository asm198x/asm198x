# Plan: `pasmo` becomes Julian Albo's Pasmo

**Status:** Agreed 2026-12-03 with Steve.
**Binding record:** 198x's
[`pasmo-means-albos-pasmo.md`](https://github.com/stevehill1981/198x/blob/main/decisions/pasmo-means-albos-pasmo.md).

`pasmo` named PasmoNext 0.1.3 with a plain-Z80 default, a mode PasmoNext does
not have. It now means Julian Albo's Pasmo, which Asm198x does not assemble
yet. `pasmonext` alone is PasmoNext; with `--cpu z80` it refuses the Z80N's
instructions as Asm198x's own target check, and assembles exactly what `pasmo`
does today. The callers move first, then `pasmo` refuses, then Albo's Pasmo
joins after step 6 of the SjASMPlus move.

## Steps

1. **Records and warnings** (Asm198x, this plan's pull request). The records,
   the book and the library's docs say what `pasmo` means. The CLI's warning
   for `pasmo` says a later release refuses it and names
   `--dialect pasmonext --cpu z80`. Nothing assembles differently.
   *Verified by* `cli_cpu.rs` and `cargo xtask docs --check`.
2. **The callers move,** one pull request per repository, each checked by its
   own build. `--dialect pasmo` becomes `--dialect pasmonext --cpu z80`,
   adding `--cpu z80` where the call had none, because `pasmonext` alone means
   the Z80N. Measured on 2026-12-03 from each default branch:

   | Repository | Lines | What they are |
   |---|---|---|
   | Code198x/code-samples | 632 | Makefiles, capture scripts, READMEs |
   | Code198x/website | 30 | checks, verification scripts, `AssembleAndRun.astro`'s default |
   | Emu198x/emu198x | 40 | mostly dated plan reports |
   | Code198x/docs | 10 | dated audit scripts |
   | Build198x/build198x | 3 | an audit script and a plan |

   Dated plans, reports and audits keep their wording as history. Emu198x
   work goes through an issue for its own session. *Verified by* each
   repository's own build assembling the same bytes before and after.

   Pages that call the web build move from `pasmo` to `pasmonext` as they
   are: the web build reads `pasmo` as an alias of `pasmonext`, PasmoNext for
   the Z80N, so nothing changes. Its own `"pasmo"` arms are never reached.
   Giving its one-call functions a target, so a Spectrum page gets the Z80
   check the CLI's `--cpu z80` gives, is a follow-up, not part of this move.
3. **The arbiter key** (Asm198x). The verdicts' arbiter key `pasmo` is the
   PasmoNext binary's file name; Albo's Pasmo installs under the same name.
   The key becomes `pasmonext`, in `ops/arbiter` and every verdict, with the
   identity line unchanged. *Verified by* the verdict replay and the ledger.
4. **`pasmo` refuses** (Asm198x, breaking), once a search of the family finds
   no live caller. The CLI, `convert --from pasmo` and the web shell refuse it
   with a message naming `pasmonext --cpu z80`, and the web build's unreached
   `"pasmo"` arms go. The library's `assemble_pasmo`
   functions, whose name says Pasmo, give way to PasmoNext functions that take
   the target, designed then. *Verified by* tests of each refusal, and a
   changelog entry saying what to use.
5. **Albo's Pasmo joins** (after SjASMPlus step 6). Install and pin it in the
   arbiter, record its verdicts, give it a z80-asm profile, and let `pasmo`
   assemble it. `pasmonext`'s book page moves from `pasmo.md` to
   `pasmonext.md` then, so `pasmo.md` can describe Pasmo.
