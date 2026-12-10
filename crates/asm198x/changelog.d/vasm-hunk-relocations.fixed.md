- **vasm hunk executables relocate every address they store.** The
  immediate of `addi`, `subi`, `cmpi`, `andi`, `ori` and `eori` (so
  `cmp.l #label,var` and `add.l #label,var`) and every copy of a
  `dcb.l label` now get a RELOC32 entry. Before, they held an unrelocated
  in-hunk offset at run time. A label in a field a hunk cannot relocate,
  such as `cmp.w #label,var`, `dc.w label` or a branch into another hunk,
  is now refused, as vasm refuses it, instead of assembling to a wrong
  value ([#1237](https://github.com/asm198x/asm198x/pull/1237)).
