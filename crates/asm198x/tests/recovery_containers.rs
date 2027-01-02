//! Recovery from the files C64 and Spectrum programs come in.
use format198x_sinclair_zx_spectrum_tap::{Header, HeaderKind, Parity, TapBlock, encode};
use std::path::Path;

#[path = "support/scratch.rs"]
mod scratch;

fn cli(folder: &Path, args: &[&str]) -> (bool, String, String) {
    let result = std::process::Command::new(env!("CARGO_BIN_EXE_asm198x"))
        .current_dir(folder)
        .args(args)
        .output()
        .expect("CLI");
    let text = |bytes| String::from_utf8(bytes).expect("UTF-8");
    (
        result.status.success(),
        text(result.stdout),
        text(result.stderr),
    )
}

fn succeed(folder: &Path, args: &[&str]) -> (String, String) {
    let (success, stdout, stderr) = cli(folder, args);
    assert!(success, "{args:?}: {stderr}");
    (stdout, stderr)
}

fn refuse(folder: &Path, args: &[&str]) -> String {
    let (success, stdout, stderr) = cli(folder, args);
    assert!(!success, "{args:?} was accepted");
    assert!(stdout.is_empty(), "{args:?} wrote source: {stdout}");
    stderr
}

fn write(folder: &Path, name: &str, bytes: impl AsRef<[u8]>) {
    std::fs::write(folder.join(name), bytes).expect("write");
}

fn same(folder: &Path, a: &str, b: &str) {
    let read = |name| std::fs::read(folder.join(name)).expect("read");
    assert_eq!(read(a), read(b), "{a} and {b} differ");
}

#[test]
fn a_prg_rebuilds_as_the_same_file() {
    let tmp = scratch::dir("recovery-prg");
    write(
        &tmp,
        "border.a",
        "* = $c000\nloop inc $d020\n jmp loop\ntable !byte 1,2,3\n",
    );
    succeed(
        &tmp,
        &[
            "-d",
            "acme",
            "--prg",
            "--debug",
            "border.a",
            "-o",
            "border.prg",
        ],
    );
    let recover = ["disasm", "--recover", "--prg", "--code", "0xc000:0xc006"];
    let (source, report) = succeed(&tmp, &[&recover[..], &["border.prg"]].concat());
    assert!(report.contains("9 byte(s) at $C000 as ACME"), "{report}");
    assert!(source.contains("JMP l_c000"), "{source}");

    let (source, _) = succeed(
        &tmp,
        &[
            &recover[..],
            &["--sidecar", "border.debug198x", "border.prg"],
        ]
        .concat(),
    );
    assert!(source.contains("JMP loop"), "{source}");
    write(&tmp, "recovered.a", source);
    succeed(
        &tmp,
        &["-d", "acme", "--prg", "recovered.a", "-o", "rebuilt.prg"],
    );
    same(&tmp, "border.prg", "rebuilt.prg");

    // A program can be loaded somewhere other than its own address.
    let (source, _) = succeed(
        &tmp,
        &[
            "disasm",
            "--recover",
            "--prg",
            "--org",
            "0x1000",
            "border.prg",
        ],
    );
    assert!(source.contains("*= $1000"), "{source}");

    write(&tmp, "short.prg", [0x00]);
    assert!(refuse(&tmp, &["disasm", "--recover", "--prg", "short.prg"]).contains("load address"));
    write(&tmp, "wraps.prg", [0xff, 0xff, 1, 2]);
    assert!(refuse(&tmp, &["disasm", "--recover", "--prg", "wraps.prg"]).contains("boundary"));
    let wrong_cpu = [
        "disasm",
        "--recover",
        "--prg",
        "-d",
        "pasmonext",
        "border.prg",
    ];
    assert!(refuse(&tmp, &wrong_cpu).contains("incompatible"));
}

const GAME: &str = " org 32768\nstart: ld a,(lives)\n jr start\nlives: defb 3\n end start\n";

#[test]
fn a_snapshot_rebuilds_as_the_same_file() {
    let tmp = scratch::dir("recovery-sna");
    write(&tmp, "game.asm", GAME);
    let z80 = ["-d", "pasmonext", "--cpu", "z80", "--sna"];
    succeed(
        &tmp,
        &[&z80[..], &["--debug", "game.asm", "-o", "game.sna"]].concat(),
    );
    let (source, report) = succeed(
        &tmp,
        &[
            "disasm",
            "--recover",
            "--sna",
            "--sidecar",
            "game.debug198x",
            "--code",
            "0x8000:0x8005",
            "game.sna",
        ],
    );
    assert!(
        report.contains("49152 byte(s) at $4000 as PasmoNext"),
        "{report}"
    );
    assert!(report.contains("resumes at $8000"), "{report}");
    assert!(source.contains("LD A,(lives)"), "{source}");
    write(&tmp, "recovered.asm", source + "        END start\n");
    succeed(
        &tmp,
        &[&z80[..], &["recovered.asm", "-o", "rebuilt.sna"]].concat(),
    );
    same(&tmp, "game.sna", "rebuilt.sna");

    // The same RAM as a 128K snapshot, with the five other banks.
    let mut big = std::fs::read(tmp.join("game.sna")).expect("snapshot");
    big.extend([0x00, 0x80, 0x10, 0x00]);
    big.extend(vec![0; 5 * 0x4000]);
    write(&tmp, "big.sna", big);
    assert!(refuse(&tmp, &["disasm", "--recover", "--sna", "big.sna"]).contains("128K"));
    write(&tmp, "bad.sna", [0; 100]);
    refuse(&tmp, &["disasm", "--recover", "--sna", "bad.sna"]);
}

fn code(name: &str, address: u16, bytes: &[u8]) -> Vec<TapBlock> {
    let length = u16::try_from(bytes.len()).expect("short");
    vec![
        Header::new(HeaderKind::Code, name, length, address, 0x8000).block(),
        TapBlock::data(bytes.to_vec()),
    ]
}

#[test]
fn a_tape_rebuilds_as_the_same_file() {
    let tmp = scratch::dir("recovery-tap");
    write(&tmp, "game.asm", GAME);
    let z80 = ["-d", "pasmonext", "--cpu", "z80", "--tapbas"];
    succeed(&tmp, &[&z80[..], &["game.asm", "-o", "game.tap"]].concat());
    std::fs::rename(tmp.join("game.tap"), tmp.join("original.tap")).expect("rename");
    let recover = ["disasm", "--recover", "--tap", "--code", "0x8000:0x8005"];
    let (source, report) = succeed(&tmp, &[&recover[..], &["original.tap"]].concat());
    assert!(
        report.contains("6 byte(s) at $8000 as PasmoNext"),
        "{report}"
    );
    write(&tmp, "recovered.asm", source + "        END l_8000\n");
    succeed(
        &tmp,
        &[&z80[..], &["recovered.asm", "-o", "game.tap"]].concat(),
    );
    same(&tmp, "original.tap", "game.tap");
}

#[test]
fn a_tape_with_several_programs_asks_which() {
    let tmp = scratch::dir("recovery-tap-files");
    let blocks = [
        code("screen", 0x4000, &[1, 2]),
        code("game", 0x8000, &[0xc9]),
    ]
    .concat();
    write(&tmp, "two.tap", encode(&blocks).expect("tape"));
    let recover = ["disasm", "--recover", "--tap", "two.tap"];
    let message = refuse(&tmp, &recover);
    assert!(
        message.contains("1: \"screen\", 2 byte(s) at $4000"),
        "{message}"
    );
    assert!(
        message.contains("2: \"game\", 1 byte(s) at $8000"),
        "{message}"
    );
    let (source, _) = succeed(&tmp, &[&recover[..], &["--file", "2"]].concat());
    assert!(source.contains("ORG $8000"), "{source}");
    for choice in ["0", "3", "game"] {
        refuse(&tmp, &[&recover[..], &["--file", choice]].concat());
    }
}

#[test]
fn a_tape_the_rom_would_refuse_is_refused() {
    let tmp = scratch::dir("recovery-tap-damage");
    let good = code("game", 0x8000, &[0xc9, 0x00]);
    let short = TapBlock::data(vec![0xc9]);
    let damaged = good[1].clone().with_parity(Parity::Stored(0x55));
    for (blocks, reason) in [
        (vec![], "no machine code file"),
        (vec![good[1].clone()], "no machine code file"),
        (vec![good[0].clone()], "missing"),
        (vec![good[0].clone(), good[0].clone()], "choose one"),
        (vec![good[0].clone(), short], "length"),
        (vec![good[0].clone(), damaged], "damaged"),
    ] {
        write(&tmp, "bad.tap", encode(&blocks).expect("tape"));
        let message = refuse(&tmp, &["disasm", "--recover", "--tap", "bad.tap"]);
        assert!(message.contains(reason), "{reason}: {message}");
    }
}

#[test]
fn container_options_that_make_no_sense_are_refused() {
    let tmp = scratch::dir("recovery-container-options");
    write(&tmp, "a.prg", [0x00, 0x10, 0x60]);
    for args in [
        &["disasm", "--recover", "--prg", "--tap", "a.prg"][..],
        &["disasm", "--recover", "--prg", "--file", "1", "a.prg"],
        &["disasm", "--recover", "--file", "1", "a.prg"],
        &["disasm", "--file", "1", "a.prg"],
        &["disasm", "--prg", "a.prg"],
    ] {
        refuse(&tmp, args);
    }
}
