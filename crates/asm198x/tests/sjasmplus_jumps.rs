//! Jumps to labels named like registers, against what SjASMPlus 1.24.0 gave each program with `--raw`:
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
        "b: nop\n call b\n call nz,b\n",
        &[("", "00cd0000c40000")],
        &[],
    ),
    (
        "a: nop\n djnz a\n jr a\n jr nz,a\n",
        &[("", "0010fd18fb20f9")],
        &[],
    ),
    ("hl: nop\n jr hl\n jr c,hl\n", &[("", "0018fd38fb")], &[]),
    (
        "hl: nop\n call hl\n djnz hl\n",
        &[("", "00cd000010fa")],
        &[],
    ),
    ("b: nop\n jp nz,b\n", &[("", "00c20000")], &[]),
    ("hl: nop\n jp nz,hl\n", &[("", "00c20000")], &[]),
    ("hl: nop\n jp hl\n", &[("", "00e9")], &[]),
    ("ix: nop\n call ix\n jr ix\n", &[("", "00cd000018fa")], &[]),
    (
        "c: nop\n jr c,c\n call c,c\n jp c,c\n",
        &[("", "0038fddc0000da0000")],
        &[],
    ),
    ("b: nop\n call b+1\n jr b+1\n", &[("", "00cd010018fb")], &[]),
    ("b: nop\n call (b)\n", &[("", "00cd0000")], &[]),
    ("hl: nop\n call (hl)\n", &[("", "00cd0000")], &[]),
    ("hl: nop\n jr (hl)\n", &[("", "0018fd")], &[]),
    ("af: nop\n call af\n jr af\n", &[("", "00cd000018fa")], &[]),
    (
        "i: nop\n call i\n jr r\nr: nop\n",
        &[("", "00cd0000180000")],
        &[],
    ),
    (
        "ixl: nop\n call ixl\n djnz ixl\n",
        &[("", "00cd000010fa")],
        &[],
    ),
    ("b: nop\n rst b\n", &[("", "00c7")], &[]),
    (
        "sp: nop\n jr sp\n call z,sp\n",
        &[("", "0018fdcc0000")],
        &[],
    ),
    ("B: nop\n call B\n", &[("", "00cd0000")], &[]),
    ("c: nop\n djnz c\n", &[("", "0010fd")], &[]),
    ("hl: nop\n jp nz,(hl)\n", &[("", "00c20000")], &[]),
    (
        " jp hl\n jp ix\n jp iy\n jp HL\n",
        &[("", "e9dde9fde9e9")],
        &[],
    ),
    ("hl: nop\n call nz,(hl)\n", &[("", "00c40000")], &[]),
    ("a: nop\n call (a)+1\n", &[("", "00cd0100")], &[]),
    ("c: nop\n djnz (c)\n", &[("", "0010fd")], &[]),
    ("a: nop\n call a,a\n", &[("", "00cd0000cd0000")], &[]),
    ("c: nop\n rst (c)\n", &[("", "00c7")], &[]),
    (
        "@b: nop\n module m\n call b\n endmodule\n",
        &[("", "00cd0000")],
        &[],
    ),
    (
        "hl: nop\n jp nz,(ix)\nix: nop\n",
        &[("", "00c2040000")],
        &[],
    ),
    (
        "b: nop\n ld a,b\n call b\n cp b\n",
        &[("", "0078cd0000b8")],
        &[],
    ),
];

const REFUSED: &[(&str, &str)] = &[
    ("b: nop\n jp b\n", "Illegal instruction"),
    ("c: nop\n jr c\n", "[JR cc] Comma expected"),
    ("c: nop\n call c\n", "[CALL cc] Comma expected"),
    ("c: nop\n jp c\n", "[JP cc] Comma expected"),
    ("z: nop\n jr z\n", "[JR cc] Comma expected"),
    ("nz: nop\n call nz\n", "[CALL cc] Comma expected"),
    ("m: nop\n jp m\n call m,m\n", "[JP cc] Comma expected"),
    (" call b\n", "Label not found"),
    (" jr hl\n", "Label not found"),
    ("po: nop\n jr po\n", "[JR] Illegal condition"),
    ("hl: nop\n call [hl]\n", "Syntax error"),
    ("hl: nop\n jr [hl]\n", "Syntax error"),
    ("hl: nop\n jp nz,[hl]\n", "Syntax error"),
    ("b: nop\nd: nop\n jr nz,b,,z,d\n", "Unexpected"),
    (" jp hl,,ix\n", "Unexpected"),
    (".a: nop\n call a\n", "Label not found"),
    ("bc: nop\n jp bc\n", "Illegal instruction"),
];

fn assemble(program: &str) -> Result<asm198x::AssemblyResult, asm198x::MultiFileError> {
    assemble_sjasmplus_files(program, "p.asm", &MemoryLoader::new())
}

#[test]
fn jumps_match_sjasmplus() {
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
fn jumps_sjasmplus_refuses_are_refused() {
    for (program, message) in REFUSED {
        assert!(
            assemble(program).is_err(),
            "{program}: SjASMPlus says {message}"
        );
    }
}
