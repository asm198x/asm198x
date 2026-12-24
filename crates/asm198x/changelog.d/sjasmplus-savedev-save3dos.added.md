- **SjASMPlus `SAVEDEV` and `SAVE3DOS`.** `SAVEDEV` writes any span of a
  device's pages, whichever are mapped in. `SAVE3DOS` writes a Spectrum +3 disk
  file: a program, an array or CODE, with its header. Both save the memory as
  it stands at their line, and match SjASMPlus 1.24.0's files byte for byte
  ([#1318](https://github.com/asm198x/asm198x/pull/1318)).
