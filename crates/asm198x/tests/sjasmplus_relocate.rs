//! `RELOCATE_START` and its table, and which label a local name is
//! read under, against what SjASMPlus 1.24.0 gave each program with `--raw`:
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
        " org $1000\n relocate_start\nla: ld hl,la\n jp la\n dw la,1,la+2\n relocate_end\n relocate_table\n dw relocate_count,relocate_size\n",
        &[("", "210010c300100010010002100110041006100a1004000800")],
        &[],
    ),
    (
        " org $1000\n relocate_start\nla: jp $\n jr la\n djnz la\n ld (ix+2),5\n ld ix,la\n ld (la),ix\n relocate_end\n relocate_table\n",
        &[("", "c3001018fb10f9dd360205dd210010dd22001001100d101110")],
        &[],
    ),
    (
        " org $1000\n relocate_start\nla: ld hl,lb-la\nlb: ld hl,la*2\n relocate_end\n relocate_table\n",
        &[("", "210300210020")],
        &[(
            4,
            "Expression can't be relocated by simple \"+offset\" mechanics, value diverts differently.",
        )],
    ),
    (
        " org $1000\n relocate_start\nla: ld a,low la\n ld a,high la\n db la\n relocate_end\n relocate_table\n",
        &[("", "3e003e1000")],
        &[
            (
                3,
                "Relocation makes one of the expressions unstable, resulting machine code is not relocatable",
            ),
            (
                4,
                "Relocation makes one of the expressions unstable, resulting machine code is not relocatable",
            ),
            (
                5,
                "Relocation makes one of the expressions unstable, resulting machine code is not relocatable",
            ),
            (5, "value 0x1000 is truncated to 8bit value: 0x00"),
        ],
    ),
    (
        " org $1000\n relocate_start\nla: nop\n align 4\n dw la\n relocate_end\n relocate_table\n",
        &[("", "0000000000100410")],
        &[(
            4,
            "[ALIGN] inside relocation block: may become misaligned when relocated",
        )],
    ),
    (
        " org $1000\n relocate_start\nla: nop\n org la+16\n dw la\n relocate_end\n relocate_table\n",
        &[("", "0000101010")],
        &[(
            4,
            "ORG does not pad output file to reach target address, bytes skipped: 15",
        )],
    ),
    (
        " org $1000\n relocate_start\nla: nop\n if la > $1000\n db 1\n endif\n assert la == $1000\n relocate_end\n relocate_table\n",
        &[("", "00")],
        &[],
    ),
    (
        " org $1000\n relocate_start\nla equ $\nlb = $+1\nlc equ 5\n dw la,lb,lc\n relocate_end\n relocate_table\n",
        &[("", "00100110050000100210")],
        &[],
    ),
    (
        " org $1000\nlx: nop\n relocate_start\nla: dw lx,la\n relocate_end\n dw la\n relocate_table\n",
        &[("", "000010011001100310")],
        &[],
    ),
    (
        " org $1000\n relocate_start\n1: jp 1B\n jp 1F\n dw 1B\n1: nop\n relocate_end\n relocate_table\n",
        &[("", "c30010c3081001000001100410")],
        &[],
    ),
    (
        " org $1000\n relocate_start\nla: dd la\n d24 la\n dw norel la\n relocate_end\n relocate_table\n",
        &[("", "001000000010000010")],
        &[],
    ),
    (
        " org $1000\n relocate_start\nla: nop\n relocate_end\n dw relocate_count\n relocate_table la\n",
        &[("", "000000")],
        &[],
    ),
    (
        " org $1000\n relocate_start\nla: ld hl,la : ld de,la\n relocate_table $1000\n relocate_end\n relocate_table\n",
        &[("", "2100101100100100040001100410")],
        &[],
    ),
    (
        " org $1000\n relocate_start\nla: ld hl,(la)\n ld bc,(la)\n ld (la),sp\n call nz,la\n rst la&0\n bit la&0,b\n ld (la),a\n relocate_end\n relocate_table\n",
        &[(
            "",
            "2a0010ed4b0010ed730010c40010c7cb403200100110051009100c101210",
        )],
        &[],
    ),
    (
        " org $1000\n relocate_start\nla: dw la\n relocate_end\n org $2000\n relocate_start\nlb: dw la,lb\n relocate_end\n relocate_table\n",
        &[("", "001000100020001000200220")],
        &[(
            5,
            "ORG does not pad output file to reach target address, bytes skipped: 4094",
        )],
    ),
    (
        " device zxspectrum48\n org $8000\n relocate_start\nla: dw la,{la},{b la}\n relocate_end\n relocate_table\n",
        &[("", "0080000000000080")],
        &[],
    ),
    (
        " org $1000\n relocate_start\nla: ds 2,la\n block 2,low la\n relocate_end\n relocate_table\n",
        &[("", "00000000")],
        &[
            (
                3,
                "Relocation makes one of the expressions unstable, resulting machine code is not relocatable",
            ),
            (3, "value 0x1000 is truncated to 8bit value: 0x00"),
            (
                4,
                "Relocation makes one of the expressions unstable, resulting machine code is not relocatable",
            ),
        ],
    ),
    (
        "la: relocate_start\nlb: dw la,lb\nlc: relocate_end\nld1: relocate_table\n dw la,lb,lc,ld1\n",
        &[("", "0000000002000000000004000400")],
        &[],
    ),
    (
        " org $1000\n relocate_start\nla: dw lb\n relocate_end\nlb: relocate_table la\n relocate_table lb-la\n",
        &[("", "0210")],
        &[],
    ),
    (
        " org $1000\n relocate_start\n dup 2\n dw $\n edup\n relocate_end\n relocate_table\n",
        &[("", "0010021000100210")],
        &[],
    ),
    (
        " org $1000\n relocate_start\n align 16\n nop\n align 1\n align 4,5\n align\n relocate_end\n align 32\n",
        &[(
            "",
            "0005050500000000000000000000000000000000000000000000000000000000",
        )],
        &[
            (
                3,
                "[ALIGN] inside relocation block: may become misaligned when relocated",
            ),
            (
                5,
                "[ALIGN] inside relocation block: may become misaligned when relocated",
            ),
            (
                6,
                "[ALIGN] inside relocation block: may become misaligned when relocated",
            ),
        ],
    ),
    (
        " org $1000\n relocate_start\n ld a,(5)\n relocate_end\n ld a,(5)\n",
        &[("", "3a05003a0500")],
        &[],
    ),
    (
        " org $1000\n relocate_start\nla: disp $4000\nlb: dw la,lb,$\n ent\n dw lb,$\n relocate_end\n relocate_table\n",
        &[("", "0010004000400040061000100810")],
        &[],
    ),
    (
        " org $1000\n disp $4000\n relocate_start\nlb: dw lb,$\n relocate_end\n ent\n relocate_table\n",
        &[("", "0040004000400240")],
        &[],
    ),
    (
        " org $1000\n relocate_start high\nla: dw la,high la,low la,la*2\n db high la,low la,la>>8,1\n ld a,high la\n ld hl,la\n ld h,high la\n ld (ix+1),high la\n relocate_end\n relocate_table\n",
        &[(
            "",
            "0010100000000020100010013e102100102610dd3601100110021008100a100d10101012101610",
        )],
        &[(
            3,
            "Expression can't be relocated by simple \"+offset\" mechanics, value diverts differently.",
        )],
    ),
    (
        " device zxspectrumnext\n org $8000\n relocate_start high\nla: push la\n push high la\n add hl,la\n nextreg 1,high la\n relocate_end\n relocate_table\n",
        &[("", "ed8a8000ed8a0080ed340080ed910180028007800b800f80")],
        &[],
    ),
    (
        " org $1000\n relocate_start\nla: dw la*2, la*3 : dw la*2\n db low la,low la\n ld a,low la : ld b,low la\n relocate_end\n relocate_table\n",
        &[("", "00200030002000003e000600")],
        &[
            (
                3,
                "Expression can't be relocated by simple \"+offset\" mechanics, value diverts differently.",
            ),
            (
                3,
                "Expression can't be relocated by simple \"+offset\" mechanics, value diverts differently.",
            ),
            (
                3,
                "Expression can't be relocated by simple \"+offset\" mechanics, value diverts differently.",
            ),
            (
                4,
                "Relocation makes one of the expressions unstable, resulting machine code is not relocatable",
            ),
            (
                5,
                "Relocation makes one of the expressions unstable, resulting machine code is not relocatable",
            ),
            (
                5,
                "Relocation makes one of the expressions unstable, resulting machine code is not relocatable",
            ),
        ],
    ),
    (
        " org $1000\n struct ST\nx word 5\ny byte 6\n ends\n relocate_start\nla: ST\nlb: ST la,low la\n dw la.x,lb.y,ST,ST.y\n relocate_end\n relocate_table\n",
        &[("", "0500060010000010051003000200031006100810")],
        &[(
            8,
            "Relocation makes one of the expressions unstable, resulting machine code is not relocatable",
        )],
    ),
    (
        " org $1000\n struct ST\nx word tg\ny byte 6\n ends\n relocate_start\ntg: ST\n relocate_end\n relocate_table\n",
        &[("", "001006")],
        &[],
    ),
    (
        " org $1000\n relocate_start\nla = 5\nla = $\n dw la\nla = 6\n dw la\n relocate_end\n relocate_table\n",
        &[("", "001006000010")],
        &[],
    ),
    (
        " org $1000\nle equ lb\n relocate_start\nlb: dw le\n relocate_end\n relocate_table\n",
        &[("", "0010")],
        &[],
    ),
    (
        " org $1000\n relocate_start\nrelocate_start: dw relocate_start\n relocate_end\n relocate_table\n",
        &[("", "00100010")],
        &[],
    ),
    (
        " org $1000\n.relocate_start\n nop\n.relocate_end\n.relocate_table\n",
        &[("", "00")],
        &[],
    ),
    (
        " org $1000\n relocate_start\n jp nz,lz\n nop\nlz: relocate_table\n relocate_table\n relocate_end\n",
        &[("", "c204100001100110")],
        &[],
    ),
    (
        " org $1000\n relocate_start\nla: nop\n relocate_end\nlb: ld hl,lb : ld de,la\n relocate_table\n",
        &[("", "00210110110010")],
        &[],
    ),
    (
        " org $1000\n relocate_start\nla: nop\n org $2000\n disp $3000\nlb: jp lb\n jp la\n ds 2,low la\n ent\n relocate_end\n relocate_table\n",
        &[("", "00c30030c3001000000420")],
        &[
            (
                4,
                "ORG does not pad output file to reach target address, bytes skipped: 4095",
            ),
            (
                8,
                "Relocation makes one of the expressions unstable, resulting machine code is not relocatable",
            ),
        ],
    ),
    (
        " org $1000\n relocate_start\n struct SA\nx word la*2 ; reldiverts-ok\ny dword la ; relunstable-ok\nz byte 300\n ends\nla: SA\n relocate_end\n",
        &[("", "0020001000002c")],
        &[
            (6, "value 0x12C is truncated to 8bit value: 0x2C"),
            (8, "value 0x12C is truncated to 8bit value: 0x2C"),
        ],
    ),
    (
        " org $1000\n relocate_start\nla: ld a,low la ; relunstable-ok\n align 8 ; relalign-ok\n dw la*2 ; reldiverts-ok\n relocate_end\n",
        &[("", "3e000000000000000020")],
        &[],
    ),
    (
        " org $1000\n struct ST\nx word 5\n ends\n relocate_start\nm1 ST = m2\n dw m1.x\n relocate_end\nm2: relocate_table\n",
        &[("", "0210")],
        &[],
    ),
    (
        " org $1000\n relocate_start\nla: ld a,low la\n assert 1 == __WARNINGS__\n relocate_end\n",
        &[("", "3e00")],
        &[(
            3,
            "Relocation makes one of the expressions unstable, resulting machine code is not relocatable",
        )],
    ),
    (
        " org $1000\n nop\n assert 0 == __WARNINGS__\n ds -1\n assert 1 == __WARNINGS__\n",
        &[("", "00")],
        &[(4, "Negative BLOCK moves PC backwards")],
    ),
    (
        " struct ST\nx word 5\n ends\nm1: nop\n.t: ST\nm2 ST = .t\n dw m2.x\n",
        &[("", "0005000100")],
        &[],
    ),
    (
        " struct ST\nx word 5\n ends\nm1: nop\n.t: nop\nm2 equ .t\n dw m2\n",
        &[("", "00000100")],
        &[],
    ),
    (
        " struct ST\nx word 5\n ends\nm1: nop\n.t: nop\nm2: ST {.t}\n.t: nop\n dw .t\n",
        &[("", "00000400000400")],
        &[],
    ),
    (
        " struct ST\nx word 5\n ends\nm1: nop\n.t: nop\nm2 ST = .t\n.t: nop\n dw .t,m1.t,m2.t\n",
        &[("", "000000020001000200")],
        &[],
    ),
    (
        " org $1000\n relocate_start\n struct SA\nx word la\ny byte low la\nz word la*2\nw dword la\n ends\nla: SA\n SA 1,2\n relocate_end\n SA\n relocate_table\n",
        &[(
            "",
            "0010000020001000000100020020001000000010000020001000000010",
        )],
        &[
            (
                5,
                "Relocation makes one of the expressions unstable, resulting machine code is not relocatable",
            ),
            (
                6,
                "Expression can't be relocated by simple \"+offset\" mechanics, value diverts differently.",
            ),
            (
                7,
                "Relocation makes one of the expressions unstable, resulting machine code is not relocatable",
            ),
        ],
    ),
    (
        " org $1000\n relocate_start high\n struct SA\nx word la\ny byte high la\nz word high la\nw byte la\n ends\nla: SA\n SA 1,2\n relocate_end\n SA\n relocate_table\n",
        &[("", "0010101000000100021000000010101000000110021003100910")],
        &[
            (
                7,
                "Relocation makes one of the expressions unstable, resulting machine code is not relocatable",
            ),
            (7, "value 0x1000 is truncated to 8bit value: 0x00"),
            (
                9,
                "Relocation makes one of the expressions unstable, resulting machine code is not relocatable",
            ),
            (9, "value 0x1000 is truncated to 8bit value: 0x00"),
            (
                10,
                "Relocation makes one of the expressions unstable, resulting machine code is not relocatable",
            ),
            (10, "value 0x1000 is truncated to 8bit value: 0x00"),
            (12, "value 0x1000 is truncated to 8bit value: 0x00"),
        ],
    ),
    (
        " org $1000\n struct SA\nx word la\n ends\n relocate_start\nla: SA\n struct SB\ny SA\nz SA la\n ends\n SB\n relocate_end\n relocate_table\n",
        &[("", "0010001000100410")],
        &[],
    ),
    (
        "m1: nop\n.t: nop\nm2 equ .t\n.u: nop\n dw m2.u\n",
        &[("", "0000000200")],
        &[],
    ),
    (
        "m1: nop\n.t: nop\nm2 = .t\n.u: nop\n dw m2.u,m2\n",
        &[("", "00000002000100")],
        &[],
    ),
    (
        "m1: nop\n.t: nop\nm2: dw .t\n.t: nop\n",
        &[("", "0000040000")],
        &[],
    ),
    (
        "m1: nop\n.t: nop\n.v equ .t\n dw .v,m1.v\n",
        &[("", "000001000100")],
        &[],
    ),
    (
        "m1: nop\n.t: nop\nm2 equ .t+1\n.t: nop\nm3 equ .t\n dw m2,m3\n",
        &[("", "00000002000200")],
        &[],
    ),
    (
        "m1: nop\n.t: nop\n@m2 equ .t\n dw m2\n",
        &[("", "00000100")],
        &[],
    ),
    (
        " module q\nm1: nop\n.t: nop\nm2 equ .t\n dw m2\n endmodule\n",
        &[("", "00000100")],
        &[],
    ),
];

const REFUSED: &[(&str, &str)] = &[
    (
        " org $1000\n relocate_start\nla: bit la>>12,b\n rst la>>9\n im la>>12\n ld (ix+la),1\n jr la+$30\n relocate_end\n relocate_table\n",
        "",
    ),
    (
        " org $1000\n relocate_start\nla: ld bc,la,de,la : push la\n relocate_end\n relocate_table\n",
        "",
    ),
    (
        " org $1000\n relocate_start\nla: dw exist la, sizeof(la), $$$, la-$\n relocate_end\n relocate_table\n",
        "",
    ),
    (
        " org $1000\n relocate_start\nla: disp la\n nop\n ent\n relocate_end\n",
        "Relocation makes one of the expressions unstable, use non-relocatable values only",
    ),
    (
        " org $1000\n relocate_start\n disp $4000\n relocate_end\n ent\n",
        "End the current DISP block first",
    ),
    (
        " org $1000\n disp $4000\n relocate_start\n ent\n relocate_end\n",
        "The DISP block did start outside of relocation block, can't end inside it",
    ),
    (
        " org $1000\n relocate_start\n disp $4000\n nop\n",
        "Missing end of relocation block started here",
    ),
    (
        " device zxspectrumnext\n org $8000\n relocate_start\nla: push la\n nextreg 1,low la\n nextreg 1,high la\n add hl,la\n relocate_end\n relocate_table\n",
        "PUSH imm16 is big-endian encoded and can't be part of RELOCATE_TABLE",
    ),
    (
        " org $1000\n relocate_start\nla: abyte la,1,2\n abyte la>>9,1\n dc \"a\"\n dz \"a\",high la\n dh 12\n relocate_end\n relocate_table\n",
        "",
    ),
    (
        " org $1000\n relocate_start ; x\n nop\n relocate_end\n relocate_table @@\n",
        "",
    ),
    (
        " org $1000\n relocate_start\nla: bit la>>9,a\n rst la>>7\n im la>>11\n ld (ix+(la>>7)),1\n ld a,(ix+(la>>8))\n relocate_end\n relocate_table\n",
        "",
    ),
    (
        " org $1000\n relocate_start\n align 2\n nop\n align 4\n align\n align 0\n relocate_end\n",
        "[ALIGN] Illegal align: 0",
    ),
    (
        " org $1000\n relocate_start\nla: block 2\n align 16,la\n relocate_end\n relocate_table\n",
        "[ALIGN] Illegal align fill-byte",
    ),
    (
        " relocate_end\n nop\n",
        "Relocation block start for this end is missing",
    ),
    (
        " org $1000\n relocate_start\n nop\n",
        "Missing end of relocation block started here",
    ),
    (
        " org $1000\n relocate_start\n relocate_start\n nop\n relocate_end\n",
        "Relocation block already started here",
    ),
    (
        " org $1000\n relocate_start high\n nop\n relocate_end\n relocate_start\n relocate_end\n",
        "HIGH mode can't be mixed with regular mode",
    ),
    (" org $1000\n relocate_table\n dw relocate_count\n", ""),
    (
        " struct ST\nx word 5\n ends\nm1: nop\n.t: nop\nm2 ST = $+5\n dw m1.t,.t\n",
        "",
    ),
    (
        " org $1000\n relocate_start\nla: ld a,low la,b,low la,c,low la\n bit la>>9,b\n res la>>9,(ix+1)\n rst la>>9\n im la>>12\n relocate_end\n relocate_table\n",
        "",
    ),
    ("m1: nop\n.t: nop\nm2 equ .t\n.u: nop\n dw m1.u\n", ""),
    ("m1: nop\n.t: nop\nm2 = .t\n.u: nop\n dw m1.u,m2\n", ""),
    ("m1: nop\n.t: nop\nm2 defl .t+1\n dw m2,.t\n", ""),
    ("m1: nop\n.t: nop\nm2: dw .t\n", ""),
    ("m1: nop\n.t: nop\nm2 equ $\n dw .t\n", ""),
    ("m1: nop\n.t: nop\nm2 ds .t\n nop\n", ""),
    ("m1: nop\n.t: nop\nm2 org .t+8\n nop\n", ""),
];

fn assemble(program: &str) -> Result<asm198x::AssemblyResult, asm198x::MultiFileError> {
    assemble_sjasmplus_files(program, "p.asm", &MemoryLoader::new())
}

#[test]
fn relocation_matches_sjasmplus() {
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
        let mut given: Vec<_> = done
            .warnings
            .iter()
            .map(|w| (w.line, w.message.as_str()))
            .collect();
        // Two on one line may come in another order.
        given.sort_unstable();
        assert_eq!(given, *warnings, "{program}");
    }
}

#[test]
fn what_sjasmplus_refuses_is_refused() {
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
