- **`assemble_sjasmplus_lang198x` honours SjASMPlus's `OPT --syntax=w`,**
  through lang198x-z80-asm 0.3.37: a warning given where it is on refuses
  the program with the warning's text, as SjASMPlus 1.24.0 does, its own
  warnings and the assembler's alike, unless `-ok` silences it first. With
  that, every SjASMPlus verdict and fixture the migration gate replays
  matches on the Lang198x path, and its list of differences is empty
  ([#1215](https://github.com/asm198x/asm198x/pull/1215)).
