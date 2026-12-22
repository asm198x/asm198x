- The vasm dialect now refuses a macro called above its definition, defined
  only in an untaken branch, or defined inside a `rept`, as vasm does
  ([#1282](https://github.com/asm198x/asm198x/pull/1282)).
