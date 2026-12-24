//! `LUA` and `INCLUDELUA` through Lang198x's SjASMPlus path, against what
//! SjASMPlus 1.24.0 did.
//!
//! `fixtures/sjasmplus-lua.json` records each small program's exit, bytes,
//! printed lines and warnings. Unlike the migration gate, this compares all
//! of them, since a script sees and shows values the bytes do not. Error
//! messages are not compared. The cases in [`DIFFERENT`] differ on purpose.

#![cfg(feature = "lua")]

use asm198x::source::MemoryLoader;

/// The cases this path answers otherwise, and why.
const DIFFERENT: [(&str, &str); 5] = [
    ("exit0", "`sj.exit` stops with part of the program written"),
    (
        "calc-trailing",
        "SjASMPlus reads one expression and ignores the rest",
    ),
    ("calc-bad", "SjASMPlus gives 0 for text it cannot read"),
    ("calc-empty", "SjASMPlus gives 0 for no text"),
    (
        "pc-err-p1",
        "SjASMPlus ignores an error before its last pass",
    ),
];

fn strings(value: &serde_json::Value) -> Vec<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .map(|item| item.as_str().expect("a string").to_owned())
        .collect()
}

/// How this path's answer to `case` differs from SjASMPlus's, if it does.
fn difference(case: &serde_json::Value, files: &MemoryLoader) -> Option<String> {
    let source = case["source"].as_str().expect("a source");
    let made = asm198x::assemble_sjasmplus_lang198x_files(source, "input.asm", false, true, files);
    let made = match (made, case["exit"] == 0) {
        (Ok(made), true) => made,
        (Err(_), false) => return None,
        (Ok(_), false) => return Some("accepted what SjASMPlus refuses".to_owned()),
        (Err(error), true) => return Some(error.error.message),
    };
    let hex: String = made
        .bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if hex != case["hex"] {
        return Some(format!("wrote {hex}, not {}", case["hex"]));
    }
    let (warnings, prints): (Vec<_>, Vec<_>) = made
        .warnings
        .iter()
        .partition(|warning| warning.kind.is_advisory());
    let prints: Vec<String> = prints.iter().map(|note| note.message.clone()).collect();
    if prints != strings(&case["prints"]) {
        return Some(format!("printed {prints:?}, not {}", case["prints"]));
    }
    let warnings: Vec<String> = warnings
        .iter()
        .map(|warning| format!("input.asm:{}: {}", warning.line, warning.message))
        .collect();
    // SjASMPlus marks every warning a script leads to with `[LUA]`; only the
    // script's own calls say it here.
    let plain = |lines: &[String]| -> Vec<String> {
        lines
            .iter()
            .map(|line| line.replace("[LUA] ", ""))
            .collect()
    };
    (plain(&warnings) != plain(&strings(&case["warnings"])))
        .then(|| format!("warned {warnings:?}, not {}", case["warnings"]))
}

#[test]
fn every_lua_case_matches_sjasmplus() {
    let facts: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/sjasmplus-lua.json")).expect("a fixture");
    let mut files = MemoryLoader::new();
    // `INCBIN` and `sj.file_exists` read a file as bytes, as disk would.
    for (name, text) in facts["text_files"].as_object().expect("files") {
        let text = text.as_str().expect("text");
        files = files
            .text(name.clone(), text.to_owned())
            .binary(name.clone(), text.as_bytes().to_vec());
    }
    let mut wrong = Vec::new();
    for case in facts["cases"].as_array().expect("cases") {
        let name = case["name"].as_str().expect("a name");
        let expected = DIFFERENT.iter().any(|(different, _)| *different == name);
        match difference(case, &files) {
            Some(why) if !expected => wrong.push(format!("{name}: {why}")),
            None if expected => wrong.push(format!("{name}: matches now, so take it off the list")),
            _ => {}
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn an_error_names_the_line_of_the_script_that_made_it() {
    let source = " nop\n lua\n local x = 1\n sj.error('stop', x)\n endlua\n";
    let error = asm198x::assemble_sjasmplus_lang198x(source, false, true).expect_err("refused");
    assert_eq!(error.message, "[LUA] stop: 1");
    assert_eq!(error.span.expect("a place").line, 4);
}

#[test]
fn catching_an_error_does_not_accept_the_program() {
    for call in [
        "sj.error('stop')",
        "sj.exit()",
        "_pc('not_an_instruction')",
        "sj.get_label('missing')",
        "sj.shellexec('anything')",
        "zx.save_snapshot_sna('a.sna', 0)",
    ] {
        let source = format!(" lua\n pcall(function() {call} end)\n endlua\n");
        let refused = asm198x::assemble_sjasmplus_lang198x(&source, false, true);
        // A `zx` call is refused inside Lua, where catching it is allowed:
        // nothing was written.
        assert_eq!(refused.is_err(), !call.starts_with("zx"), "{call}");
    }
}

#[test]
fn what_a_script_makes_is_bounded() {
    for script in [
        "_pc('ds 1000000000')",
        "while true do _pc('ds 1000000') end",
        "while true do end",
        "while true do pcall(function() _pc('ds 100000') end) end",
    ] {
        let source = format!(" lua allpass\n {script}\n endlua\n");
        let error =
            asm198x::assemble_sjasmplus_lang198x(&source, false, true).expect_err("bounded");
        assert!(error.message.contains("budget"), "{script}: {error}");
    }
}

#[test]
fn a_script_that_catches_every_error_still_ends() {
    let source = " lua\n while true do pcall(function() _pc('zork') end) end\n endlua\n";
    let error = asm198x::assemble_sjasmplus_lang198x(source, false, true).expect_err("refused");
    assert!(
        error
            .message
            .starts_with("[LUA] unknown instruction `zork`"),
        "{error}"
    );
}

/// SjASMPlus gives these on the line of the `ENDLUA`.
#[test]
fn an_address_a_script_sets_warns_as_org_does() {
    for (value, device, bytes, message) in [
        (
            "0x82345",
            "none",
            [0x45, 0x23],
            "value 0x82345 is truncated to 16bit value: 0x2345",
        ),
        (
            "0x10000",
            "zxspectrum48",
            [0, 0],
            "value 0x10000 is truncated to 16bit value: 0x0000",
        ),
    ] {
        let source = format!(
            " device {device}\n lua allpass\n sj.current_address={value}\n endlua\nx: dw x\n"
        );
        let files = MemoryLoader::new();
        let made =
            asm198x::assemble_sjasmplus_lang198x_files(&source, "input.asm", false, true, &files)
                .unwrap_or_else(|error| panic!("{value}: {}", error.error.message));
        assert_eq!(made.bytes, bytes, "{value}");
        let given: Vec<_> = made
            .warnings
            .iter()
            .map(|warning| (warning.line, warning.message.as_str()))
            .collect();
        assert_eq!(given, [(3, message)], "{value}");
    }
}
