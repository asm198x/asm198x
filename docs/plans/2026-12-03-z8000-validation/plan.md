# Match ASL's Z8000 operand validation

1. Remove only the seven #1152 rows in `crates/asm198x/tests/verdicts/mutant-gaps.tsv` and verify that replay fails.
2. Compare neighbouring operands with ASL, then correct the flag lists, shift counts and block translate operands in `crates/asm198x/src/dialects/z8000.rs`. Verify the existing verdicts and ASL probes.
3. Refresh `docs/book/src/why.md`, add a release fragment and run formatting, Clippy and both Linux package checks.
