# Restore the ecosystem audit's native tool controls

Asm198x #718 tracks two pinned cc65 opcode fixtures. The weekly audit also
stops six related targets at their version probes. Run 46280729510 retained
eight infrastructure failures, including both opcode fixtures. The global
arbiter already verifies newer pinned executables.

1. In `ecosystem/corpus.json`, use the observed ACME, ca65, ld65 and SjASMPlus
   identities from the pinned arbiter. Keep every source commit and build plan.
2. Use the published ca65 frontend that matches the native 65CE02 bit-branch
   displacements. Update both Cargo lockfiles and assemble the two pinned
   opcode fixtures locally against their native reference artifacts.
3. Run the complete ecosystem workflow with the updated manifest. Inspect
   every target in the retained report and verify the 6502DTV and 65CE02
   native artifacts against the upstream expected bytes.
4. Retain the new capture in `ecosystem/results/current.json`, update its
   provenance in `ecosystem/results/README.md`, and regenerate the ecosystem
   and book tables. Verify the ledger, replay and CI before closing #718.
