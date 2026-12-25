- **`__DATE__` and `__TIME__` in SjASMPlus source** give the local date and
  time, as SjASMPlus does. `--timestamp <seconds>` or `SOURCE_DATE_EPOCH` sets
  them in UTC instead, for a build that gives the same bytes every time
  ([#1360](https://github.com/asm198x/asm198x/pull/1360)).
