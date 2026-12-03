# Reject unreachable 1802 and 8048 branch targets

1. Replay the 1802 and 8048 cases in mutant-gaps.tsv against native ASL and
   the current CLI. Probe the address of the operand byte at a page boundary
   and use a forward label to exercise the second pass.
2. Validate the resolved operands in engine.rs through the existing dialect
   interface. Keep the page and address rules in dialects/cdp1802.rs and
   dialects/i8048.rs and preserve instruction form and timing information.
3. Remove the 1802 and 8048 waivers for #1150, add the boundary regressions,
   record the change, and check the verdict replay, generated docs and CI.
