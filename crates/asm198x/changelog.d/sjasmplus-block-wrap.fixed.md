- **`DS 0` at the very end of memory** in SjASMPlus source now takes the
  address from `$10000` back to 0, as SjASMPlus does. Before, `$` and any label
  after it were out by `$10000`, and with a `DEVICE` open the next byte was
  refused. Blocks filled by their own bytes, such as `DS 1,5`, and empty blocks
  in structures did the same
  ([#1363](https://github.com/asm198x/asm198x/pull/1363)).
- **`x @EQU 5` and `x @DEFL 5`** are refused, as in SjASMPlus.
