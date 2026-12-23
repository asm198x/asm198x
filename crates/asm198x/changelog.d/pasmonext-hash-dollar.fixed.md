- **`pasmonext` reads `#$12` as the number 12h,** as PasmoNext 0.1.3 does, so
  source with a `$` after the `#`, such as `jp c,#$1234` or `nextreg #$12,a`,
  assembles. It was refused with "'#' is not allowed here"
  ([#1286](https://github.com/asm198x/asm198x/pull/1286)).
- **`pasmonext` ignores operands after the Next's `add hl,a`,** as PasmoNext
  0.1.3 does, and warns that it has: `add hl,a,b` is `add hl,a`
  ([#1286](https://github.com/asm198x/asm198x/pull/1286)).
