//! `--machine`: the CLI adds a machine's memory wait states to cycle figures,
//! and refuses a machine it does not know or a dialect for another CPU.
use std::path::PathBuf;
use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_asm198x"))
}

fn scratch(name: &str, contents: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("asm198x-cli-machine-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch dir");
    let path = dir.join(name);
    std::fs::write(&path, contents).expect("write source");
    path
}

#[test]
fn the_listing_names_the_machine_and_its_figures() {
    let src = scratch("on.s", " org 6000h\nstart: mov r1,r2\n lwpi 8300h\n");
    let listing = src.with_extension("lst");
    let out = bin()
        .args(["--dialect", "tms9900", "--machine", "ti-99-4a"])
        .arg(format!("--listing={}", listing.display()))
        .arg(&src)
        .arg("-o")
        .arg(src.with_extension("bin"))
        .output()
        .expect("run");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = std::fs::read_to_string(&listing).expect("listing");
    assert!(
        text.contains("cycle totals (spec plus ti-99-4a wait states"),
        "{text}"
    );
    assert!(
        text.contains("start ($6000)  6 bytes, >=36 cycles"),
        "{text}"
    );
}

#[test]
fn an_unknown_machine_is_refused() {
    let src = scratch("unknown.s", " org 0h\n");
    let out = bin()
        .args(["--dialect", "tms9900", "--machine", "c64"])
        .arg(&src)
        .output()
        .expect("run");
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("unknown machine `c64`"), "{stderr}");
    assert!(stderr.contains("ti-99-4a"), "{stderr}");
}

#[test]
fn a_machine_needs_its_cpus_dialect() {
    let src = scratch("other.s", "\n");
    let out = bin()
        .args(["--dialect", "acme", "--machine", "ti-99-4a"])
        .arg(&src)
        .output()
        .expect("run");
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("needs `--dialect tms9900`"), "{stderr}");
}

#[test]
fn an_asserted_workspace_makes_figures_exact() {
    let src = scratch(
        "ws.s",
        " org 0a000h\nstart: mov r1,r2\n; asm198x: workspace(start) = $8300\n",
    );
    let listing = src.with_extension("ws.lst");
    let out = bin()
        .args(["--dialect", "tms9900", "--machine", "ti-99-4a"])
        .arg(format!("--listing={}", listing.display()))
        .arg(&src)
        .arg("-o")
        .arg(src.with_extension("ws.bin"))
        .output()
        .expect("run");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = std::fs::read_to_string(&listing).expect("listing");
    assert!(text.contains("start ($A000)  2 bytes, 18 cycles"), "{text}");
}

#[test]
fn the_intellivision_prices_cp1610_code() {
    let src = scratch(
        "intv.s",
        " org 5000h\nstart: mvi 0100h, r1\n sdbd\n mvii 1234h, r0\n",
    );
    let listing = src.with_extension("intv.lst");
    let out = bin()
        .args(["--dialect", "cp1610", "--machine", "intellivision"])
        .arg(format!("--listing={}", listing.display()))
        .arg(&src)
        .arg("-o")
        .arg(src.with_extension("intv.bin"))
        .output()
        .expect("run");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = std::fs::read_to_string(&listing).expect("listing");
    assert!(
        text.contains("cycle totals (spec plus intellivision wait states"),
        "{text}"
    );
    // MVI 10, SDBD 4, MVII after SDBD 10: no access waits.
    assert!(
        text.contains("start ($5000)  12 bytes, 24 cycles"),
        "{text}"
    );
    let out = bin()
        .args(["--dialect", "tms9900", "--machine", "intellivision"])
        .arg(&src)
        .output()
        .expect("run");
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("needs `--dialect cp1610`"), "{stderr}");
}

/// `--machine amiga500` prices a hunk executable on a quiet bus and says so;
/// `amiga500-any-dma` leaves chip RAM open-ended.
#[test]
fn the_amiga_prices_chip_code_on_a_quiet_bus() {
    let src = scratch(
        "amiga.s",
        " section code,code_c\nstart: move.w d0,d1\n; asm198x: cycles(start) <= 7\n",
    );
    let run = |machine: &str| {
        bin()
            .args(["--dialect", "vasm", "--exe", "--machine", machine])
            .arg(&src)
            .arg("-o")
            .arg(src.with_extension(""))
            .output()
            .expect("run")
    };
    let quiet = run("amiga500");
    let stderr = String::from_utf8_lossy(&quiet.stderr);
    assert!(quiet.status.success(), "{stderr}");
    assert!(stderr.contains("quiet bus"), "{stderr}");
    let any = run("amiga500-any-dma");
    let stderr = String::from_utf8_lossy(&any.stderr);
    assert!(!any.status.success());
    assert!(stderr.contains("no finite worst case"), "{stderr}");
}

#[test]
fn the_amiga_needs_a_hunk_executable_and_the_vasm_dialect() {
    let src = scratch("flat.s", "start: move.w d0,d1\n");
    let flat = bin()
        .args(["--dialect", "vasm", "--machine", "amiga500"])
        .arg(&src)
        .output()
        .expect("run");
    assert!(!flat.status.success());
    let stderr = String::from_utf8_lossy(&flat.stderr);
    assert!(stderr.contains("needs `--exe`"), "{stderr}");
    let other = bin()
        .args(["--dialect", "tms9900", "--machine", "amiga500"])
        .arg(&src)
        .output()
        .expect("run");
    let stderr = String::from_utf8_lossy(&other.stderr);
    assert!(stderr.contains("needs `--dialect vasm`"), "{stderr}");
}
