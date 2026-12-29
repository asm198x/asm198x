- **Comments after 68000 instructions that take no operands**, such as
  `rts back to the caller`, are now ignored, as vasm ignores them. They were
  refused before ([#1390](https://github.com/asm198x/asm198x/pull/1390)).
