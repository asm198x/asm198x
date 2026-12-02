# Accept PDP-11 zero-displacement indexed deferred operands

1. Assemble `jmp @(r0)` and the surrounding addressing modes with ASL.
2. Remove the #1155 exception from `crates/asm198x/tests/verdicts/mutant-gaps.tsv`. Run the verdict replay and check that the existing fixture fails.
3. In `crates/asm198x/src/dialects/pdp11.rs`, encode `@(Rn)` with mode 7 and a zero extension word. Replay the verdicts, compare the assembled bytes with ASL, and refresh the generated compatibility counts.
