# Decision: ACME sizes zero page from a tracked location counter

**Status:** Superseded for assembly, 2026-12-29. It still describes the reader that
the formatter and the converter use.

Assembly now reads ACME through
[`lang198x-acme`](https://github.com/lang198x/acme), which reads the program
again until every symbol has a value, as ACME does, and chooses each width
itself. `dialects/acme_walk.rs` takes the bytes it settles on and must not size
an operand again: a second opinion could only be a wrong one. What follows about
ACME's rules is still true, apart from the two places where it says that we
refuse what ACME widens on the 65816. The rest goes when the formatter and the
converter move too.

**Date:** 2026-08-23.

## The decision

**The ACME walk tracks the location counter as it parses, binds each label to
the address it names, and gives up on knowing the counter the moment it cannot
follow it.** Zero-page operand sizing then falls out of the ordinary constant
fold, because a backward label is an ordinary constant once its address is
known.

The width rule itself is not restated here. [`engine::next_pc`] is the single
definition of how far an operation moves the counter, and the walk calls it —
the engine's own address pass calls the same function.

## The problem

ACME picks zero page when an operand's value fits in a byte:

```asm
* = $0000
lbl     lda #5
        lda lbl     ; A5 00 — zero page
```

We emitted `AD 00 00`. Wrong size *and* wrong byte count, on source with
nothing unusual in it (#128).

The cause was structural rather than a missing case. Sizing folds the operand
against the walk's `env`, and `env` held `=` constants but never label
addresses — because the walk had no addresses. A label was symbolic until the
engine's layout pass, which runs after every mode has already been chosen.

## Why a single forward pass is enough

The obvious objection is that this is the fixpoint every assembler has: a
label's address depends on the sizes of what precedes it, and those sizes
depend on label values.

It is not a fixpoint here, because the dependency only ever points **backward**.
When the walk reaches `lda lbl`, `lbl`'s address was fixed by the widths of the
operations before it, and every one of those widths was already decided when
its own line was walked. Nothing later can move it. So one left-to-right pass
is self-consistent, and no relaxation loop is needed.

A **forward** reference genuinely is unknown, and stays absolute — which is
what ACME does too, warning *"Using oversized addressing mode"* when the value
later turns out to have fit. We now say the same: a channel arrived with
`Dialect::parse_warned` (see
[`forward-conditions-and-passes.md`](forward-conditions-and-passes.md)). The
candidates are the operands left to their value to size, whose value did not
fold yet. An operand whose Force Bits chose absolute is never one, and nor is
one whose forward symbol turns out to force 16 bits (see below).

## Giving up is the safe direction

`pc` is an `Option`, and `None` is a normal outcome rather than an error: an
`*=` whose expression does not fold yet, or an operation whose form the ISA
cannot supply, leaves the counter unknown for the rest of the walk.

While it is unknown no label address enters `env`, so every label reference
sizes absolute — exactly what this dialect did everywhere before this change.
That asymmetry is the point. **A counter that is only probably right is worse
than no counter at all**: absolute is merely wider than it needed to be, while
a wrong zero-page pick emits the wrong instruction.

## Force Bits come first

*Added 2026-11-05.*

ACME gives a value **Force Bits** that choose its addressing width whatever
the value is (`AddrModes.txt` in its documentation). They are decided before
anything else in this record. A postfix on the mnemonic (`lda+2`) decides
first, then the operand's Force Bits. Only an operand with neither is sized by
its value from the tracked location counter. So `NR = $0070` then `lda NR` is
`AD 70 00`, although `$70` fits a byte.

The walk keeps each symbol's Force Bits beside its value. An `=` constant or a
`!set` variable takes its value's, and a label or a loop variable has none. A
leading-zero literal (`$0070`), a postfix on the definition (`NR+2 = $70`) and
a byte operator (`<NR`) all set them. The rules were measured on ACME 0.97 and
are written out once, in `crates/asm198x/src/dialects/acme/force.rs`.

A forward reference still sizes absolute, as above. Its force is checked once
every symbol is defined. A 16-bit force makes absolute the right width, so the
instruction is not reported as oversized. A force wider than the form allows
is "Number out of range", as ACME says. On the 65816, ACME widens such an
instruction to a long form after the fact. The walk refuses it as our gap
instead, because widening would move labels it has already bound.

## A symbol read before its definition stays absolute

*Added 2026-11-07, for #968.*

"A forward reference stays absolute" is narrower than what ACME does. ACME
taints a symbol the first time it is read before it is defined
(`NUMBER_EVER_UNDEFINED` in its `alu.c`), and nothing clears the taint. In
the 0.97 dialect an operand that names a tainted symbol sizes absolute
wherever it is, after the definition too, and warns "Using oversized
addressing mode" when the value fits a byte (`calc_arg_size` in `mnemo.c`):

```asm
        sta p       ; forward: 8D 70 00
p = $70
        lda p       ; after the definition, still AD 70 00
```

So the walk keeps a tainted set beside `env`. A symbol joins it when a
statement reads it with no value yet, and when it is defined, by `=` or
`!set`, from an expression that names a tainted symbol outside a byte
operator. A byte operator gives a value ACME knows fits a byte
(`NUMBER_FITS_BYTE`), so `lda <p` and a symbol defined as `<p` still size to
zero page. Force Bits still decide first. Only an operand left to its value
is affected.

**An instruction with one width takes it.** When nothing forces a width and
the instruction offers only one, ACME uses that one whatever the value is or
whether it is known yet. STX has no absolute,y, so a forward or tainted
`stx p,y` is `96 70`.

ACME prints a warning once per pass where its value was already known, so it
can name the same line twice. We name each line once.

## What this does not do

- It does not make the walk a layout pass. It computes no image, resolves no
  forward reference, and the engine's two passes are untouched.
- It does not extend to other dialects. ca65 and vasm run their own multi-pass
  layout and have no need of it; the flat Z80 dialects size nothing from a
  value.

## Drift triggers

- *"Copy the width rule into the walk, it's only a few lines."* → No. Two
  copies of the width rule drift, and a drifted counter is wrong bytes rather
  than a missed optimisation. Call [`engine::next_pc`].
- *"Make `pc` an `i64` and default it to zero."* → That turns "I don't know
  where I am" into a confident wrong answer, which is the one failure mode this
  design is shaped to avoid.
- *"Loop until the sizes settle, so forward references shrink too."* → ACME
  does not shrink them either; it warns and stays wide. Matching the reference
  is the goal, not being cleverer than it.
- *"Size by value, then apply the force afterwards."* → No. The Force Bits
  decide before the value does. A zero-page pick for a forced operand is the
  wrong instruction, not a missed optimisation.
- *"The symbol is defined by now, so its value can decide."* → Not if it was
  read before its definition. ACME's taint outlives the definition, and
  sizing it to zero page moves every label after it.

[`engine::next_pc`]: ../crates/asm198x/src/engine.rs
