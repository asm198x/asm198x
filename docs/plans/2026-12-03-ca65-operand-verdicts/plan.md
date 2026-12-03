# Replay the ca65 operand fixes from the published crate

1. Update the existing frontend requirement in crates/asm198x/Cargo.toml
   and its Cargo.lock entry to published lang198x-ca65 0.0.38.
2. Compare all seven #1160 cases with native ca65. Check that both 45GS02
   forms emit the native bytes and warn about the encoding.
3. Remove the seven waivers from crates/asm198x/tests/verdicts/mutant-gaps.tsv,
   remove the resolved case from the frontend gate, regenerate the book
   and add a changelog fragment.
4. Run the full verdict replay, tests, Clippy and generated docs check.
   Merge once CI and both Linux archive qualification checks pass.
