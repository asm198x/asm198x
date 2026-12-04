- **`assemble_sjasmplus_lang198x` gives SjASMPlus 1.24.0's warnings from
  its runner and its passes,** through lang198x-z80-asm 0.3.34: `OPT pop`
  with nothing pushed, `UNDEFINE` of an unknown name, `ENDM` ending a
  repeat, an empty macro argument, a backslash in an `INCLUDE`, a module
  left open, too-wide structure defaults, `[fwdref]` for a condition
  reaching forward, `[fileorg]` for an `ORG` that skips output, and a label
  whose last-pass value moved, each placed and worded as SjASMPlus does
  ([#1212](https://github.com/asm198x/asm198x/pull/1212)).
