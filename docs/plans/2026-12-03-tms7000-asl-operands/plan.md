# TMS7000 ASL operand spellings

1. Remove the 24 issue #1153 waivers from the verdict replay and confirm those cases fail.
2. Probe native ASL's operand selection, including register, peripheral and direct-address forms. Match the confirmed forms in `crates/asm198x/src/dialects/tms7000.rs`.
3. Replay the verdicts, check operand boundaries against native ASL, regenerate the coverage table and run formatting and Clippy.
