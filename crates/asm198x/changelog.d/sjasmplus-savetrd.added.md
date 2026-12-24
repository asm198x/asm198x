- **SjASMPlus `EMPTYTRD` and `SAVETRD`.** They write TR-DOS disks for the ZX
  Spectrum: `EMPTYTRD` makes an empty one, and `SAVETRD` adds a file to it,
  replaces one or adds to the end of one. The disks match SjASMPlus 1.24.0's
  byte for byte. The program has to make the disk itself; adding to one from
  outside it is an error
  ([#1326](https://github.com/asm198x/asm198x/pull/1326)).
