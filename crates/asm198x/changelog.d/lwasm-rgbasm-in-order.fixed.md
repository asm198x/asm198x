- **lwasm and rgbasm macros work across an include, and always use the right
  definition.** String symbols cross an include too. A macro defined once in
  each branch of a conditional used to assemble as its last definition, with
  no warning. Check any program that does that.
  ([#1284](https://github.com/asm198x/asm198x/pull/1284))
- **lwasm and rgbasm skip what a conditional doesn't take.** An untaken branch
  can hold text that wouldn't assemble, or include a file that isn't there.
  ([#1284](https://github.com/asm198x/asm198x/pull/1284))
- lwasm's `end` now stops the read, a second `else` turns the branch round
  again, and `ifdef` sees a label, as in lwasm 4.25.
  ([#1284](https://github.com/asm198x/asm198x/pull/1284))
