- **`assemble_sjasmplus_lang198x` reads names in a condition or repeat
  count as any line reads them,** through lang198x-z80-asm 0.3.38: a
  module's names, a local label and a temporary label reference such as
  `1_b` or `1_f` now resolve in `IF`, `DUP` and the other lines the
  runner evaluates, as SjASMPlus 1.24.0 resolves them
  ([#1224](https://github.com/asm198x/asm198x/pull/1224)).
