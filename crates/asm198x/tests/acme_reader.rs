//! What Asm198x reads of ACME through `lang198x-acme`. The bytes and refusals
//! are ACME 0.97's.

use asm198x::source::MemoryLoader;
use asm198x::{assemble_acme, assemble_acme_bytes, assemble_acme_files, directives};

fn bytes(source: &str) -> Vec<u8> {
    let source = format!("*=$1000\n{source}\n");
    assemble_acme(&source)
        .unwrap_or_else(|error| panic!("{source}: {error}"))
        .bytes
}

#[test]
fn values_are_acmes_own() {
    for (source, want) in [
        ("!byte 7/2.0+0.5, int(100*sin(1))", &[4, 0x54][..]),
        (
            "l=[1,2,\"ab\"]\n!byte len(l), l[1]\n!text l[2]",
            &[3, 2, 0x61, 0x62],
        ),
        ("!text \"a\\nb\"", &[0x61, 0x0a, 0x62]),
        ("!byte 16 >>> 1", &[8]),
        ("!text \"a\" + \"b\"", &[0x61, 0x62]),
    ] {
        assert_eq!(bytes(source), want, "{source}");
    }
}

#[test]
fn a_cheap_label_belongs_to_the_label_before_it() {
    assert_eq!(
        bytes("x nop\n@a nop\n jmp @a\ny nop\n@a nop\n jmp @a"),
        [0xea, 0xea, 0x4c, 1, 0x10, 0xea, 0xea, 0x4c, 6, 0x10]
    );
}

#[test]
fn a_macro_can_use_itself() {
    let source = "!macro m v { !if v > 0 { !byte v\n +m v-1\n } }\n+m 3";
    assert_eq!(bytes(source), [3, 2, 1]);
}

/// ACME reads the `a` as a symbol, so source with it does not build in ACME.
#[test]
fn an_accumulator_is_not_written() {
    let error = assemble_acme("*=$1000\n asl a\n").expect_err("no symbol `a`");
    assert_eq!(error.message, "`a` has no value yet");
    assert_eq!(bytes(" asl"), [0x0a]);
}

/// ACME's names for these are not the ones that the opcode tables use.
#[test]
fn acmes_other_names_for_instructions_are_known() {
    for (source, want) in [
        ("!cpu 6510\n asr #1\n alr #1", &[0x4b, 1, 0x4b, 1][..]),
        (
            "!cpu 65816\n cop $12\n jsl $123456\n wdm",
            &[2, 0x12, 0x22, 0x56, 0x34, 0x12, 0x42],
        ),
    ] {
        assert_eq!(bytes(source), want, "{source}");
    }
}

#[test]
fn source_is_bytes_and_not_always_utf_8() {
    let loader = MemoryLoader::new()
        .source_bytes("part.a", b"!text \"\xe8\"\n".to_vec())
        .source_bytes("table.bin", (0..=255).rev().collect());
    let source = b"*=$1000\n!text \"\xe9\"\n!src \"part.a\"\n".to_vec();
    let result = assemble_acme_bytes(&source, "main.a", &loader).expect("bytes");
    assert_eq!(result.bytes, [0xe9, 0xe8]);
}

#[test]
fn a_character_table_can_come_from_a_file() {
    let loader = MemoryLoader::new().binary("table.bin", (0..=255).rev().collect::<Vec<u8>>());
    let source = "*=$1000\n!ct \"table.bin\" { !text \"a\" }\n!text \"a\"\n";
    let result = assemble_acme_files(source, "main.a", &loader).expect("a table");
    assert_eq!(result.bytes, [0x9e, 0x61]);
}

/// `--sym` and the debug information have these too, as ACME's symbol list does.
#[test]
fn symbols_have_the_value_they_end_with() {
    let result = assemble_acme("*=$1000\n!set n = 1\n!set n = 2\nhere nop\n").expect("symbols");
    assert_eq!(result.symbols.get("n"), Some(&2));
    assert_eq!(result.symbols.get("here"), Some(&0x1000));
}

/// An error in a macro says where the macro is used, and where it is made.
#[test]
fn an_error_in_a_macro_has_both_places() {
    let source = "*=$1000\n!macro m v {\n lda #v\n}\n+m 300\n";
    let error = assemble_acme(source).expect_err("too big");
    let span = error.span.expect("a place");
    assert_eq!((span.line, span.col), (5, 1));
    assert_eq!(span.expansion_frames.len(), 1);
}

/// The reference page lists every pseudo opcode that the reader has.
#[test]
fn the_declared_pseudo_opcodes_are_the_readers() {
    let surface = directives::surfaces()
        .into_iter()
        .find(|surface| surface.dialect == "acme")
        .expect("acme has a surface");
    let mut declared: Vec<String> = surface
        .directives
        .iter()
        .filter(|one| !matches!(one.category, directives::Category::RefusedByReference(_)))
        .flat_map(directives::Directive::spellings)
        .collect();
    declared.sort();
    let mut read: Vec<String> = lang198x_acme::pseudo_ops()
        .map(|one| format!("!{one}"))
        .collect();
    read.sort();
    assert_eq!(declared, read);
}
