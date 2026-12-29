//! The surface as JavaScript sees it, run under the wasm32 target by
//! `wasm-pack test --node` — a host `cargo test` registers none of these.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use wasm_bindgen_test::wasm_bindgen_test;

/// A successful assembly is the CLI's `AssemblyResult` object: the bytes the
/// reference assembler produces, under the contract version the CLI prints.
#[wasm_bindgen_test]
fn a_program_assembles_to_the_contract_object() {
    let json =
        asm198x_web::assemble("sjasmplus", " org 32768\n ld a,1\n ret\n").expect("a dialect");
    let value: serde_json::Value = serde_json::from_str(&json).expect("json");
    assert_eq!(value["bytes"], serde_json::json!([0x3E, 1, 0xC9]));
    assert_eq!(value["origin"], 32768);
    assert_eq!(value["version"], asm198x::CONTRACT_VERSION);
}

/// A failure is the diagnostics array, its span naming the placeholder root
/// path — the same array `asm198x --json` prints.
#[wasm_bindgen_test]
fn a_bad_line_is_the_diagnostics_array() {
    let json = asm198x_web::assemble("acme", " lda #$1234\n").expect("a dialect");
    let value: serde_json::Value = serde_json::from_str(&json).expect("json");
    let diagnostics = value.as_array().expect("an array");
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0]["severity"], "Error");
    assert!(diagnostics[0]["message"].as_str().is_some());
    assert_eq!(diagnostics[0]["span"]["path"], "input.asm");
}

/// An include has nowhere to resolve from: the loader is empty by design, and
/// the page learns that from a diagnostic, not a trap.
#[wasm_bindgen_test]
fn an_include_is_a_diagnostic_not_a_trap() {
    let json = asm198x_web::assemble("acme", " !src \"other.asm\"\n").expect("a dialect");
    let value: serde_json::Value = serde_json::from_str(&json).expect("json");
    assert!(value.is_array(), "diagnostics, got {json}");
}

/// The browser boundary carries a whole named project without filesystem
/// access, and target selection reaches the same Z80N entry as the host.
#[wasm_bindgen_test]
fn a_named_project_includes_a_second_file_on_the_selected_target() {
    let request = serde_json::json!({
        "dialect": "sjasmplus",
        "target": "z80n",
        "root": "main.asm",
        "files": {
            "main.asm": " include \"part.asm\"\n",
            "part.asm": " nextreg $12,$34\n"
        }
    });
    let json = asm198x_web::assemble_project(&request.to_string()).expect("valid project");
    let value: serde_json::Value = serde_json::from_str(&json).expect("json");
    assert_eq!(value["bytes"], serde_json::json!([0xed, 0x91, 0x12, 0x34]));
    assert_eq!(value["files"], serde_json::json!(["main.asm", "part.asm"]));
}

#[wasm_bindgen_test]
fn an_alias_selects_its_dialect_and_nonsense_is_null() {
    assert!(asm198x_web::assemble("6502", " nop\n").is_some());
    assert!(asm198x_web::assemble("cobol", " nop\n").is_none());
}

#[wasm_bindgen_test]
fn the_listing_shows_address_bytes_and_source() {
    let text = asm198x_web::listing("pasmo", " org 100h\n nop\n").expect("assembles");
    assert!(text.contains("0100"), "address column: {text}");
    assert!(text.contains("00"), "bytes column: {text}");
    assert!(text.contains("nop"), "source column: {text}");
    // A bare word is a label in PasmoNext 0.1.3, so a line it rejects is an
    // expression it cannot finish.
    assert!(asm198x_web::listing("pasmo", " ld a,(\n").is_none());
}

/// The picker list is the dialect table, first row first.
#[wasm_bindgen_test]
fn dialects_is_the_table_in_order() {
    let value: serde_json::Value = serde_json::from_str(&asm198x_web::dialects()).expect("json");
    let rows = value.as_array().expect("an array");
    assert_eq!(rows.len(), asm198x::dialect_table::DIALECTS.len());
    assert_eq!(rows[0]["name"], "acme");
    assert_eq!(rows[0]["aliases"][0], "6502");
    assert!(rows[0]["blurb"].as_str().is_some_and(|b| !b.is_empty()));
}

#[wasm_bindgen_test]
fn a_z80_project_can_return_the_sidecar_for_the_same_image() {
    let mut request = serde_json::json!({
        "dialect": "pasmonext",
        "target": "z80",
        "root": "main.asm",
        "files": {
            "main.asm": " org $8000\n include \"part.asm\"\n ret\n",
            "part.asm": " ld a,$9a\n"
        }
    });
    let assemble = |request: &serde_json::Value| -> serde_json::Value {
        serde_json::from_str(
            &asm198x_web::assemble_project(&request.to_string()).expect("valid project"),
        )
        .expect("valid response")
    };
    let without_debug = assemble(&request);
    request["debug198x"] = serde_json::json!(true);
    let mut with_debug = assemble(&request);
    let sidecar = with_debug
        .as_object_mut()
        .expect("assembly result")
        .remove("debug198x")
        .expect("requested sidecar");
    let records: Vec<serde_json::Value> = sidecar
        .as_str()
        .expect("NDJSON text")
        .lines()
        .map(|line| serde_json::from_str(line).expect("sidecar record"))
        .collect();
    assert_eq!(with_debug, without_debug);
    assert_eq!(with_debug["bytes"], serde_json::json!([0x3e, 0x9a, 0xc9]));
    assert_eq!(records[0]["cpu"], "z80");
    assert_eq!(
        records[0]["sources"],
        serde_json::json!(["main.asm", "part.asm"])
    );
    assert_eq!(records[1]["base"], 0x8000);
    assert!(records.contains(&serde_json::json!({
        "t": "line", "file": "part.asm", "line": 1, "section": 0, "offset": 0, "length": 2
    })));
    request["files"]["part.asm"] = serde_json::json!(" ld a,(\n");
    let diagnostics = assemble(&request);
    assert!(diagnostics.is_array(), "{diagnostics}");
}
