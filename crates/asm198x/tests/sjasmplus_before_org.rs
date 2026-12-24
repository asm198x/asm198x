//! Lines before a program's first `ORG`, against what SjASMPlus 1.24.0 gave each
//! program with `--raw`: they are at address 0 on, and their bytes and labels are
//! in the pages of a device's memory that hold it.

use asm198x::assemble_sjasmplus_files;
use asm198x::source::MemoryLoader;

/// A program, its bytes and the files it writes in hex, its bytes being the
/// file with no name, and its warnings by line.
type Measured = (
    &'static str,
    &'static [(&'static str, &'static str)],
    &'static [(usize, &'static str)],
);

const BEFORE: &[Measured] = &[
    (
        " device zxspectrum48\n db 1,2,3\n org $c000\n db 4\n savebin \"o\",0,4\n savebin \"q\",$c000,4\n",
        &[("", "01020304"), ("o", "01020300"), ("q", "04000000")],
        &[(
            3,
            "ORG does not pad output file to reach target address, bytes skipped: 49149",
        )],
    ),
    (
        " device zxspectrum48\n db 1,2,3\n org $c000\n savebin \"q\",$c000,4\n",
        &[("", "010203"), ("q", "00000000")],
        &[(
            3,
            "ORG does not pad output file to reach target address, bytes skipped: 49149",
        )],
    ),
    (
        " device zxspectrum48\na: db 1,2,3\n org $c000\nb: ds 1\n labelslist \"l\"\n",
        &[
            ("", "01020300"),
            ("l", "3a3030303020610a30303a3030303020620a"),
        ],
        &[(
            3,
            "ORG does not pad output file to reach target address, bytes skipped: 49149",
        )],
    ),
    (
        " device zxspectrum128\n page 3\na: nop\n org $c000\nb: nop\n labelslist \"l\"\n",
        &[
            ("", "0000"),
            ("l", "30373a3030303020610a30333a3030303020620a"),
        ],
        &[(
            4,
            "ORG does not pad output file to reach target address, bytes skipped: 49151",
        )],
    ),
    (
        " device zxspectrum48\n org 0\n db 1,2,3\n org $c000\n db 4\n savebin \"o\",0,4\n savebin \"q\",$c000,4\n",
        &[("", "01020304"), ("o", "01020300"), ("q", "04000000")],
        &[(
            4,
            "ORG does not pad output file to reach target address, bytes skipped: 49149",
        )],
    ),
    (
        " device zxspectrum48\n jr $\n org $c000\n jr $\n savebin \"o\",0,4\n",
        &[("", "18fe18fe"), ("o", "18fe0000")],
        &[(
            3,
            "ORG does not pad output file to reach target address, bytes skipped: 49150",
        )],
    ),
    (
        "a: jr $\n dw $\n org $c000\n dw a,$\n",
        &[("", "18fe0200000000c0")],
        &[(
            3,
            "ORG does not pad output file to reach target address, bytes skipped: 49148",
        )],
    ),
    (
        " align 4\n db 1\n align 4\n org $8001\n align 4\n db 1\n",
        &[("", "0100000000000001")],
        &[(
            4,
            "ORG does not pad output file to reach target address, bytes skipped: 32765",
        )],
    ),
    ("x equ $\n org $8000\n dw x,$\n", &[("", "00000080")], &[]),
    ("x equ 5\n org $8000\n db x\n", &[("", "05")], &[]),
    ("a:\n org $8000\n dw a\n", &[("", "0000")], &[]),
    (" org $8000\n db 1\n", &[("", "01")], &[]),
    (" db 1\n", &[("", "01")], &[]),
    (
        " device zxspectrum48\n org $8000\n db 1\n savebin \"o\",$8000,1\n",
        &[("", "01"), ("o", "01")],
        &[],
    ),
    (
        " disp $4000\n db 1\n dw $\n ent\n org $8000\n dw $\n",
        &[("", "0101400080")],
        &[(
            5,
            "ORG does not pad output file to reach target address, bytes skipped: 32765",
        )],
    ),
    (
        " output \"o\"\n db 1\n org $8000\n db 2\n",
        &[("", "0102"), ("o", "0102")],
        &[(
            3,
            "ORG does not pad output file to reach target address, bytes skipped: 32767",
        )],
    ),
    (" ds 0\n org $8000\n dw $\n", &[("", "0080")], &[]),
    (
        "a: align 4\nb: org $8001\n align 4\n db 1\n dw a,b\n",
        &[("", "0000000100000000")],
        &[],
    ),
    (
        " device zxspectrum128\na:\nb: ds 2\nc equ $4000\n org $8000\n db 1\n labelslist \"l\"\n",
        &[
            ("", "000001"),
            (
                "l",
                "30373a3030303020610a30373a3030303020620a30353a3030303020630a",
            ),
        ],
        &[(
            5,
            "ORG does not pad output file to reach target address, bytes skipped: 32766",
        )],
    ),
    (
        " device zxspectrum48\na:\nc equ $c000\n org $8000\n db 1\n labelslist \"l\"\n",
        &[("", "01"), ("l", "3a3030303020610a30303a3030303020630a")],
        &[],
    ),
    (
        " device zxspectrum128\n mmu 0,4\na: db 1\n org $8000\n db 1\n labelslist \"l\"\n savebin \"o\",0,1\n",
        &[("", "0101"), ("l", "30343a3030303020610a"), ("o", "01")],
        &[(
            4,
            "ORG does not pad output file to reach target address, bytes skipped: 32767",
        )],
    ),
    (
        " disp $100\na: db 1\n dw $\n ent\nb: dw $\n org $8000\n dw a,b\n",
        &[("", "010101030000010300")],
        &[(
            6,
            "ORG does not pad output file to reach target address, bytes skipped: 32763",
        )],
    ),
    (
        " device zxspectrum128\n page 3\na: db $$a\n labelslist \"l\"\n",
        &[("", "07"), ("l", "30373a3030303020610a")],
        &[],
    ),
    (
        " device zxspectrum128\na: db $$a\n labelslist \"l\"\n",
        &[("", "07"), ("l", "30373a3030303020610a")],
        &[],
    ),
    (
        " device zxspectrum128\n page 3\na: db $$a\n org $c000\nb: db $$b\n labelslist \"l\"\n",
        &[
            ("", "0703"),
            ("l", "30373a3030303020610a30333a3030303020620a"),
        ],
        &[(
            4,
            "ORG does not pad output file to reach target address, bytes skipped: 49151",
        )],
    ),
    (
        " device none\n device zxspectrum128\n page 3\na: db $$a\n org $c000\nb: db 1\n labelslist \"l\"\n",
        &[
            ("", "0701"),
            ("l", "30373a3030303020610a30333a3030303020620a"),
        ],
        &[(
            5,
            "ORG does not pad output file to reach target address, bytes skipped: 49151",
        )],
    ),
    (
        " device zxspectrum128\n page 3\na:\n org $4000\nb:\n org $8000\nc:\n org $c000\nd:\n page 4\ne:\n labelslist \"l\"\n",
        &[
            ("", ""),
            (
                "l",
                "30373a3030303020610a30353a3030303020620a30323a3030303020630a30333a3030303020640a30343a3030303020650a",
            ),
        ],
        &[],
    ),
    (
        " device zxspectrumnext\n mmu 6,20,$c000\n db 1\n dw $\n savebin \"a\",$c000,3\n",
        &[("", "0101c0"), ("a", "0101c0")],
        &[],
    ),
    (
        " DEVICE ZXSPECTRUMNEXT\n mmu 6 n,20,$dfff\n DEVICE ZXSPECTRUMNEXT\n db 1,2\n savebin \"o\",$c000,1\n",
        &[("", "0102"), ("o", "02")],
        &[],
    ),
    (
        " device zxspectrumnext\n db 7\n mmu 6,20,$c000\n db 1\n savebin \"a\",0,3\n savebin \"b\",$c000,2\n",
        &[("", "0701"), ("a", "070000"), ("b", "0100")],
        &[],
    ),
    (
        " device zxspectrumnext\na:\n mmu 6,20\n db 1\nb: dw $\n org $c000\n dw a,b\n savebin \"a\",0,3\n",
        &[("", "01010000000100"), ("a", "010100")],
        &[(
            6,
            "ORG does not pad output file to reach target address, bytes skipped: 49149",
        )],
    ),
];

fn assemble(program: &str) -> Result<asm198x::AssemblyResult, asm198x::MultiFileError> {
    assemble_sjasmplus_files(program, "p.asm", &MemoryLoader::new())
}

fn matches(programs: &[Measured]) {
    for (program, files, warnings) in programs {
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
fn lines_before_the_first_org_start_at_0() {
    matches(BEFORE);
}

/// Lines above the `ORG` that make no bytes leave the program starting there.
#[test]
fn a_program_starts_at_its_first_org_when_nothing_is_above_it() {
    for above in ["x equ 5\n", "a:\n", " device zxspectrum48\n", ""] {
        let done = assemble(&format!("{above} org $8000\n nop\n"))
            .unwrap_or_else(|e| panic!("{above}: {}", e.error.message));
        assert_eq!(done.origin, Some(0x8000), "{above}");
    }
}
