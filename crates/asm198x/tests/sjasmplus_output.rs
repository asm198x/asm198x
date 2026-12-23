//! `OUTPUT`, `OUTEND`, `SIZE`, `FPOS`, `TAPOUT` and `TAPEND`, against what
//! SjASMPlus 1.24.0 gave each program with `--raw`: the files it wrote and
//! its warnings, or the start of its first error.

use asm198x::assemble_sjasmplus_files;
use asm198x::source::MemoryLoader;

/// A program, the files it writes in hex, and its warnings by line.
type Measured = (
    &'static str,
    &'static [(&'static str, &'static str)],
    &'static [(usize, &'static str)],
);

const WRITES: &[Measured] = &[
    (
        " db 1\n output \"a\"\n db 2,3\n outend\n db 4\n",
        &[("a", "0203")],
        &[],
    ),
    (" output a.bin\n db 1\n", &[("a.bin", "01")], &[]),
    (
        " output \"a\"\n db 1\n output \"b\"\n db 2\n outend\n outend\n",
        &[("a", "01"), ("b", "02")],
        &[],
    ),
    (" output\n db 1\n", &[("p.out", "01")], &[]),
    (
        " output \"a\"\n db 1\n outend\n output\n db 2\n",
        &[("a", "02")],
        &[],
    ),
    (" outend\n", &[], &[]),
    (
        " output \"a\",t\n db 1\n outend\n output \"a\",a\n db 2\n outend\n output \"a\",r\n db 3\n outend\n",
        &[("a", "0302")],
        &[],
    ),
    (" output \"a\"\n size 4\n db 1\n", &[("a", "01000000")], &[]),
    (
        " size 4\n output \"a\"\n db 1\n outend\n output \"b\"\n db 2\n",
        &[("a", "01000000"), ("b", "02")],
        &[],
    ),
    (" output \"a\"\n size -1\n db 1\n", &[("a", "01")], &[]),
    (
        " output \"a\"\n db 1,2,3,4\n fpos 1\n db 9\n fpos -1\n db 8\n fpos +2\n db 7\n",
        &[("a", "0108030407")],
        &[],
    ),
    (" fpos 1\n db 1\n", &[], &[]),
    (
        " output \"a\"\n org $8000\n db 1\n org $9000\n db 2\n",
        &[("a", "0102")],
        &[(
            4,
            "ORG does not pad output file to reach target address, bytes skipped: 4095",
        )],
    ),
    (
        " org $8000\n db 1\n output \"a\"\n org $9000\n db 2\n org $a000\n db 3\n outend\n org $b000\n db 4\n",
        &[("a", "0203")],
        &[(
            6,
            "ORG does not pad output file to reach target address, bytes skipped: 4095",
        )],
    ),
    (
        " output \"a\"\n org $8000\n db 1\n org $9000\n db 2\n outend\n org $a000\n",
        &[("a", "0102")],
        &[(
            4,
            "ORG does not pad output file to reach target address, bytes skipped: 4095",
        )],
    ),
    (" tapend\n", &[], &[]),
    (
        " output \"a\"\n ds 3\n align 4\n ds 2,255\n disp 5\n dw $\n ent\n",
        &[("a", "00000000ffff0500")],
        &[],
    ),
    (" output \"a\"\n", &[("a", "")], &[]),
    (
        " output \"a\" ; hi\nx: outend\n.outend\n .output \"b\"\n db 1\n",
        &[("a", ""), ("b", "01")],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n output \"a\"\n db 1\n outend\n savebin \"a2\",$8000,1\n",
        &[("a", "01"), ("a2", "01")],
        &[],
    ),
    (" output <a>\n db 1\n", &[("a", "01")], &[]),
    (
        " output \"a\"\n db 1\n ds -1\n db 2\n",
        &[("a", "0102")],
        &[(3, "Negative BLOCK moves PC backwards")],
    ),
    (
        " output \"a\"\n db 1,2\n fpos 5\n db 3\n",
        &[("a", "010200000003")],
        &[],
    ),
    (
        " output \"a\"\n size 3\n db 1,2\n fpos 0\n db 3\n",
        &[("a", "0302")],
        &[],
    ),
    (
        " output \"a\"\n if 0\n output \"b\"\n endif\n db 1\n",
        &[("a", "01")],
        &[],
    ),
    (
        " output \"a\"\n dup 2\n db 1\n output \"b\"\n edup\n",
        &[("a", "01"), ("b", "")],
        &[],
    ),
    (
        " output \"a\"\n db 1,2\n outend\n tapout \"a\"\n db 1,2,3\n tapend\n tapout \"a\",0\n db 4\n",
        &[("a", "01020500ff010203ff0300000404")],
        &[],
    ),
    (
        " output \"a\"\n db 1,2,3\n outend\n output \"a\",r\n db 9\n outend\n output \"a\",a\n fpos 1\n db 8\n",
        &[("a", "090803")],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2\n savebin \"a\",$8000,2\n output \"a\",a\n db 3\n",
        &[("a", "010203")],
        &[],
    ),
    (
        " output \"a\"\n db 1\n disp $4000\n dw $\n ent\n dw $\n",
        &[("a", "0100400300")],
        &[],
    ),
    (
        " output \"a\"\n ld a,1\n ld hl,x\nx: ret\n",
        &[("a", "3e01210500c9")],
        &[],
    ),
    (
        " output \"a\"\n db 1\n outend\n tapout \"a\"\n org $9000\n db 1\n org $9100\n db 2\n",
        &[("a", "010400ff0102fc")],
        &[(
            7,
            "ORG does not pad output file to reach target address, bytes skipped: 255",
        )],
    ),
    (
        " output \"a\"\n db 1\n outend\n org $9000\n db 1\n org $9100\n db 2\n",
        &[("a", "01")],
        &[(
            6,
            "ORG does not pad output file to reach target address, bytes skipped: 255",
        )],
    ),
];

const REFUSED: &[(&str, &str)] = &[
    (
        " output \"a\",x\n db 1\n",
        "[OUTPUT] Invalid <mode> (valid modes",
    ),
    (
        " output \"a\",\n db 1\n",
        "[OUTPUT] Invalid <mode> (valid modes",
    ),
    (
        " output \"a\"\n size 1\n db 1,2\n",
        "File exceeds 'size' by: 1",
    ),
    (
        " output \"a\"\n size 4\n size 5\n db 1\n",
        "[SIZE] Different size than previous: 4",
    ),
    (" size\n", "[SIZE] Syntax error in <filesize>"),
    (" output \"a\" junk\n db 1\n", "Unexpected"),
    (" output \"a\",TT\n db 1\n", "Unexpected"),
    (
        " output \"a\"\n db 1,2\n fpos -5\n db 3\n",
        "File seek error (FPOS)",
    ),
    (
        " opt --syntax=w\n output \"a\"\n db 1\n org $9000\n db 2\n",
        "ORG does not pad output file to reach target address, bytes skipped: 36863",
    ),
    (
        " output \"a\"\n db 1\n outend\n tapout \"a\"\n ds 65534\n",
        "Tape block exceeds maximal size",
    ),
];

fn assemble(program: &str) -> Result<asm198x::AssemblyResult, asm198x::MultiFileError> {
    assemble_sjasmplus_files(program, "p.asm", &MemoryLoader::new())
}

#[test]
fn files_opened_by_the_source_match_sjasmplus() {
    for (program, files, warnings) in WRITES {
        let done = assemble(program).unwrap_or_else(|e| panic!("{program}: {}", e.error.message));
        let mut wrote: Vec<(String, String)> = done
            .artifacts
            .iter()
            .map(|a| {
                let hex = a.bytes.iter().map(|b| format!("{b:02x}")).collect();
                (a.name.clone(), hex)
            })
            .collect();
        wrote.sort();
        let expected: Vec<(String, String)> = files
            .iter()
            .map(|(name, bytes)| ((*name).to_owned(), (*bytes).to_owned()))
            .collect();
        assert_eq!(wrote, expected, "{program}");
        let given: Vec<_> = done
            .warnings
            .iter()
            .map(|w| (w.line, w.message.as_str()))
            .collect();
        assert_eq!(given, *warnings, "{program}");
    }
}

#[test]
fn files_sjasmplus_refuses_are_refused() {
    for (program, message) in REFUSED {
        let Err(refused) = assemble(program) else {
            panic!("{program} is not refused");
        };
        let given = refused.error.message;
        assert!(
            given.starts_with(message),
            "{program}: {given} is not {message}"
        );
    }
}

/// SjASMPlus goes on with a file that was there before. This never writes
/// over a file it reads, so it says so at the directive's own line.
#[test]
fn a_file_from_outside_the_program_is_refused_where_it_is_named() {
    for (program, word) in [
        (" nop\n output \"old\",a\n", "OUTPUT"),
        (" nop\n output \"old\",r\n nop\n", "OUTPUT"),
        (" nop\n tapout \"old\"\n nop\n", "TAPOUT"),
    ] {
        let Err(refused) = assemble(program) else {
            panic!("{program} is not refused");
        };
        assert_eq!(
            refused.error.message,
            format!("`{word}` onto a file this program did not write itself is not supported yet")
        );
        assert_eq!(refused.error.line, 2, "{program}");
    }
}
