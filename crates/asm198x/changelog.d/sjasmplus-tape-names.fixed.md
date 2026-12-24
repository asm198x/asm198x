- **Names on SjASMPlus tapes.** `SAVETAP` now writes a name that isn't UTF-8
  with the bytes it has in the source, as SjASMPlus does. It used to put four
  wrong bytes on the tape for each such character
  ([#1323](https://github.com/asm198x/asm198x/pull/1323)).
