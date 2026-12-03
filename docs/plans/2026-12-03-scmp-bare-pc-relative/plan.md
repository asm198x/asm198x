# SC/MP bare PC-relative operands

1. Measure native ASL's output for bare jump and memory operands, displacement limits, 4 KiB wraparound and page crossings.
2. Reproduce the failures in the existing dialect tests in `crates/asm198x/src/dialects/scmp.rs`. Resolve bare operands through the ISA's pointer-zero forms with the measured displacement rules.
3. Run the dialect tests, compare with native ASL, replay the committed verdicts, and run formatting and Clippy.
