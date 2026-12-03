- **`pasmo` now means Julian Albo's Pasmo, and a later release refuses it
  until Asm198x assembles that tool.** It used to name PasmoNext 0.1.3 for a
  plain Z80, a mode PasmoNext does not have: PasmoNext always takes the
  Z80N's instructions. `pasmo` still assembles as before, and its warning now
  names the replacement, `--dialect pasmonext --cpu z80`, which assembles
  the same bytes ([#1180](https://github.com/asm198x/asm198x/pull/1180)).
