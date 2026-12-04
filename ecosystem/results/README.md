# Retained ecosystem evidence

`current.json` is the reviewed native capture used by the generated compatibility
table and ordinary-CI replay of every native-qualified target. It records the exact manifest, source pins,
producer source/lock/executable identities, native tool/version processes,
commands, first failures and final artifact identities. Small reference bytes
and their original licence notices are retained for reproducible replay.
Upstream source trees remain an index and are fetched at their full pins.

The current capture was built from revision
`ae4981b55ced2f6d21a4d1b049c8dc9f972ba87e`, retained on
`evidence/ecosystem-native-tools-2026-12-03`. The
[native workflow](https://github.com/asm198x/asm198x/actions/runs/47204174589)
retains the report, process logs, generated tables and Linux SjASMPlus shift
replay. All ten targets produced identical artifacts. The 6502DTV and 65CE02
outputs also match the upstream expected bytes at the pinned source commit.

The [October main capture](https://github.com/asm198x/asm198x/actions/runs/38945646806)
retains its 84-file artifact and Linux replay of all 646 native shift cases.
Its ZIP, API identity, inventory, reports and independent verifier remain in
`docs/plans/2026-10-16-next-project-boundaries/github-checkpoint/`.
The earlier main/development captures remain in
`docs/plans/2026-10-16-ecosystem-execution/github-checkpoint/`; the development
producer is retained on `evidence/ecosystem-producer-2026-10-16`.
Public package qualification is versioned separately in release checkpoints.

Issue links can be attached during triage; native process results and binary
identities are retained unchanged. Regeneration checks the complete report,
source pins, manifest/plan digests and positive native-control/artifact evidence.
Replay also records its own Asm producer and the original native capture date.
It does not turn an old native control into a fresh one.
