- **SjASMPlus source can save a Spectrum snapshot with `SAVESNA`,** for the 48K
  machine and those with 128K or more. The start address is the command's own or
  `END`'s. Unlike SjASMPlus, a comma with no address after it is an error, not a
  snapshot silently left unwritten ([#1301](https://github.com/asm198x/asm198x/pull/1301)).
