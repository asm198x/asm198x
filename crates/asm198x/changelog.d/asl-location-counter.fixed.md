- **`$` is the location counter** in the 8080, 1802, 8048, SC/MP, F8, 2650,
  TMS7000, TMS9900 and Z8000 dialects, as it is in asl: `jr $`, `lxi h,$+3`.
  These dialects used to read `*` there instead and refused `$`, so source
  written for asl failed. `*` where a value starts is now refused, as asl
  refuses it, and still multiplies after a value. The 6800, PDP-11 and CP1610
  keep `*`, which is what asl uses on those chips
  ([#1132](https://github.com/asm198x/asm198x/issues/1132)).
