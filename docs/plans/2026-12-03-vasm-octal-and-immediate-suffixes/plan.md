# Accept vasm octal literals and warn about a trailing immediate suffix

1. Reproduce the four remaining #1165 cases with vasm 2.0f and in the committed 68000 verdict replay.
2. Pass numeric `@` prefixes to the dialect's number parser in `crates/asm198x/src/dialects/mos6502.rs`. In `crates/asm198x/src/dialects/vasm/mod.rs`, accept octal literals and report a trailing parenthesised suffix after a complete immediate expression.
3. Run the targeted 68000 tests, native comparisons, full verdict replay, docs check, formatting and Clippy.
