- **Z8000 refuses R0 as a pointer or index, and byte immediates out of
  range,** as asl does. Both used to assemble to the wrong instruction
  without a warning. A zero in the mode field selects the immediate or
  direct mode, so `ld r1,@r0` came out as an immediate load missing its
  immediate, and `ld r1,1234h(r0)` as `ld r1,1234h`. A byte immediate was
  masked rather than checked, so `addb rl1,#100h` became `#0`.
