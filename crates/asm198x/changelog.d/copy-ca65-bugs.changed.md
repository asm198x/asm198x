- **The `ca65` dialect now gives ca65 V2.19's bytes where ca65 goes against
  the CPU or its manual,** under 198x's new decision to copy the reference
  ([#1176](https://github.com/asm198x/asm198x/pull/1176)). Each such line
  now gets ca65's bytes, with a warning saying what ca65 does:
  - a bare `cop` is `$02`;
  - on the M740, `INC A` and `DEC A` are `$1A` and `$3A`;
  - on the M740, `LDM` lays the address first;
  - on the M740, a bit branch on A lands a byte early.

  The M740's `FST` and `SLW` now assemble, as `$E2` and `$C2`. `scrcode`
  follows cc65's own packages, so `scrcode 1+1` in `cbm` is `$02`.
  `.exitmacro` inside a `.repeat` lets the repeat finish first. Only
  `sprintf-raw-flags` is still a difference, because ca65's result there
  depends on memory it never sets.
