# Release candidates must qualify before hosting

**Status:** Active. Accepted 2026-10-15 for #668; the checked generation wrapper
was explicitly approved in the task conversation.

Keep cargo-dist, at the version Cargo.toml pins, and its existing reusable
package job. Qualification runs at the global-artifact stage after
archives/installers exist, on every native host target. Required checks must succeed before GitHub hosting/publication.
Failed, missing, skipped or cancelled qualification cannot count as success.

The pinned generator allows skipped custom global jobs to reach hosting and
runs custom global jobs alongside its own global build. The checked wrapper
`scripts/generate-release-workflow.cjs` preserves the complete generated workflow
and requires qualification to wait for global artifacts and hosting to require
qualification success. The approved producer-lock extension wraps local packaging
with `scripts/build-locked-package.cjs`, installs the same Node version used by
qualification, and uploads the resulting per-target receipt. The host job copies
its own `dist-manifest.json` into the release rather than relisting the artifact
it uploaded moments earlier, which missed it in v0.0.79, and then fails unless
the published release holds that manifest and every artifact it names. All transformations
match exact generator anchors and reject upstream template drift. Regenerate and check
through that wrapper, not direct `dist generate`.

`allow-dirty = ["ci"]` delegates the built-in CI-file comparison to the wrapper.
It does not waive regeneration verification: every candidate package job checks
the full freshly generated/transformed workflow in a disposable copy, and tests
exercise publication under unsuccessful and absent qualification results. The
wrapper fails if the upstream template no longer matches its exact edits. Only
the disposable generation copy removes `allow-dirty` so the generator will run.

This is a narrow override of the former direct-`dist generate` maintenance
instruction in `Cargo.toml`, needed because the upstream guard accepts skipped
required checks. It does not replace the release system or loosen branch/merge
rules. Revisit when cargo-dist supports a strict required-job guard directly;
remove the transformation only after the same failure-state tests pass.

Candidate reports identify checkout commit, native host, plan version and archive/
executable hashes. A successful candidate is distinct from a downloaded public
release. Public qualification must be rerun against published artifacts, and old
failures remain tied to their audited versions. The historical observational
audit is retained unchanged; it is not the promotion gate.

## Producer source-lock receipts

The first Asm198x implementation of umbrella qualification #137 was approved on
2026-10-16. Both native PR packages and release producer jobs compare Cargo.lock
with the checked-out commit before and after the actual cargo-dist build. A
failed command or a changed, empty or missing lock cannot produce a receipt.
The lock is checked out as LF bytes on every host so the comparison with the Git
blob remains meaningful on Windows.

Each unsigned `asm198x-<target>-source-lock.json` names the source commit, committed/
before/after lock digests, target, version, producer run/attempt/job and archive/
executable digests. It travels with the producer artifacts and is included in the
release asset upload. Required pre-host candidate qualification rechecks those
identities against the checkout and actual archive, including the run. The
producer attempt may be this one or an earlier one of the same run (§ Retries
keep finished builds). Missing or stale receipts cannot fall back to
artifact-only qualification.

Published reconciliation validates an available receipt against the public tag's
resolved commit, source lock and downloaded archive. Historical releases without
receipts retain explicit `artifact-only` scope. A bad available receipt is a
failure, not a reason to discard it and retry without provenance. Passing receipts
are recorded as `verified-producer-lock`; they do not establish a per-binary
compiled dependency/features graph or a cryptographic signer identity.

Published-source acquisition uses the workflow's existing read-only token only
for the fixed GitHub API lookup, without authenticated redirects or credentials
on public archive/raw hosts. Acquisition records are written before fetching,
including unsuccessful outcomes and bounded status/rate-limit/request-ID
diagnostics, so failure can be retained before qualification starts. A successful
acquisition is not qualification; source, receipt and archive checks remain
mandatory. Response bodies and credentials are not acquisition evidence.

## Retries keep finished builds

Since 2026-12-16, an archive built in an earlier attempt of the same run can be
qualified in a later one. Before that the attempts had to match, so any retry
had to rebuild all five archives. v0.0.96 took three full attempts because
GitHub twice had no Apple Silicon runner for one job, and each attempt needed
two of those runners. Steve chose this; Emu198x has retried only the failed jobs
since 2026-11-02.

Every attempt of a run builds the same commit, and the receipt still has to
match the checkout's commit and lock and the archive's and executable's
digests. A receipt from another run, or with an attempt later than the current
one, still fails. Every archive is still qualified before hosting.

`.github/workflows/capacity-retry.yml` re-runs the failed jobs of a release
that GitHub found no runner for. By hand, that is `gh run rerun <id> --failed`.

## Pull requests qualify the Linux archives

Since 2026-11-03, pull requests and pushes to `main` build and qualify the two
Linux archives only. A release, and a manual run of the candidate workflow,
still qualifies every target, and hosting still waits for every one of them, so no
archive is published unqualified. The macOS and Windows checks moved because
GitHub's runners for them were slow and scarce: on asm198x#1037 the Intel Mac
job ran past its 30-minute limit after qualifying, and Windows took 20 minutes.
Steve chose this, matching Emu198x, which already left macOS out of its pull
request checks.

What this costs: a change that breaks only the macOS or Windows build, or an
archive's behaviour there, is found when a release is cut rather than when the
change is merged. The release then stops before hosting, and the fix goes in
as a normal pull request. The shared CI's macOS and Windows `cargo check` and
the Lua job's macOS and Windows legs left pull requests at the same time.

## macOS signing and the end of Intel Mac packages

Since 2026-12-24 a release signs its macOS binary with a Developer ID and has
Apple notarise it before any package is qualified or hosted.
`scripts/macos-signing.sh` does this, and the wrapper calls it. dist's own
template would give the signing secrets to every build job on every system, so
the wrapper takes them out and passes them to the macOS steps alone. A missing
secret, a wrong signature or a refusal from Apple stops the release.

Running the candidate workflow by hand with `sign-macos` signs and notarises
the same way without publishing. Use it after changing the certificate, the
key or the script.

The 198x family supports the latest three versions of macOS, and macOS 27 is
the first that does not run on Intel. 0.0.106 is the last version with an
Intel Mac package. The wrapper adds a notice saying so to the Homebrew
formula, because Homebrew otherwise stops there with a stack trace.
