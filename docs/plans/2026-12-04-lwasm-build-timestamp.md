# Reproducible lwasm date directives

- Compare the six-byte and text records against lwasm 4.25 with a fixed clock, including leap day and the one-byte year boundaries.
- Add the checked UTC timestamp to the lwasm dialect and its library entry points in `mod.rs` and `lib.rs`. Verify live and skipped directives and their effect on labels.
- Wire `--timestamp` and the CLI fallback through human and JSON assembly in `main.rs`. Exercise both with an include, check diagnostics, and verify formatted source round-trips.
- Record the contract in the clock decision, regenerate the dialect reference and directive surface, then run the Linux package checks and CI before merging.
