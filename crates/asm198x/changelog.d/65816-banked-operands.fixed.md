- **65816 code can use its own labels in any bank.** In a segment linked above
  `$FFFF`, `jsr label`, `jmp label`, `lda label` and the other two-byte operands
  were refused as out of range. They now take the low word of the address, as
  ca65 and ld65 make them ([#610](https://github.com/asm198x/asm198x/issues/610)).
- **A `far` label no longer slips into two bytes.** `.word label` and
  `lda label` were accepted for a label in a `far` segment that landed below
  `$10000`. They are now refused wherever it lands, as ca65 refuses them. Write
  `.loword(label)` for the low word, or `f:label` for all three bytes ([#610](https://github.com/asm198x/asm198x/issues/610)).
- **`.bank` has its argument's address size.** `lda .bank(label)` gave the
  two-byte instruction for a label in a `far` segment, where ca65 gives the
  three-byte one ([#610](https://github.com/asm198x/asm198x/issues/610)).
