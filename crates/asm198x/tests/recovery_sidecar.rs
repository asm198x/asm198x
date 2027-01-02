//! Recovery with a program's Debug198x sidecar: its names, and what its line
//! records settle about code and data.
use asm198x::debug198x::{DebugInfo, LineSpan, Section, Space, Symbol, SymbolKind};
use asm198x::{RecoveryOptions, assemble_acme, debug_info, recover_6502};

#[path = "support/scratch.rs"]
mod scratch;

fn build(source: &str) -> (Vec<u8>, DebugInfo) {
    let result = assemble_acme(source).expect("source assembles");
    let info = debug_info(&result, "6502", "acme", "program.a");
    (result.bytes, info)
}

/// The whole image marked as code, with its sidecar.
fn options(bytes: &[u8], info: &DebugInfo) -> RecoveryOptions {
    let origin = RecoveryOptions::origin_in(info).expect("one section");
    let mut options = RecoveryOptions::new(origin);
    options
        .code
        .push(u32::from(origin)..u32::from(origin) + bytes.len() as u32);
    options.debug = Some(info.clone());
    options
}

fn recover(source: &str) -> String {
    let (bytes, info) = build(source);
    let recovered = recover_6502(&bytes, &options(&bytes, &info)).expect("recovery");
    assert_eq!(
        assemble_acme(&recovered).expect("rebuild").bytes,
        bytes,
        "{recovered}"
    );
    recovered
}

fn has_line(source: &str, wanted: &str) -> bool {
    source
        .lines()
        .any(|line| line.split_whitespace().eq(wanted.split_whitespace()))
}

#[test]
fn labels_replace_generated_names_and_tables_stay_data() {
    let source = recover(
        "* = $c000\nstart ldx #0\nloop lda table,x\n sta buffer,x\n inx\n bne loop\n jmp start\n\
         table !byte $a9,$01,$60,$ea\nbuffer = $0400\n",
    );
    for line in [
        "start:",
        "loop:",
        "LDA table,X",
        "STA buffer,X",
        "BNE loop",
        "JMP start",
        "!byte $A9, $01, $60, $EA",
        "buffer = $0400",
    ] {
        assert!(has_line(&source, line), "{line} missing from:\n{source}");
    }
    assert!(!source.contains("l_c0"), "{source}");
}

#[test]
fn decoding_restarts_at_each_statement() {
    // Read straight through, $2C would swallow the instruction after it.
    let (bytes, info) = build("* = $c000\n !byte $2c\nskip lda #1\n rts\n");
    let source = recover_6502(&bytes, &options(&bytes, &info)).expect("recovery");
    assert!(has_line(&source, "!byte $2C"), "{source}");
    assert!(has_line(&source, "LDA #$01"), "{source}");
    let mut without = options(&bytes, &info);
    without.debug = None;
    let source = recover_6502(&bytes, &without).expect("recovery");
    assert!(!source.contains("LDA"), "{source}");
}

#[test]
fn alignment_gaps_are_data_and_the_readers_ranges_still_decide() {
    let (bytes, info) = build("* = $c000\n lda #1\n !align 7,0,$ea\n rts\n nop\n");
    let mut options = options(&bytes, &info);
    let source = recover_6502(&bytes, &options).expect("recovery");
    assert!(
        has_line(&source, "!byte $EA, $EA, $EA, $EA, $EA, $EA"),
        "{source}"
    );
    assert!(has_line(&source, "NOP"), "{source}");

    options.data.push(0xc009..0xc00a);
    let source = recover_6502(&bytes, &options).expect("recovery");
    assert!(!source.contains("NOP"), "{source}");

    options.code.clear();
    let source = recover_6502(&bytes, &options).expect("recovery");
    assert!(!source.contains("RTS"), "a sidecar marks no code: {source}");
}

#[test]
fn names_acme_cannot_read_are_respelled_beside_the_original() {
    let source = recover("* = $c000\n_x rts\n.x dex\n bne .x\n!zone other {\n.x inx\n bne .x\n}\n");
    for line in [
        "_x:",
        "_x_2: ; `.x` in the sidecar",
        "BNE _x_2",
        "other_1_x: ; `other@1.x` in the sidecar",
        "BNE other_1_x",
    ] {
        assert!(has_line(&source, line), "{line} missing from:\n{source}");
    }
}

#[test]
fn a_name_that_would_change_an_operand_is_respelled() {
    let (bytes, mut info) = build("* = $c000\nplace asl place\n rts\n");
    for (name, spelling) in [
        ("nop", "nop_"),
        ("not", "not_"),
        ("2nd", "_2nd"),
        ("", "_"),
        ("a b\n!byte 1", "a_b__byte_1"),
    ] {
        info.symbols[0].name = name.into();
        let source = recover_6502(&bytes, &options(&bytes, &info)).expect("recovery");
        assert!(has_line(&source, &format!("ASL {spelling}")), "{source}");
    }
}

#[test]
fn an_address_with_two_names_keeps_both() {
    let source = recover(
        "* = $c000\n jsr draw\n sta phase\n rts\ndraw\n.loop bne .loop\n rts\nstate\nphase !byte 0,0\n",
    );
    for line in [
        "draw:",
        "JSR draw",
        "BNE _loop",
        "state:",
        "phase:",
        "STA phase",
    ] {
        assert!(has_line(&source, line), "{line} missing from:\n{source}");
    }
}

#[test]
fn a_name_inside_an_instruction_is_defined_from_its_start() {
    let source = recover("* = $c000\n inc value\nvalue = * + 1\n lda #0\n rts\n");
    for line in ["INC value", "value = l_c003 + 1", "LDA #$00"] {
        assert!(has_line(&source, line), "{line} missing from:\n{source}");
    }
    // The definition moves with the code, which is why it isn't a number.
    let edited = source.replace("INC value", "NOP\n INC value");
    let bytes = assemble_acme(&edited).expect("edited").bytes;
    assert_eq!(bytes[..6], [0xea, 0xee, 0x05, 0xc0, 0xa9, 0x00]);
}

#[test]
fn a_constant_names_an_address_only_on_evidence() {
    let source = recover(
        "* = $c000\nBORDER = $d020\nPAPER = $d021\nINK = $d021\nCOUNT = 160\nLIMIT = $c001\n\
         lda #COUNT\n sta BORDER\n sta PAPER\n rts\n",
    );
    for line in [
        "STA BORDER",
        "STA $D021",
        "LDA #$A0",
        "COUNT = $A0",
        "INK = $D021",
        // Nothing uses this address, so it stays a number.
        "LIMIT = $C001",
    ] {
        assert!(has_line(&source, line), "{line} missing from:\n{source}");
    }
}

#[test]
fn the_readers_name_wins_over_the_sidecars() {
    let (bytes, info) = build("* = $c000\nfirst jsr second\n rts\nsecond rts\n");
    let mut options = options(&bytes, &info);
    options.labels.insert(0xc000, "second".into());
    let source = recover_6502(&bytes, &options).expect("recovery");
    for line in [
        "second:",
        "JSR second_2",
        "second_2: ; `second` in the sidecar",
    ] {
        assert!(has_line(&source, line), "{line} missing from:\n{source}");
    }
    assert!(!source.contains("first"), "{source}");
}

#[test]
fn a_sidecar_for_something_else_is_refused() {
    let (bytes, info) = build("* = $c000\nstart lda #1\n rts\n");
    let refusal = |bytes: &[u8], change: &dyn Fn(&mut RecoveryOptions)| {
        let mut options = options(bytes, &info);
        change(&mut options);
        recover_6502(bytes, &options).expect_err("refused").message
    };
    let message = refusal(&bytes, &|o| {
        o.debug.as_mut().expect("sidecar").header.cpu = "z80".into();
    });
    assert!(message.contains("`z80` CPU"), "{message}");
    let message = refusal(&bytes, &|o| {
        o.debug.as_mut().expect("sidecar").header.format_version = "9".into();
    });
    assert!(message.contains("version 9"), "{message}");
    let message = refusal(&bytes[..2], &|_| {});
    assert!(message.contains("$C000:$C003"), "{message}");
    for origin in [0xbfff, 0xc001, 0x1000] {
        let message = refusal(&bytes, &|o| {
            o.origin = origin;
            o.code.clear();
        });
        assert!(message.contains("check the origin"), "{message}");
    }
}

#[test]
fn paged_and_unplaced_names_are_listed_not_guessed() {
    let (bytes, mut info) = build("* = $c000\nstart rts\n");
    info.sections.push(Section {
        id: 7,
        name: "bank7".into(),
        base: Some(0xc000),
        space: Some(Space::Paged { slot: 3, page: 7 }),
    });
    info.symbols.push(Symbol {
        name: "paged".into(),
        kind: SymbolKind::Label {
            section: 7,
            offset: 0,
            space: None,
        },
    });
    info.symbols.push(Symbol {
        name: "minus_one".into(),
        kind: SymbolKind::Const { value: u64::MAX },
    });
    let source = recover_6502(&bytes, &options(&bytes, &info)).expect("recovery");
    assert!(
        source.contains("16-bit value: paged, minus_one"),
        "{source}"
    );
}

#[test]
fn bytes_written_twice_stay_data() {
    let (bytes, mut info) = build("* = $c000\n lda #1\n rts\n");
    info.lines.push(LineSpan {
        file: "program.a".into(),
        line: 9,
        section: 0,
        offset: 1,
        length: 1,
    });
    let source = recover_6502(&bytes, &options(&bytes, &info)).expect("recovery");
    assert!(has_line(&source, "!byte $A9, $01"), "{source}");
    assert!(has_line(&source, "RTS"), "{source}");
}

fn cli(args: &[&str]) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_asm198x"))
        .args(args)
        .output()
        .expect("CLI")
}

#[test]
fn cli_takes_the_origin_from_the_sidecar() {
    let tmp = scratch::dir("recovery-sidecar");
    let (bytes, mut info) = build("* = $c000\nstart lda #1\n rts\n");
    let input = tmp.join("program.bin");
    let sidecar = tmp.join("program.debug198x");
    std::fs::write(&input, &bytes).expect("binary");
    std::fs::write(&sidecar, info.to_ndjson()).expect("sidecar");
    let input = input.to_str().expect("path");
    let sidecar_path = sidecar.to_str().expect("path");
    let base = ["disasm", "--recover", "--sidecar", sidecar_path, input];

    let result = cli(&[&base[..], &["--code", "0xc000:0xc003"]].concat());
    let message = String::from_utf8_lossy(&result.stderr).into_owned();
    assert!(result.status.success(), "{message}");
    assert!(message.contains("at $C000"), "{message}");
    assert!(!message.contains("every byte is data"), "{message}");
    let source = String::from_utf8(result.stdout).expect("source");
    assert!(
        source.contains("start:") && source.contains("LDA #$01"),
        "{source}"
    );

    let result = cli(&base);
    assert!(String::from_utf8_lossy(&result.stderr).contains("every byte is data"));

    // With two places for the bytes, the reader has to say.
    let mut second = info.lines[0].clone();
    second.section = 1;
    info.lines.push(second);
    std::fs::write(&sidecar, info.to_ndjson()).expect("sidecar");
    let result = cli(&base);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("--org"));

    std::fs::write(&sidecar, "not json").expect("sidecar");
    let result = cli(&base);
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
    assert!(String::from_utf8_lossy(&result.stderr).contains("not a debug sidecar"));
}
