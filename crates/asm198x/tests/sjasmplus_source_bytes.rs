//! Source that is not UTF-8, against what SjASMPlus 1.24.0 gave each program
//! with `--raw`. It reads source as bytes, so a string holds the bytes it was
//! written with.

use std::process::Command;

use asm198x::source::MemoryLoader;
use asm198x::{AssemblyResult, MultiFileError, assemble_sjasmplus_bytes};

mod support;

fn assemble(source: &[u8], loader: &MemoryLoader) -> Result<AssemblyResult, MultiFileError> {
    assemble_sjasmplus_bytes(source, "p.asm", loader)
}

fn bytes(source: &[u8], loader: &MemoryLoader) -> Vec<u8> {
    assemble(source, loader)
        .unwrap_or_else(|failed| panic!("{}: {failed}", source.escape_ascii()))
        .bytes
}

#[test]
fn a_string_keeps_the_bytes_it_was_written_with() {
    let programs: [(&[u8], &[u8]); 13] = [
        (b" db \"caf\xe9\",'\xe9'\n", b"caf\xe9\xe9"),
        (
            b" db \"\xe9\"+1\n ld a,\"\xe9\"\n dw \"\xe9\xc3\"\n",
            b"\xea\x3e\xe9\xc3\xe9",
        ),
        (b" db \"\xc3\xa9\xe9\"\n", b"\xc3\xa9\xe9"),
        (b" db \"\xa3\x7f\x80\xff\"\n", b"\xa3\x7f\x80\xff"),
        (b" db \"\xf4\x8f\xbe\x80\"\n", b"\xf4\x8f\xbe\x80"),
        (b" db \"\\\xe9\"\n", b"\\\xe9"),
        (b" dw \"abcd\xe9\"\n", b"\xe9\x64"),
        (
            b" dz \"\xe9\"\n dc \"a\xe9\"\n abyte 1 \"\xe9\"\n",
            b"\xe9\0a\xe9\xea",
        ),
        (b" define X \"\xe9\"\n db X\n", b"\xe9"),
        (b" macro mm a\n db a\n endm\n mm \"\xe9\"\n", b"\xe9"),
        (b" db 1 /* \xe9 */ , 2 // \xe9\n", b"\x01\x02"),
        (b" if \"\xe9\" == 233\n db 1\n endif\n", b"\x01"),
        (b"\xef\xbb\xbf db \"\xe9\"\n", b"\xe9"),
    ];
    for (source, expected) in programs {
        assert_eq!(
            bytes(source, &MemoryLoader::new()),
            expected,
            "{}",
            source.escape_ascii()
        );
    }
}

#[test]
fn an_included_file_is_read_as_bytes_too() {
    let loader = MemoryLoader::new().source_bytes("i.asm", b" db \"\xe9\"\n".to_vec());
    assert_eq!(bytes(b" include \"i.asm\"\n", &loader), b"\xe9");
}

#[test]
fn a_name_on_a_tape_keeps_its_bytes() {
    let programs: [(&[u8], &[u8]); 3] = [
        (
            b" device zxspectrum48\n savetap \"o\",CODE,\"caf\xe9\",$8000,3\n",
            b"\x03caf\xe9      \x03\0",
        ),
        (
            b" device zxspectrum48\n savetap \"o\",CODE,\"caf\xc3\xa9\",$8000,3\n",
            b"\x03caf\xc3\xa9     \x03\0",
        ),
        (
            b" device amstradcpc464\n savecdt empty \"o\"\n savecdt code \"o\",\"caf\xe9\",$8000,3\n",
            b"\x2ccaf\xe9\0\0\0\0\0\0\0\0\0\0\0\0\x01",
        ),
    ];
    for (source, expected) in programs {
        let done = assemble(source, &MemoryLoader::new())
            .unwrap_or_else(|failed| panic!("{}: {failed}", source.escape_ascii()));
        let tape = &done.artifacts[0].bytes;
        assert!(
            tape.windows(expected.len()).any(|part| part == expected),
            "{}: {}",
            source.escape_ascii(),
            tape.escape_ascii()
        );
    }
}

#[cfg(feature = "lua")]
#[test]
fn a_script_sees_the_bytes_and_gives_them_back() {
    let programs: [(&[u8], &[u8]); 5] = [
        (
            b" lua allpass\nsj.add_byte(string.byte(\"\xe9\"))\n endlua\n",
            b"\xe9",
        ),
        (
            b" lua allpass\n_pc(\"db '\xe9'\") -- \xe9\n endlua\n",
            b"\xe9",
        ),
        (
            b" lua allpass\nsj.add_byte(sj.calc(\"'\xe9'\"))\n endlua\n",
            b"\xe9",
        ),
        (
            b" lua allpass\nsj.insert_define(\"Q\", \"'\xe9'\")\n endlua\n db Q\n",
            b"\xe9",
        ),
        (
            b" define N \"\xe9\"\n lua allpass\nsj.add_byte(#sj.get_define(\"N\"))\n endlua\n",
            b"\x03",
        ),
    ];
    for (source, expected) in programs {
        assert_eq!(
            bytes(source, &MemoryLoader::new()),
            expected,
            "{}",
            source.escape_ascii()
        );
    }
}

#[test]
fn a_message_shows_the_character_and_its_column_in_bytes() {
    let failed =
        assemble(b" db \"\xe9\xe9\" : nop \xe9\n", &MemoryLoader::new()).expect_err("a stray byte");
    let message = failed.to_string();
    assert!(
        message.contains("'\u{e9}' is not allowed here"),
        "{message}"
    );
    let span = failed.error.span.expect("a place");
    assert_eq!((span.line, span.col), (1, 16));

    let shown = assemble(b" display \"\xe9\"\n db 1\n", &MemoryLoader::new()).expect("a program");
    assert_eq!(shown.warnings[0].message, "\u{e9}");
}

#[test]
fn a_long_line_is_measured_in_bytes() {
    let mut source = b" db 1 ; ".to_vec();
    source.extend([0xE9; 1500]);
    assert_eq!(bytes(&source, &MemoryLoader::new()), [1]);
}

#[test]
fn a_utf_16_file_is_refused_by_name() {
    let utf_16 = b"\xff\xfe \0".to_vec();
    let failed = assemble(&utf_16, &MemoryLoader::new()).expect_err("UTF-16");
    assert!(failed.to_string().contains("UTF16LE"), "{failed}");

    let loader = MemoryLoader::new().source_bytes("i.asm", utf_16);
    let failed = assemble(b" include \"i.asm\"\n", &loader).expect_err("UTF-16");
    let message = failed.to_string();
    assert!(
        message.contains("i.asm") && message.contains("UTF16LE"),
        "{message}"
    );
    // SjASMPlus never opens a file the program skips.
    let skipped = b" if 0\n include \"i.asm\"\n endif\n db 1\n";
    assert_eq!(bytes(skipped, &loader), [1]);
}

#[test]
fn the_command_line_reads_and_lists_files_as_bytes() {
    let dir = support::scratch::dir("sjasmplus-source-bytes-cli");
    let source = dir.join("p.asm");
    std::fs::write(&source, b" db \"\xe9\" ; \xa9\n include \"i.asm\"\n").expect("source");
    std::fs::write(dir.join("i.asm"), b" db \"\xe8\"\n").expect("included source");
    let out = dir.join("p.bin");
    let run = Command::new(env!("CARGO_BIN_EXE_asm198x"))
        .args(["--dialect", "sjasmplus", "--listing"])
        .arg(&source)
        .arg("-o")
        .arg(&out)
        .output()
        .expect("CLI");
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(std::fs::read(&out).expect("image"), b"\xe9\xe8");
    let listing = std::fs::read_to_string(dir.join("p.lst")).expect("listing");
    assert!(listing.contains("db \"\u{e9}\" ; \u{a9}"), "{listing}");
    assert!(listing.contains("db \"\u{e8}\""), "{listing}");
}

/// What SjASMPlus 1.24.0 made of each program. A line is changed after its
/// names are replaced, so text in a `DEFINE` is changed twice.
#[test]
fn encoding_changes_each_line_it_reads() {
    for (program, expected) in [
        (
            &b" db \"\xC0\"\n encoding \"dos\"\n db \"\xC0\"\n encoding win\n db \"\xC0\"\n"[..],
            &[0xC0, 0x80, 0xC0][..],
        ),
        (b" encoding \"DOS\" : db \"\xB8\xBF\"\n", &[0xF1, b' ']),
        (b" encoding \"dos\"\n define q \"\xC0\"\n db q\n", &[0xB0]),
        (b" define q \"\xC0\"\n encoding \"dos\"\n db q\n", &[0x80]),
        (
            b" encoding \"dos\"\n macro m a\n db a\n db \"\xC0\"\n endm\n m \"\xC0\"\n",
            &[0xB0, 0x80],
        ),
        (
            b" dup 2\n db \"\xC0\"\n encoding \"dos\"\n edup\n",
            &[0xC0, 0x80],
        ),
        // A structure's own lines are left as they are.
        (
            b" encoding \"dos\"\n struct s\na db \"\xC0\"\n ends\nx s\ny s \"\xC0\"\n",
            &[0xC0, 0x80],
        ),
        (" encoding \"dos\"\n db \"é\"\n".as_bytes(), &[0x83, 0xD8]),
    ] {
        let given = bytes(program, &MemoryLoader::new());
        assert_eq!(given, expected, "{}", program.escape_ascii());
    }
}

#[test]
fn encoding_takes_only_dos_and_win() {
    let wrong = "[ENCODING] Invalid argument (valid values: \"dos\" and \"win\"): ";
    for (given, message) in [
        ("\"Win\"", format!("{wrong}Win")),
        ("", wrong.to_owned()),
        ("\"dos", "No closing delimiter: \"".to_owned()),
        ("dos , 5", "Unexpected: , 5".to_owned()),
    ] {
        let source = format!(" encoding {given}\n");
        let refused = assemble(source.as_bytes(), &MemoryLoader::new()).err();
        let refused = refused.map(|failed| failed.error.message);
        assert_eq!(refused, Some(message), "{given}");
    }
}
