//! Structures' `TEXT` members, and words with `@` before them, against what
//! SjASMPlus 1.24.0 gave each program with `--raw`.

use asm198x::assemble_sjasmplus;

/// A program and its bytes in hexadecimal.
const BUILDS: &[(&str, &str)] = &[
    (
        " struct S\na text 5\nb byte 9\n ends\n org $8000\n S\n",
        "000000000009",
    ),
    (
        " struct S\na text 5,{\"ab\"}\nb byte 9\n ends\n org $8000\n S\n",
        "616262626209",
    ),
    (
        " struct S\na text 5,{\"ab\",0}\nb byte 9\n ends\n org $8000\n S\n",
        "616200000009",
    ),
    (
        " struct S\na text 5,{1,2,3,4,5}\nb byte 9\n ends\n org $8000\n S\n",
        "010203040509",
    ),
    (
        " struct S\na text 5,{}\nb byte 9\n ends\n org $8000\n S\n",
        "000000000009",
    ),
    (
        " struct S\na text 5,{ }\nb byte 9\n ends\n org $8000\n S\n",
        "000000000009",
    ),
    (
        " struct S\na text 5,{\"abcde\"}\nb byte 9\n ends\n org $8000\n S\n",
        "616263646509",
    ),
    (
        " struct S\na text 5,{'a','b'}\nb byte 9\n ends\n org $8000\n S\n",
        "616262626209",
    ),
    (
        " struct S\na text 5,{\"ab\",}\nb byte 9\n ends\n org $8000\n S\n",
        "616262626209",
    ),
    (
        " struct S\na text 5,{$41,\"b\"+1}\nb byte 9\n ends\n org $8000\n S\n",
        "416363636309",
    ),
    (
        " struct S\na text 5,{300}\nb byte 9\n ends\n org $8000\n S\n",
        "2c2c2c2c2c09",
    ),
    (
        " struct S\na text 5,{x}\n ends\nx equ 7\n S\n",
        "0707070707",
    ),
    (
        " struct S\na text 5,{\"wxyz\",46}\nb byte 9\n ends\n org $8000\nx S {\"ab\"}\nlater equ 5\n",
        "7778797a2e62",
    ),
    (
        " struct S\na text 5,{\"wxyz\",46}\nb byte 9\n ends\n org $8000\nx S ,7\nlater equ 5\n",
        "7778797a2e07",
    ),
    (
        " struct S\na text 5,{\"wxyz\",46}\nb byte 9\n ends\n org $8000\nx S {\"abcde\"}\nlater equ 5\n",
        "7778797a2e65",
    ),
    (
        " struct S\na text 5,{\"wxyz\",46}\nb byte 9\n ends\n org $8000\nx S {\"abcdef\"}\nlater equ 5\n",
        "7778797a2e66",
    ),
    (
        " struct S\na text 5,{\"wxyz\",46}\nb byte 9\n ends\n org $8000\nx S { {\"ab\"},7 }\nlater equ 5\n",
        "6162797a2e07",
    ),
    (
        " struct S\na text 5,{\"wxyz\",46}\nb byte 9\n ends\n org $8000\nx S { ,7 }\nlater equ 5\n",
        "7778797a2e07",
    ),
    (
        " struct S\na text 5,{\"wxyz\",46}\nb byte 9\n ends\n org $8000\nx S \"ab\"\nlater equ 5\n",
        "7778797a2e62",
    ),
    (
        " struct S\na text 5,{\"wxyz\",46}\nb byte 9\n ends\n org $8000\nx S {$}\nlater equ 5\n",
        "7778797a2e05",
    ),
    (
        " struct S\na text 5,{\"wxyz\",46}\nb byte 9\n ends\n org $8000\nx S {later}\nlater equ 5\n",
        "7778797a2e05",
    ),
    (
        " struct S\na text 5,{\"wxyz\",46}\nb byte 9\n ends\n org $8000\nx S {,1}\nlater equ 5\n",
        "7778797a2e01",
    ),
    (
        " struct S\na text 5,{\"wxyz\",46}\nb byte 9\n ends\n org $8000\nx S { {\"ab\"} }\nlater equ 5\n",
        "6162797a2e09",
    ),
    (
        " struct S\na text 5,{\"wxyz\",46}\nb byte 9\n ends\n org $8000\nx S { \"ab\" }\nlater equ 5\n",
        "7778797a2e62",
    ),
    (
        " struct S\na text 5,{\"wxyz\",46}\nb byte 9\n ends\n org $8000\nx S {\"é\"}\nlater equ 5\n",
        "7778797a2ea9",
    ),
    (
        " struct S\na text 5,{\"wxyz\",46}\nb byte 9\n ends\n org $8000\nx S {-1}\nlater equ 5\n",
        "7778797a2eff",
    ),
    (
        " struct S\na text 5,{\"wxyz\",46}\nb byte 9\n ends\n org $8000\nx S {256}\nlater equ 5\n",
        "7778797a2e00",
    ),
    (" struct S\na text 1\n ends\n S\n db S\n", "0001"),
    (" struct S\na text 2+1\n ends\n S\n db S\n", "00000003"),
    (
        " device zxspectrum48\n struct S\na text 4\nb byte\n ends\n org $8000\n block 8,$ff\n org $8000\n S\n savebin \"o\",$8000,8\n",
        "ffffffffffffffff0000000000",
    ),
    (
        " device zxspectrum48\n struct S\na text 4,{\"x\"}\nb byte\n ends\n org $8000\n block 8,$ff\n org $8000\n S {\"a\"}\n savebin \"o\",$8000,8\n",
        "ffffffffffffffff7878787861",
    ),
    (
        " struct S\na text 4,{\"ab\",\n \"c\"}\n ends\n S\n",
        "61626363",
    ),
    (
        " struct S\na text 4,{\"ab\"}\n ends\n S {{\"x\",\n \"y\"}}\n",
        "78796262",
    ),
    (
        " struct S\na text 4,{\"\"}\n ends\n S {{\"\",1}}\n",
        "01000000",
    ),
    (
        " struct S\na text 4,{\"ab\"} ; why\n ends\n S\n",
        "61626262",
    ),
    (
        " struct S\na text 4, { 'a'|128 }\n ends\n S {{'b'|128}}\n",
        "e2e1e1e1",
    ),
    (
        " struct S\na text 6\nb word\n ends\n org $8000\n S {{\"a\"},$1234}\nq S {{300,$},2}\n db q.b-q\n",
        "61000000000034122c0800000000020006",
    ),
    (
        " struct S\nTEXT text 2,{1}\n ends\n S\n db S.TEXT\n",
        "010100",
    ),
    ("djnz macro x\n ld b,x\n endm\n djnz 5\n", "0605"),
    (
        "djnz macro x\n dec b\n @djnz x\n endm\nq: djnz q\n",
        "0510fd",
    ),
    (" @ld a,5\n", "3e05"),
    (" @db 5\n", "05"),
    (" @nop\n", "00"),
    (" @ nop\n", "00"),
    ("@nop\n", ""),
    ("@lab: nop\n dw @lab\n", "000000"),
    ("m macro\n nop\n endm\n m\n", "00"),
    ("ld macro\n nop\n endm\n ld\n @ld a,1\n", "003e01"),
    ("db macro x\n nop\n endm\n db 1\n @db 1\n", "0001"),
    (" @org 5\n db $\n", "05"),
    ("nop macro\n @nop\n @nop\n endm\n nop : @nop\n", "000000"),
    (" @LD a,1\n", "3e01"),
    (
        "db macro x\n dw x\n endm\n db $1234\n @db $35\n @ db $36\n",
        "34123536",
    ),
    (
        "djnz macro x\n dec c\n jr nz,x\n endm\n1: djnz 1B\n1: @djnz 1B\n1: @ djnz 1B\n@label djnz label\n@label2 @djnz label2\n @djnz @label2\n",
        "0d20fd10fe10fe0d20fd10fe10fc",
    ),
    (" @.db 1\n", "01"),
    (" @db \"ab\"\n @bit 1,a\n", "6162cb4f"),
    (" @ld a,(hl) : @ inc hl\n", "7e23"),
    ("m macro\n @ld a,1\n endm\n m\n", "3e01"),
    (" @end\n db 1\n", ""),
];

const REFUSES: &[&str] = &[
    " struct S\na text 5,{1,2,3,4,5,6}\nb byte 9\n ends\n org $8000\n S\n",
    " struct S\na text 5{\"ab\"}\nb byte 9\n ends\n org $8000\n S\n",
    " struct S\na text 5,\"ab\"\nb byte 9\n ends\n org $8000\n S\n",
    " struct S\na text 5,{\"abcdef\"}\nb byte 9\n ends\n org $8000\n S\n",
    " struct S\na text 5,{\"a\" \"b\"}\nb byte 9\n ends\n org $8000\n S\n",
    " struct S\na text 5,{,}\nb byte 9\n ends\n org $8000\n S\n",
    " struct S\na text 5,{\"ab\"\nb byte 9\n ends\n org $8000\n S\n",
    " struct S\na text 5{1}\nb byte 9\n ends\n org $8000\n S\n",
    " struct S\na text 5,{x}\nb byte 9\n ends\n org $8000\n S\n",
    " struct S\na text 5,{\"a\nb\"}\nb byte 9\n ends\n org $8000\n S\n",
    " struct S\na text 5,{'a\nb'}\nb byte 9\n ends\n org $8000\n S\n",
    " struct S\na text 5,{\"wxyz\",46}\nb byte 9\n ends\n org $8000\nx S {\"ab\"},7\nlater equ 5\n",
    " struct S\na text 5,{\"wxyz\",46}\nb byte 9\n ends\n org $8000\nx S {},7\nlater equ 5\n",
    " struct S\na text 5,{\"wxyz\",46}\nb byte 9\n ends\n org $8000\nx S {\"ab\",0}\nlater equ 5\n",
    " struct S\na text 5,{\"wxyz\",46}\nb byte 9\n ends\n org $8000\nx S {1,2,3},8\nlater equ 5\n",
    " struct S\na text 5,{\"wxyz\",46}\nb byte 9\n ends\n org $8000\nx S {\"ab\"} 7\nlater equ 5\n",
    " struct S\na text 5,{\"wxyz\",46}\nb byte 9\n ends\n org $8000\nx S {\"ab\"\nlater equ 5\n",
    " struct S\na text 5,{\"wxyz\",46}\nb byte 9\n ends\n org $8000\nx S 300,7\nlater equ 5\n",
    " struct S\na text 0\n ends\n S\n db S\n",
    " struct S\na text 8193\n ends\n S\n db S\n",
    " struct S\na text -1\n ends\n S\n db S\n",
    " struct S\na text x\n ends\n S\n db S\n",
    " struct T\nt text 3,{\"q\"}\n ends\n struct S\nm T\nn T {\"zz\"}\n ends\n S\n S {{\"ab\"}},{{\"c\"}}\n",
    " struct S\na text 4,{\"ab\"} 5\n ends\n S\n",
    " @@nop\n",
    " @.ld a,1\n",
    " @foo\n",
    "m macro\n nop\n endm\n @m\n",
    " @if 1\n nop\n @endif\n",
    " @dup 2\n nop\n @edup\n",
    " @struct S\n nop\n ends\n",
];

#[test]
fn text_members_and_bare_words_match_sjasmplus() {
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
