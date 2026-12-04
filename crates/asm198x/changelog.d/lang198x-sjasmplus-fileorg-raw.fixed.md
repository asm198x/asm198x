- **`assemble_sjasmplus_lang198x` warns of an `ORG` jump only when asked
  for `--raw` output,** through a new `raw` argument, as SjASMPlus 1.24.0
  warns only while an output file is open. Without it, a program with
  several `ORG`s gives no warning, and under `OPT --syntax=w` it assembles
  rather than being refused ([#1220](https://github.com/asm198x/asm198x/pull/1220)).
