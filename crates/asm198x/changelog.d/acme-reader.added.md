- **More of ACME's language assembles.** Decimals, lists, longer strings, functions such as
  `sin()` and `len()`, `@cheap` labels, macros that use themselves, `?` in names, one-line
  blocks, `else if`, `!break`, `!ct` with a table file, and 16-bit values on the 65816 all give
  the bytes that ACME 0.97 gives. The 210 programs that differed from ACME now match it.
  ([#1393](https://github.com/asm198x/asm198x/pull/1393))
- **ACME source does not have to be UTF-8.** Like ACME, the assembler copies a string's bytes as
  they are in the file ([#1393](https://github.com/asm198x/asm198x/pull/1393)).
