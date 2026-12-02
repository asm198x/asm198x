# Refusal differential: refuse what the reference refuses

**Status:** done for every reference tool (2026-12-02).

- **asl:** 3,831 mutants across the thirteen asl corpora; asl refused 2,912.
  173 disagree, under #1150–#1156.
- **The other seven tools:** ACME, ca65 (thirteen CPUs, including the 65xx
  variants seeded from its `.setcpu` opcode probes), lwasm, PasmoNext,
  SjASMPlus, RGBDS and vasm. 6,008 mutants; the references refused 4,320. 138
  disagree, under #1158–#1165. The two that matter most are #1165, where vasm's
  `addq.w #0` assembles here as `addq.w #8`, and #1159, an M740 branch offset
  that differs from ca65's by one on accepted source.

Two things made the first recordings unstable, and both are fixed. Most tools
print the full path of the file they were given, which carries the scratch
directory's process id, so diagnostics are recorded with the scratch directory
removed. SjASMPlus also prints a timing line, so it runs with `--msg=err`. Every
tool's second run now records nothing new.

## Why

Every differential check here starts from input the reference accepts. The form
audits and sweeps disassemble bytes and require both tools to reproduce them;
the source differential skips a probe the reference rejects; corpus replay skips
a `rejected` verdict. So nothing checks that asm198x refuses what the reference
refuses, and that is where silent wrong output hides: until #1143, `ld r1,@r0`
on the Z8000 assembled to an immediate load with its immediate missing.

A spike mutated asl-accepted corpus lines (boundary numbers, register numbers,
`#`/`@` added or removed, operands dropped or doubled) and ran 250 per CPU
through both tools. On ten of the twelve asl CPUs, asm198x accepted something
asl refuses, 93 cases in all. On five it refused something asl accepts, 35
cases. No accepted mutant produced different bytes.

## Design

- **Generator.** A new `Mutant` suite. Seeds are the corpus's asl `form`
  verdicts. Each seed's instruction line is mutated by fixed rules, and a mutant
  is kept when a hash of its source falls in the CPU's sample, so the sample is
  stable as the corpus grows rather than reshuffled by it. asl arbitrates; the
  outcome (`rejected`, or bytes) is recorded. `#[ignore]`d, like every check
  that needs a reference tool.
- **Replay.** A `rejected` mutant verdict requires asm198x to refuse the source
  too. A bytes verdict is replayed as every other one is. Runs in the existing
  CI Replay job, which has no reference tool installed, so every recorded
  refusal is enforced on every pull request.
- **Known gaps.** A fixture lists each mutant we know we get wrong, with its
  issue. A listed case that starts matching fails, asking for its line to be
  deleted, so the list cannot go stale (the discipline `Divergence` uses).

## Tasks

1. `Suite::Mutant` in `verdict-corpus`; xtask's suite matches and ledger.
   Verify: workspace builds, xtask and verdict-corpus tests pass.
2. Replay rule for `rejected` mutant verdicts, and the known-gaps fixture.
   Verify: unit tests on constructed corpora in `support/verdicts.rs` (refused
   and refused, refused and accepted, listed gap still open, listed gap
   closed); a mutation of each rule fails them.
3. Generator test, seeded from the asl corpus. Verify: two runs record the
   identical corpus; the recorded counts match a direct asl run of a sample.
4. Record the twelve asl CPUs; triage every disagreement by cause into issues;
   list them in the fixture. Verify: replay passes with the fixture, and fails
   with any line of it removed.
5. Docs: the ledger and the testing chapter say what the suite covers and what
   it does not. Verify: `cargo xtask docs --check`.

## Not in this plan

Fixing the causes found: separate work, one issue each.
