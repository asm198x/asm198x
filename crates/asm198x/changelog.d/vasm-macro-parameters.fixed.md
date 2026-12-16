- **vasm macro arguments inside other text.** `\1` to `\9` are now replaced
  wherever they appear in a macro, as vasm does: in an index (`(a1,\1.w)`), a
  size (`move.\1`), a number, a label or a string. They were only replaced when
  they stood alone. Most other uses were refused, but `dc.b "\1"` assembled to
  the characters `\1` instead of the argument
