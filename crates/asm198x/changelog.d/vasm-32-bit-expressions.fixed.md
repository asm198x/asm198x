- **68000 arithmetic is signed and 32 bits wide**, as it is in vasm.
  `$ffffffff>>4`, `$80000000/32` and `$80000000<4` silently gave different
  values before. `dc.b $ffffffff` and `org -4096` are now accepted, and code
  placed above `$80000000` gets the short jumps and branches vasm gives it
  ([#1387](https://github.com/asm198x/asm198x/pull/1387)).
- **`=` and `!=` bind looser than `<` and `>`** in 68000 source, so `9=6<3`
  means `9=(6<3)`, as in vasm
  ([#1387](https://github.com/asm198x/asm198x/pull/1387)).
- **Remainders in 68000 source**: `13%6` and `13//6`
  ([#1387](https://github.com/asm198x/asm198x/pull/1387)).
