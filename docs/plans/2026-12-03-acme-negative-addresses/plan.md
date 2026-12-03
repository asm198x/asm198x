# ACME negative addresses

1. Remove the 22 waivers for #1158 and replay the recorded verdicts before editing the mode selection.
2. Use native ACME to check negative operands with one or two widths, forced operands, immediates and symbol references. Apply its rule in `crates/asm198x/src/dialects/acme/force.rs` and preserve fixed-width encodings.
3. Replay the full verdict corpus and ACME tests, check Clippy and regenerate the verdict coverage table.
