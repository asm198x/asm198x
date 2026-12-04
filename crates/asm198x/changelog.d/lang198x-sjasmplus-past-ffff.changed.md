- **`assemble_sjasmplus_lang198x` counts addresses past $FFFF** as
  SjASMPlus 1.24.0 does without a device: labels go on to $10000 and
  beyond, the bytes go on in the output, and the first byte written there
  warns `RAM limit exceeded`. It also sets a lone `DEVICE` before the last
  pass, as SjASMPlus does, gives `[sldswap]`, `[noramtop]`, `[devramtop]`,
  the `DG` warnings once an assembly, and "Temporary label has different
  address", through lang198x-z80-asm 0.3.36
  ([#1214](https://github.com/asm198x/asm198x/pull/1214)).
