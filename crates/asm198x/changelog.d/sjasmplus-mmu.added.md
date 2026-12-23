- **SjASMPlus source can map memory with `MMU`.** `MMU 6,20` puts page 20 in
  slot 6, `MMU 0 3,4` fills a range of slots, and a third value sets the
  address. The `e`, `w` and `n` options say what happens when code runs past
  the end of a slot: `n` carries on in the next page, so data can be longer
  than one. `ORG address,page` works too
  ([#1299](https://github.com/asm198x/asm198x/pull/1299)).
