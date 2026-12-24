- **SjASMPlus's warning switches.** `OPT -Wno-out0` turns a named warning off
  for the rest of the program, `-Wout0` turns it back on, and `-Wall` and
  `-Wno-all` set them all. Two that start off can be turned on: `rdlow`, for
  `ld a,(5)`, and `decimalz`, for `1.0`. `; nexstack-ok` now silences
  `SAVENEX`'s stack warning as well
  ([#1357](https://github.com/asm198x/asm198x/pull/1357)).
- **SjASMPlus's `OPT --syntax=i`.** Instructions, directives and registers
  then count in any mix of capitals and small letters, such as `Ld Hl,5`
  ([#1357](https://github.com/asm198x/asm198x/pull/1357)).
- **The R800's multiplies in SjASMPlus source.** `mulub a,b` and
  `muluw hl,bc` now assemble; they were always refused
  ([#1357](https://github.com/asm198x/asm198x/pull/1357)).
