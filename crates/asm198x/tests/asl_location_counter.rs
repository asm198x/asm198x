//! The location-counter symbol in the asl-arbitrated dialects (#1132).
//!
//! asl spells the location counter `$` on nine of its chips and refuses `*`
//! where a value starts; on its Motorola-style chips it is `*`, and `$` is
//! refused. The bytes below are `asl -L` output (asl 1.42 Bld 311) at
//! `org 256`, so they pin the value as well as the spelling.

use asm198x::{AsmError, AssemblyResult};

type Assemble = fn(&str) -> Result<AssemblyResult, AsmError>;

const DOLLAR: &[(&str, Assemble, &str, &[u8])] = &[
    (
        "8080",
        asm198x::assemble_i8080,
        "jmp $+3\nlxi h,$",
        &[0xC3, 0x03, 0x01, 0x21, 0x03, 0x01],
    ),
    (
        "1802",
        asm198x::assemble_1802,
        "br $\nlbr $+1",
        &[0x30, 0x00, 0xC0, 0x01, 0x03],
    ),
    (
        "8048",
        asm198x::assemble_8048,
        "jmp $\njmp $+2",
        &[0x24, 0x00, 0x24, 0x04],
    ),
    (
        "SC/MP",
        asm198x::assemble_scmp,
        "ldi $-0xF0\nld $-0x100+2(1)",
        &[0xC4, 0x10, 0xC1, 0x04],
    ),
    (
        "F8",
        asm198x::assemble_f8,
        "br $\ndci $+1",
        &[0x90, 0xFF, 0x2A, 0x01, 0x03],
    ),
    (
        "2650",
        asm198x::assemble_2650,
        "bctr,un $\nbcta,un $+3",
        &[0x1B, 0x7E, 0x1F, 0x01, 0x05],
    ),
    (
        "TMS7000",
        asm198x::assemble_tms7000,
        "jmp $\nbr @$+2",
        &[0xE0, 0xFE, 0x8C, 0x01, 0x04],
    ),
    (
        "TMS9900",
        asm198x::assemble_tms9900,
        "b @$+2\nli r1,$",
        &[0x04, 0x60, 0x01, 0x02, 0x02, 0x01, 0x01, 0x04],
    ),
    (
        "Z8000",
        asm198x::assemble_z8000,
        "jr $+4\nldar r1,$\nld r1,#$*2",
        &[0xE8, 0x01, 0x34, 0x01, 0xFF, 0xFC, 0x21, 0x01, 0x02, 0x0C],
    ),
];

const STAR: &[(&str, Assemble)] = &[
    ("6800", asm198x::assemble_m6800),
    ("PDP-11", asm198x::assemble_pdp11),
    ("CP1610", asm198x::assemble_cp1610),
];

fn source(lines: &str) -> String {
    let mut s = String::from("\torg 256\n");
    for l in lines.lines() {
        s.push('\t');
        s.push_str(l);
        s.push('\n');
    }
    s
}

#[test]
fn dollar_is_the_location_counter_where_asl_says_so() {
    for (chip, assemble, lines, want) in DOLLAR {
        let got = assemble(&source(lines))
            .unwrap_or_else(|e| panic!("{chip}: `{lines}` should assemble: {e:?}"));
        assert_eq!(got.bytes, *want, "{chip}: {lines}");
        // asl refuses `*` where a value starts, and still multiplies after one.
        assert!(
            assemble(&source("x equ *")).is_err(),
            "{chip}: `*` is not the location counter"
        );
        assert!(
            assemble(&source("x equ 2*3")).is_ok(),
            "{chip}: `*` after a value multiplies"
        );
    }
}

#[test]
fn star_is_the_location_counter_on_the_motorola_style_chips() {
    for (chip, assemble) in STAR {
        assert!(
            assemble(&source("x equ *+2")).is_ok(),
            "{chip}: `*` is the location counter"
        );
        assert!(
            assemble(&source("x equ $")).is_err(),
            "{chip}: asl refuses a bare `$`"
        );
    }
}
