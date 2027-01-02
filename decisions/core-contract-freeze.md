# Decision: the core contract ships public-draft and freezes at first surface contact

**Status:** Active. Binding for how the `asm198x` core contract
(`AssemblyResult`, `Diagnostic`, and kin in `crates/asm198x/src/contract.rs`)
governs its stability promise. Implements R7 of the core-contract plan
(`docs/plans/2026-07-03-003-feat-core-contract-plan.md`).

**Date:** 2026-07-06.

## The decision

The contract's public types are **public draft from day one, frozen only at real
surface contact.** They ship now — `#[non_exhaustive]`, versioned, additive,
skip-unknown — so consumers can build against them, but the semver-stability
*promise* stays **draft** until a real surface has exercised them. Real surface
contact falsifies API designs; the irreversible promise waits for it.

This borrows the **debug198x design pattern** — a versioned, serde-based,
additive/skip-unknown contract that ships as public draft and freezes at first
consumption. (debug198x's own freeze is likewise still pending its first
consumer.)

## The additive mechanism (landed, U1/U2/U5)

The shape is safe to extend without a break, so "draft" costs consumers nothing:

- **`#[non_exhaustive]`** on `AssemblyResult`, `Diagnostic`, `Severity`, `Code`,
  `Fix`, `DiagnosticEnvelope`, and the `span` types — new fields/variants are
  additive, and external code constructs through the provided constructors.
- **`#[serde(default)]`** on every optional field + serde's default
  skip-unknown — a newer producer's payload still loads on an older consumer,
  and an older producer's payload still loads on a newer consumer.
- **`CONTRACT_VERSION`** (currently `1`) stamped on every `AssemblyResult` and
  defaulted when absent. Bumped **only** for a breaking shape change — additive
  fields never bump it. A consumer branches on `AssemblyResult::version` for a
  major shape change; there is only version 1 today.

So the freeze is a *promise*, not a mechanism change: the types already behave
additively. Freezing means committing to not making a **breaking** change without
a version bump + migration.

## The freeze trigger — MCP, the first surface

The v1 core (**R1** structured result, **R2** diagnostics, **R3** JSON) freezes
when the **first surface, MCP**, has consumed it — not at sibling-crate
consumption. Crates in the family (debug198x, Forge198x) **may build against the
draft** before then; the promise is about *external, cross-surface* stability,
which only a real surface exercises.

The freeze at the trigger is gated on a **bounded review** — a deliberate pass
over the shape against the consuming surface, recorded here, not an automatic
flip the moment MCP imports a type. The review asks: did surface contact reveal a
field that is wrong, missing, or misnamed? Fix it while still draft; only then
freeze.

## Split freeze — the highest-risk APIs hold draft past the trigger

Two carve-outs stay draft **past** MCP, because MCP alone is too thin a check for
them (a secondary trigger, per R7):

- **R4 (public `Dialect` trait) + R5 (spec-query)** ship *with* MCP — the freeze
  trigger — but hold their promise draft until a **second surface** (LSP or WASM)
  has also consumed them. These are the most integrator-facing, highest-risk
  APIs; freezing them against a single surface with only a paper cross-surface
  check is the exact failure draft-then-freeze exists to prevent.
- **The symbol/section slice of `AssemblyResult`** (the `symbols` exposure,
  co-designed with debug198x's KTD4 model) stays draft **past MCP** until a resumed
  debug198x has actually **read an `AssemblyResult`**. The slice was designed with a
  paused sibling; freezing it before that sibling exercises it would freeze
  against an unexercised model. (Mirrors the R4/R5 split-freeze reasoning.)

## Dated notes (additive changes while draft)

- **2026-10-28 — a failure may carry every error.** `AsmError.further`
  (`Option<Box<Vec<AsmError>>>`, boxed so the error stays under clippy's
  `result_large_err` limit) holds the errors found after the first in the
  same assembly, in order, for a
  dialect that carries on past an error as its reference assembler does; the
  owner chose this for ca65, which reports every error. Each further error
  carries none of its own (`AsmError::gather` flattens). `Display` still shows
  the first alone; `AsmError::all` gives every one. The CLI renders each, and
  its JSON failure output, already an array "so the JSON shape is stable if
  multi-error accumulation lands later", now lists one diagnostic per error.
  A dialect that stops at the first error leaves the field `None`, so its
  output is unchanged. No version bump: additive, and the contract is still
  draft. `AsmError` is not `#[non_exhaustive]`; nothing outside this
  workspace builds one with a struct literal, so the new field breaks no
  consumer. The engine carries on past an error in its second pass for a
  dialect whose `Dialect::reports_every_error` says so (default no; only
  the ca65 walk does), and `DiagSeverity` gains `Fatal`, ca65's `.fatal`,
  which stops at once (`docs/plans/2026-10-27-ca65-walk/plan.md`).
- **2026-09-06 — native ca65 section records (#521).** `AssemblyResult.section_debug`
  composes the existing Debug198x `Section` and `DebugData`, plus an optional
  output-file byte offset. Each nested debug record's offsets are relative to
  that section. Flat producers omit the new field; older payloads default it
  to empty. No Debug198x format change, contract version bump, or freeze:
  this is the native listing consumer exercising the still-draft section slice.
  CPU bases and file offsets remain independent per `layouts-are-data.md`.
- **2027-01-02 — vasm listings read the same section records (#521).** An Amiga
  executable and an Atari ST program now fill in the output-file offset of each
  section. Their sections still have no CPU base, because the loader chooses it.
  No new field, format change or contract version bump.

- **2026-07-07 — multi-file source model (language-surface U1).** Two additive
  fields, both `#[serde(default)]` and skipped when empty/absent so existing
  payloads stay byte-identical: `AssemblyResult.files` (the FileId→path table,
  index = `FileId`, entry 0 = the root input) and `Span.path` (a resolved-path
  string on serialized spans, so a JSON consumer of the bare diagnostic-array
  *failure* output can resolve a file without the success-only table). No
  version bump — additive per the mechanism above. Plan:
  `docs/plans/2026-07-04-001-feat-language-surface-plan.md` (KTD2).
- **2026-07-07 — file dimension on warnings and line records (language-surface
  U2).** `Warning.file` and `LineRec.file` gain an additive `FileId` field,
  `#[serde(default, skip_serializing_if)]`-guarded so it serializes only for a
  non-root file — pre-multi-file payloads stay byte-identical. `AssemblyResult.files`
  is now populated by the first include-capable dialect (sjasmplus), and failure
  diagnostics resolve `Span.path` from the failure-path source map
  (`MultiFileError`). No version bump. `LineRec` and `Warning` join the
  `#[non_exhaustive]` roster (they compose `AssemblyResult` and grew the
  field), closing a gap in the additive mechanism above.
- **2026-07-07 — human-mode rendering superseded (language-surface U1).** The
  CLI's default human error format is now rustc-style `file:line:col: error:
  message` (rendered from the span, with `included from <file>:<line>` notes),
  replacing the `{input}: line N:` prefix. This supersedes the core-contract
  plan's U4-era acceptance line that human output stays byte-identical — that
  promise held for the JSON-mode work it gated; the multi-file model
  deliberately changed the human rendering (plan
  `docs/plans/2026-07-04-001-feat-language-surface-plan.md`, U1). JSON-mode
  shapes are unchanged apart from the additive fields above.
- **2026-07-07 — known accepted gap for the bounded review: include-chain
  provenance is CLI-only.** A JSON consumer resolves *which* file via
  `Span.path`/`files`, but the hop-by-hop include chain the human renderer
  shows is not in the wire contract (deliberate v1 deferral, plan KTD3 — the
  chain must never squat on `expansion_frames`). Revisit at the MCP bounded
  review: if a surface consumer needs the chain, add it as an additive sibling
  field rather than letting the gap freeze in by default.

## Drift triggers

Re-consult this record if a change would:

- **Freeze the contract at sibling-crate consumption** (debug198x building against
  it) rather than at the MCP surface. Family crates use the draft; the promise is
  cross-surface.
- **Make a breaking change to a contract type without bumping `CONTRACT_VERSION`
  and providing a migration.** Additive-only is the whole posture; a breaking
  change is a versioned event, not a silent one.
- **Freeze R4 (`Dialect`) or R5 (spec-query) at MCP** rather than holding them for
  a second surface — or **freeze the symbol/section slice** before a resumed
  debug198x has read an `AssemblyResult`.
- **Flip the freeze the instant a surface imports a type**, skipping the bounded
  review that is the point of shipping draft first.

See the core-contract plan (`docs/plans/2026-07-03-003-feat-core-contract-plan.md`
R7, KTD4, KTD7) and the sequencing decision
([`roadmap-sequencing.md`](roadmap-sequencing.md) § freeze-at-first-consumer).
