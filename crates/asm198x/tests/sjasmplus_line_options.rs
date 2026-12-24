//! `OPT --dirbol` and `OPT --syntax=s` against what SjASMPlus 1.24.0 gave
//! each program with `--raw`.

use asm198x::assemble_sjasmplus;

/// A program and its bytes in hexadecimal.
const BUILDS: &[(&str, &str)] = &[
    (
        "m macro x\n ld c,x\nlabel_x: dec c\n jr nz,label_x\n endm\n define y 34\n opt --syntax=s\n m 23\n ld b,y\nlabel_y: dec b\n jr nz,label_y\n",
        "0e170d20fd06220520fd",
    ),
    (
        " define ab 1\n opt --syntax=s\nx_ab: db ab\n_ab: db ab_\nab_ equ 5\n",
        "0105",
    ),
    (" define ab 1\nx_ab equ 7\n db x_ab\n", "07"),
    (" define a.b 3\n opt --syntax=s\n db a.b\n", "03"),
    (
        " define ab 1\n opt push --syntax=s\nx_ab equ 9\n db x_ab\n opt pop\n db x_ab\nx_1 equ 4\n",
        "0904",
    ),
    (
        " define _ab 1\n define _ab_ 2\n opt --syntax=s\n db _ab,_ab_\n",
        "0102",
    ),
    (" opt --dirbol\norg 5\ndb 1\nnop\n", "01"),
    (" opt --dirbol\ndb: nop\n", "00"),
    (
        " opt --dirbol\nif 1\ndb 1\nendif\nif 0\ndb 2\nelse\ndb 3\nendif\n",
        "0103",
    ),
    (" opt --dirbol\ndup 2\ndb 1\nedup\n", "0101"),
    (" opt --dirbol\n1 dup 2\n nop\nedup\n djnz 1b\n", "000010fc"),
    (" opt --dirbol\nx equ 5\ndb x\n", "05"),
    (" opt --dirbol\nend\n db 1\n", "01"),
    (" opt --dirbol\n db 1\nend equ 5\n db end\n", "0105"),
    (" opt --dirbol\nm macro\n db 1\nendm\n m\nm\n", "01"),
    (" opt --dirbol\nstruct S\na byte 1\nends\n S\n", "01"),
    (" opt --dirbol\n.2 nop\n.db 1\n", "000001"),
    (" opt --dirbol\nlab: db 1\nlab2 db 2\n", "0102"),
    (
        " opt --dirbol\nmodule a\nx: nop\nendmodule\n dw a.x\n",
        "000000",
    ),
    (" opt --dirbol\ndefine org 5\norg nop\n", "00"),
    (" opt --dirbol\n.org 5\n.end\n db 1\n", "01"),
    (" opt --dirbol\ndb 1 : db 2\n", "0102"),
    (" opt --dirbol\ndw $,$\ndb::\n", "00000000"),
    (" opt --dirbol\nsize 5\n", ""),
    (" opt --dirbol\nif 0\nlab else\n db 1\nendif\n db 2\n", "02"),
    (" if 0\nlab else\n db 1\nendif\n db 2\n", "0102"),
    (
        " opt --dirbol\nif 1\nelse\nx endif\n db 1\nendif\n db 2\n",
        "02",
    ),
    (" opt --dirbol\nmacro m x\ndb x\nendm\n m 1\n m 2\n", "0102"),
    (" opt --dirbol\nwhile $<3\ndb 1\nendw\n", "010101"),
    (" opt --dirbol\nrept 2\ndb 1\nendr\n", "0101"),
    (" opt --dirbol\n.(1+1) nop\n", "0000"),
    (" opt --dirbol\n.x nop\n", "00"),
    (" opt --dirbol\nifdef q\ndb 1\nendif\ndb 2\n", "02"),
    (" opt --dirbol\ndefarray a 1,2\ndb a[1]\n", "02"),
    (
        " opt --syntax=s\n define ab 1\n db ab_c\nab_c equ 9\nab__d equ 8\n db ab__d\n",
        "0908",
    ),
    (
        " opt --syntax=s\n define __x 4\n db __x\n db __COUNTER__,__LINE__\n",
        "040004",
    ),
    (
        " opt --syntax=s\nm macro p\nl_p: db p\n endm\n m 3\n dw l_p\n",
        "030000",
    ),
    (
        " opt --dirbol\ndup 2\n dup 2\n nop\nedup\n db 1\nEDUP\n",
        "000001000001",
    ),
    (" opt --dirbol\ndup 2\n.edup\n", ""),
    (" opt --dirbol\ndup 2\n opt reset\n nop\nedup\n", "0000"),
    (
        " opt --dirbol\n macro db\n dw 0\n endm\ndb 6\n db\n",
        "060000",
    ),
    (" opt --dirbol\nend\n.end\n db 4\n", "04"),
    (" opt --dirbol\ndb 1\ndb: db 2\n db db\n", "010201"),
];

const REFUSES: &[&str] = &[
    " define ab 1\n opt --syntax=s\n db ab,ab+1,(ab)\n opt --syntax=S\n",
    "m macro x\n db .x\n db l.x\n endm\n opt --syntax=s\nl:\n.x: m 2\n",
    " opt --dirbol\nld a,1\n",
    " opt --dirbol\ndefine q 3\n db q\ninclude \"zz\"\n",
    " opt push --dirbol\ndb 1\n opt pop\ndb 1\n",
    " opt --dirbol\nif 0\nx if 1\n db 1\nendif\nendif\n db 2\n",
    " opt --dirbol\nstruct S\nbyte byte 1\nbyte 2\nends\n S\n",
    " opt --dirbol\nORG $8000\nDB 1\nDb 2\n",
    " opt --dirbol\n@db 1\n",
    " opt --dirbol\ndb macro\n nop\n endm\n db 1\n",
    "db macro\n nop\n endm\n opt --dirbol\ndb\ndb 1\n",
    " opt --dirbol\ndb=5\n",
    " opt --dirbol\ndb equ 5\n",
    " opt --dirbol\nopt reset\ndb 1\n",
    " opt --dirbol\n.2\n",
    " opt --dirbol\n dup 2\n1 edup\n nop\n edup\n",
    " opt --dirbol\ndup 2\nx dup 2\nnop\nedup\nedup\n",
    " opt --dirbol\ndup 2\nedup: nop\nedup\n",
    " opt --dirbol\nm macro\ndup 2\n nop\nendm\nendm\n m\n",
    " dup 2\nedup\n nop\n edup\n",
    " opt --dirbol\ndup 2\nend\n nop\nedup\n",
];

#[test]
fn dirbol_and_whole_names_match_sjasmplus() {
    for (program, bytes) in BUILDS {
        let done = assemble_sjasmplus(program).unwrap_or_else(|error| panic!("{program}: {error}"));
        let hex: String = done.bytes.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, *bytes, "{program}");
    }
}

#[test]
fn what_sjasmplus_refuses_is_refused() {
    for program in REFUSES {
        assert!(assemble_sjasmplus(program).is_err(), "{program}");
    }
}
