- **Atari ST programs** with `--tos`, or `assemble_vasm_tos_files`. The file is
  relocatable, so TOS can load it anywhere, and it matches
  `vasmm68k_mot -Ftos -nosym`. Every section of a type joins one text, data or
  bss segment, and PC-relative code can reach all three. Asm198x also warns
  about addresses TOS cannot fix up, which vasm writes without comment
  ([#1368](https://github.com/asm198x/asm198x/pull/1368)).
- **`text`, `cseg` and `dseg`** open a code or data section in the vasm
  dialect, as vasm's do ([#1368](https://github.com/asm198x/asm198x/pull/1368)).
