- **ca65 configurations: `file` and `fillval`.** A memory area with no `file`
  was left out of the output without a word, so such a program linked to an
  empty file. It is now written, as ld65 does. Areas can also have different
  `fillval`s, which was refused
  ([#1325](https://github.com/asm198x/asm198x/pull/1325)).
