- **Z80 programs can be recovered as source.** `disasm --recover -d pasmonext`
  turns a raw Z80 binary into PasmoNext source and checks that it rebuilds to
  the same bytes, as recovery already did for the 6502. With a sidecar it picks
  the CPU itself. Meteor Storm, a complete Spectrum game, comes back with all of
  its labels and every instruction right. The library has `recover_z80`
  ([#504](https://github.com/asm198x/asm198x/issues/504)).
