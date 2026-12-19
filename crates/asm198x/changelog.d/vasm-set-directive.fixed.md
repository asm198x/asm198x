- **vasm `set` directive.** `set` now defines a rebindable assembly-time symbol
  that can be redefined by later `set` lines (including inside `rept` and with
  self-references such as `A set A-1`), while still refusing collisions with
  labels and `equ`. Previously `set` was unrecognised, so a second assignment
  failed with `label redefined`
  ([#1259](https://github.com/asm198x/asm198x/issues/1259)).
