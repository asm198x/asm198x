# Decision: assembly has no implicit wall-clock input

**Status:** Active. Binding for Asm198x.

**Date:** 2026-08-29. Updated 2026-12-04 for lwasm date directives.

Ordinary assembly is a function of the source and the files and options
supplied by its caller. The assembler library never reads the host clock or
environment for date directives.

## lwasm date directives

`dtb` writes six bytes for year minus 1900, month, day, hour, minute and second.
`dts` writes the 24 ASCII characters of lwasm's English date string, without a
newline or terminator. Both use UTC and accept signed Unix seconds from the
start of 1900 through the end of 2155. Dates outside that range would wrap the
binary year field, so the checked timestamp constructor rejects them.

Library callers pass an explicit `LwasmTimestamp`. CLI callers pass
`--timestamp <seconds>` or set `SOURCE_DATE_EPOCH` as a fallback. A live
directive without a timestamp fails at its source line.

Native lwasm uses the current local date and time. A supplied UTC instant
preserves the native record layout and gives builds, release artefacts and
verdict replays a stable result even when run at different times and in
different time zones.
