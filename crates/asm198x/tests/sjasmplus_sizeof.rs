//! `SIZEOF`, against what SjASMPlus 1.24.0 gave each program with `--raw`:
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
        "a: db 1,2\nb: db 3\n dw sizeof(a),sizeof(b)\n",
        &[("", "01020302000500")],
        &[],
    ),
    (" dw sizeof(a)\na: db 1,2,3\n", &[("", "0300010203")], &[]),
    (
        "a: db 1\n.l: db 2,3\n.m: db 4\nb: dw sizeof(a),sizeof(a.l),sizeof(a.m)\n",
        &[("", "01020304040002000100")],
        &[],
    ),
    (
        "a: db 1\n.l: db 2,3 :.:\n db 4 ::\n db 5\n dw sizeof(a),sizeof(a.l)\n",
        &[("", "010203040504000200")],
        &[],
    ),
    ("a: db 1\n dw sizeof a\nb:\n", &[("", "010300")], &[]),
    ("a: db 1\n dw sizeof (a)+1\nb:\n", &[("", "010400")], &[]),
    (
        "a equ 5\n dw sizeof(a)\n",
        &[("", "0000")],
        &[(1, "SIZEOF(...) this type of label is invalid, size is zero")],
    ),
    (
        "a = 5\n dw sizeof(a)\n",
        &[("", "0000")],
        &[(1, "SIZEOF(...) this type of label is invalid, size is zero")],
    ),
    (
        "a: db 1\n org $9000\n db 2\n dw sizeof(a)\n",
        &[("", "01020100")],
        &[(
            2,
            "ORG does not pad output file to reach target address, bytes skipped: 36863",
        )],
    ),
    (
        "a: db 1\n align 16\nb: dw sizeof(a)\n",
        &[("", "010000000000000000000000000000001000")],
        &[],
    ),
    (
        "a: db 1\n1: db 2\nb: dw sizeof(a)\n",
        &[("", "01020200")],
        &[],
    ),
    (
        "a: db 1\n module m\n db 2\n endmodule\n dw sizeof(a)\n",
        &[("", "01020100")],
        &[],
    ),
    (
        "a: db 1\n disp $4000\n db 2,3\n ent\n db 4\nb: dw sizeof(a)\n",
        &[("", "010203040400")],
        &[],
    ),
    (
        " org $8000\n disp $4000\na: db 2,3\nb:\n ent\n dw sizeof(a)\n",
        &[("", "02030200")],
        &[],
    ),
    (
        " macro m\n@n: db 1\n endm\na: m\n db 2\nb: dw sizeof(a),sizeof(n)\n",
        &[("", "010202000100")],
        &[],
    ),
    (
        " macro m\n org $9000\n endm\na: db 1\n m\n db 2\n dw sizeof(a)\n",
        &[("", "01020100")],
        &[
            (
                2,
                "There are labels in parent scope being SIZEOF-tracked at this point. Stopping their count here.",
            ),
            (
                2,
                "ORG does not pad output file to reach target address, bytes skipped: 36863",
            ),
        ],
    ),
    (
        " struct s\nx byte\ny word\n ends\nq s\n db 9\n dw sizeof(s),sizeof(q),sizeof(q.x),sizeof(s.y)\n",
        &[("", "000000090300030000000000")],
        &[],
    ),
    (
        "a: rept 3\n db 1\n endr\nb: dw sizeof(a)\n",
        &[("", "0101010300")],
        &[],
    ),
    (
        "a: ds 5\nb equ $\n db 1\nc: dw sizeof(a)\n",
        &[("", "0000000000010500")],
        &[],
    ),
    (
        "a: ds sizeof(a)+1\nb: dw sizeof(a)\n",
        &[("", "00000200")],
        &[(
            2,
            "Label has different value in pass 3: previous value 1 not equal 2",
        )],
    ),
    (
        "a: nop\n if sizeof(a)=1\n db 7\n endif\nb:\n",
        &[("", "0007")],
        &[(
            5,
            "Label has different value in pass 3: previous value 1 not equal 2",
        )],
    ),
    ("a: nop\nb:\n assert sizeof(a)==1\n", &[("", "00")], &[]),
    (
        "sizeof equ 5\n dw sizeof\n",
        &[("", "0500")],
        &[(
            1,
            "Label collides with one of the operator keywords, try capitalizing it or other name: sizeof",
        )],
    ),
    ("a: db 1\n end\n", &[("", "01")], &[]),
    ("a: db 1\n dw sizeof(a)\n", &[("", "010300")], &[]),
    (
        "a: ds 3\nx equ sizeof(a)\nb: dw x\n",
        &[("", "0000000300")],
        &[(
            2,
            "Label has different value in pass 3: previous value 0 not equal 3",
        )],
    ),
    (
        " device zxspectrumnext\n mmu 6 n,20,$dffe\na: ds 6\nb: dw sizeof(a)\n savebin \"o\",$c000,8\n",
        &[("", "0000000000000200"), ("o", "0000000002000000")],
        &[(
            3,
            "SIZEOF-tracking does not work across wrap-around. Stopping count here.",
        )],
    ),
    (
        " org $fffe\na: db 1,2,3\nb: dw sizeof(a)\n",
        &[("", "0102030300")],
        &[(2, "RAM limit exceeded 0x10000 by ORG")],
    ),
    (
        " module m\na: db 1\nb: dw sizeof(a),sizeof(m.a),sizeof(@m.a)\n endmodule\n",
        &[("", "01010001000100")],
        &[],
    ),
    (
        " macro m\n@n: db 1,2\n endm\n m\n macro k\n@o: db 3\n endm\n k\n dw sizeof(n),sizeof(o)\n",
        &[("", "01020302000100")],
        &[],
    ),
    (
        " macro m\n.l: db 1\n :.:\n db 2\n ::\n db 3\n dw sizeof(.l)\n endm\na: m\nb: dw sizeof(a)\n",
        &[("", "01020301000500")],
        &[],
    ),
    (
        "a: db 1\n module m\nc: db 2\n module n\nd: db 3\n endmodule\n db 4\n endmodule\n dw sizeof(a),sizeof(m.c),sizeof(m.n.d)\n",
        &[("", "01020304010001000100")],
        &[],
    ),
    (
        "x: module m\n db 1\n endmodule\n dw sizeof(x)\n",
        &[("", "010000")],
        &[],
    ),
    (
        " struct s\nx byte\n ends\na: db 1\nq s\n db 2\nb: dw sizeof(a),sizeof(q)\n",
        &[("", "01000203000100")],
        &[],
    ),
    (
        " macro m\n module z\n endmodule\n endm\na: db 1\n m\n db 2\nb: dw sizeof(a)\n",
        &[("", "01020100")],
        &[(
            2,
            "There are labels in parent scope being SIZEOF-tracked at this point. Stopping their count here.",
        )],
    ),
    (
        " org $fffe\n disp $fffe\na: ds 6\nb:\n ent\n dw sizeof(a)\n",
        &[("", "0000000000000600")],
        &[
            (3, "RAM limit exceeded 0x10000 by DISP"),
            (3, "RAM limit exceeded 0x10000 by ORG"),
            (6, "RAM limit exceeded 0x10004 by ORG"),
        ],
    ),
    (
        " device zxspectrumnext\n mmu 6,20,$c000\na: db 1\n mmu 7,21,$e000\n db 2\nb: dw sizeof(a)\n savebin \"o\",$e000,4\n",
        &[("", "01020100"), ("o", "02010000")],
        &[],
    ),
    (
        "a: db 1\n dw sizeof(a)+sizeof a*2\nb:\n",
        &[("", "010900")],
        &[],
    ),
    (
        "a: db 1\nsizeof: db 2\n dw sizeof+1\n",
        &[("", "01020200")],
        &[(
            2,
            "Label collides with one of the operator keywords, try capitalizing it or other name: sizeof",
        )],
    ),
    (".l: db 1\n.m: dw sizeof(.l)\n", &[("", "010100")], &[]),
    ("a: dw sizeof(a)\nb: db sizeof(b)\n", &[("", "020001")], &[]),
    (
        " org $8000\n disp $fffe\na: db 1,2\nb: db 3\nc:\n ent\n dw sizeof(a),sizeof(b)\n",
        &[("", "01020302000100")],
        &[(4, "RAM limit exceeded 0x10000 by DISP")],
    ),
    (
        " device zxspectrum48\n org $8000\n disp $fffe\na: db 1,2\n db 3\n db 4\nb:\n ent\n dw sizeof(a)\n",
        &[("", "010203040200")],
        &[
            (5, "RAM limit exceeded 0x10000 by DISP"),
            (
                5,
                "SIZEOF-tracking does not work across wrap-around. Stopping count here.",
            ),
        ],
    ),
    (
        "a: db 1\nx equ sizeof(x)\n dw x\n",
        &[("", "010000")],
        &[(2, "SIZEOF(...) this type of label is invalid, size is zero")],
    ),
    (
        "a: db 1\nb equ sizeof(a)\n dw b,sizeof(a)\n",
        &[("", "0101000100")],
        &[(
            2,
            "Label has different value in pass 3: previous value 0 not equal 1",
        )],
    ),
    (
        "a: db 1\nx = sizeof(a)\n db 2\nx = sizeof(a)\n dw x\n",
        &[("", "01020100")],
        &[],
    ),
];

const REFUSED: &[(&str, &str)] = &[
    ("a: db 1\nb:\n dw sizeof(nope)\n", "Label not found"),
    (
        "a: rept 2\n db 1\n.l: db 2\n endr\nb: dw sizeof(a)\n",
        "Duplicate label",
    ),
];

fn assemble(program: &str) -> Result<asm198x::AssemblyResult, asm198x::MultiFileError> {
    assemble_sjasmplus_files(program, "p.asm", &MemoryLoader::new())
}

#[test]
fn sizes_match_sjasmplus() {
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
fn sizes_sjasmplus_refuses_are_refused() {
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

/// SjASMPlus refuses these too, in words of its own.
#[test]
fn sizes_of_no_label_are_refused() {
    for size in ["sizeof(a", "SizeOf(a)", "sizeof(1b)"] {
        let program = format!("a: db 1\n dw {size}\nb:\n");
        assert!(assemble(&program).is_err(), "{size}");
    }
}
