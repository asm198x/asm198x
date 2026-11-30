# Move `asm198x-ir` to its own repository

[#939](https://github.com/asm198x/asm198x/issues/939), under the umbrella's
`decisions/assembly-source-layer-moves-to-lang198x.md`: the IR is Asm198x's,
in its own repository, with its own version and changelog. Lang198x front ends
depend on it through published versions.

`asm198x-ir` is already on crates.io, published in lockstep with `asm198x`
(0.0.77, then 0.0.78). It restarts at 0.1.0 in the new repository, as
`formats-graduate-to-their-own-projects.md` requires. 0.1.0 is above every
lockstep version, so the registry sees an ordinary increase. No new crate
name is claimed.

The IR contract does not change in this move. The test of the split, from
#939: most front-end fixes should ship with no IR change.

## Steps

1. **Create `asm198x/ir`** (done 2026-11-30). Public, rebase merge only,
   matching `isa198x/isa198x`. #939 also asks for
   `can_approve_pull_request_reviews`. The `asm198x` organisation forbids
   Actions from creating or approving pull requests, so the repository
   setting is refused. That is not needed: the shared release-plz workflow
   opens its pull requests with the org's `RELEASE_PLZ_TOKEN`, as it does for
   `asm198x/asm198x` under the same restriction.

2. **Move the crate with its history**, after anything open that touches
   `crates/asm198x-ir` has merged here (#1097 does).
   - `git subtree split -P crates/asm198x-ir` from `origin/main`, then lay the
     split history under `crates/asm198x-ir/` in the new repository, as
     `isa198x` keeps its crates under `crates/`.
   - Add the skeleton around it, following `isa198x/isa198x` file for file:
     workspace `Cargo.toml` (lints, profiles, `version = "0.1.0"`),
     `rust-toolchain.toml` on the latest stable (1.100.1), `release-plz.toml`
     (publish, tag, changelog), the thin callers of the shared workflows
     (`ci`, `codeql`, `pr-title`, `release-plz`, `release-pr`,
     `rust-toolchain`), `dependabot.yml`, `LICENSE` (GPL-2.0-or-later, as the
     crate is now), `README.md`, `AGENTS.md` with a `CLAUDE.md` symlink, and
     a `CHANGELOG.md` whose 0.1.0 entry says why the version restarted.
   - The workspace dependencies the crate inherits (`serde`, `serde_json`)
     become explicit, at the versions `asm198x` resolves today.
   - Verify: `cargo test`, Clippy with `-D warnings`, fmt, `cargo doc`, and
     `cargo package --list` matching the files the registry's 0.0.78 holds,
     plus the new ones.
   - Push `main`, then add the `Protect main` ruleset with the checks the
     shared workflows actually report, as on `isa198x`. Confirm CI is green.

3. **Trusted Publishing** (needs Steve: crates.io owner). Add a trusted
   publisher for `asm198x-ir`: repository `asm198x/ir`, workflow
   `release-plz.yml`. Until this exists, the first release run fails at
   publish. Then merge release-plz's 0.1.0 pull request and confirm 0.1.0 on
   crates.io.

4. **Lang198x front ends** (`lang198x/z80-asm`, `lang198x/ca65`). Both cap
   the IR at `>=0.0.72, <0.1`. Raise each to `0.1`, test the `ir` feature
   against the published crate, and release both. An Asm198x-only switch
   would put two incompatible IR types in one build.

5. **Switch Asm198x** in one pull request: depend on `asm198x-ir = "0.1"` and
   the two new parser releases; remove the workspace member, the
   `[patch.crates-io]` entry and the `asm198x-ir` package in
   `release-plz.toml`; delete `crates/asm198x-ir`. Verify that
   `cargo tree -i asm198x-ir` shows exactly one registry copy with both parser
   features, then replay the PasmoNext corpus verdicts and run the ca65
   suites.

6. **Record it.** Add the repository to the container's `AGENTS.md` table,
   the umbrella's `docs/repo-map.yaml`, and the book wherever it names the IR
   crate's home. Close #939.

## Failure modes to keep

- Two IR copies in one build: the reason for the patch today, and for step
  4 before step 5.
- An IR release that the registry cannot accept: 0.1.0 must not have been
  published before, and the first publish needs the trusted publisher.
- A release-plz run that tags and starts a binary release in `asm198x`: the
  old untagged entry goes in step 5, not before.
