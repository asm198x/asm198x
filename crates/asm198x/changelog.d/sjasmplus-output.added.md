- **SjASMPlus source can name its output files as it goes.** Bytes after
  `OUTPUT "file"` go to that file until `OUTEND` or the next `OUTPUT`. `SIZE`
  pads the file, `FPOS` moves about in it, and `TAPOUT` and `TAPEND` add a tape
  block to a file the program has written. Adding to a file that was there
  before is not supported yet, and is refused
  ([#1298](https://github.com/asm198x/asm198x/pull/1298)).
