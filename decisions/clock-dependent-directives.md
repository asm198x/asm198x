# Decision: the library reads no clock, and the command only for SjASMPlus

**Status:** Active. Binding for Asm198x.

**Date:** 2026-08-29. Updated 2026-12-04 for lwasm date directives, and
2026-12-25 for SjASMPlus's `__DATE__` and `__TIME__`.

Ordinary assembly is a function of the source and the files and options
supplied by its caller. The assembler library never reads the host clock or
environment for a date. The command reads the clock in one case, described
under SjASMPlus below.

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

## SjASMPlus's `__DATE__` and `__TIME__`

SjASMPlus 1.24.0 defines both before it reads any source, from the local
clock: `"2000-02-29"` and `"01:02:03"`. It has no way to set them, and
`-D__DATE__=…` is an error.

The command takes them from the first of:

1. `--timestamp <seconds>`, in UTC;
2. `SOURCE_DATE_EPOCH`, in UTC;
3. the computer's local date and time.

The third is an exception to the rule above. These names have a value in every
program SjASMPlus assembles, so refusing them would refuse source it accepts.
A program that uses neither is not affected. One that uses either gives
different bytes on each run until a time is supplied.

The library still reads no clock. A caller passes an `SjasmplusTimestamp`, and
without one both names are undefined. lwasm's directives still need a supplied
time.

The command reads the clock through `chrono`, with only its `clock` feature,
because Rust's standard library gives UTC alone. UTC as the default was
rejected: near midnight it gives a date other than SjASMPlus's.
