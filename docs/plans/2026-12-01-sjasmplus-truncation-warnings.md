# Report the value retained by SjASMPlus data directives

1. Probe the installed native assemblers with an oversized data value and check the SjASMPlus corpus against the current warning. Keep the observations here.
2. Pin Asm198x's warning text for SjASMPlus data in the dialect tests. Verify the assertion fails before changing the emitter.
3. Use the dialect's wording in the engine's byte, word and wide data warning paths. Run the dialect, corpus and workspace checks.

## Native probes

The probes use an 8-bit directive given $1234 and a 16-bit directive given
$123456. Each row records the corresponding native data directives.

| Reference | Byte result | Word result |
| --- | --- | --- |
| SjASMPlus 1.24.0 | Warns with original and retained hex | Same warning with 16 bits |
| RGBASM 1.0.4 | Warns that the expression must be 8-bit and mentions `LOW()` | Warns that the expression must be 16-bit |
| PasmoNext 0.1.3 | Emits $34 silently | Reports `Number out of range` |
| lwTOOLS 4.25 | Emits $34 silently | Emits $3456 silently |
| ca65 2.19 | Reports a range error with the decimal bounds | Reports the corresponding range error |
| ACME 0.97 | Reports that the number does not fit in 8 bits | Reports the corresponding 16-bit error |
| ASL 1.42 Beta | Reports `range overflow` | Reports `range overflow` |
| vasm M68k 2.0f | Reports `data out of range` | Reports `data out of range` |

The pinned SjASMPlus test also covers a zero retained value, a signed 32-bit
packed value, a 24-bit directive, and an immediate operand that uses the same
native warning. The native corpus continues to compare warning kinds, following
the decision in [Verifying non-byte behaviour](../../decisions/verifying-non-byte-behaviour.md).
