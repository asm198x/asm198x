# Decision: `SAVENEX` writes its file through the shared NEX crate

**Status:** Active. Binding for Asm198x (accepted 2026-12-24). It is the
record [`sjasmplus-save-family.md`](sjasmplus-save-family.md) asked for before
the rest of `SAVENEX` was built.

**Date:** 2026-12-24.

## The decision

1. **Every command is supported:** `OPEN`, `CORE`, `CFG`, `CFG3`, `BAR`,
   `PALETTE`, `SCREEN`, `COPPER`, `BANK`, `AUTO` and `CLOSE`, as SjASMPlus
   1.24.0 has them.
2. **The layout is `format198x-specnext-zx-spectrum-next-nex`'s.** Asm198x had
   a writer of its own, taken from SjASMPlus's source, which
   [`multi-artifact-output.md`](multi-artifact-output.md) rules out. It is gone.
3. **Asm198x keeps only what is SjASMPlus's own:** what a command accepts and
   warns of, the order they must come in, and which memory a screen is read
   from. That is `crates/asm198x/src/nex.rs`.
4. **A picture is read here.** Turning a BMP into a screen is part of what
   `SCREEN BMP` means, so its few accepted forms stay with the command. It is
   not a general picture reader, and is not to grow into one.

## The sources

- Jim Bagley's `.nexload`, version 18 (2024), the ZX Spectrum Next's own
  loader: the header and the order of the blocks, for V1.0 to V1.2.
- SpecNext Wiki, "NEX file format" and "Alternative NEX file formats": the
  order of the banks, and all of V1.3. This is community material.

The crate cites both. SjASMPlus's files are what the tests compare with, not
where the layout comes from.

## Where it differs from SjASMPlus

**The checksum is matched, with a warning.** `CFG3` asks for a CRC-32C of the
file. SjASMPlus works it out while the file still has the header `OPEN` wrote,
so it is wrong for the finished file. Asm198x writes the same bytes, because
matching the reference is the rule, and says so, because a loader that checks
it would refuse the file. The alternative was the right checksum, which would
have been the more useful file but not SjASMPlus's.

**An offset before the start of memory is refused.** For `SCREEN L2 0,-1`
SjASMPlus reads whatever is next to its own copy of the memory. There is
nothing to match.

## Drift triggers

- "the header field is only one byte, so set it here": a layout fact goes in
  the crate.
- "SjASMPlus wrote these bytes, so that is what V1.3 means": the checksum
  shows why not.
