- **65816 source can declare `far` names.** `.export`, `.import` and `.global`
  take `name: far`, as ca65 does, so a program can name code and data in another
  bank ([#610](https://github.com/asm198x/asm198x/issues/610)).
- **`jml (address)` assembles**, as another way to write `jml [address]`
  ([#610](https://github.com/asm198x/asm198x/issues/610)).
- **Segment sizes ca65 refuses are refused.** `.segment "X": far` needs the
  65816, and `dp` and `long` are not sizes on any CPU
  ([#610](https://github.com/asm198x/asm198x/issues/610)).
