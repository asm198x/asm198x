//! `SAVEDEV`, `SAVE3DOS`, `SAVEAMSDOS` and `SAVECPCSNA`, against what SjASMPlus
//! 1.24.0 gave each program with `--raw`: the files it wrote and its warnings, or the start of its
//! first error.

use asm198x::assemble_sjasmplus_files;
use asm198x::source::MemoryLoader;

/// A program, the length and CRC-32 of each file it writes, and its warnings
/// by line.
type Measured = (
    &'static str,
    &'static [(&'static str, usize, u32)],
    &'static [(usize, &'static str)],
);

const WRITES: &[Measured] = &[
    (
        " device zxspectrum48\n org $8000\na: db 1,2,3\n save3dos \"o\",$8000,3\n",
        &[("o", 131, 0xB2FE9E9E)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n save3dos \"o\",$8000,3,0\n",
        &[("o", 131, 0x8788C594)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n save3dos \"o\",$8000,3,0,10,2\n",
        &[("o", 131, 0x65065BA3)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n save3dos \"o\",$8000,3,1\n",
        &[("o", 131, 0x870D1914)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n save3dos \"o\",$8000,3,2,$3456,$ABCD\n",
        &[("o", 131, 0x91E7044E)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n save3dos \"o\",$8000,3,3,$12345,-2\n",
        &[("o", 131, 0xBA70B749)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n save3dos \"o\",$8000,3,3,-1,-1\n",
        &[("o", 131, 0xB2FE9E9E)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n save3dos \"o\",0,$10000\n",
        &[("o", 65664, 0x167B6D7C)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1\n save3dos \"o\",x,1\nx equ $8000\n",
        &[("o", 129, 0xF5558BF6)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1\n save3dos \"o\",$8000,1\n org $8000\n db 2\n",
        &[("o", 129, 0xF5558BF6)],
        &[(
            5,
            "ORG does not pad output file to reach target address, bytes skipped: -1",
        )],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1\n save3dos \"o\",$8000,1\n",
        &[("o", 129, 0xF5558BF6)],
        &[],
    ),
    (
        " device zxspectrum128\n org $8000\n db 1,2,3\n savedev \"o\",2,0,3\n",
        &[("o", 3, 0x55BC801D)],
        &[],
    ),
    (
        " device zxspectrum128\n org $8000\n db 1,2,3\n savedev \"o\",0,$8000,3\n",
        &[("o", 3, 0x55BC801D)],
        &[],
    ),
    (
        " device zxspectrum128\n org $8000\n db 1,2,3\n savedev \"o\",3,-$4000,3\n",
        &[("o", 3, 0x55BC801D)],
        &[],
    ),
    (
        " device zxspectrum128\n org $8000\n db 1,2,3\n savedev \"o\",0,0,$20000\n",
        &[("o", 131072, 0xEAB0DD43)],
        &[],
    ),
    (
        " device zxspectrum128\n org $8000\n db 1\n savedev \"o\",2,0,0\n",
        &[],
        &[(4, "[SAVEDEV] zero length requested")],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1\n savedev \"o\",p,0,1\np equ 2\n",
        &[("o", 1, 0xA505DF1B)],
        &[],
    ),
    (
        " device zxspectrumnext\n mmu 0,30\n org 0\n db 9\n savedev \"o\",30,0,2\n",
        &[("o", 2, 0x901BA9B6)],
        &[],
    ),
    (
        " device zxspectrum128\n org $8000\n db 1\n savedev \"o\",2,0,1\n org $8000\n db 2\n",
        &[("o", 1, 0xA505DF1B)],
        &[(
            5,
            "ORG does not pad output file to reach target address, bytes skipped: -1",
        )],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n saveamsdos \"o\",$8000,3\n",
        &[("o", 131, 0x4E9CBD31)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n saveamsdos \"o\",$8000,3,$8001\n",
        &[("o", 131, 0x8E2106D6)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n saveamsdos \"o\",$8000,3,$8001,0\n",
        &[("o", 131, 0x0F2C325F)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n saveamsdos \"o\",$8000,3,0,255\n",
        &[("o", 131, 0xA869CF74)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n saveamsdos \"o\",$8000,3,0,256\n",
        &[("o", 131, 0xCF9189B8)],
        &[(4, "value 0x100 is truncated to 8bit value: 0x00")],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n saveamsdos \"o\",$8000,3,0,-1\n",
        &[("o", 131, 0xCF9189B8)],
        &[(4, "value 0xFFFFF000 is truncated to 8bit value: 0x00")],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n saveamsdos \"o\",$8000,3,$12345\n",
        &[("o", 131, 0xBFEE0320)],
        &[(4, "value 0x12345 is truncated to 16bit value: 0x2345")],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n saveamsdos \"o\",$8000,3,-1\n",
        &[("o", 131, 0x94F25CE1)],
        &[(4, "value 0xFFFFFFFF is truncated to 16bit value: 0xFFFF")],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1\n saveamsdos \"o\",0,$10000\n",
        &[("o", 65664, 0x86FE0218)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1\n saveamsdos \"abc.bin\",$8000,1\n",
        &[("abc.bin", 129, 0x306841AD)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1\n saveamsdos \"o\",$8000,1\n",
        &[("o", 129, 0x306841AD)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecpcsna \"o\",$8000\n",
        &[("o", 65792, 0xF83F01F6)],
        &[],
    ),
    (
        " device amstradcpc6128\n org $8000\n db 1,2,3\n savecpcsna \"o\",$8000\n",
        &[("o", 131328, 0x33134612)],
        &[],
    ),
    (
        " device amstradcpc6128\n org $8000\n db 1\n mmu 3,5\n savecpcsna \"o\",$8000\n",
        &[("o", 131328, 0x6E9E5340)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\ns: db 1\n savecpcsna \"o\"\n end s\n",
        &[("o", 65792, 0x0F34989C)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\ns: db 1\n savecpcsna \"o\",$9000\n end s\n",
        &[("o", 65792, 0x585786C8)],
        &[(
            4,
            "[SAVECPCSNA] Start address was also defined by END, SAVECPCSNA argument used instead",
        )],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1\n savecpcsna \"o\",$12345\n",
        &[("o", 65792, 0x29DD818A)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1\n savecpcsna \"o\",$8000\n org $8000\n db 2\n",
        &[("o", 65792, 0x0F34989C)],
        &[(
            5,
            "ORG does not pad output file to reach target address, bytes skipped: -1",
        )],
    ),
];

const REFUSED: &[(&str, &str)] = &[
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n save3dos \"o\",$8000,3,,5\n",
        "Unexpected: ,,5",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1\n save3dos \"o\",$8000,0\n",
        "[SAVE3DOS] [address, size] region outside of 64ki",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1\n save3dos \"o\",$FFFF,2\n",
        "[SAVE3DOS] [address, size] region outside of 64ki",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1\n save3dos \"o\",-1,2\n",
        "[SAVE3DOS] [address, size] region outside of 64ki",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1\n save3dos \"o\",$8000,1,4\n",
        "[SAVE3DOS] expected type 0..3",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1\n save3dos \"o\",$8000,1,-1\n",
        "[SAVE3DOS] expected type 0..3",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1\n save3dos \"o\",$8000\n",
        "[SAVE3DOS] expected syntax is <filename>,<address>,<size>[,<type>[,<w2_line>[,<w3>]]]",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1\n save3dos \"o\"\n",
        "[SAVE3DOS] expected syntax is <filename>,<address>,<size>[,<type>[,<w2_line>[,<w3>]]]",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1\n save3dos \"o\",$8000,1,3,1,2,3\n",
        "[SAVE3DOS] expected syntax is <filename>,<address>,<size>[,<type>[,<w2_line>[,<w3>]]]",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1\n save3dos \"o\",$8000,1,\n",
        "[SAVE3DOS] expected syntax is <filename>,<address>,<size>[,<type>[,<w2_line>[,<w3>]]]",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1\n save3dos \"o\",$8000,1,3,,7\n",
        "Unexpected: ,,7",
    ),
    (
        " save3dos \"o\",$8000,1\n",
        "SAVE3DOS works in real device emulation mode (See DEVICE)",
    ),
    (
        " device zxspectrum128\n org $8000\n db 1\n savedev \"o\",0,0,$20001\n",
        "[SAVEDEV] invalid end address (bad length?): 131073",
    ),
    (
        " device zxspectrum128\n org $8000\n db 1\n savedev \"o\",8,0,1\n",
        "[SAVEDEV] page number is out of range: 8",
    ),
    (
        " device zxspectrum128\n org $8000\n db 1\n savedev \"o\",-1,0,1\n",
        "[SAVEDEV] page number is out of range: -1",
    ),
    (
        " device zxspectrum128\n org $8000\n db 1\n savedev \"o\",0,-1,1\n",
        "[SAVEDEV] calculated start address is out of range: -1",
    ),
    (
        " device zxspectrum128\n org $8000\n db 1\n savedev \"o\",7,$4000,1\n",
        "[SAVEDEV] calculated start address is out of range: 131072",
    ),
    (
        " device zxspectrum128\n org $8000\n db 1\n savedev \"o\",2,0,-1\n",
        "[SAVEDEV] invalid end address (bad length?): 32767",
    ),
    (
        " device zxspectrum128\n org $8000\n db 1\n savedev \"o\",2,0\n",
        "Expected syntax SAVEDEV <filename>,<startPage>,<startOffset>,<length>",
    ),
    (
        " device zxspectrum128\n org $8000\n db 1\n savedev \"o\"\n",
        "Expected syntax SAVEDEV <filename>,<startPage>,<startOffset>,<length>",
    ),
    (
        " device zxspectrum128\n org $8000\n db 1\n savedev \"o\",2,0,1,1\n",
        "Unexpected: ,1",
    ),
    (
        " device zxspectrum128\n org $8000\n db 1\n savedev \"o\",2,,1\n",
        "Expected syntax SAVEDEV <filename>,<startPage>,<startOffset>,<length>",
    ),
    (
        " savedev \"o\",2,0,1\n",
        "SAVEDEV only allowed in real device emulation mode (See DEVICE)",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n saveamsdos \"o\",$8000,3,,1\n",
        "Unexpected: ,,1",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n saveamsdos \"o\",$8000,3,\n",
        "[SAVEAMSDOS] expected syntax is <filename>,<address>,<size>[,<start = 0>[,<type = 2>]",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n saveamsdos \"o\",$8000,3,1,2,3\n",
        "[SAVEAMSDOS] expected syntax is <filename>,<address>,<size>[,<start = 0>[,<type = 2>]",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1\n saveamsdos \"o\",$FFFF,2\n",
        "[SAVEAMSDOS] [address, size] region outside of 64ki",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1\n saveamsdos \"o\",$8000,0\n",
        "[SAVEAMSDOS] [address, size] region outside of 64ki",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1\n saveamsdos \"o\",$8000\n",
        "[SAVEAMSDOS] expected syntax is <filename>,<address>,<size>[,<start = 0>[,<type = 2>]",
    ),
    (
        " saveamsdos \"o\",$8000,1\n",
        "SAVEAMSDOS works in real device emulation mode (See DEVICE)",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1\n savecpcsna \"o\"\n",
        "[SAVECPCSNA] No start address defined",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1\n savecpcsna \"o\",-1\n",
        "[SAVECPCSNA] Negative values are not allowed",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1\n savecpcsna \"o\",$8000,1\n",
        "Unexpected: ,1",
    ),
    (
        " device amstradcpcplus\n org $8000\n db 1\n savecpcsna \"o\",$8000\n",
        "[SAVECPCSNA] Device must be AMSTRADCPC464 or AMSTRADCPC6128.",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1\n savecpcsna \"o\",$8000\n",
        "[SAVECPCSNA] Device must be AMSTRADCPC464 or AMSTRADCPC6128.",
    ),
    (
        " savecpcsna \"o\",$8000\n",
        "SAVECPCSNA only allowed in real device emulation mode (See DEVICE)",
    ),
];

/// The CRC-32 zip files use.
fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
            (crc >> 1) ^ (0xEDB8_8320 * (crc & 1))
        })
    })
}

fn assemble(program: &str) -> Result<asm198x::AssemblyResult, asm198x::MultiFileError> {
    assemble_sjasmplus_files(program, "p.asm", &MemoryLoader::new())
}

#[test]
fn saves_match_sjasmplus() {
    for (program, files, warnings) in WRITES {
        let done = assemble(program).unwrap_or_else(|e| panic!("{program}: {}", e.error.message));
        let mut wrote: Vec<(String, usize, u32)> = done
            .artifacts
            .iter()
            .map(|a| (a.name.clone(), a.bytes.len(), crc32(&a.bytes)))
            .collect();
        wrote.sort();
        let expected: Vec<(String, usize, u32)> = files
            .iter()
            .map(|(name, length, crc)| ((*name).to_owned(), *length, *crc))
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
fn saves_sjasmplus_refuses_are_refused() {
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
