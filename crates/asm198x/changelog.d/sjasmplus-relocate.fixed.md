- **Local names in SjASMPlus assignments.** `next equ .loop` now finds the
  `.loop` of the label before `next`, as SjASMPlus does. It was refused. `=`,
  `DEFL` and the address in `name STRUCT = .loop` are fixed too
  ([#1309](https://github.com/asm198x/asm198x/pull/1309)).
- **`__WARNINGS__` in SjASMPlus source.** It was always 0. It now counts the
  warnings given so far, apart from those `asm198x` gives only once a line's
  bytes are written, such as for a value too big for its byte
  ([#1309](https://github.com/asm198x/asm198x/pull/1309)).
