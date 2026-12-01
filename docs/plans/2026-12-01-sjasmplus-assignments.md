# SjASMPlus source assignments

1. Capture bytes and diagnostics from SjASMPlus for both assignment spellings, redefinition, forward references, and clashes with fixed labels.
2. Use the existing redefinable symbol operation in `crates/asm198x/src/dialects/z80.rs`. Keep the reference's pass semantics and test position-dependent values.
3. Add a label-shaped probe in `xtask/src/surface.rs` for recognised assignment forms. Verify that a non-keyword control is rejected and regenerate the report with the reference tooling.
