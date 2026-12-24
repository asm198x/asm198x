- **SjASMPlus `SAVECDT`.** It writes Amstrad CPC tape files, in all five forms:
  `FULL`, `EMPTY`, `BASIC`, `CODE` and `HEADLESS`. `FULL` makes a tape that
  sets the screen up, loads the whole program and runs it. The tapes match
  SjASMPlus 1.24.0's byte for byte, and `FULL` carries its loader, whose notice
  is in `LICENSE-SJASMPLUS`. Two things it accepts are errors here: a `FULL`
  screen mode other than 0, 1 or 2, which makes a tape that can't run, and
  adding to a tape file the program did not start itself
  ([#1323](https://github.com/asm198x/asm198x/pull/1323)).
