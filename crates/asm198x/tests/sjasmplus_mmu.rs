//! `MMU` and `ORG address,page`, against what SjASMPlus 1.24.0 gave each
//! program with `--raw`: the files it wrote and its warnings, or the start of
//! its first error.

use asm198x::assemble_sjasmplus_files;
use asm198x::source::MemoryLoader;

/// A program, the files it writes in hex, and its warnings by line.
type Measured = (
    &'static str,
    &'static [(&'static str, &'static str)],
    &'static [(usize, &'static str)],
);

const WRITES: &[Measured] = &[
    // The page `n` moves on to is forgotten before the next pass.
    (
        " device zxspectrumnext\n org $c000\n db 1\n mmu 6 n,20,$dfff\n db 2\n mmu 6,0\n savebin \"a\",$c000,1\n",
        &[("a", "01")],
        &[],
    ),
    (
        " device zxspectrumnext\n org $8000\n mmu 0,5\n db 1\n savebin \"a\",0,2\n",
        &[("a", "0000")],
        &[],
    ),
    (
        " device zxspectrumnext\n mmu 6,20,$c000\n db 1\n dw $\n savebin \"a\",$c000,3\n",
        &[("a", "0101c0")],
        &[],
    ),
    (
        " device zxspectrumnext\n mmu 6 n,20\n org $dfff\n db 1,2,3\n mmu 6,21\n savebin \"a\",$c000,2\n",
        &[("a", "0203")],
        &[],
    ),
    (
        " device zxspectrumnext\n mmu 6 w,20\n org $dfff\n db 1,2,3\n savebin \"a\",$c000,2\n savebin \"b\",$dfff,1\n",
        &[("a", "0000"), ("b", "01")],
        &[(4, "Write outside of memory slot")],
    ),
    (
        " device zxspectrumnext\n mmu 6,20\n org $dfff\n db 1,2,3\n savebin \"a\",$dfff,3\n",
        &[("a", "010203")],
        &[],
    ),
    (" device zxspectrumnext\n mmu $c000,20\n", &[], &[]),
    (
        " device zxspectrumnext\n mmu 6 x,20\n",
        &[],
        &[(2, "[MMU] Unknown slot option (legal: e, w, n): x,20")],
    ),
    (
        " device zxspectrumnext\n mmu 6,20,$10000\n db 1\n",
        &[],
        &[
            (2, "value 0x10000 is truncated to 16bit value: 0x0000"),
            (
                2,
                "[MMU] Requested ORG address 0x0000 is out of range 0xC000..0xDFFF",
            ),
        ],
    ),
    (
        " mmu 6,20\n",
        &[],
        &[(
            1,
            "MMU is allowed only in real device emulation mode (See DEVICE)",
        )],
    ),
    (
        " device zxspectrum128\n mmu 3,1\n org $c000\n db 7\n mmu 3,2\n db 8\n mmu 3,1\n savebin \"a\",$c000,2\n",
        &[("a", "0700")],
        &[],
    ),
    (" device zxspectrum48\n mmu 0,1\n", &[], &[]),
    (
        " device zxspectrumnext\nx: mmu 6,20,$c000\n dw x,$\n savebin \"a\",$c000,4\n",
        &[("a", "000000c0")],
        &[],
    ),
    (
        " device zxspectrumnext\n mmu 6 7,20,$c000\n slot 6\n page 30\n db 5\n page 20\n savebin \"a\",$c000,1\n",
        &[("a", "00")],
        &[],
    ),
    (
        " device zxspectrumnext\n mmu 6,20\n page 31\n org $e000\n db 5\n mmu 7,31\n savebin \"a\",$e000,1\n",
        &[("a", "05")],
        &[],
    ),
    (
        " device zxspectrumnext\n db 1\n mmu 6,20,$c000\n db 2\n",
        &[],
        &[],
    ),
    (
        " device zxspectrumnext\n mmu 6,20,$c000\nlab: db 1\n db $$,$$lab\n savebin \"a\",$c000,3\n",
        &[("a", "011414")],
        &[],
    ),
    (
        " device zxspectrumnext\n org $c000,20\n db 1\n savebin \"a\",$c000,1\n",
        &[("a", "01")],
        &[(
            2,
            "[ORG] page argument affects current slot while address is outside: address 0xC000 vs slot 7 range 0xE000..0xFFFF",
        )],
    ),
    (
        " device zxspectrumnext\n slot 6\n org $c000,20\n db 1\n savebin \"a\",$c000,1\n",
        &[("a", "01")],
        &[],
    ),
    (
        " device zxspectrumnext\n mmu 6 n,20\n org $dffe\n db 1,2\n db 3\n dw $\n db $$\n savebin \"a\",$c000,4\n",
        &[("a", "0301c015")],
        &[],
    ),
    (
        " device zxspectrumnext\n mmu 6 n,20,$dffe\n db 1,2\nx: dw x,$\n savebin \"a\",$c000,4\n",
        &[("a", "00c000c0")],
        &[],
    ),
    (
        " device zxspectrumnext\n mmu 6 n,20,$dffe\n db 1,2,3,4\nx: db $$x,$$\n dw x\n savebin \"a\",$c000,6\n",
        &[("a", "0304151502c0")],
        &[],
    ),
    (
        " device zxspectrumnext\n mmu 6 n,20,$c000\n ds 20000,7\n dw $\n db $$\n savebin \"a\",$c000,2\n",
        &[("a", "0707")],
        &[],
    ),
    (
        " device zxspectrumnext\n mmu 6 n,20,$dfff\n ld hl,$\n dw $\n savebin \"a\",$c000,4\n",
        &[("a", "ffdf02c0")],
        &[],
    ),
    (
        " device zxspectrumnext\n mmu 6 e,20,$dfff\n db 1\n org $e000\n db 2\n savebin \"a\",$e000,1\n",
        &[("a", "02")],
        &[],
    ),
    (
        " device zxspectrumnext\n mmu 6 w,20,$dfff\n db 1\n db 2\n db 3\n savebin \"a\",$e000,2\n",
        &[("a", "0203")],
        &[(4, "Write outside of memory slot")],
    ),
    (
        " device zxspectrumnext\n mmu 6 w,20,$dfff\n db 1\n",
        &[],
        &[],
    ),
    (
        " device zxspectrumnext\n mmu 6 n,20\n org $c000\n db 1\n org $dfff\n db 5,6\n savebin \"a\",$c000,1\n",
        &[("a", "06")],
        &[(
            5,
            "ORG does not pad output file to reach target address, bytes skipped: 8190",
        )],
    ),
    (
        " device zxspectrumnext\n mmu 6 n,20,$dfff\n page 30\n db 5,6\n savebin \"a\",$c000,1\n mmu 6,21\n savebin \"b\",$c000,1\n",
        &[("a", "06"), ("b", "06")],
        &[],
    ),
    (
        " device zxspectrumnext\n mmu 5 n,20,$bfff\n db 5,6\n savebin \"a\",$a000,1\n",
        &[("a", "06")],
        &[],
    ),
    (
        " device zxspectrumnext\n mmu 7 n,20,$ffff\n db 5,6\n db 7\n dw $\n savebin \"a\",$e000,4\n",
        &[("a", "060702e0")],
        &[],
    ),
    (
        " device zxspectrumnext\n mmu 7 n,20,$ffff\n db 5\nx: dw x\n savebin \"a\",$e000,2\n",
        &[("a", "00e0")],
        &[],
    ),
    (
        " device zxspectrumnext\n mmu 6 n,20,$dffe\n disp $4000\n db 1,2,3\n dw $,$$$\n ent\n dw $\n savebin \"a\",$c000,8\n",
        &[("a", "03034001c005c000")],
        &[],
    ),
    (
        " device zxspectrumnext\n mmu 6 n,20,$dffe\n mmu 6,40\n db 1,2,3\n savebin \"a\",$c000,1\n savebin \"b\",$e000,1\n",
        &[("a", "00"), ("b", "03")],
        &[],
    ),
    (
        " device zxspectrumnext\n mmu 6,20,$dffe\n disp $100\n mmu 7,30,$e000\n db 1\n dw $,$$$\n ent\n savebin \"a\",$e000,6\n",
        &[("a", "e0ffdf000000")],
        &[(
            4,
            "ORG-address set inside displaced block, the physical address is not modified, only displacement address",
        )],
    ),
    (
        " device zxspectrumnext\n mmu 6 n,20,$dfff\n db 1,2\n output \"o\"\n db 3\n org $c100\n db 4\n",
        &[("o", "0304")],
        &[(
            6,
            "ORG does not pad output file to reach target address, bytes skipped: 254",
        )],
    ),
    (
        " device zxspectrumnext\n output \"o\"\n db 1\n mmu 6,20,$c000\n db 2\n",
        &[("o", "0102")],
        &[],
    ),
    (
        " device zxspectrumnext\n output \"o\"\n mmu 6 n,20,$dfff\n db 1,2,3\n db 4\n",
        &[("o", "01020304")],
        &[],
    ),
    (
        " device zxspectrumnext\n mmu 6 7,20,$a000\n",
        &[],
        &[(
            2,
            "[MMU] Requested ORG address 0xA000 is out of range 0xC000..0xFFFF",
        )],
    ),
    (" device zxspectrumnext\n mmu 6 7,20,$e000\n", &[], &[]),
    (" device zxspectrumnext\n mmu 6 N , 20\n", &[], &[]),
    (" device zxspectrumnext\nn equ 7\n mmu 6 n,20\n", &[], &[]),
    (" device zxspectrumnext\n mmu 6 (7),20\n", &[], &[]),
    (" device zxspectrumnext\n mmu 6 n,x\nx equ 20\n", &[], &[]),
    (
        " device zxspectrumnext\n slot 6\n page 20\n org $dfff\n db 1,2\n page 21\n savebin \"a\",$dfff,2\n",
        &[("a", "0002")],
        &[],
    ),
];

const REFUSED: &[(&str, &str)] = &[
    (
        " device zxspectrumnext\n mmu 6 e,20\n org $dfff\n db 1,2,3\n",
        "Write outside of memory slot: 57344",
    ),
    (
        " device zxspectrumnext\n mmu $c000 $ffff,20\n org $c000\n db 1\n savebin \"a\",$c000,1\n",
        "[MMU] Slot number(s) must be in range 0..7 (or exact starting address of slot) and form a range",
    ),
    (
        " device zxspectrumnext\n mmu 8,20\n",
        "[MMU] Slot number(s) must be in range 0..7 (or exact starting address of slot) and form a range",
    ),
    (
        " device zxspectrumnext\n mmu 3 1,20\n",
        "[MMU] Slot number(s) must be in range 0..7 (or exact starting address of slot) and form a range",
    ),
    (
        " device zxspectrumnext\n mmu 6,999\n",
        "[MMU] Requested page(s) must be in range 0..223",
    ),
    (
        " device zxspectrumnext\n mmu 6 7,223\n",
        "[MMU] Requested page(s) must be in range 0..223",
    ),
    (
        " device zxspectrumnext\n mmu 6\n",
        "[MMU] Second slot number parsing failed",
    ),
    (
        " device zxspectrumnext\n mmu\n",
        "[MMU] First slot number parsing failed",
    ),
    (
        " device zxspectrumnext\n mmu 6 7 n,20\n",
        "[MMU] Comma and page number expected after slot info",
    ),
    (
        " device zxspectrumnext\n mmu 6,20,\n",
        "[MMU] address parsing failed",
    ),
    (
        " device zxspectrumnext\n org $c000,999\n",
        "[ORG] Page number must be in range 0..223: 999",
    ),
    (" org $c000,2\n", "Unexpected"),
    (
        " device zxspectrumnext\n mmu 6 n,223,$dfff\n db 1,2\n",
        "No more memory pages to map next one into slot: 6",
    ),
    (
        " device zxspectrumnext\n mmu 6 n,223,$dfff\n db 1\n",
        "No more memory pages to map next one into slot: 6",
    ),
    (
        " device zxspectrumnext\n mmu 6 e,20,$dfff\n db 1\n db 2\n",
        "Write outside of memory slot: 57344",
    ),
    (" device zxspectrumnext\n mmu 6,20,1,2\n", "Unexpected"),
    (
        " device zxspectrumnext\n mmu -1,20\n",
        "[MMU] Slot number(s) must be in range 0..7 (or exact starting address of slot) and form a range",
    ),
    (" device zxspectrumnext\n org $c000,20,3\n", "Unexpected"),
];

fn assemble(program: &str) -> Result<asm198x::AssemblyResult, asm198x::MultiFileError> {
    assemble_sjasmplus_files(program, "p.asm", &MemoryLoader::new())
}

#[test]
fn mapped_pages_match_sjasmplus() {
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
fn mappings_sjasmplus_refuses_are_refused() {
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
fn values_that_cannot_be_read_are_refused() {
    for line in ["mmu 6n,20", "mmu 6 7,20 21", "org $c000,"] {
        let program = format!(" device zxspectrumnext\n {line}\n");
        assert!(assemble(&program).is_err(), "{line}");
    }
}
