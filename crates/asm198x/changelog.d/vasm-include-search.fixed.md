- vasm `include` and `incbin` now find paths relative to the working
  directory, so projects can build from their root without adding `-I .`.
  Both directives then search the top-level source directory and the `-I`
  paths in order. ([#1228](https://github.com/asm198x/asm198x/pull/1228))
