# Where we differ

Every differential suite assembles the same source with a real assembler and
compares the bytes. Where they differ and the difference is known, it is
recorded against a join id that ties the recorded fact to the expectation of our
own output, so neither half can quietly disappear. If a tracked difference
stops being a difference, the build fails and says so.

This is that list.

It is here because a claim of parity asks to be believed, and a list can be read
instead. If you are deciding whether to move a project that already builds, what
you need is not reassurance — it is to know what will change.

<!-- generated: xtask divergences --markdown -->
6 tracked differences across 22 recorded cases.

| Difference | CPU | Dialect | Reference tool | Cases |
|---|---|---|---|---|
| `cop-signature` | 65816 | ca65 | ca65 | 1 |
| `m740-bit-branch-a` | M740 | ca65 | ca65 | 16 |
| `m740-inc-dec-a` | M740 | ca65 | ca65 | 2 |
| `m740-ldm-order` | M740 | ca65 | ca65 | 1 |
| `scrcode-cbm-expression` | 6502 | ca65 | ca65 | 1 |
| `sprintf-raw-flags` | 6502 | ca65 | ca65 | 1 |
<!-- /generated -->

## What each one is

**`issue-98` — `:` as a statement separator.** sjasmplus treats a colon as both
a label terminator and a statement separator. We read the label form and not the
separator form.

**`issue-99` — conditions on forward-referenced symbols.** sjasmplus resolves
`IF` against a label defined later in the file, which needs more passes than we
currently make.

**`sprintf-raw-flags` (ca65) — what `.sprintf` converts stays raw.** ca65
keeps, for each character of a string, whether the source wrote it, and its
character map translates only those. What a `.sprintf` conversion writes is
meant to be raw, so `.charmap` leaves it alone. But ca65 V2.19 never sets
those flags for a conversion: `SB_VPrintf` writes the characters and leaves
the flags as whatever the newly allocated memory held. Fresh memory is
usually zero, so the conversions stay raw; memory reused from an earlier
`.sprintf` is not, so `.byte .sprintf("%c", $41), .sprintf("%d", 1)` maps
the `1` while `.byte .sprintf("%d", 1)` on its own does not. That is a read
of uninitialised memory, a bug, so Asm198x leaves every conversion raw.

**`canonicalisation-68000-*` — three encodings with more than one spelling.**
The 68000 encodes some operations more than one way, so assembling, then
disassembling, then reassembling can land on the other spelling. Each is pinned
to the exact bytes it concerns.

## What leaves this list

A difference that stops being one. Macros used to be here: twelve recorded
cases across five dialects, where ACME, ca65, lwasm, vasm and sjasmplus all
expanded macros in ways we did not reproduce. They were implemented, their
verdicts became ordinary ones (`cargo xtask close-divergence`), and the rows
went. The corpus holds what is true now; git history holds what was.

## What is not here

Differences nobody has found. The list covers what the differential suites
compare, which is every instruction form the reference tools accept, the
curriculum, and the fuzz and probe corpora — not every program that could ever
be written.

A difference found later gets a join id and appears here. One that turns out to
be a plain bug gets fixed instead, and the recorded verdict goes with it.
