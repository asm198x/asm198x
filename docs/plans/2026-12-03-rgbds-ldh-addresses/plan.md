# RGBDS high-memory operands

1. Run the RGBDS assembler and linker against both load directions and constant and relocated operands.
2. Reproduce the four invalid high-memory operands in issue #1163. In `crates/asm198x/src/dialects/rgbasm/project.rs`, check the complete address after layout and before the byte is emitted.
3. Verify accepted bytes and refused inputs in flat output and linked ROMs. Replay the corpus, regenerate its coverage table, and run formatting and Clippy.
