- **A change of processor in an asl-style source** is now an error. Asm198x
  ignored `cpu` lines, so after a switch from an 8080 to a 6800, everything was
  still encoded for the 8080 with no warning. A source that names a processor
  other than the one it's assembled for stops too. Other names for the same
  family, such as `cpu 8085` in 8080 source, still work
  ([#1374](https://github.com/asm198x/asm198x/pull/1374)).
- **`asm198x fmt` keeps `cpu` lines** in asl-style sources, where it used to
  delete them ([#1374](https://github.com/asm198x/asm198x/pull/1374)).
