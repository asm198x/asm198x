//! A bank-switched NES cartridge built from several source files: UxROM
//! (iNES mapper 2), with 128K of PRG ROM in eight 16K banks.
//!
//! The program is in `fixtures/ca65-uxrom`. It calls a routine in three
//! switched banks, each at the start of the same window, and shows a green
//! screen if every one ran. The digest is of the ROM that ca65 V2.19 and
//! ld65 made from it; the ignored test makes that ROM again.

mod support;

use std::fs;
use std::path::Path;
use std::process::Command;

use asm198x::assemble_ca65_files_debug_with_config;
use asm198x::debug198x::{BaseMap, DebugInfo, Space};
use asm198x::source::MemoryLoader;
use support::verdicts::sha256_hex;

const CONFIG: &str = include_str!("fixtures/ca65-uxrom/uxrom.cfg");
const SOURCE: &str = include_str!("fixtures/ca65-uxrom/main.s");
const LOW: &str = include_str!("fixtures/ca65-uxrom/low.inc");
const HIGH: &str = include_str!("fixtures/ca65-uxrom/high.inc");
const DIGEST: &str = "e4e14f84ed7c54191c18e82d8df6ca0d79e54565fd89584c0f232233fe77a7f5";

/// Where the switched banks appear, and how large a bank is.
const WINDOW: u64 = 0x8000;
const BANK: usize = 0x4000;

fn build(low: &str, config: &str) -> Result<(Vec<u8>, DebugInfo), String> {
    let loader = MemoryLoader::new()
        .text("low.inc", low)
        .text("high.inc", HIGH);
    assemble_ca65_files_debug_with_config(SOURCE, "main.s", &loader, config)
        .map(|(result, info)| (result.bytes, info))
        .map_err(|error| error.error.message)
}

/// The sections to place when the machine has `page` in the window.
fn with_bank(info: &DebugInfo, page: u16) -> BaseMap {
    info.sections
        .iter()
        .filter(|s| matches!(s.space, Some(Space::Paged { page: p, .. }) if p == page))
        .map(|s| (s.id, WINDOW))
        .collect()
}

#[test]
fn the_rom_matches_ca65_and_ld65() {
    let (rom, _) = build(LOW, CONFIG).expect("links");
    assert_eq!(rom.len(), 16 + 8 * BANK);
    assert_eq!(sha256_hex(&rom), DIGEST);
}

/// Three routines share `$8000`. The bank in the window says which one an
/// address means, and a bank that is switched out has no address.
#[test]
fn the_bank_in_the_window_decides_what_an_address_means() {
    let (_, info) = build(LOW, CONFIG).expect("links");
    for (page, name, file, line) in [
        (0, "show0", "low.inc", 3),
        (1, "show1", "low.inc", 8),
        (5, "show5", "high.inc", 3),
    ] {
        let live = with_bank(&info, page);
        let symbol = info.symbol_at(WINDOW, Some(&live)).expect("a symbol");
        assert_eq!(symbol.name, name);
        let span = info.line_at(WINDOW, Some(&live)).expect("a line");
        assert_eq!((span.file.as_str(), span.line), (file, line));
        assert_eq!(info.addr_of(name, Some(&live)), Some(WINDOW));
        assert_eq!(info.addr_of(name, None), None, "{name} is switched out");
        assert_eq!(
            info.addr_of(name, Some(&with_bank(&info, 6))),
            None,
            "{name} is not in bank 6"
        );
    }
    // The fixed bank is always there.
    assert_eq!(info.addr_of("reset", None), Some(0xC008));
}

/// Offsets count from the window, so a bank's second segment is placed by
/// the same map as its first.
#[test]
fn a_banks_later_segments_keep_their_addresses() {
    let (_, info) = build(LOW, CONFIG).expect("links");
    let live = with_bank(&info, 1);
    assert_eq!(info.addr_of("message", Some(&live)), Some(0x8100));
}

/// Code in a switched bank that `.org` assembles to run in RAM keeps its RAM
/// address, whichever bank is in.
#[test]
fn code_copied_out_of_a_bank_keeps_its_own_address() {
    let low = format!("{LOW}\n.segment \"BANK0\"\n.org $0300\ncopied: rts\n.reloc\nafter: rts\n");
    let (_, info) = build(&low, CONFIG).expect("links");
    assert_eq!(info.addr_of("copied", None), Some(0x0300));
    assert_eq!(info.addr_of("after", None), None);
    assert_eq!(
        info.addr_of("after", Some(&with_bank(&info, 0))),
        Some(0x8006)
    );
}

/// Areas at different addresses are not switched, whatever their banks.
#[test]
fn banks_that_share_no_addresses_keep_their_bases() {
    let config = "MEMORY { A: start = $8000, size = $4000, bank = 0; \
                  B: start = $C000, size = $4000, bank = 1; } \
                  SEGMENTS { CODE: load = A, type = ro; FAR: load = B, type = ro; }";
    let source = "near: rts\n.segment \"FAR\"\nfar_away: rts\n";
    let (_, info) =
        assemble_ca65_files_debug_with_config(source, "main.s", &MemoryLoader::new(), config)
            .expect("links");
    assert!(info.sections.iter().all(|s| s.space.is_none()));
    assert_eq!(info.addr_of("near", None), Some(0x8000));
    assert_eq!(info.addr_of("far_away", None), Some(0xC000));
}

/// Builds that ask for more than a bank holds, or for a place outside it.
fn refused() -> [(&'static str, String, String, &'static str); 3] {
    [
        (
            "a bank that is too full",
            format!("{LOW}\n.segment \"BANK0\"\n.res $4000\n"),
            CONFIG.into(),
            "exceeds memory area `P0`",
        ),
        (
            "a segment that starts below its bank",
            LOW.into(),
            CONFIG.replace(
                "BANK0:    load = P0,",
                "BANK0:    load = P0, start = $7000,",
            ),
            "BANK0",
        ),
        (
            "a segment that starts past its bank",
            LOW.into(),
            CONFIG.replace(
                "BANK0:    load = P0,",
                "BANK0:    load = P0, start = $C000,",
            ),
            "exceeds memory area `P0`",
        ),
    ]
}

#[test]
fn a_bank_cannot_hold_what_does_not_fit() {
    for (name, low, config, expected) in refused() {
        let error = build(&low, &config).expect_err(name);
        assert!(error.contains(expected), "{name}: {error}");
    }
}

/// The ROM ca65 and ld65 make, or `None` if they refuse.
fn native(dir: &Path, low: &str, config: &str) -> Option<Vec<u8>> {
    for (name, text) in [
        ("main.s", SOURCE),
        ("low.inc", low),
        ("high.inc", HIGH),
        ("uxrom.cfg", config),
    ] {
        fs::write(dir.join(name), text).expect("write");
    }
    let rom = dir.join("ref.nes");
    let _ = fs::remove_file(&rom);
    let run = |tool: &str, args: &[&str]| {
        let output = Command::new(tool).args(args).current_dir(dir).output();
        output.expect(tool).status.success()
    };
    assert!(run("ca65", &["main.s", "-o", "main.o"]), "ca65");
    run("ld65", &["-C", "uxrom.cfg", "main.o", "-o", "ref.nes"])
        .then(|| fs::read(&rom).expect("ROM"))
}

#[test]
#[ignore = "needs ca65 and ld65"]
fn ca65_and_ld65_agree() {
    let dir = support::scratch::dir("ca65-uxrom");
    let rom = native(&dir, LOW, CONFIG).expect("links");
    assert_eq!(sha256_hex(&rom), DIGEST);
    for (name, low, config, _) in refused() {
        assert!(native(&dir, &low, &config).is_none(), "{name}");
    }
}
