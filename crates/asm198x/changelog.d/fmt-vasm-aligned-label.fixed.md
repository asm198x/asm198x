- **`fmt` no longer changes a vasm program by moving a label.** The vasm
  formatter now keeps a label on the line of an instruction, `even`, `cnop` or
  `align`, with the operation at column 9 (`e:      rts`). vasm pads before
  these, and a label on the same line takes the address after the padding, so
  moving it to a line of its own changed its value whenever the location
  counter was odd ([#1238](https://github.com/asm198x/asm198x/issues/1238)).
