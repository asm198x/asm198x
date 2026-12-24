- **The rest of SjASMPlus's `SAVENEX`.** `CFG`, `CFG3`, `BAR`, `BANK`,
  `COPPER`, `PALETTE`, `SCREEN` and `CLOSE` with files to add now work, so a
  ZX Spectrum Next program can have a loading screen, from memory or a BMP
  picture. `CFG3`'s checksum matches SjASMPlus's, which is wrong for the
  finished file, so it comes with a warning.
  ([#1354](https://github.com/asm198x/asm198x/pull/1354))
