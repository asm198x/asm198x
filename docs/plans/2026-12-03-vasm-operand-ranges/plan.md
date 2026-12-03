# Reject out-of-range 68000 operands

1. Compare the 19 refusal verdicts in #1165 and their operand boundaries with vasm 2.0f in both optimisation modes.
2. Check immediate fields and absolute short addresses in `crates/asm198x/src/dialects/vasm/mod.rs`. Preserve count 8, signed address spellings and the reference's MOVEQ warning.
3. Remove the 19 refusal waivers, regenerate the coverage page and verify with the 68000 tests and verdict replay. The four syntax verdicts stay in #1165.
