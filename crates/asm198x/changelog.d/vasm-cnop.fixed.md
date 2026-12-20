- **68000 `cnop` now matches vasm’s label addresses and fill bytes.**
  A label on the directive takes the aligned address before the offset.
  In code, only whole NOPs at even addresses fill the space after that
  label. Data sections use zeros. This fixes different bytes and symbol
  values for the same source ([#1273](https://github.com/asm198x/asm198x/issues/1273)).
