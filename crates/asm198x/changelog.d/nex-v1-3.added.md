- **SjASMPlus's NEX V1.3 files.** `SAVENEX OPEN` with file version 3 now
  writes a V1.3 file, as SjASMPlus 1.24.0 does, where Asm198x refused it
  as not implemented. With `OPEN`, `CORE`, `AUTO` and `CLOSE`, a V1.3 file
  differs from V1.2 only in its version and the offset of its first bank;
  the checksum comes with `SAVENEX CFG3`, which is not written yet
  ([#1205](https://github.com/asm198x/asm198x/pull/1205)).
