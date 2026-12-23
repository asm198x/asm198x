- **`DEVICE`'s RAMTOP is no longer ignored in SjASMPlus source.** It sets where a
  Spectrum's stack starts and the system variables that point there, and -1
  leaves the memory blank, so files saved from it now match SjASMPlus's.
- **A device named in small letters is new each time SjASMPlus source opens it,**
  and one in capitals is as it was left, pages included, as in SjASMPlus.
  Both kept their memory before ([#1301](https://github.com/asm198x/asm198x/pull/1301)).
