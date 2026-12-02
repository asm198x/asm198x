- **The rest of the Z8000:** loads and stores through a base register,
  `ld r1,r2(#4)` and `ld r1,r2(r3)` for `LD`, `LDB`, `LDL` and `LDA`
  ([#1131](https://github.com/asm198x/asm198x/issues/1131)), and immediates
  loaded into or compared with memory, `ld @r1,#5` and `cpb 1234h(r1),#5`
  ([#1142](https://github.com/asm198x/asm198x/issues/1142)). Every form asl
  accepts is byte-identical on both the Z8002 and the segmented Z8001. Every
  form in Zilog's manual is now covered, and isa198x checks that in a test.
