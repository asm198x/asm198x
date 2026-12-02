# Match vasm operand parsing

1. In `crates/asm198x/src/dialects/vasm/mod.rs`, pin native vasm's bytes for quoted commas and parentheses, dot labels, and real absolute size suffixes. Confirm the first two fixtures fail on the current parser.
2. Teach the operand splitter in that file to skip quoted literals when locating top-level commas. Keep the existing grouping for indexed operands.
3. Recognise absolute size suffixes there only when an address precedes them. Run the vasm unit tests and compare the issue fixtures byte for byte against native vasm.
