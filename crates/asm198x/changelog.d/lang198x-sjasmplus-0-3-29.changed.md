- **`assemble_sjasmplus_lang198x` reads more of SjASMPlus 1.24.0,**
  through lang198x-z80-asm 0.3.29: `out (c),0`, `ORG` outside 16 bits,
  `ABS`, `U16`, `NOREL`, `PAIR`, `EXIST`, `?name`, operator words that need
  a break after them, and numbers with a decimal part. It gives SjASMPlus's
  `[opkeyword]` and `[backslash]` warnings, lets `-ok` in a comment silence
  a named one, and writes a `\` in a file name as `/`. The default
  SjASMPlus path is frozen and still refuses nine of these forms; the
  differential corpus records them as gaps
  ([#1209](https://github.com/asm198x/asm198x/pull/1209)).
