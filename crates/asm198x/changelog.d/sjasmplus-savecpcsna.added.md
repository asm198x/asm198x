- **SjASMPlus `SAVECPCSNA`.** It writes a CPC 464 or 6128 device's memory as a
  snapshot an emulator can load, and matches SjASMPlus 1.24.0's files byte for
  byte. A comma with no start address after it is an error, where SjASMPlus
  writes no file and reports success
  ([#1321](https://github.com/asm198x/asm198x/pull/1321)).
