//! `__DATE__` and `__TIME__` in SjASMPlus source. SjASMPlus 1.24.0 gives the
//! local clock as `"2000-02-29"` and `"01:02:03"`, quotes included.

#[path = "support/scratch.rs"]
mod scratch;

use std::{fs, process::Command};

use asm198x::source::MemoryLoader;
use asm198x::{
    SjasmplusTimestamp, assemble_sjasmplus_bytes, assemble_sjasmplus_bytes_with_timestamp,
};

const LEAP_DAY: i64 = 951_786_123;
const SOURCE: &str = " include \"date.inc\"\n";
const DATE: &str = " db __DATE__\n db __TIME__\n ifdef __DATE__\n db 1\n endif\n";

#[test]
fn a_supplied_timestamp_gives_the_date_and_time() {
    let loader = MemoryLoader::new().text("date.inc", DATE);
    let timestamp = SjasmplusTimestamp::from_unix_seconds(LEAP_DAY);
    for z80n in [false, true] {
        let result = assemble_sjasmplus_bytes_with_timestamp(
            SOURCE.as_bytes(),
            "main.asm",
            &loader,
            z80n,
            timestamp,
        )
        .expect("assembles");
        assert_eq!(result.bytes, b"2000-02-2901:02:03\x01");
    }
}

#[test]
fn the_library_reads_no_clock() {
    let loader = MemoryLoader::new();
    let source = b" ifdef __DATE__\n db 1\n else\n db 2\n endif\n";
    let result = assemble_sjasmplus_bytes(source, "main.asm", &loader).expect("assembles");
    assert_eq!(result.bytes, [2]);
}

#[test]
fn the_command_takes_its_option_then_the_environment_then_the_local_clock() {
    let temp = scratch::dir("sjasmplus-cli-timestamp");
    fs::write(temp.join("main.asm"), SOURCE).expect("root");
    fs::write(temp.join("date.inc"), DATE).expect("include");
    let run = |args: &[&str], epoch: Option<&str>| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_asm198x"));
        match epoch {
            Some(epoch) => command.env("SOURCE_DATE_EPOCH", epoch),
            None => command.env_remove("SOURCE_DATE_EPOCH"),
        };
        let status = command
            .current_dir(&temp)
            .args(["-d", "sjasmplus", "main.asm", "-o", "out.bin"])
            .args(args)
            .output()
            .expect("run");
        assert!(status.status.success(), "{status:?}");
        fs::read(temp.join("out.bin")).expect("output")
    };
    assert_eq!(
        run(&["--timestamp", "951786123"], Some("0")),
        b"2000-02-2901:02:03\x01"
    );
    assert_eq!(
        run(&["--timestamp=951786123"], Some("junk")),
        b"2000-02-2901:02:03\x01"
    );
    assert_eq!(run(&[], Some("0")), b"1970-01-0100:00:00\x01");

    let clock = || {
        let now = chrono::Local::now();
        format!("{}\x01", now.format("%Y-%m-%d%H:%M:%S")).into_bytes()
    };
    let before = clock();
    let given = run(&[], None);
    let after = clock();
    assert!(before <= given && given <= after, "{given:?}");
}
