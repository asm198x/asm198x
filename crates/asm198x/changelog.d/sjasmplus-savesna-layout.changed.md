- **SjASMPlus `SAVESNA`.** Snapshots are now laid out by Format198x, and the
  files are the same as before. One case is now refused: page 10, 13 or another
  page above 7 at $C000 that a 128K snapshot would mistake for bank 2 or 5.
  SjASMPlus writes a file that contradicts itself
  ([#1315](https://github.com/asm198x/asm198x/pull/1315)).
