//! Three things SjASMPlus does that change a program's bytes: `IFUSED`, the
//! padding a structure or `ALIGN` leaves in a device's memory, and the address
//! after the last byte of memory. Each program is against what SjASMPlus
//! 1.24.0 gave it with `--raw`: its bytes, the files it wrote and its warnings,
//! or the start of its first error. What `DISPLAY` prints is a note among the warnings here.

use asm198x::assemble_sjasmplus_files;
use asm198x::source::MemoryLoader;

/// A program, its bytes and the files it writes in hex, its bytes being the
/// file with no name, and its warnings by line.
type Measured = (
    &'static str,
    &'static [(&'static str, &'static str)],
    &'static [(usize, &'static str)],
);

const USED: &[Measured] = &[
    (
        "L1: nop\n call L1\n ifused L1\n db 1\n endif\n",
        &[("", "00cd000001")],
        &[],
    ),
    (
        "L1: nop\n ifused L1\n db 1\n endif\n call L1\n",
        &[("", "0001cd0000")],
        &[],
    ),
    (
        " call L1\n ifused L1\nL1: ret\n endif\n",
        &[("", "cd0300c9")],
        &[],
    ),
    (
        " call L2\n ifused L1\nL1: call L3\n ret\n endif\n ifused L2\nL2: ret\n endif\n ifused L3\nL3: ret\n endif\n",
        &[("", "cd0300c9")],
        &[],
    ),
    (
        " call L1\n ifused L1\nL1: call L2\n ret\n endif\n ifused L2\nL2: ret\n endif\n",
        &[("", "cd0300cd0700c9c9")],
        &[],
    ),
    (
        "L1: nop\n ifused\n db 1\n endif\n call L1\n",
        &[("", "0001cd0000")],
        &[],
    ),
    (
        "L1: ifused\n db 1\n endif\n call L1\n",
        &[("", "01cd0000")],
        &[],
    ),
    ("L1: ifnused\n db 1\n endif\n", &[("", "01")], &[]),
    (
        "L1: ifused L1\n db 1\n endif\n call L1\n",
        &[("", "01cd0000")],
        &[],
    ),
    (
        "L1:\n.a: nop\n ifused .a\n db 1\n endif\n jr .a\n",
        &[("", "000118fc")],
        &[],
    ),
    (
        "L1:\n.a: nop\n ifused L1.a\n db 1\n endif\n jr .a\n",
        &[("", "000118fc")],
        &[],
    ),
    (
        " ifused Nope\n db 1\n else\n db 2\n endif\n",
        &[("", "02")],
        &[],
    ),
    (
        " ifnused Nope\n db 1\n else\n db 2\n endif\n",
        &[("", "01")],
        &[],
    ),
    (
        "L1 equ 5\n ld a,L1\n ifused L1\n db 1\n endif\n",
        &[("", "3e0501")],
        &[],
    ),
    (
        "L1=5\n ifused L1\n db 1\n endif\n ld a,L1\n",
        &[("", "013e05")],
        &[],
    ),
    (
        "L1: nop\n if L1==0\n db 3\n endif\n ifused L1\n db 1\n endif\n",
        &[("", "000301")],
        &[],
    ),
    (
        "L1: nop\n assert L1==0\n ifused L1\n db 1\n endif\n",
        &[("", "0001")],
        &[],
    ),
    (
        "L1: nop\n display L1\n ifused L1\n db 1\n endif\n",
        &[("", "0001")],
        &[(2, "0x0000")],
    ),
    (
        "L1: nop\n ifdef L1\n db 3\n endif\n ifused L1\n db 1\n endif\n",
        &[("", "00")],
        &[],
    ),
    (
        "L1: nop\n if exist L1\n db 3\n endif\n ifused L1\n db 1\n endif\n",
        &[("", "0003")],
        &[],
    ),
    (
        "L1: nop\n db sizeof(L1)\n ifused L1\n db 1\n endif\n",
        &[("", "000301")],
        &[],
    ),
    (
        " device zxspectrum48\nL1: nop\n db $$L1\n ifused L1\n db 1\n endif\n",
        &[("", "000001")],
        &[],
    ),
    (
        "L1: nop\n if 0\n call L1\n endif\n ifused L1\n db 1\n endif\n",
        &[("", "00")],
        &[],
    ),
    (
        " module M\nL1: nop\n call L1\n ifused L1\n db 1\n endif\n endmodule\n ifused M.L1\n db 2\n endif\n ifused L1\n db 3\n endif\n",
        &[("", "00cd00000102")],
        &[],
    ),
    (
        " module M\nL1: nop\n endmodule\nL1: nop\n module M\n call @L1\n ifused L1\n db 1\n endif\n ifused @L1\n db 2\n endif\n ifused M.L1\n db 3\n endif\n endmodule\n",
        &[("", "0000cd010002")],
        &[],
    ),
    (
        " struct S\na db 1\n ends\n db S.a\n ifused S.a\n db 1\n endif\n ifused S\n db 2\n endif\n",
        &[("", "0001")],
        &[],
    ),
    (
        " struct S\na db 1\n ends\n S\n ifused S\n db 2\n endif\n",
        &[("", "01")],
        &[],
    ),
    (
        " struct S\na db 1\n ends\nx S\n db x.a\n ifused x\n db 2\n endif\n ifused x.a\n db 3\n endif\n",
        &[("", "010003")],
        &[],
    ),
    (
        " macro m\n.q: nop\n jr .q\n ifused .q\n db 1\n endif\n endm\n m\n",
        &[("", "0018fd01")],
        &[],
    ),
    (
        " macro m\nq: nop\n jr q\n ifused q\n db 1\n endif\n endm\n m\n",
        &[("", "0018fd01")],
        &[],
    ),
    (
        " define D L1\nL1: nop\n call D\n ifused D\n db 1\n endif\n ifused L1\n db 2\n endif\n",
        &[("", "00cd00000102")],
        &[],
    ),
    (
        "L1: ifused .a\n db 1\n endif\n.a: jr .a\n",
        &[("", "0118fe")],
        &[],
    ),
    (
        "L1: nop\nx equ L1\n ifused L1\n db 1\n endif\n",
        &[("", "0001")],
        &[],
    ),
    (
        "L1: nop\n org L1+5\n ifused L1\n db 1\n endif\n",
        &[("", "0001")],
        &[(
            2,
            "ORG does not pad output file to reach target address, bytes skipped: 4",
        )],
    ),
    (
        "L1: nop\n ds L1\n dup L1\n edup\n ifused L1\n db 1\n endif\n",
        &[("", "0001")],
        &[],
    ),
    (
        "L1: nop\n while L1\n endw\n ifused L1\n db 1\n endif\n",
        &[("", "0001")],
        &[],
    ),
    ("L1: nop\n end L1\n", &[("", "00")], &[]),
];

const PADDING: &[Measured] = &[
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4,5,6\n struct S\na block 2\nb db 9\n ends\n org $8000\n S\n savebin \"o\",$8000,6\n",
        &[("", "010203040506000009"), ("o", "010209040506")],
        &[(
            8,
            "ORG does not pad output file to reach target address, bytes skipped: -6",
        )],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4,5,6\n struct S\na block 2\nb db 9\n ends\n org $8000\nx S {}\n savebin \"o\",$8000,6\n",
        &[("", "010203040506000009"), ("o", "010209040506")],
        &[(
            8,
            "ORG does not pad output file to reach target address, bytes skipped: -6",
        )],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4,5,6\n struct S\na block 2,7\nb db 9\n ends\n org $8000\nx S {}\n savebin \"o\",$8000,6\n",
        &[("", "010203040506070709"), ("o", "070709040506")],
        &[(
            8,
            "ORG does not pad output file to reach target address, bytes skipped: -6",
        )],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4,5,6\n org $8000\n ds 3\n savebin \"o\",$8000,6\n",
        &[("", "010203040506000000"), ("o", "000000040506")],
        &[(
            4,
            "ORG does not pad output file to reach target address, bytes skipped: -6",
        )],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4,5,6\n struct S\na #2\nb db 9\n ends\n org $8000\nx S {}\n savebin \"o\",$8000,6\n",
        &[("", "010203040506000009"), ("o", "010209040506")],
        &[(
            8,
            "ORG does not pad output file to reach target address, bytes skipped: -6",
        )],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4,5,6\n struct S\na db 7\n align 4\nb db 9\n ends\n org $8000\nx S {}\n savebin \"o\",$8000,6\n",
        &[("", "0102030405060700000009"), ("o", "070203040906")],
        &[(
            9,
            "ORG does not pad output file to reach target address, bytes skipped: -6",
        )],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4,5,6\n struct S\na text 3\nb db 9\n ends\n org $8000\nx S {}\n savebin \"o\",$8000,6\n",
        &[("", "01020304050600000009"), ("o", "000000090506")],
        &[(
            8,
            "ORG does not pad output file to reach target address, bytes skipped: -6",
        )],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4,5,6\n struct S,1\na byte\n ends\n org $8000\nx S {}\n savebin \"o\",$8000,6\n",
        &[("", "0102030405060000"), ("o", "010003040506")],
        &[(
            7,
            "ORG does not pad output file to reach target address, bytes skipped: -6",
        )],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4,5,6\n org $8000\n align 4\n db 7\n org $8001\n align 4\n db 8\n savebin \"o\",$8000,6\n",
        &[("", "0102030405060700000008"), ("o", "070203040806")],
        &[(
            4,
            "ORG does not pad output file to reach target address, bytes skipped: -6",
        )],
    ),
    (
        " struct S\na block 2\nb db 9\n ends\n db 1,2,3,4,5,6\n org 0\nx S {}\n",
        &[("", "010203040506000009")],
        &[(
            6,
            "ORG does not pad output file to reach target address, bytes skipped: -6",
        )],
    ),
    (
        " device zxspectrum48\n org $8000\n savebin \"o\",$FFFF,0\n",
        &[("", ""), ("o", "00")],
        &[],
    ),
    (
        " org 5\nend1:\n.sz equ $-end1\n db end1.sz\n",
        &[("", "00")],
        &[],
    ),
];

const TOP: &[Measured] = &[
    (
        " device zxspectrum48\n org $FFFF\n db 1\nx:\n org $8000\n dw x\n",
        &[("", "010000")],
        &[
            (
                5,
                "ORG does not pad output file to reach target address, bytes skipped: -32768",
            ),
            (6, "value 0x10000 is truncated to 16bit value: 0x0000"),
        ],
    ),
    (
        " device zxspectrum48\n org $FFFF\n db 1\nx equ $\n org $8000\n dd x\n",
        &[("", "0100000100")],
        &[(
            5,
            "ORG does not pad output file to reach target address, bytes skipped: -32768",
        )],
    ),
    (
        " device zxspectrum48\n org $FFFF\n db 1\nx:\n org $8000\n dd x\n",
        &[("", "0100000100")],
        &[(
            5,
            "ORG does not pad output file to reach target address, bytes skipped: -32768",
        )],
    ),
    (
        " device zxspectrum48\n org $FFF0\n ds 16\nz equ $\n org $8000\n dd z\n",
        &[("", "0000000000000000000000000000000000000100")],
        &[(
            5,
            "ORG does not pad output file to reach target address, bytes skipped: -32768",
        )],
    ),
    (
        " device zxspectrum48\n org $FFFF\n db 1\n align 4\nz equ $\n org $8000\n dd z\n",
        &[("", "0100000100")],
        &[(
            6,
            "ORG does not pad output file to reach target address, bytes skipped: -32768",
        )],
    ),
    (
        " device zxspectrum48\nq:\n org $FFFE\na1: db 1,2\nb1:\n org $8000\n dw sizeof(a1)\n dd b1\n",
        &[("", "0102020000000100")],
        &[(
            6,
            "ORG does not pad output file to reach target address, bytes skipped: -32768",
        )],
    ),
    (
        " device zxspectrum48\n org $FFFF\n db 1\n page 3\nz equ $\n slot 3\ny equ $\n org $8000\n dd z,y\n",
        &[("", "010000010000000100")],
        &[(
            8,
            "ORG does not pad output file to reach target address, bytes skipped: -32768",
        )],
    ),
    (
        " device zxspectrum128\n mmu 3 n,4,$c000\n org $ffff\n db 1\nz equ $\n db 2\ny equ $\n org $8000\n dd z,y\n",
        &[("", "010200c0000001c00000")],
        &[(
            8,
            "ORG does not pad output file to reach target address, bytes skipped: -16385",
        )],
    ),
    (
        " device zxspectrum128\n mmu 3 e,4,$c000\n org $ffff\n db 1\nz equ $\n org $8000\n dd z\n",
        &[("", "0100000100")],
        &[(
            6,
            "ORG does not pad output file to reach target address, bytes skipped: -32768",
        )],
    ),
];

/// Programs SjASMPlus refuses, and its first error.
const REFUSED: &[(&str, &str)] = &[
    (
        " ifused L2\nL2: ret\n endif\n ifused L1\nL1: call L2\n ret\n endif\n call L1\n",
        "Label not found: L2",
    ),
    (
        " ifused L3\nL3: ret\n endif\n ifused L2\nL2: call L3\n endif\n ifused L1\nL1: call L2\n ret\n endif\n call L1\n",
        "Label not found: L2",
    ),
    (
        "1: nop\n jr 1b\n ifused 1\n db 1\n endif\n",
        "Invalid character at start of labelname: 1",
    ),
    (
        " ifused 5\n db 1\n endif\n",
        "Invalid character at start of labelname: 5",
    ),
    (
        " ifused !\n db 1\n endif\n",
        "Invalid character at start of labelname:",
    ),
    (
        " ifused @\n db 1\n endif\n",
        "Invalid character at start of labelname:",
    ),
    (
        " device zxspectrum48\n org $8000\n savebin \"o\",$FFFF,-1\n",
        "[SAVEBIN] Negative values are not allowed",
    ),
    (
        " device zxspectrum48\n org $FFFF\n db 1\nx: dw x\n",
        "Write outside of device memory at: 65536",
    ),
    (
        " device zxspectrum48\n org $FFFF\n db 1\nx equ $\ny equ $\n db 5\nz equ $\n org $8000\n dd x,y,z\n",
        "Write outside of device memory at: 65536",
    ),
    (
        " device zxspectrum48\n org $FFFF\n db 1\n db 5\nz equ $\n org $8000\n dd z\n",
        "Write outside of device memory at: 65536",
    ),
    (
        " device zxspectrum48\n org $FFFF\n db 1,5\nz equ $\n org $8000\n dd z\n",
        "Write outside of device memory at: 65536",
    ),
    (
        " device zxspectrum48\n org $FFFF\n dw $1234\nz equ $\n org $8000\n dd z\n",
        "Write outside of device memory at: 65536",
    ),
    (
        " device zxspectrum48\n org $FFF0\n ds 17\nz equ $\n org $8000\n dd z\n",
        "Write outside of device memory at: 65536",
    ),
    (
        " device zxspectrum48\n org $FFFF\n db 1\n dd $\n",
        "Write outside of device memory at: 65536",
    ),
    (
        " device zxspectrum48\n org $FFFF\nq: ld a,(q+1)\nz equ $\n org $8000\n dd z\n",
        "Write outside of device memory at: 65536",
    ),
    (
        " device zxspectrum48\n org $FFFF\n db 1\n disp $4000\nz equ $\n db 2\n ent\ny equ $\n org $8000\n dd z,y\n",
        "Write outside of device memory at: 65536",
    ),
    (
        " device zxspectrum48\n org $FFFF\n db 1\n assert $==$10000\n if $==$10000\n db 9\n endif\n",
        "Write outside of device memory at: 65536",
    ),
    (
        " device zxspectrum48\n org $FFFF\n db 1\n ds 2\nz equ $\n org $8000\n dd z\n",
        "Write outside of device memory at: 65536",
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
fn programs_sjasmplus_refuses_are_refused() {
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
fn ifused_knows_the_labels_a_program_reads() {
    matches(USED);
}

#[test]
fn padding_with_no_fill_keeps_a_devices_memory() {
    matches(PADDING);
}

#[test]
fn the_address_after_memory_is_past_its_end() {
    matches(TOP);
}

/// SjASMPlus refuses this too, as `Unexpected: L2`.
#[test]
fn ifused_takes_one_label() {
    assert!(assemble(" ifused L1 L2\n db 1\n endif\n").is_err());
}
