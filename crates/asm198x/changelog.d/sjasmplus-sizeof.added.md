- **`SIZEOF(label)` works in SjASMPlus source.** It gives the bytes from a label
  to the next at its level, or a structure's size. `::` and `:.:` stop the
  count early, as do `ORG` and `MODULE` ([#1303](https://github.com/asm198x/asm198x/pull/1303)).
