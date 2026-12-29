# Asm198x

> Read [`PRINCIPLES.md`](PRINCIPLES.md) first. [`MANIFESTO.md`](MANIFESTO.md) is why the project exists.

Asm198x is the 198x family’s assembler/disassembler workspace: modern, single-binary, cross-platform tooling for the project’s target CPUs. It is a sibling of Code198x and Emu198x, not a child of either.

For family-wide context and cross-project rules, read the 198x family's shared project context (private; not part of this repository). For the sibling/project boundary, read the 198x family's decision *The 198x projects are siblings, not parent and child* (private). For the Asm198x/ISA architecture, read the 198x family's decision *Asm198x is a third sibling, built on a shared declarative ISA-spec layer* (private).

## Current role

Asm198x owns:

- assembler and disassembler front-ends for retro CPU dialects;
- the assembler's use of the neutral Isa198x instruction specifications;
- emission of debug sidecars using the independent [Debug198x format](https://github.com/debug198x/debug198x), also consumed by Emu198x;
- the command-line contract for diagnostics, JSON output, formatting, listings, symbols, and debug sidecars.

Hardware facts come from the project's private reference library, which is never cited by path; cite the published source by name (title, publisher or author, year, page or section). The ISA spec is the executable distillation of instruction encoding facts and should cite those sources, not emulator code.

## Crate layout

| Crate | Role |
|---|---|
| [`isa198x`](https://github.com/isa198x/isa198x) | Neutral dependency supplying the executable instruction-set specs and spec-driven disassemblers used by Asm198x and Emu198x. |
| [`asm198x-ir`](https://github.com/asm198x/ir) | The front-end/back-end boundary: the semantic AST, the statement stream dialects produce, spans, source loading and diagnostics. Its own repository and version; `asm198x` and the Lang198x front ends that use it require the same release from crates.io. |
| [`crates/asm198x`](crates/asm198x) | Assembler library, dialect front-ends, shared engine, formatter, diagnostics contract, and `asm198x` CLI. |
| [`crates/asm198x-web`](crates/asm198x-web) | `wasm-bindgen` shell over the library for the browser playground (#493). Excluded from the workspace; CI's `web` job builds and tests it. |

Isa198x keeps CPU families as modules until an isolated consumer or measured
build cost makes per-CPU crates worthwhile.

## Supported CPU and dialect surface

The current implementation covers 8-bit and 16-bit CPU families used across the 198x target machines. The exact source-compatible dialects and aliases live in `crates/asm198x` and the CLI help/tests; keep this file as a routing guide, not a coverage ledger.

Implemented ISA families include:

- MOS 6502 family: 6502 and its ca65 relatives (6502X, 6502DTV, 65SC02,
  65C02, W65C02, 65CE02, 4510, 45GS02), 65816, HuC6280, M740, and the SWEET16
  pseudo-CPU;
- Zilog / Intel lineage: Z80, Z80N, SM83, 8080, Z8000;
- Motorola family: 6800, 6809, 68000;
- microcontroller / early-console CPUs: CDP1802, MCS-48/8048 family, SC/MP, Fairchild F8, Signetics 2650, TMS7000;
- 16-bit systems: PDP-11, TMS9900, CP1610.

When adding or changing a CPU, prefer the existing encoding models before introducing new machinery:

- fixed-slot form tables;
- target extensions over a base ISA;
- computed operands via the existing operand seam;
- field-packed bespoke tables for word-oriented or CISC-like encodings.

The engine ↔ dialect ↔ spec seam is documented in `crates/asm198x/src/lib.rs`. The encoding-model taxonomy and CPU roadmap live in [`decisions/packaging-and-cpu-roadmap.md`](decisions/packaging-and-cpu-roadmap.md) and the 198x family's decision *Asm198x full-CPU-coverage roadmap + the `isa198x` extraction trigger* (private).

## Layers above the encoder

The assembler has three shared layers above per-CPU encoding. Check [`decisions/roadmap-sequencing.md`](decisions/roadmap-sequencing.md) before changing their responsibilities.

- **Semantic AST** (`asm198x-ir`'s `src/ast.rs`, in [`asm198x/ir`](https://github.com/asm198x/ir)) — source-preserving tree between parsing and byte-lowering.
- **Formatter** (`--fmt`) — canonical layout via AST emit, with byte-identical/idempotent round trips expected.
- **Core contract** (`crates/asm198x/src/contract.rs`, and `asm198x-ir`'s `span.rs` and `diagnostic.rs`) — machine-readable results plus rustc-style diagnostics and JSON output.

Keep new dialects on these shared layers unless a documented native payload path is required for a multi-pass/CISC assembler path.

## Correctness model

Correctness is differential and reference-driven. Tests should either compare against the relevant real assembler/disassembler or prove internal round-trip invariants.

Primary layers:

- curriculum fixtures: byte-identical output against reference tools and assemble → disassemble → reassemble round trips;
- conformance tests: opcode/form sweeps, opcode-space sweeps for non-form specs, targeted position-dependent round trips, and seeded differential fuzzing;
- formatter tests: source formatting must remain idempotent and byte-identical after reassembly;
- contract/debug fixtures: JSON, symbol, listing, and Debug198x outputs must remain stable under their governed contracts.

Reference-tool tests are ignored by default when the external tools are absent. See [`decisions/spec-conformance-and-fuzzing.md`](decisions/spec-conformance-and-fuzzing.md).

## Build-time discipline

Keep assemblers featherweight: no GUI, audio, emulator, or graphics dependencies. The workspace should remain fast to build and test through scoped `default-members`, a lean dependency graph, and appropriate dev-profile settings. If build time regresses, investigate dependencies and profiles before changing repo boundaries.

## Where things live

- [`crates/`](crates/) — Rust workspace.
- [`decisions/`](decisions/) — Asm198x-only decisions.
- [`docs/`](docs/) — plans and implementation notes.
- [`examples/`](examples/) — sample source.
- [`../docs/`](../docs/) — org-level public docs: the ISA spec format, the CLI and dialect references.
- The 198x family's cross-project decisions (private; not part of this repository).
- The project's private reference library — the hardware source-of-truth layer. It is never cited by path; cite the published source by name (title, publisher or author, year, page or section).

## Working rules for agents

- Land work through a checked pull request and rebase-merge it. Every commit
  subject and the PR title must be conventional commits; do not merge main
  into the task branch. The approved 2026-10-07 update in
  the 198x family's decision *How a published crate lands work and describes a release* (private)
  supersedes the older local squash instructions in
  [`decisions/branch-and-merge-workflow.md`](decisions/branch-and-merge-workflow.md).
  `main` requires pull requests and status checks; this convention also requires
  the complete current checks and native candidate qualification before merging.
  Pull requests run on Linux only; macOS and Windows are built and qualified
  when a release is cut
  ([`release-candidate-qualification.md`](decisions/release-candidate-qualification.md)).
- Read the relevant decision record before changing crate boundaries, ISA modelling, syntax compatibility, diagnostics, or external formats.
- Do not copy facts from emulator implementations into `isa198x`; use primary references and cite upward.
- Prefer existing dialect/encoding patterns over adding special cases.
- Before building something for one assembler, look at how the family's other
  assemblers do the same thing, and build it once where they share it, not
  once per dialect. Lang198x's
  [reading settings](https://github.com/lang198x/lang198x/blob/main/decisions/reading-settings.md)
  record is an example.
- Keep this front door current-state focused. Detailed CPU bring-up notes, dated milestones, and implementation history belong in decisions, plans, or commit history, not here.
