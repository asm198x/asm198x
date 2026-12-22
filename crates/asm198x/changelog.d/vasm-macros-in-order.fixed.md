- **vasm macros work across an `include`, and always use the right definition.**
  A macro file included at the top of a program now works, as does a macro
  called from an included file. A macro defined twice, or once in each branch
  of an `if`, used to assemble as its last definition wherever it was called,
  with no warning. Check any program that does either
  ([#1282](https://github.com/asm198x/asm198x/pull/1282)).
- **vasm conditionals skip what they don't take.** An untaken branch can hold
  text that wouldn't assemble, or `include` a file that isn't there, and an
  included file or a macro can open or close a conditional
  ([#1282](https://github.com/asm198x/asm198x/pull/1282)).
