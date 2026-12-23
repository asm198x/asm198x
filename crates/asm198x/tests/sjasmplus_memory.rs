//! `{address}`, against what SjASMPlus 1.24.0 gave each program with `--raw`:
//! its bytes, the files it wrote and its warnings, or the start of its first
//! error.

use asm198x::assemble_sjasmplus_files;
use asm198x::source::MemoryLoader;

/// A program, its bytes and the files it writes in hex, its bytes being the
/// file with no name, and its warnings by line.
type Measured = (
    &'static str,
    &'static [(&'static str, &'static str)],
    &'static [(usize, &'static str)],
);

const WRITES: &[Measured] = &[
    (
        " device zxspectrum48\n org $8000\na: db 1,2\n dw {a},{b a}\n",
        &[("", "010201020100")],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n dw {a},{b a}\na: db 1,2\n",
        &[("", "000000000102")],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\na: db 1\na2: db 2\n dw {a}+1\n db {b a}*2\n",
        &[("", "0102020202")],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\na: db 1,2\n db {ba}\nba equ a\n",
        &[("", "010201")],
        &[(4, "value 0x201 is truncated to 8bit value: 0x01")],
    ),
    (
        " device zxspectrum48\n org $8000\na: db 1,2\n db {B a}\n",
        &[("", "010201")],
        &[],
    ),
    (
        " device zxspectrum48\n dw {$5c00},{23606}\n",
        &[("", "ff00003c")],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\na: db 5,0\n if {a}=5\n db 9\n endif\n",
        &[("", "050009")],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\na: db 5,0\n if {b a}=5\n db 9\n else\n db 8\n endif\n",
        &[("", "050009")],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\na: db 5,0\nx = {b a}\n org a\n db x+1\n org $8010\n db {b a},x\n",
        &[("", "0500060605")],
        &[
            (
                5,
                "ORG does not pad output file to reach target address, bytes skipped: -2",
            ),
            (
                7,
                "ORG does not pad output file to reach target address, bytes skipped: 15",
            ),
        ],
    ),
    (
        " device zxspectrum48\n org $8000\na: db 5,0\n dup {b a}\n db 1\n edup\n",
        &[("", "05000101010101")],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\na: db 1,2,3\n ld a,({a})\n ld hl,{a+1}\n",
        &[("", "0102033a0102210203")],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n disp $4000\na: db 7,8\n dw {a},{$8000}\n ent\n",
        &[("", "070800000708")],
        &[],
    ),
    (
        " device zxspectrum128\n org $c000\n page 1\na: db 1\n page 3\n org $c000\n db 3\n page 1\n db {b $c000}\n",
        &[("", "010301")],
        &[(
            6,
            "ORG does not pad output file to reach target address, bytes skipped: -1",
        )],
    ),
    (
        " device zxspectrum48\n org $8000\na: ds 3,7\n dw {a}\n org $8001\n db 9\n dw {a}\n",
        &[("", "0707070707090709")],
        &[(
            5,
            "ORG does not pad output file to reach target address, bytes skipped: -4",
        )],
    ),
    (
        " device zxspectrum48\n org $8000\nx equ {b a}\na: db 4\n db x\n",
        &[("", "0400")],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\na: db {b a}+1\n",
        &[("", "01")],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\na: db {b a}+1\nb: db {b b}+1\n db {b a}\n",
        &[("", "010101")],
        &[],
    ),
    (
        " device zxspectrum48,$7fff\n org $8000\n dw {$5cb2},{$5c3d},{$7ffc}\n",
        &[("", "ff7ffc7f0313")],
        &[],
    ),
    (
        " device zxspectrumnext\n mmu 6 n,20,$dffe\n db 1,2,3,4\n mmu 7,20\n db {b $fffe},{b $ffff},{b $e000}\n mmu 7,21\n db {b $e000}\n",
        &[("", "0102030401020003")],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\na: db 1,2\n device zxspectrum128\n org $8000\n db {b $8000}\n device ZXSPECTRUM48\n org $9000\n db {b $8000}\n",
        &[("", "01020001")],
        &[
            (
                5,
                "ORG does not pad output file to reach target address, bytes skipped: -2",
            ),
            (
                8,
                "ORG does not pad output file to reach target address, bytes skipped: 4095",
            ),
        ],
    ),
    (
        " device zxspectrum48\n org $8000\ngo: call sub\n jr go\nsub: ld hl,sub\n dw {go},{go+1},{go+3},{sub+1}\n",
        &[("", "cd058018fb210580cd05058018fb0580")],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\na: db 1,2,3\n align 8,9\n db {b $8004}\n align 16\n db {b $800b}\n",
        &[("", "0102030909090909090000000000000000")],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\nsum = 0\na: db 1,2,3,4\np = a\n dup 4\nsum = sum+{b p}\np = p+1\n edup\n db sum\n",
        &[("", "010203040a")],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\na: db 5,6\n ds 3\n org $8000\n ds 2\n dw {a}\n",
        &[("", "050600000000000000")],
        &[(
            5,
            "ORG does not pad output file to reach target address, bytes skipped: -5",
        )],
    ),
    (
        " device zxspectrum48\n org $8000\na: db 5,6\n if {b a}=5\n db {b a+1}\n endif\n",
        &[("", "050606")],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\nn: ld a,{b n+1}\n ld (ix+{b n}),{b n}\n",
        &[("", "3e00dd363e3e")],
        &[],
    ),
];

const REFUSED: &[(&str, &str)] = &[
    (
        " device zxspectrum48\n org $8000\na: db 1,2\n dw {$ffff}\n",
        "Address in {..} must fetch bytes from 0x0000..0xFFFF range",
    ),
    (
        " device zxspectrum48\n org $8000\na: db 1,2\n dw {$10000}\n",
        "Address in {..} must fetch bytes from 0x0000..0xFFFF range",
    ),
    (
        " device zxspectrum48\n org $8000\na: db 1,2\n dw {-1}\n",
        "Address in {..} must fetch bytes from 0x0000..0xFFFF range",
    ),
    (
        " device zxspectrum48\n org $8000\na: db 1,2,3\n assert {b a}==1\n assert {b a+1}==9\n",
        "[ASSERT] Assertion failed",
    ),
    (
        " device zxspectrum48\n org $8000\na: db 1,2\n db {b nope}\n",
        "Label not found",
    ),
    (" org $8000\n db {b $8000}\n", "Syntax error"),
];

fn assemble(program: &str) -> Result<asm198x::AssemblyResult, asm198x::MultiFileError> {
    assemble_sjasmplus_files(program, "p.asm", &MemoryLoader::new())
}

#[test]
fn memory_reads_match_sjasmplus() {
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
        let bytes = done.bytes.iter().map(|b| format!("{b:02x}")).collect();
        wrote.push((String::new(), bytes));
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
fn memory_reads_sjasmplus_refuses_are_refused() {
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

#[test]
fn a_read_written_wrongly_is_refused() {
    for read in ["{b(a)}", "{ b a }", "{a"] {
        let program = format!(" device zxspectrum48\n org $8000\na: db 1\n db {read}\n");
        assert!(assemble(&program).is_err(), "{read}");
    }
}
