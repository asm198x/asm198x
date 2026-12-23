- **`assemble_sjasmplus_lang198x` runs `LUA` and `INCLUDELUA`,** through
  lang198x-z80-asm 0.3.42, in builds with the `lua` feature. A script runs in
  the middle of the pass, so what it reads after `_pc` has moved on, as in
  SjASMPlus 1.24.0. The 15 recorded Lua verdicts now go through the migration
  gate, which still has no differences, and 105 more programs recorded from
  1.24.0 are compared on their printed lines and warnings too. The `asm198x`
  command still uses the older path, whose Lua is unchanged
  ([#1287](https://github.com/asm198x/asm198x/pull/1287)).
