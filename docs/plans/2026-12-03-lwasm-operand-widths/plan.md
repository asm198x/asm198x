# Match lwasm 4.25 operand widths

1. Reproduce the 21 cases in the 6809 verdict replay and compare them with the official lwasm 4.25 binary.
2. Update branch parsing, constant bare-address selection and word emission in `crates/asm198x/src/dialects/lwasm/mod.rs`. Check that short branches, byte immediates and bare constants above the address space still reject overflow.
3. Remove the 21 waivers from `crates/asm198x/tests/verdicts/mutant-gaps.tsv`. Regenerate the book coverage summary and run the lwasm tests, native comparisons, full verdict replay, formatting and Clippy.
