//! Cycle listings for 68000 source (#521), over the three files it can make.

use asm198x::{AssemblyResult, VasmOutput, assemble_vasm_files_with, source::MemoryLoader};
use serde_json::{Value, json};
use std::process::Command;

#[path = "support/scratch.rs"]
mod scratch;

const SOURCE: &str = "\tsection prog,code\nstart:\tmoveq #1,d0\n\tdivu d1,d0\n.loop:\tdbra d0,.loop\n\trts\n\tsection prog,data\nvalue:\tdc.l start\n\tsection work,bss\nspace:\tds.l 2\n";

fn assemble(source: &str, output: VasmOutput) -> AssemblyResult {
    assemble_vasm_files_with(source, "main.s", &MemoryLoader::new(), output, false)
        .expect("assembles")
        .0
}

fn listing(source: &str, result: &AssemblyResult) -> (String, Value) {
    let text = asm198x::render_listing(source, result, 1);
    let json = asm198x::render_listing_json("main.s", result, 1);
    (text, serde_json::from_str(&json).expect("listing JSON"))
}

/// The bytes the JSON listing places a line at, or `None` if it has none.
fn bytes_of<'a>(result: &'a AssemblyResult, listing: &Value, line: u64) -> Option<&'a [u8]> {
    let row = listing["lines"]
        .as_array()
        .expect("lines")
        .iter()
        .find(|row| row["line"] == line)
        .expect("a row for the line");
    let start = row["file_offset"].as_u64()? as usize;
    let length = row["bytes"].as_u64().expect("bytes") as usize;
    Some(&result.bytes[start..start + length])
}

#[test]
fn a_hunk_listing_finds_its_bytes_in_the_file_and_gives_no_address() {
    let result = assemble(SOURCE, VasmOutput::Hunk(None));
    let (text, json) = listing(SOURCE, &result);
    assert_eq!(bytes_of(&result, &json, 2), Some(&[0x70, 1][..]));
    assert_eq!(bytes_of(&result, &json, 5), Some(&[0x4e, 0x75][..]));
    assert_eq!(bytes_of(&result, &json, 7), Some(&[0, 0, 0, 0][..]));
    assert_eq!(bytes_of(&result, &json, 9), None, "BSS is not in the file");
    for row in json["lines"].as_array().expect("lines") {
        assert!(row["address"].is_null(), "{row}");
    }
    assert!(
        text.contains("section prog (no CPU base, file +$"),
        "{text}"
    );
    assert!(
        text.contains("section work (no CPU base, no file bytes)"),
        "{text}"
    );
    assert!(text.contains("+0000  70 01"), "{text}");
}

#[test]
fn an_atari_program_listing_finds_its_bytes_after_an_odd_segment() {
    let source =
        "\tmoveq #1,d0\n\tdc.b 9\n\tsection d,data\n\tdc.b 7,8\n\tsection b,bss\n\tds.b 4\n";
    let result = assemble(source, VasmOutput::Tos);
    let (_, json) = listing(source, &result);
    assert_eq!(bytes_of(&result, &json, 1), Some(&[0x70, 1][..]));
    assert_eq!(bytes_of(&result, &json, 2), Some(&[9][..]));
    assert_eq!(bytes_of(&result, &json, 4), Some(&[7, 8][..]));
    assert_eq!(bytes_of(&result, &json, 6), None);
}

#[test]
fn a_flat_listing_gives_addresses_from_the_origin() {
    let source = "\torg $1000\nstart:\tmoveq #1,d0\n\trts\n";
    let result = assemble(source, VasmOutput::Flat);
    let (text, json) = listing(source, &result);
    assert_eq!(bytes_of(&result, &json, 3), Some(&[0x4e, 0x75][..]));
    assert_eq!(json["lines"][1]["address"], 0x1002);
    assert!(text.contains("(CPU $1000, file +$0)"), "{text}");
    assert!(text.contains("1002  4E 75"), "{text}");
    assert!(
        text.contains("start (+$0000): 4 bytes, 20 cycles"),
        "{text}"
    );
}

#[test]
fn a_time_that_depends_on_data_is_a_range() {
    let result = assemble(SOURCE, VasmOutput::Hunk(None));
    let (text, json) = listing(SOURCE, &result);
    let cycles = |line: usize| &json["lines"][line]["cycles"];
    assert_eq!(cycles(0), &json!({"min": 4, "max": 4}), "moveq");
    assert_eq!(cycles(1)["max"], 140, "Motorola gives DIVU only a maximum");
    assert!(cycles(1)["min"].as_u64() < Some(140), "{}", cycles(1));
    assert_eq!(cycles(2), &json!({"min": 10, "max": 14}), "dbra");
    assert!(text.contains("/140 "), "{text}");
    assert!(text.contains(" 10/14 "), "{text}");
}

#[test]
fn hunks_that_share_a_name_keep_their_own_totals() {
    // vasm calls the section before any directive `code`, and keeps it apart
    // from one the source calls that.
    let source = "one:\tnop\n\tsection code,code\n\tnop\n\tnop\ntwo:\tnop\n";
    let result = assemble(source, VasmOutput::Hunk(None));
    let (_, json) = listing(source, &result);
    let labels: Vec<_> = json["labels"]
        .as_array()
        .expect("labels")
        .iter()
        .map(|l| {
            (
                l["name"].as_str().expect("name"),
                &l["bytes"],
                &l["cycles"]["max"],
            )
        })
        .collect();
    assert_eq!(
        labels,
        [("one", &json!(2), &json!(4)), ("two", &json!(2), &json!(4))]
    );
}

#[test]
fn a_machine_is_named_and_an_unbounded_wait_has_no_maximum() {
    let source = "\tsection c,code_c\ncopy:\tmove.w (a0)+,d0\n\trts\n";
    let machine = &asm198x::machine198x::amiga500::MEMORY_TIMING;
    let result = assemble(source, VasmOutput::Hunk(Some(machine)));
    let (text, json) = listing(source, &result);
    assert_eq!(json["machine"], machine.configuration);
    assert!(
        text.starts_with("cycles include the wait states of an A500"),
        "{text}"
    );
    assert!(json["lines"][0]["cycles"]["max"].is_null(), "{json}");
    assert!(text.contains(">="), "{text}");

    let plain = assemble(source, VasmOutput::Hunk(None));
    assert!(listing(source, &plain).1.get("machine").is_none());
}

#[test]
fn the_command_lists_included_source_in_both_modes() {
    let dir = scratch::dir("vasm-listings");
    std::fs::write(
        dir.join("main.s"),
        "start:\tmoveq #1,d0\n\tinclude \"part.i\"\n",
    )
    .expect("source");
    std::fs::write(dir.join("part.i"), "part:\trts\n").expect("include");
    for format in ["human", "json"] {
        for output in [None, Some("--exe"), Some("--tos")] {
            let out = Command::new(env!("CARGO_BIN_EXE_asm198x"))
                .current_dir(&dir)
                .args(["--dialect", "vasm", "main.s", "-o", "out.bin"])
                .args(["--listing=out.lst", "--listing-json=out.json"])
                .arg(format!("--message-format={format}"))
                .args(output)
                .output()
                .expect("asm198x runs");
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "{format} {output:?}: {stderr}");
            let text = std::fs::read_to_string(dir.join("out.lst")).expect("listing");
            assert!(text.contains("part.i:1  part:\trts"), "{text}");
            assert!(text.contains("4E 75"), "{text}");
            let json = std::fs::read(dir.join("out.json")).expect("JSON listing");
            let json: Value = serde_json::from_slice(&json).expect("JSON");
            assert_eq!(json["lines"][1]["cycles"]["max"], 16);
            std::fs::remove_file(dir.join("out.lst")).expect("remove");
            std::fs::remove_file(dir.join("out.json")).expect("remove");
        }
    }
}
