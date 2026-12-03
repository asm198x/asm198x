# Match ASL's Z8000 exchange and load-multiple operands

1. Remove the two #1156 entries from `crates/asm198x/tests/verdicts/mutant-gaps.tsv` and replay the recorded ASL verdicts to reproduce both failures.
2. Correct the exchange operand order and load-multiple count handling in `crates/asm198x/src/dialects/z8000.rs`. Replay the verdicts and run the assembler lint checks.
3. Regenerate the coverage figures in `docs/book/src/why.md` and add a release note under `crates/asm198x/changelog.d/`.
