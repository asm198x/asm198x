- **A flat 65816 program can be longer than 64K.** `--dialect 65816` stopped at
  64K, though the CPU has 24-bit addresses ([#610](https://github.com/asm198x/asm198x/issues/610)).
- **Running past the end of memory is reported once.** The same error was
  printed 100 times.
