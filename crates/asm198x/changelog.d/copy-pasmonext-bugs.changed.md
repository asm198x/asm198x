- **`pasmo` and `pasmonext` now assemble what PasmoNext 0.1.3 assembles,
  bugs included,** under 198x's new decision to copy the reference
  ([#1172](https://github.com/asm198x/asm198x/pull/1172)). Each line
  PasmoNext reads other than as written now gets PasmoNext's bytes, with a
  warning saying what it does. Before, these lines were refused:
  - miscompiles such as `sbc hl,1234h` (the Next's `ADD HL,nn`) and
    `ld h,ixh` (`LD IXH,IXH`);
  - the Next's `push nn`, written low byte first;
  - text PasmoNext never reads, as in `org 5 junk` or after `ENDM`;
  - `ret:`, `HEX 0ABh` and a name's `$`, so `ab$c` is `ac`.

  Across passes, a byte an earlier pass wrote where the last pass writes
  nothing stays in the program. A name only an earlier pass defined keeps
  that pass's value. `RB` without `RSSET` ends in PasmoNext's phase error.
  The one exception is `HEX` with a pair that does not start with a hex
  digit, where PasmoNext writes a byte it never set; that line is still
  refused.
