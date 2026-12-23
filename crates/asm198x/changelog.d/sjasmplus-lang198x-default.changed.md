- **SjASMPlus source is now read by Lang198x's front end,** which follows
  SjASMPlus 1.24.0. `WHILE`, `UNDEFINE`, `DEFARRAY`, `IFUSED`, `OPT push`,
  `OPT --syntax=f`, `out (c),0`, `abs`, `pair`, `exist`, `norel` and `u16` now
  assemble, and so do the Next's instructions after `DEVICE ZXSPECTRUMNEXT`.
  Warnings and errors use SjASMPlus's own words, and an error in a macro is
  reported at the line of its body. Pairs of operands make an instruction each,
  as in `ld b,4,c,6`
  ([#1291](https://github.com/asm198x/asm198x/pull/1291)).
