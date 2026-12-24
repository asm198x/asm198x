- **Debug files for bank-switched ca65 programs.** When a `-C` configuration
  gives several banks the same address, `--debug` now says which bank each
  routine and source line is in, so a debugger can tell them apart. Those
  sections have no fixed address in the file any more: a debugger places them
  where the bank is switched in
  ([#1325](https://github.com/asm198x/asm198x/pull/1325)).
