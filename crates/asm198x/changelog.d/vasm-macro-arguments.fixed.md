- **vasm macro arguments.** A call now splits its arguments as vasmm68k_mot
  does: an argument in angle brackets passes what is inside, so
  `P <(a1,d0.w)>` works; a comma inside parentheses no longer splits, so
  `P (a1,d0.w),d5` passes two arguments; a space that does not follow a comma
  ends the list; and a trailing comma adds nothing. In a macro body, `\#` gives
  the number of arguments, and an escape vasm gives no meaning loses its
  backslash, so `"\n"` is `"n"`
  ([#1256](https://github.com/asm198x/asm198x/issues/1256)).
