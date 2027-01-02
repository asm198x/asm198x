//! 65816 programs beyond `$FFFF`, as the SNES and Apple IIGS need: code and
//! data in more than one bank, measured on ca65 V2.19 and ld65 V2.19.
//!
//! `fixtures/ca65-65816-banks.json` holds programs that each use a label in
//! another bank in one kind of operand, and `fixtures/ca65-65816-two-banks`
//! a whole program, with its config and what ca65 and ld65 made of it. The
//! ignored tests record the results, and the others replay them with no
//! reference tools present.

mod support;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const FIXTURE: &str = "tests/fixtures/ca65-65816-banks.json";
const GAME: &str = include_str!("fixtures/ca65-65816-two-banks/game.s");
const CONFIG: &str = include_str!("fixtures/ca65-65816-two-banks/bank.cfg");

fn facts() -> serde_json::Value {
    serde_json::from_str(include_str!("fixtures/ca65-65816-banks.json")).expect("fixture")
}

fn two_banks() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ca65-65816-two-banks")
}

/// Runs ca65 and ld65 on each program and records what they made.
#[test]
#[ignore = "needs ca65 and ld65; run with --ignored to record the results"]
fn the_banked_programs_record_their_results() {
    support::linked::record(facts(), FIXTURE, "ca65-65816-banks");
}

/// Every program gives what ca65 and ld65 gave: the same bytes, or a
/// refusal.
#[test]
fn every_banked_program_matches_ca65() {
    assert_eq!(support::linked::replay(&facts()), 909);
}

/// Builds the two-bank program with ca65 and ld65, and records its bytes
/// and the address ld65 gave each label.
#[test]
#[ignore = "needs ca65 and ld65; run with --ignored to record the results"]
fn the_two_bank_program_records_its_result() {
    let tmp = support::scratch::dir("ca65-65816-two-banks");
    let run = |command: &mut Command| {
        let output = command.output().expect("runs");
        assert!(output.status.success(), "{output:?}");
    };
    let (object, image, labels) = (tmp.join("g.o"), tmp.join("g.bin"), tmp.join("g.lbl"));
    run(Command::new("ca65")
        .arg("-g")
        .arg(two_banks().join("game.s"))
        .arg("-o")
        .arg(&object));
    run(Command::new("ld65")
        .arg("-C")
        .arg(two_banks().join("bank.cfg"))
        .arg(&object)
        .arg("-o")
        .arg(&image)
        .arg("-Ln")
        .arg(&labels));
    let labels: BTreeMap<String, String> = fs::read_to_string(labels)
        .expect("labels")
        .lines()
        .map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            (fields[2][1..].to_owned(), fields[1].to_owned())
        })
        .collect();
    let native = serde_json::json!({
        "source": "What ca65 V2.19 and ld65 V2.19 (Git 8d86ca7) made of game.s under bank.cfg: \
                   the image, and the address ld65's label file gives each label.",
        "hex": verdict_corpus::encode_hex(&fs::read(image).expect("image")),
        "labels": labels,
    });
    let text = serde_json::to_string_pretty(&native).expect("json") + "\n";
    fs::write(two_banks().join("native.json"), text).expect("record");
}

fn native() -> serde_json::Value {
    serde_json::from_str(include_str!("fixtures/ca65-65816-two-banks/native.json"))
        .expect("fixture")
}

/// The address ld65 gave each label of the two-bank program.
fn native_labels() -> BTreeMap<String, u64> {
    native()["labels"]
        .as_object()
        .expect("labels")
        .iter()
        .map(|(name, address)| {
            let address = address.as_str().expect("address");
            (
                name.clone(),
                u64::from_str_radix(address, 16).expect("address"),
            )
        })
        .collect()
}

/// A program with code in two banks, calls and jumps between them, and long
/// reads of the other bank's data is byte for byte what ca65 and ld65 make.
#[test]
fn the_two_bank_program_matches_ca65() {
    let loader = asm198x::source::MemoryLoader::new();
    let (result, _) =
        asm198x::assemble_ca65_files_on(GAME, "game.s", &loader, "65816", Some(CONFIG))
            .expect("assembles");
    assert_eq!(
        verdict_corpus::encode_hex(&result.bytes),
        native()["hex"].as_str().expect("hex")
    );
}

/// The debug record gives each label the address ld65 does, bank included,
/// and says which line made the bytes in bank 1.
#[test]
fn the_debug_record_has_24_bit_addresses() {
    let loader = asm198x::source::MemoryLoader::new();
    let (_, debug) =
        asm198x::assemble_ca65_files_on(GAME, "game.s", &loader, "65816", Some(CONFIG))
            .expect("assembles");
    // What a reader of the sidecar has, rather than what was written to it.
    let debug = debug198x::DebugInfo::read(&debug.to_ndjson()).expect("reads back");
    let base = |id: debug198x::SectionId| {
        let section = debug.sections.iter().find(|s| s.id == id);
        section.and_then(|s| s.base).expect("a base")
    };
    let labels: BTreeMap<String, u64> = debug
        .symbols
        .iter()
        .filter_map(|symbol| match symbol.kind {
            debug198x::SymbolKind::Label {
                section, offset, ..
            } => Some((symbol.name.clone(), base(section) + offset)),
            _ => None,
        })
        .collect();
    assert_eq!(labels, native_labels());
    let call = 1 + GAME
        .lines()
        .position(|line| line.contains("jsr local"))
        .expect("the line");
    let line = debug.lines.iter().find(|line| line.line == call as u32);
    let line = line.expect("a line record");
    // `phb` to `sta f:result` are 1+1+1+3+1+3+3+3+4 bytes.
    assert_eq!(base(line.section) + line.offset, 0x01_8000 + 20);
}

fn cli(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_asm198x"))
        .current_dir(root)
        .args(args)
        .output()
        .expect("runs")
}

/// `--dialect 65816` takes a linker config, and the listing, the symbols and
/// the memory map all give addresses in full.
#[test]
fn the_cli_links_banks_and_writes_full_addresses() {
    let root = support::scratch::dir("ca65-65816-cli");
    fs::write(root.join("game.s"), GAME).expect("source");
    fs::write(root.join("bank.cfg"), CONFIG).expect("config");
    for selection in [
        &["--dialect", "65816"][..],
        &["--dialect", "ca65", "--cpu", "65816"],
    ] {
        let mut args = selection.to_vec();
        args.extend([
            "-C",
            "bank.cfg",
            "game.s",
            "-o",
            "game.bin",
            "--sym=game.sym",
            "--listing=game.lst",
            "--map=game.map",
        ]);
        let output = cli(&root, &args);
        assert!(output.status.success(), "{output:?}");
        let read = |name: &str| fs::read_to_string(root.join(name)).expect("written");
        assert_eq!(
            verdict_corpus::encode_hex(&fs::read(root.join("game.bin")).expect("image")),
            native()["hex"].as_str().expect("hex")
        );
        let symbols = read("game.sym");
        for (name, address) in native_labels() {
            let line = format!("{name} = ${address:04X}");
            assert!(symbols.lines().any(|l| l == line), "{line}\n{symbols}");
        }
        let listing = read("game.lst");
        assert!(
            listing.contains("section CODE1 (CPU $18000, file +$100)"),
            "{listing}"
        );
        let call = listing.lines().find(|line| line.contains("jsr local"));
        assert!(
            call.is_some_and(|line| line.trim_start().starts_with("18014  20 1C 80")),
            "{listing}"
        );
        assert!(read("game.map").contains("$18000-$180FF"), "{selection:?}");
    }
}

/// A program with no linker config may say where it runs with `.org`, in any
/// bank, and may be longer than one bank.
#[test]
fn a_flat_program_may_pass_64k_on_the_65816() {
    let at = asm198x::assemble_ca65_816(
        ".org $018000\n.a16\nstart: lda #$1234\n jsr start & $FFFF\n jml start\n .faraddr start\n",
    )
    .expect("assembles");
    // ca65: a9 34 12 20 00 80 5c 00 80 01 00 80 01
    assert_eq!(
        verdict_corpus::encode_hex(&at.bytes),
        "A934122000805C008001008001"
    );
    assert_eq!(at.symbols["start"], 0x01_8000);

    let long = asm198x::assemble_ca65_816(
        "first: .res $9000, 1\n .res $9000, 2\n .faraddr last\n jsr last\nlast: rtl\n",
    )
    .expect("assembles");
    // ca65 and ld65, with `CODE` at 0: $12000 bytes of data, then
    // 06 20 01 20 06 20 6b.
    assert_eq!(long.bytes.len(), 0x1_2007);
    assert_eq!(
        long.bytes[0x1_2000..],
        [0x06, 0x20, 0x01, 0x20, 0x06, 0x20, 0x6B]
    );
    let area = &long.areas[0];
    assert_eq!((area.size, area.used), (0x100_0000, 0x1_2007));
}

/// A CPU with 16-bit addresses still has 64K, and says so once.
#[test]
fn other_cpus_still_stop_at_64k() {
    let source = ".res $9000, 1\n .res $9000, 2\n nop\n";
    let error = asm198x::assemble_ca65_huc6280(source).expect_err("too long");
    let said: Vec<String> = error.all().map(ToString::to_string).collect();
    assert_eq!(said, ["line 2: program exceeds the 64K address space"]);
}
