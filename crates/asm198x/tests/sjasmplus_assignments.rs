//! Byte and diagnostic observations from SjASMPlus 1.24.0.

use asm198x::source::MemoryLoader;
use asm198x::{assemble_sjasmplus_files, assemble_sjasmplus_next_files, format_sjasmplus};

#[test]
fn assignments_match_the_reference_in_source_order() {
    let cases: &[(&str, &[u8])] = &[
        (
            "v defl 1\n dw v\nv: DEFL v+1\n dw v\nv=7\n dw v\n",
            &[1, 0, 2, 0, 7, 0],
        ),
        (" dw v\nv=6\nv: = 9\n dw v\n", &[9, 0, 9, 0]),
        ("v .defl 5\n dw v\nv:=8\n dw v\n", &[5, 0, 8, 0]),
        (
            "v=0\n IF v = 0\n db 3\n ENDIF\nv=1\n IF v = 1\n db 5\n ENDIF\n",
            &[3, 5],
        ),
        ("v=1\n dw v\nv equ 2\n dw v\n", &[1, 0, 2, 0]),
        ("v=1\n dw v\nv: nop\n dw v\n", &[1, 0, 0, 2, 0]),
        // The value is read under the label before the line: `anchor.local`.
        (
            " org $8000\nanchor: nop\n.local: nop\nv = .local\n dw v\n",
            &[0, 0, 1, 0x80],
        ),
    ];
    for (source, expected) in cases {
        let formatted = format_sjasmplus(source).expect("format assignments");
        assert_eq!(
            format_sjasmplus(&formatted).expect("format again"),
            formatted
        );
        for assemble in [assemble_sjasmplus_files, assemble_sjasmplus_next_files] {
            for input in [*source, formatted.as_str()] {
                let result = assemble(input, "test.asm", &MemoryLoader::new())
                    .unwrap_or_else(|error| panic!("{input}: {error}"));
                assert_eq!(result.bytes, *expected, "{input}");
            }
        }
    }
}

#[test]
fn assignments_keep_reference_refusals() {
    for (source, reason) in [
        ("v = later\n dw v\nlater: nop\n", "Forward reference"),
        ("v = v+1\n dw v\n", "Forward reference"),
        ("v equ 1\nv = 2\n", "Duplicate label"),
        ("v: nop\nv defl 2\n", "Duplicate label"),
        ("v DeFl 5\n dw v\n", "unknown instruction"),
        ("1=2\n", "Number labels"),
        // `v` is the main label once its first line is done, so this is
        // `v.local`.
        (
            " org $8000\nanchor: nop\n.local: nop\nv = 1\nv = .local\n dw v\n",
            "Forward reference",
        ),
    ] {
        let error = assemble_sjasmplus_files(source, "test.asm", &MemoryLoader::new())
            .expect_err("reference rejects source");
        assert!(error.to_string().contains(reason), "{source}: {error}");
    }
}
