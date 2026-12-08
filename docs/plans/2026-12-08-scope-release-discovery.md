# Limit release discovery to the assembler

1. Reproduce the spurious version bump on the same main commit as release PR
   #1233 with `release-plz update`.
2. Exclude the repository-only packages in `release-plz.toml`. Verify the
   corpus-only history leaves the workspace version unchanged. Verify a
   releasing assembler commit still advances the lockstep version.
3. Land the checked configuration PR and confirm its Release-plz run creates
   no corpus-only release. Close #1233 as superseded.
