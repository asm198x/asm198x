//! `HEXOUT`, `HEXEND`, `EXPORT` and `INCHOB`, against the files SjASMPlus
//! 1.24.0 wrote for each program.

use asm198x::assemble_sjasmplus_files;
use asm198x::source::MemoryLoader;

/// The name and text of each file a program writes, and its warnings.
type Built = (Vec<(String, String)>, Vec<String>);

fn build(program: &str) -> Result<Built, String> {
    let loader = MemoryLoader::new().text("i.inc", "b equ 3\n export b\n");
    let built = assemble_sjasmplus_files(program, "main.asm", &loader)
        .map_err(|failure| failure.error.message)?;
    let files = built.artifacts.into_iter();
    Ok((
        files
            .map(|file| (file.name, String::from_utf8(file.bytes).expect("text")))
            .collect(),
        built.warnings.into_iter().map(|w| w.message).collect(),
    ))
}

/// Asserts that `program` writes one file, `name`, holding `text`.
fn writes(program: &str, name: &str, text: &str) {
    let (files, _) = build(program).unwrap_or_else(|error| panic!("{program}: {error}"));
    assert_eq!(files, [(name.to_owned(), text.to_owned())], "{program}");
}

#[test]
fn hexout_writes_intel_hex() {
    for (program, text) in [
        (
            " hexout \"o\"\n org $1234\n db \"HEX only\",1,2,3,4,5,6,7,8,9,10\n org $3456\n db 1\n hexend\n",
            ":10123400484558206F6E6C790102030405060708BF\n:02124400090A95\n:013456000174\n\
             :0400000300000000F9\n:00000001FF\n",
        ),
        // The start: `HEXEND`'s own, none, and `END`'s.
        (
            " hexout \"o\"\n db 1\n hexend $1234\n",
            ":0100000001FE\n:0400000300001234B3\n:00000001FF\n",
        ),
        (
            " hexout \"o\"\n db 1\n hexend -1\n",
            ":0100000001FE\n:00000001FF\n",
        ),
        (" hexout \"o\"\n db 1\n", ":0100000001FE\n:00000001FF\n"),
        (
            " hexout \"o\"\n db 1\n end $55\n",
            ":0100000001FE\n:0400000300000055A4\n:00000001FF\n",
        ),
        // The address a byte is assembled for, not where `DISP` puts it.
        (
            " hexout \"o\"\n disp $8000\n db 1,2\n ent\n db 3\n",
            ":0280000001027B\n:0100020003FA\n:00000001FF\n",
        ),
        (
            " hexout \"o\"\n db 1\n hexend\n hexout \"o\"\n db 2\n hexend\n",
            ":0100010002FC\n:0400000300000000F9\n:00000001FF\n",
        ),
        // `MMU` with `n` goes back to the slot's start, but in the middle of a
        // line it does so a byte late.
        (
            " device zxspectrum48\n mmu 2 n,0\n org $bfff\n hexout \"o\"\n db 1\n db 2\n db 3\n",
            ":01BFFF000140\n:02800000020379\n:00000001FF\n",
        ),
        (
            " device zxspectrum48\n mmu 2 n,0\n org $bfff\n hexout \"o\"\n db 1,2,3\n",
            ":02BFFF0001023D\n:01800100037B\n:00000001FF\n",
        ),
    ] {
        writes(program, "o", text);
    }
}

#[test]
fn a_hex_file_is_opened_and_closed_once() {
    for (program, message) in [
        (
            " hexout \"o\"\n hexout \"p\"\n",
            "HEX output is already active, can't open for file: p",
        ),
        (" hexend\n", "[HEXEND] HEX output was not active"),
        (
            " hexout \"o\"\n hexend 70000\n",
            "[HEXEND] Invalid address: 70000",
        ),
        (
            " hexout \"o\"\n hexend -2\n",
            "[HEXEND] Invalid address: -2",
        ),
    ] {
        let error = build(program).expect_err(program);
        assert!(error.contains(message), "{program}: {error}");
    }
}

#[test]
fn export_lists_labels_as_they_are_written() {
    writes(
        " module m\nx: nop\n export x\n endmodule\n export m.x\n export y\ny equ -1\n",
        "main.exp",
        "x: EQU 0x00000000\nm.x: EQU 0x00000000\ny: EQU 0xFFFFFFFF\n",
    );
    // The file with the first `EXPORT` in it names the export file.
    writes(
        " include \"i.inc\"\n export b\n",
        "i.exp",
        "b: EQU 0x00000003\nb: EQU 0x00000003\n",
    );
    let (_, warnings) = build("b equ 1\n export b\n export b\n").expect("a program");
    assert_eq!(
        warnings,
        ["[EXPORT] Filename for exportfile was not indicated. Output will be in: main.exp"]
    );
    let error = build(" export zz\n").expect_err("no such label");
    assert!(error.contains("Label not found: zz"), "{error}");
}

#[test]
fn an_export_does_not_make_its_label_used() {
    writes(
        "l: nop\n output \"o\"\n ifused l\n db \"used\"\n else\n db \"no\"\n endif\n outend\n",
        "o",
        "no",
    );
    let (files, _) = build(
        "l: nop\n output \"o\"\n ifused l\n db \"used\"\n else\n db \"no\"\n endif\n outend\n export l\n",
    )
    .expect("a program");
    assert_eq!(files[0], ("o".to_owned(), "no".to_owned()));
}
