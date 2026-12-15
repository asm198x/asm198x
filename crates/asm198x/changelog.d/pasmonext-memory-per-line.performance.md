- **PasmoNext memory no longer grows with the lines a repeat runs.** Each
  pass now keeps a map of the addresses it wrote instead of a copy of every
  statement that wrote them, so a source whose nested `REPT`s run ten million
  lines stops at the line limit in under 5 MB instead of about 3.5 GB. Output
  is unchanged ([#1252](https://github.com/asm198x/asm198x/pull/1252)).
