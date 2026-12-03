# RGBDS relative operands

1. Measure native RGBDS on relative branches, 16-bit wrapping and signed stack offsets, including truncation warnings and real out-of-range branches.
2. Reproduce the last two #1163 failures. Use the existing instruction forms and resolved expressions in `crates/asm198x/src/dialects/rgbasm/project.rs`.
3. Verify the new unit cases, the committed corpus, native ROMs and warnings, generated docs, formatting and Clippy.
