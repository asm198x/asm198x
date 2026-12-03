# TMS9900 symbolic operands

1. Replay the 18 waived ASL verdicts for #1154 with the waivers removed.
2. Update symbolic and jump targets in `crates/asm198x/src/dialects/tms9900.rs`. Verify register expressions, named destinations, and invalid R0 indexing with native ASL.
3. Replay the verdicts, run the TMS9900 tests, regenerate the coverage table and run formatting and Clippy.
