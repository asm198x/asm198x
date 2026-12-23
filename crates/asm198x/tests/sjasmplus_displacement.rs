//! `DISP` and the `$$` forms, against what SjASMPlus 1.24.0 gave each
//! program with `--raw`: its bytes and warnings, or the start of its first
//! error.

use asm198x::assemble_sjasmplus;

/// A program, its bytes in hex, and its warnings by line.
type Measured = (&'static str, &'static str, &'static [(usize, &'static str)]);

const ASSEMBLES: &[Measured] = &[
    (
        " org $8000\n nop\n disp $4000\na: dw a,$,$$$\n org $4100\nb: dw b,$\n ent\nc: dw c\n",
        "00004000400180004100410b80",
        &[
            (
                5,
                "ORG does not pad output file to reach target address, bytes skipped: 250",
            ),
            (
                5,
                "ORG-address set inside displaced block, the physical address is not modified, only displacement address",
            ),
        ],
    ),
    (
        " org $8000\n phase $4000\n nop\n phase $5000\nx: nop\n dephase\ny: nop\n dw x,y\n",
        "00000001400280",
        &[(
            4,
            "[DISP] displacement inside another displacement block, ignoring it.",
        )],
    ),
    (" textarea $4000\nq: dw q\n endt\n", "0040", &[]),
    (" org $8000\n disp $4000\n nop\n", "00", &[]),
    (" disp later\nlater: dw later\n ent\n", "0000", &[]),
    (
        " org $8000\n disp $fffe\n db 1,2,3\n ent\n dw $\n",
        "0102030380",
        &[(3, "RAM limit exceeded 0x10000 by DISP")],
    ),
    (
        " org $8000\n disp $fffe\n db 1,2,3\n dw $,$$$\n ent\n dw $\n",
        "010203010003800780",
        &[(3, "RAM limit exceeded 0x10000 by DISP")],
    ),
    (
        " org $8000\n disp $fffe\n nop\n nop\n nop\n nop\n dw $,$$$\n ent\n dw $\n",
        "00000000020004800880",
        &[(5, "RAM limit exceeded 0x10000 by DISP")],
    ),
    (
        " org $8000\n disp $fffe\n nop\n nop\nq: ent\n dw q,$\n",
        "000000000280",
        &[(6, "value 0x10000 is truncated to 16bit value: 0x0000")],
    ),
    (
        " device zxspectrum128\n org $c000\n disp $4000,3\nz: db 1\n db $$z,$$\n ent\n",
        "010303",
        &[],
    ),
    (
        " org $8000\n disp $4000\n nop\n org $4100\n nop\n ent\n dw $\n",
        "00000280",
        &[
            (
                4,
                "ORG does not pad output file to reach target address, bytes skipped: 255",
            ),
            (
                4,
                "ORG-address set inside displaced block, the physical address is not modified, only displacement address",
            ),
        ],
    ),
    (
        " org $8000\n disp $4000\n db 1\n align 4\n db $$$&255,$$$>>8\n ds 2\nx: ent\ny: disp $5000\nw: ent\n dw x,y,w\n",
        "0100000004800000084008800050",
        &[],
    ),
    (
        " org $8000\n disp $4000\n nop\n ds -1\n dw $,$$$\n ent\n dw $\n",
        "00004000800480",
        &[(4, "Negative BLOCK moves PC backwards")],
    ),
    (
        " disp $4000 : nop : ent\n .disp 5\n .ent\n .phase 1\n .dephase\n .textarea 2\n .endt\n",
        "00",
        &[],
    ),
    (
        " disp $12345\n dw $\n ent\n",
        "4523",
        &[(1, "value 0x12345 is truncated to 16bit value: 0x2345")],
    ),
    (
        " disp -1\n dw $\n ent\n",
        "ffff",
        &[
            (1, "value 0xFFFFFFFF is truncated to 16bit value: 0xFFFF"),
            (2, "RAM limit exceeded 0x10000 by DISP"),
        ],
    ),
    (
        " disp later\na: nop\n ent\nlater equ $4000\n dw a\n",
        "000040",
        &[],
    ),
    (
        " disp 1\n org later\n nop\n ent\nlater equ 7\n",
        "00",
        &[(
            2,
            "ORG-address set inside displaced block, the physical address is not modified, only displacement address",
        )],
    ),
    (
        " org $8000\n disp $4000\n org $4000\n nop\n ent\n dw $\n",
        "000180",
        &[(
            3,
            "ORG-address set inside displaced block, the physical address is not modified, only displacement address",
        )],
    ),
    (" org $8000\n disp $4000+$\nx: dw x\n ent\n", "00c0", &[]),
    (
        " org $8000\n disp $4000\n org $5000 ; displacedorg-ok\n ent\n",
        "",
        &[],
    ),
    (
        " device zxspectrum128\n org $c000\n db $$\n page 3\n db $$\na: db $$a,$$later\n org $8000\n db $$,$$a\nlater:\n",
        "000303020203",
        &[(
            7,
            "ORG does not pad output file to reach target address, bytes skipped: -16388",
        )],
    ),
    (
        " device zxspectrum128\nk equ $c000\nm=5\n page 3\nk2 equ $c000\nm2=$c000\n db $$k,$$k2,$$m,$$m2\n",
        "00030703",
        &[],
    ),
    (
        " device zxspectrum128\n org $c000\n slot 1\n page 4\n db $$\n org $4000\nb: db $$,$$b\n",
        "000404",
        &[(
            6,
            "ORG does not pad output file to reach target address, bytes skipped: -32769",
        )],
    ),
    (
        " device zxspectrum128\n org $c000\n page 3\n disp $4000\nz: db $$z,$$,$$$$\n ent\n",
        "050303",
        &[],
    ),
    (
        " device zxspectrum128\n org $c000\n page 3\n disp $4000,6\nz: db $$z,$$,$$$$\n db $$$>>8\n ent\n",
        "060603c0",
        &[],
    ),
    (
        " device zxspectrum128\n disp $4000,later\nq: db $$q\n ent\nlater equ 2\n",
        "02",
        &[],
    ),
    (
        " device zxspectrum128\n org $c000\na: nop\n db $$$a\n",
        "0000",
        &[(4, "value 0xC000 is truncated to 8bit value: 0x00")],
    ),
    (
        " device zxspectrum128\n org $c000\n page 3\n disp $4000\na: nop\n dw $$$a\n db $$$$a\n ent\n dw $$$a\n",
        "0000c00300c0",
        &[],
    ),
    (" disp $4000\na: dw $$$a\n db $$$$\n ent\n", "0000ff", &[]),
    (
        " device zxspectrum128\n page 3\n org $c000\na:\n.l:\n db $$.l,$$a.l,$$a+1\n",
        "030304",
        &[],
    ),
    (
        " device zxspectrum128\n module m\n page 3\n org $c000\na: db $$a,$$m.a\n endmodule\n db $$m.a\n",
        "030303",
        &[],
    ),
    (
        " device zxspectrum128\n db $$ \n db $$+1\n db ($$)\n db $$*2+1\n",
        "0708070f",
        &[],
    ),
    (
        " device zxspectrum128\n org $c000\n page 3\n disp $4000\nk equ $8000\nm=$c001\n dw $$$k,$$$m\n db $$k,$$$$k,$$m,$$$$m\n ent\n",
        "00c000c002030303",
        &[],
    ),
    (
        " device zxspectrum128\n org $c000\n page 3\n disp $4000,6\nk equ $8000\nm=$c001\nt: nop\n dw $$$k,$$$m,$$$t\n db $$k,$$$$k,$$m,$$$$m,$$t,$$$$t\n page 1\n db $$,$$$$\n ent\n db $$\n",
        "0000c000c000c0060306030603060101",
        &[],
    ),
    (
        " device zxspectrum128\nk equ $18000\nj equ -1\n db $$k&255,$$j&255\n",
        "8080",
        &[],
    ),
    (
        " disp $4000\nk equ 5\n dw $$$k\n dw $$$$k\n dd $$$$\n ent\n",
        "0000007fffffffff",
        &[],
    ),
    (
        " device zxspectrum128\n org $c000\nx: disp $4000,6\ny: ent\nz: db $$x,$$y,$$z\n",
        "000600",
        &[],
    ),
    (
        " device zxspectrum128\n org $c000\n if $$=0\n db 1\n endif\n",
        "01",
        &[],
    ),
    (
        " org $8000\n struct S\nf byte\ng word\n ends\n disp $4000\ns: S 1,2\n dw s,s.f,s.g\n ent\nt: S\n dw t.g\n",
        "0102000040004001400000000a80",
        &[],
    ),
    (
        " org $8000\n rept 2\n disp $4000\n dw $\n ent\n endr\n dw $\n",
        "004000400480",
        &[],
    ),
    (" org $8000\n disp $4000\n dw $\n end\n", "0040", &[]),
    (
        " device zxspectrum128\n ld a,$$a\n ld hl,$$$a\na:\n",
        "3e07210500",
        &[],
    ),
    (
        " org $fffe\n disp $4000\n nop\n nop\n nop\n nop\n ent\n",
        "00000000",
        &[(5, "RAM limit exceeded 0x10000 by ORG")],
    ),
    (
        " org $fffe\n disp $fffe\n nop\n nop\n nop\n nop\n ent\n",
        "00000000",
        &[
            (5, "RAM limit exceeded 0x10000 by DISP"),
            (5, "RAM limit exceeded 0x10000 by ORG"),
        ],
    ),
];

const REFUSED: &[(&str, &str)] = &[
    (
        " org $8000\n phase $4000\n dephase\n dephase\n",
        "ENT should be after DISP",
    ),
    (" disp\n", "[DISP] Syntax error in <address>"),
    (
        " disp 1,2\n ent\n",
        "[DISP] <page number> is accepted only in device mode",
    ),
    (" disp nothere\n ent\n", "Label not found"),
    (" disp $4000\n ent junk\n", "Unexpected"),
    (" dw $$$\n", "Unexpected"),
    (
        " opt --syntax=w\n org $8000\n disp $4000\n org $5000\n ent\n",
        "ORG-address set inside displaced block, the physical address is not modified, only displacement address",
    ),
    (" db $$\n", "Unexpected"),
    ("a: nop\n db $$a\n", "Unexpected"),
    (" db $$later\nlater:\n", "Unexpected"),
    (" device zxspectrum128\n db $$nothere\n", "Label not found"),
    (
        " device zxspectrum128\n org $c000\n page 3\n disp $4000\nz: nop\n ent\n db $$$$\n",
        "Unexpected",
    ),
    (
        " device zxspectrum128\n disp $4000,9\n",
        "[DISP] <page number> is out of range",
    ),
    (
        " device zxspectrum128\n disp $4000,-1\n",
        "[DISP] <page number> is out of range",
    ),
    (" module m\na:\n.l:\n endmodule\n db $$m.a\n", "Unexpected"),
    (
        " device zxspectrum128\n assert $$=0\n org $c000\n assert $$=0\n display $$\n",
        "[ASSERT] Assertion failed",
    ),
    (
        " device zxspectrum48\n org $8000\n db 0\n org $ffff\n db 1\n db 2\n org $c000\n db 1\n",
        "Write outside of device memory at",
    ),
];

#[test]
fn displaced_programs_match_sjasmplus() {
    for (program, bytes, warnings) in ASSEMBLES {
        let done = assemble_sjasmplus(program).unwrap_or_else(|e| panic!("{program}: {e}"));
        let hex: String = done.bytes.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, *bytes, "{program}");
        let given: Vec<_> = done
            .warnings
            .iter()
            .map(|w| (w.line, w.message.as_str()))
            .collect();
        assert_eq!(given, *warnings, "{program}");
    }
}

#[test]
fn displacements_sjasmplus_refuses_are_refused() {
    for (program, message) in REFUSED {
        let error = assemble_sjasmplus(program).expect_err(program);
        assert!(
            error.message.starts_with(message),
            "{program}: {} is not {message}",
            error.message
        );
    }
}

/// The bytes of a block go on where they were going, after each `ORG` and in
/// the page mapped there, whatever address and page the block is for.
#[test]
fn displaced_bytes_reach_the_device_where_they_were_going() {
    let saved = |program: &str| -> Vec<String> {
        assemble_sjasmplus(program)
            .expect("it assembles")
            .artifacts
            .iter()
            .map(|a| a.bytes.iter().map(|b| format!("{b:02x}")).collect())
            .collect()
    };
    assert_eq!(
        saved(
            " device zxspectrum48\n org $8000\n disp $4000\n db 1,2\n org $4100\n db 3\n ent\n dw $\n savebin \"x.bin\",$8000,5\n"
        ),
        ["0102030380"]
    );
    assert_eq!(
        saved(
            " device zxspectrum48\n org $8000\n disp $fffe\n db 1,2,3\nq: dw $,$$$\n ent\n dw $\n savebin \"x.bin\",$8000,9\n"
        ),
        ["010203010003800780"]
    );
    assert_eq!(
        saved(
            " device zxspectrum128\n org $c000\n page 3\n disp $4000\n db 7,8\n ent\n savebin \"x.bin\",$c000,3\n page 0\n savebin \"y.bin\",$c000,2\n"
        ),
        ["070800", "0000"]
    );
    assert_eq!(
        saved(
            " device zxspectrum48\n org $8000\n db 9\n org $9000\n db 1\n disp $4000\n db 2,3\n dw $,$$$\n org $5000\n db 4\n dw $,$$$\n ent\n db 5\n org $a000\n db 6\n disp $4000\n db 7\n ent\n savebin \"a.bin\",$8000,4\n savebin \"b.bin\",$9000,16\n savebin \"c.bin\",$a000,4\n savebin \"d.bin\",$4000,4\n"
        ),
        [
            "09000000",
            "01020302400390040150089005000000",
            "06070000",
            "00000000"
        ]
    );
    assert_eq!(
        saved(
            " device zxspectrum128\n org $c000\n db 1\n page 3\n org $c000\n disp $8000,4\n db 2,3\n ds -1\n db 8\n ent\n db 4\n savebin \"a.bin\",$c000,4\n page 0\n savebin \"b.bin\",$c000,4\n"
        ),
        ["02080400", "01000000"]
    );
    assert_eq!(
        saved(
            " device zxspectrum48\n org $8000\n db 9\n org $9000\n struct S\nf byte\ng word\n ends\ns: S 1,2\n disp $4000\nt: S 3,4\n dw t.g\n ent\n savebin \"b.bin\",$9000,12\n"
        ),
        ["010200030400014000000000"]
    );
}

/// `DISP address,page` puts its names in that page, in a symbol map too.
#[test]
fn a_displaced_page_reaches_the_symbol_map() {
    let done = assemble_sjasmplus(" device zxspectrum128\n org $c000\n disp $4000,6\nv: db 1\nk equ $8000\nm=5\n ent\nw: nop\n cspectmap \"x.map\"\n labelslist \"x.lbl\"\n").expect("it assembles");
    assert_eq!(done.artifacts[0].bytes, "00008000 00000000 01 K\n00000005 00000005 02 M\n00004000 00018000 00 V\n0000C001 00000001 00 W\n".as_bytes());
    assert_eq!(
        done.artifacts[1].bytes,
        "06:0000 k\n06:0005 m\n06:0000 v\n00:0001 w\n".as_bytes()
    );
}
