- **vasm `==` and `!=`.** The vasm dialect now reads `==` and `!=` as equal
  and not equal, in a condition such as `if A==2` and in any expression, as
  vasmm68k_mot does. Previously both failed with `expected a value`.
