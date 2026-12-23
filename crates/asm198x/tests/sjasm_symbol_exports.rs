use asm198x::{ArtifactFormat, assemble_sjasmplus};
use std::process::Command;

#[path = "support/scratch.rs"]
mod scratch;

const BANKED: &str = " DEVICE ZXSPECTRUM128\n ORG $C010\n PAGE 1\ndraw: db 1\n PAGE 3\n ORG $C010\nmusic: db 3\nanswer EQU $C010\n CSPECTMAP \"native.map\"\n LABELSLIST \"native.lbl\"\n END draw\n";

fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).expect("text artifact")
}
fn sorted(text: &str) -> Vec<&str> {
    let mut rows: Vec<_> = text.lines().collect();
    rows.sort_unstable();
    rows
}

#[test]
fn source_requests_use_final_symbols_without_writing_files_or_changing_bytes() {
    let result = assemble_sjasmplus(BANKED).expect("assembly");
    assert_eq!(result.bytes, [1, 3]);
    assert_eq!(result.artifacts.len(), 2);
    assert_eq!(result.artifacts[0].format, ArtifactFormat::CspectMap);
    assert_eq!(
        text(&result.artifacts[0].bytes),
        "0000C010 00000010 01 ANSWER\n0000C010 00004010 00 DRAW\n0000C010 0000C010 00 MUSIC\n"
    );
    assert_eq!(
        text(&result.artifacts[1].bytes),
        "03:0010 answer\n01:0010 draw\n03:0010 music\n"
    );
}

#[test]
fn last_request_wins_and_virtual_labels_keep_logical_addresses() {
    let result = assemble_sjasmplus(" DEVICE ZXSPECTRUM48\n CSPECTMAP \"old.map\"\n LABELSLIST \"old.lbl\"\n ORG $8000\ncode: nop\n CSPECTMAP \"new.map\"\n LABELSLIST \"new.lbl\",1\n").expect("assembly");
    assert_eq!(
        result
            .artifacts
            .iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>(),
        ["new.map", "new.lbl"]
    );
    assert_eq!(text(&result.artifacts[1].bytes), ":8000 code\n");
    assert!(assemble_sjasmplus(" CSPECTMAP \"bad.map\"\n").is_err());
    assert!(assemble_sjasmplus(" DEVICE ZXSPECTRUM48\n LABELSLIST\n").is_err());
    // SjASMPlus 1.24.0 accepts a value defined below.
    assert!(
        assemble_sjasmplus(" DEVICE ZXSPECTRUM48\n LABELSLIST \"x\",future\nfuture EQU 1\n")
            .is_ok()
    );
}

#[test]
fn includes_default_names_conditionals_and_formatting_preserve_requests() {
    let loader = asm198x::source::MemoryLoader::new().text("maps.inc", " CSPECTMAP\n");
    let source = " DEVICE ZXSPECTRUM128\n ORG $C010\nentry: nop\n INCLUDE \"maps.inc\"\n IF 0\n LABELSLIST\n ENDIF\n";
    let result = asm198x::assemble_sjasmplus_files(source, "root.asm", &loader).expect("include");
    assert_eq!(result.artifacts.len(), 1);
    assert_eq!(result.artifacts[0].name, "maps.inc.map");
    let formatted = asm198x::format_sjasmplus(BANKED).expect("format");
    assert_eq!(
        asm198x::format_sjasmplus(&formatted).expect("format again"),
        formatted
    );
    let reformatted = assemble_sjasmplus(&formatted).expect("reassemble");
    let original = assemble_sjasmplus(BANKED).expect("original");
    assert_eq!(reformatted.bytes, original.bytes);
    assert_eq!(reformatted.artifacts, original.artifacts);
}

#[test]
fn cli_writes_source_maps_under_outprefix_in_human_and_json_modes() {
    let dir = scratch::dir("sjasm-symbol-cli");
    let prefix = dir.join("exports");
    std::fs::create_dir(&prefix).expect("export directory");
    std::fs::write(dir.join("input.asm"), BANKED).expect("source");
    // The library is pure even with an absolute artifact name.
    let absolute = dir.join("not-written.map");
    assemble_sjasmplus(&BANKED.replace("native.map", absolute.to_str().expect("UTF-8 path")))
        .expect("absolute request");
    assert!(!absolute.exists());
    let output = Command::new(env!("CARGO_BIN_EXE_asm198x"))
        .current_dir(&dir)
        .args([
            "--dialect",
            "sjasmplus",
            "input.asm",
            "-o",
            "code.bin",
            "--outprefix",
        ])
        .arg(&prefix)
        .output()
        .expect("human CLI");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let expected = assemble_sjasmplus(BANKED).expect("assembly");
    for artifact in &expected.artifacts {
        assert_eq!(
            std::fs::read(prefix.join(&artifact.name)).expect("written artifact"),
            artifact.bytes
        );
    }
    assert_eq!(
        std::fs::read(dir.join("code.bin")).expect("image"),
        expected.bytes
    );
    for artifact in &expected.artifacts {
        std::fs::remove_file(prefix.join(&artifact.name)).expect("remove human artifact");
    }
    let json = Command::new(env!("CARGO_BIN_EXE_asm198x"))
        .current_dir(&dir)
        .args([
            "--dialect",
            "sjasmplus",
            "input.asm",
            "--message-format=json",
            "--outprefix",
        ])
        .arg(&prefix)
        .output()
        .expect("JSON CLI");
    assert!(json.status.success());
    let value: serde_json::Value = serde_json::from_slice(&json.stdout).expect("JSON result");
    assert_eq!(value["artifacts"][0]["format"], "cspectmap");
    assert_eq!(value["artifacts"][1]["format"], "labelslist");
    for artifact in &expected.artifacts {
        assert_eq!(
            std::fs::read(prefix.join(&artifact.name)).expect("JSON writes artifact"),
            artifact.bytes
        );
    }
    assert!(!dir.join("native.map").exists());
    assert!(!dir.join("native.lbl").exists());
}

#[test]
#[ignore = "requires an installed SjASMPlus reference"]
fn maps_match_native_for_pages_constants_structures_and_options() {
    let cases = [
        BANKED.to_string(),
        " DEVICE ZXSPECTRUM48\n ORG $8000\ncode: nop\nvalue EQU 7\n CSPECTMAP <native.map>\n LABELSLIST <native.lbl>,1\n".into(),
        " DEVICE ZXSPECTRUMNEXT\n ORG $E010\n PAGE 10\nParent: db 1\n.local: db 2\nvalue EQU $E010\nsmall EQU 7\nlarge EQU $123456\nnegative EQU -1\n PAGE 20\n CSPECTMAP \"native.map\"\n LABELSLIST \"native.lbl\"\n".into(),
        " DEVICE ZXSPECTRUM48\n ORG $8000\ncode: nop\nvalue EQU 7\n CSPECTMAP\n LABELSLIST bare.lbl,1\n".into(),
        " DEVICE ZXSPECTRUM128\n STRUCT Pair\nfirst BYTE 1\nsecond BYTE 2\n ENDS\n ORG $C010\ninstance Pair\n CSPECTMAP \"native.map\"\n LABELSLIST \"native.lbl\"\n".into(),
        " ORG $8000\nflat: nop\n DEVICE ZXSPECTRUMNEXT\n CSPECTMAP \"old.map\"\n LABELSLIST \"old.lbl\"\nnext: nop\n DEVICE ZXSPECTRUM48\n CSPECTMAP \"native.map\"\n LABELSLIST \"native.lbl\"\n".into(),
    ];
    for (case, source) in cases.iter().enumerate() {
        let dir = scratch::dir(&format!("sjasm-symbols-{case}"));
        std::fs::write(dir.join("input.asm"), source).expect("source");
        let native = Command::new("sjasmplus")
            .current_dir(&dir)
            .args(["--nologo", "--raw=native.bin", "input.asm"])
            .output()
            .expect("native");
        assert!(
            native.status.success(),
            "case {case}: {}",
            String::from_utf8_lossy(&native.stderr)
        );
        let ours = assemble_sjasmplus(source).unwrap_or_else(|e| panic!("case {case}: {e}"));
        assert_eq!(
            ours.bytes,
            std::fs::read(dir.join("native.bin")).expect("bytes"),
            "case {case}"
        );
        for artifact in ours.artifacts {
            let native = std::fs::read_to_string(dir.join(&artifact.name))
                .unwrap_or_else(|e| panic!("case {case}: {}: {e}", artifact.name));
            assert_eq!(
                sorted(text(&artifact.bytes)),
                sorted(&native),
                "case {case}: {}",
                artifact.name
            );
        }
    }
}

/// The configured path an emulator-consumer test drives, or `None` — after
/// saying so — when it is unset. These tests prove an emulator reads what we
/// export; they need a probe this machine may not have. Growth runs every
/// ignored test and has no emulators, so an unset probe is a skip, as an
/// absent reference assembler is, rather than a failure.
fn probe(var: &str) -> Option<std::ffi::OsString> {
    let value = std::env::var_os(var);
    if value.is_none() {
        eprintln!("SKIP: {var} not set");
    }
    value
}

#[test]
#[ignore = "requires CSPECT_SYMBOL_PROBE (see support/cspect)"]
fn cspect_consumes_our_generated_map() {
    let (Some(probe_dll), Some(cspect)) = (probe("CSPECT_SYMBOL_PROBE"), probe("CSPECT_EXE"))
    else {
        return;
    };
    let dir = scratch::dir("cspect-symbols");
    let ours = assemble_sjasmplus(BANKED).expect("assembly");
    let map = dir.join("ours.map");
    std::fs::write(&map, &ours.artifacts[0].bytes).expect("map");
    let result = Command::new("dotnet")
        .arg(probe_dll)
        .arg(cspect)
        .arg(map)
        .output()
        .expect("consumer");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
#[ignore = "requires UNREAL_SYMBOL_PROBE (see docs/sjasmplus-symbol-exports.md)"]
fn unrealspeccy_consumes_our_generated_labels() {
    let Some(unreal) = probe("UNREAL_SYMBOL_PROBE") else {
        return;
    };
    let dir = scratch::dir("unreal-symbols");
    let ours = assemble_sjasmplus(BANKED).expect("assembly");
    let path = dir.join("ours.lbl");
    std::fs::write(&path, &ours.artifacts[1].bytes).expect("labels");
    let result = Command::new(unreal).arg(path).output().expect("consumer");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stdout)
    );
}

/// Every kind of name a map lists, as SjASMPlus 1.24.0 writes it: structures
/// and what they embed, their instances wherever they are placed, and labels
/// local to a macro call.
#[test]
fn a_map_lists_structures_instances_and_macro_labels_as_sjasmplus_does() {
    let source = "\
\x20device zxspectrumnext\n\
\x20org $8000\n\
\x20struct In\n\
x byte\n\
\x20ends\n\
\x20struct S,2\n\
f byte\n\
i In\n\
g word\n\
\x20ends\n\
s: S 1,{2},3\n\
.loc nop\n\
v S = $4000\n\
w: S\n\
q: ds 4\n\
\x20org $c000\n\
r S\n\
t: equ s.f\n\
u: = s.f\n\
1: nop\n\
\x20jr 1b\n\
\x20module mm\n\
z: S\n\
\x20struct T\n\
n byte\n\
\x20ends\n\
\x20endmodule\n\
\x20macro mac\n\
.p nop\n\
.j S\n\
\x20endm\n\
\x20mac\n\
y: mac\n\
\x20cspectmap \"k.map\"\n\
";
    let result = assemble_sjasmplus(source).expect("assembly");
    assert_eq!(
        text(&result.artifacts[0].bytes),
        "\
0000C010 00000010 00 0>J\n\
0000C012 00000012 00 0>J@F\n\
0000C014 00000014 00 0>J@G\n\
0000C013 00000013 00 0>J@I\n\
0000C013 00000013 00 0>J.I@X\n\
0000C00F 0000000F 00 0>P\n\
0000C017 00000017 00 1>J\n\
0000C019 00000019 00 1>J@F\n\
0000C01B 0000001B 00 1>J@G\n\
0000C01A 0000001A 00 1>J@I\n\
0000C01A 0000001A 00 1>J.I@X\n\
0000C016 00000016 00 1>P\n\
00000001 00000001 04 IN\n\
00000000 00000000 04 IN@X\n\
00000006 00000006 04 S\n\
00000002 00000002 04 S@F\n\
00000004 00000004 04 S@G\n\
00000003 00000003 04 S@I\n\
00000003 00000003 04 S.I@X\n\
00000001 00000001 04 MM.T\n\
00000000 00000000 04 MM.T@N\n\
0000C009 00000009 00 MM.Z\n\
0000C00B 0000000B 00 MM.Z@F\n\
0000C00D 0000000D 00 MM.Z@G\n\
0000C00C 0000000C 00 MM.Z@I\n\
0000C00C 0000000C 00 MM.Z.I@X\n\
0000800D 0000800D 00 Q\n\
0000C000 00000000 00 R\n\
0000C002 00000002 00 R@F\n\
0000C004 00000004 00 R@G\n\
0000C003 00000003 00 R@I\n\
0000C003 00000003 00 R.I@X\n\
00008000 00008000 00 S\n\
00008002 00008002 00 S@F\n\
00008004 00008004 00 S@G\n\
00008003 00008003 00 S@I\n\
00008003 00008003 00 S.I@X\n\
00008006 00008006 00 S@LOC\n\
00008002 00000002 01 T\n\
00008002 00000002 02 U\n\
00004000 00014000 00 V\n\
00004002 00014002 00 V@F\n\
00004004 00014004 00 V@G\n\
00004003 00014003 00 V@I\n\
00004003 00014003 00 V.I@X\n\
00008007 00008007 00 W\n\
00008009 00008009 00 W@F\n\
0000800B 0000800B 00 W@G\n\
0000800A 0000800A 00 W@I\n\
0000800A 0000800A 00 W.I@X\n\
0000C016 00000016 00 Y\n\
"
    );
}
