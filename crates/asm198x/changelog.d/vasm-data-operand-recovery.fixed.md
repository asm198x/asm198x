- **vasm quoted data.** `dc` now follows vasm's recovery rules for quoted
  operands with trailing garbage or a missing closing quote. It emits the
  recovered bytes and reports the problem
  ([#1377](https://github.com/asm198x/asm198x/pull/1377)).
