#[path = "support/scratch.rs"]
mod scratch;

use std::{fs, process::Command};

use asm198x::{LwasmTimestamp, assemble_lwasm_with_timestamp, format_lwasm};

const LEAP_DAY: i64 = 951_786_123;
const DATE_SOURCE: &str =
    "        org $8000\nstart   DtB 42\n        DtS junk\nfinish  fdb finish-start\n";
const LEAP_RECORDS: &[u8] = b"\x64\x02\x1d\x01\x02\x03Tue Feb 29 01:02:03 2000\x00\x1e";

#[test]
fn formats_lwasms_binary_and_text_records_for_fixed_utc_dates() {
    // Captured from lwtools 4.25 in UTC with a fixed clock.
    for (seconds, expected) in [
        (
            -2_208_988_800,
            &b"\x00\x01\x01\x00\x00\x00Mon Jan  1 00:00:00 1900\x00\x1e"[..],
        ),
        (LEAP_DAY, LEAP_RECORDS),
        (
            5_869_583_999,
            &b"\xff\x0c\x1f\x17\x3b\x3bWed Dec 31 23:59:59 2155\x00\x1e"[..],
        ),
    ] {
        let timestamp = LwasmTimestamp::from_unix_seconds(seconds).expect("valid timestamp");
        let result =
            assemble_lwasm_with_timestamp(DATE_SOURCE, Some(timestamp)).expect("date records");
        assert_eq!(result.bytes, expected);
    }
    for seconds in [i64::MIN, -2_208_988_801, 5_869_584_000, i64::MAX] {
        assert_eq!(LwasmTimestamp::from_unix_seconds(seconds), None);
    }
    let formatted = format_lwasm(DATE_SOURCE).expect("format without a timestamp");
    let timestamp = LwasmTimestamp::from_unix_seconds(LEAP_DAY);
    assert_eq!(
        assemble_lwasm_with_timestamp(&formatted, timestamp)
            .expect("formatted date records")
            .bytes,
        LEAP_RECORDS
    );
}

#[test]
fn cli_uses_the_same_utc_timestamp_in_includes_and_json_assembly() {
    let temp = scratch::dir("lwasm-cli-timestamp");
    fs::write(temp.join("program.asm"), " include \"date.inc\"\n").expect("root");
    fs::write(temp.join("date.inc"), DATE_SOURCE).expect("date include");
    let command = || {
        let mut child = Command::new(env!("CARGO_BIN_EXE_asm198x"));
        child
            .current_dir(&temp)
            .args(["--dialect", "lwasm", "program.asm", "-o", "program.bin"])
            .env_remove("SOURCE_DATE_EPOCH");
        child
    };
    let missing = command().output().expect("assemble without a timestamp");
    assert!(!missing.status.success());
    let error = String::from_utf8_lossy(&missing.stderr);
    assert!(
        error.contains("date.inc") && error.contains("`dtb` requires a build timestamp"),
        "{error}"
    );
    assert!(!temp.join("program.bin").exists());

    let env_fallback = command()
        .env("SOURCE_DATE_EPOCH", LEAP_DAY.to_string())
        .env("TZ", "EST5")
        .output()
        .expect("assemble with the environment fallback");
    assert!(env_fallback.status.success(), "{env_fallback:?}");
    assert_eq!(
        fs::read(temp.join("program.bin")).expect("output"),
        LEAP_RECORDS
    );

    for args in [
        &["--timestamp", "951786123"][..],
        &["--timestamp=951786123"][..],
    ] {
        let explicit = command()
            .args(args)
            .args(["--message-format=json"])
            .env("SOURCE_DATE_EPOCH", "ignored")
            .env("TZ", "UTC0")
            .output()
            .expect("assemble with an explicit timestamp");
        assert!(explicit.status.success(), "{explicit:?}");
        assert_eq!(
            fs::read(temp.join("program.bin")).expect("output"),
            LEAP_RECORDS
        );
    }

    for timestamp in ["junk", "5869584000"] {
        let invalid = command()
            .args(["--timestamp", timestamp])
            .env("SOURCE_DATE_EPOCH", LEAP_DAY.to_string())
            .output()
            .expect("reject the explicit timestamp");
        assert!(!invalid.status.success());
        assert!(String::from_utf8_lossy(&invalid.stderr).contains("1900–2155"));
        assert_eq!(
            fs::read(temp.join("program.bin")).expect("existing output"),
            LEAP_RECORDS
        );
    }
}
