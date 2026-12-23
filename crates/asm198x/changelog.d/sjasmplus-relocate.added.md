- **SjASMPlus programs that can be loaded anywhere.** `RELOCATE_START`,
  `RELOCATE_END` and `RELOCATE_TABLE` now work, with `HIGH`, `NOREL`,
  `relocate_count` and `relocate_size`. The table lists each address a loader
  must correct, and values it could not correct get SjASMPlus's warnings
  ([#1309](https://github.com/asm198x/asm198x/pull/1309)).
