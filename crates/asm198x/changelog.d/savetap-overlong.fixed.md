- `SAVETAP` now warns when a block is too long for a tape, over 65,533 bytes.
  The file is still the one SjASMPlus writes, but it does not load. A length
  over `$FFFF` is refused, as in SjASMPlus
  ([#1288](https://github.com/asm198x/asm198x/pull/1288)).
