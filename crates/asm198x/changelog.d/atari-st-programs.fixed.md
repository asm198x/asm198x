- **Amiga executables** now match vasm in three rare cases: a `dc.l *` when
  several sections use `*`, a `dcb.l` of the distance between two sections, and
  an address stored in a bss section. Data in a bss section now gets a warning,
  because the program will not hold it
  ([#1368](https://github.com/asm198x/asm198x/pull/1368)).
- **`dc.b` and `dc.w` refuse a value too big for them**, as vasm does. Asm198x
  used to drop the high bits without saying so
  ([#1368](https://github.com/asm198x/asm198x/pull/1368)).
