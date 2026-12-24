//! `EMPTYTAP` and `SAVETAP`, against what SjASMPlus 1.24.0 gave each program
//! with `--raw`: the tapes it wrote, or that it refused the program.

use asm198x::assemble_sjasmplus_files;
use asm198x::source::MemoryLoader;

/// A program, and the length and CRC-32 of each file it writes.
type Measured = (&'static str, &'static [(&'static str, usize, u32)]);

const WRITES: &[Measured] = &[
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE,\"n\",$8000,2\n",
        &[("o", 27, 0xE2C6B169)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",code,\"n\",$8000,2\n",
        &[("o", 27, 0xE2C6B169)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE,\"n\",$8000,2,$9000\n",
        &[("o", 27, 0xA2B6AC4F)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE,\"n\",$8000,2,$9000,5\n",
        &[("o", 27, 0x6134A98F)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE,\"n\",$8000,0\n",
        &[("o", 32793, 0x87AAB3FE)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE,\"n\",$FFFE,5\n",
        &[("o", 27, 0xB8B3FB2C)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE,<n>,$8000,2\n",
        &[("o", 27, 0xE2C6B169)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE,\"12345678901\",$8000,2\n",
        &[("o", 27, 0xC0090539)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE,'n',$8000,2\n",
        &[("o", 27, 0xE2C6B169)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",BASIC,\"n\",$8000,4\n",
        &[("o", 29, 0x0C612948)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",BASIC,\"n\",$8000,4,10\n",
        &[("o", 29, 0xA582AA5F)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",BASIC,\"n\",$8000,4,10,2\n",
        &[("o", 29, 0x3E2D1996)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",BASIC,\"n\",$8000,4,$8000\n",
        &[("o", 29, 0x0C612948)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",BASIC,\"n\",$8000,4,10,9\n",
        &[("o", 29, 0x9F59000F)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",NUMBERS,\"n\",$8000,4\n",
        &[("o", 29, 0x1DBCE870)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",NUMBERS,\"n\",$8000,4,2\n",
        &[("o", 29, 0x53AF0645)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",NUMBERS,\"n\",$8000,4,\"b\"\n",
        &[("o", 29, 0x53AF0645)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",NUMBERS,\"n\",$8000,4,'b'\n",
        &[("o", 29, 0x53AF0645)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",NUMBERS,\"n\",$8000,4,0\n",
        &[("o", 29, 0x1DBCE870)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",NUMBERS,\"n\",$8000,4,2,7\n",
        &[("o", 29, 0x53AF0645)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CHARS,\"n\",$8000,4\n",
        &[("o", 29, 0x38978DBA)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CHARS,\"n\",$8000,4,3\n",
        &[("o", 29, 0xFA5A3BA3)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",chars,\"n\",$8000,4,26\n",
        &[("o", 29, 0x6B8818E4)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",HEADLESS,$8000,2\n",
        &[("o", 6, 0x73A953C6)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",HEADLESS,$8000,2,7\n",
        &[("o", 6, 0x831D17A0)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",HEADLESS,$8000\n",
        &[("o", 32772, 0x1301B963)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",headless,$8000,0\n",
        &[("o", 32772, 0x1301B963)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE , \"n\" , $8000 , 2\n",
        &[("o", 27, 0xE2C6B169)],
    ),
    (
        " device zxspectrumnext\n org $8000\n db 1,2\n savetap \"o\",CODE,\"n\",$8000,2\n",
        &[("o", 27, 0xE2C6B169)],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2\n savetap \"o\",CODE,\"n\",$8000,2\n",
        &[("o", 27, 0xE2C6B169)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE,\"n\",$8000,2\n org $8000\n db 9,9\n savetap \"o\",CODE,\"n\",$8000,2\n",
        &[("o", 54, 0x856726CB)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE,\"n\",0,$FFFE\n",
        &[("o", 65559, 0xD4BB76F5)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE,\"n\",0,$FFFF\n",
        &[("o", 65560, 0x9215C14E)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savebin \"o\",$8000,2\n savetap \"o\",CODE,\"n\",$8000,2\n",
        &[("o", 29, 0x938405E2)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE,\"n\",$8000,2\n tapout \"o\"\n db 7\n tapend\n",
        &[("o", 32, 0x0BBB1296)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n output \"o\"\n db 5\n outend\n savetap \"o\",CODE,\"n\",$8000,2\n",
        &[("o", 28, 0x7FAE9D5A)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE,\"n\",$8000,2\n savetap \"o\",CODE,\"m\",$8001,1\n",
        &[("o", 53, 0x8C00977E)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3,4\nx: savetap \"o\",CODE,\"n\",x-4,2\n",
        &[("o", 27, 0xE2C6B169)],
    ),
    (
        " device zxspectrum128\n org $c000\n mmu 3,4\n db 1,2\n savetap \"o\",CODE,\"n\",$c000,2\n",
        &[("o", 27, 0x3877C3B0)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2\n savetap \"o\",HEADLESS,0\n",
        &[("o", 65540, 0xACBAB641)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2\n savetap \"o\",CODE,\"n\",0,0\n",
        &[("o", 65561, 0xF611C6ED)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2\n savetap \"o\",CODE,\"n\",later,2\nlater equ $8000\n",
        &[("o", 27, 0xE2C6B169)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2\n emptytap \"o\"\n savetap \"o\",CODE,\"n\",$8000,2\n savetap \"o\",HEADLESS,$8000,2\n emptytap \"p\"\n savetap \"p\",BASIC,\"n\",$8000,2,10\n",
        &[("o", 33, 0x88B599E4), ("p", 27, 0xC1B8B062)],
    ),
    (" emptytap \"o\"\n", &[("o", 0, 0x00000000)]),
    (
        " emptytap \"o\"\n emptytap \"o\"\n",
        &[("o", 0, 0x00000000)],
    ),
    (" emptytap o\n", &[("o", 0, 0x00000000)]),
    (
        " device zxspectrum48\n org $8000\n db 1,2\n emptytap \"o\"\n savetap \"o\",CODE,\"n\",$8000,2\n",
        &[("o", 27, 0xE2C6B169)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2\n savetap \"o\",CODE,\"n\",$8000,2\n emptytap \"o\"\n",
        &[("o", 0, 0x00000000)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2\n emptytap \"o\"\n savetap \"o\",CODE,\"n\",$8000,2\n savetap \"o\",CODE,\"m\",$8001,1\n",
        &[("o", 53, 0x8C00977E)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2\n savetap \"o\",CODE,\"n\",$8000,2\n savetap \"o\",CODE,\"m\",$8001,1\n",
        &[("o", 53, 0x8C00977E)],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2\n savebin \"o\",$8000,2\n emptytap \"o\"\n",
        &[("o", 0, 0x00000000)],
    ),
    (
        " emptytap \"o\"\n tapout \"o\"\n db 1\n tapend\n",
        &[("o", 5, 0x7C04577A)],
    ),
    (
        " output \"o\"\n db 1\n outend\n emptytap \"o\"\n",
        &[("o", 0, 0x00000000)],
    ),
    (" if 0\n emptytap \"o\"\n endif\n db 1\n", &[]),
    ("x: emptytap \"o\"\n dw x\n", &[("o", 0, 0x00000000)]),
    (" emptytap <o>\n", &[("o", 0, 0x00000000)]),
];

const REFUSES: &[&str] = &[
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",Code,\"n\",$8000,2\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE,\"n\",$8000,2,,5\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE,\"n\",$8000\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE,\"n\"\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE,\"n\",$8000,-1\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE,\"n\",-1,2\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE,\"n\",$10000,2\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE,\"n\",$8000,$10000\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE,\"n\",$8000,2,-1\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE,\"n\",$8000,2,$10000\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE,\"n\",$8000,2,1,-1\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE,\"n\",$8000,2,1,2,3\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE,\"\",$8000,2\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE,n,$8000,2\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",BASIC,\"n\",$8000,4,16384\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",NUMBERS,\"n\",$8000,4,27\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",NUMBERS,\"n\",$8000,4,32\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",HEADLESS,$8000,2,256\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",HEADLESS,$8000,2,-1\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",HEADLESS\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",HEADLESS,,2\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",HEADLESS,$8000,2,1,1\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",HEADLESS,-1,2\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",HEADLESS,$8000,$10000\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",WRONG,\"n\",$8000,2\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",,$8000\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n savetap \"o\",CODE,\"n\",x,2\n",
    " savetap \"o\",CODE,\"n\",$8000,2\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n tapout \"p\"\n db 1\n savetap \"p\",CODE,\"n\",$8000,2\n tapend\n",
    " device zxspectrum48\n org $8000\n db 1,2,3,4\n emptytap \"o\",1\n",
    " device zxspectrum48\n org $8000\n db 1,2\n savetap \"\",CODE,\"n\",$8000,2\n",
    " device zxspectrum48\n org $8000\n db 1,2\n savetap o,CODE,\"n\",$8000,2\n",
    " emptytap\n",
    " emptytap \"o\",1\n",
    " tapout \"o\"\n db 1\n tapend\n emptytap \"o\"\n",
    " emptytap \"\"\n",
];

fn crc(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
            (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg())
        })
    })
}

#[test]
fn tapes_match_sjasmplus() {
    for (program, files) in WRITES {
        let done = assemble_sjasmplus_files(program, "p.asm", &MemoryLoader::default())
            .unwrap_or_else(|failure| panic!("{program}: {}", failure.error.message));
        let mut wrote: Vec<_> = done
            .artifacts
            .iter()
            .map(|file| (file.name.as_str(), file.bytes.len(), crc(&file.bytes)))
            .collect();
        wrote.sort_unstable();
        assert_eq!(wrote, *files, "{program}");
    }
}

#[test]
fn what_sjasmplus_refuses_is_refused() {
    for program in REFUSES {
        let done = assemble_sjasmplus_files(program, "p.asm", &MemoryLoader::default());
        assert!(done.is_err(), "{program}");
    }
}

/// SjASMPlus says nothing of a block too long for its length word.
#[test]
fn a_block_that_cannot_load_is_warned_of() {
    let program = " device zxspectrum48\n savetap \"o\",HEADLESS,0\n";
    let done = assemble_sjasmplus_files(program, "p.asm", &MemoryLoader::default())
        .unwrap_or_else(|failure| panic!("{}", failure.error.message));
    assert_eq!(done.warnings.len(), 1);
    assert!(
        done.warnings[0]
            .message
            .starts_with("a tape block holds at most 65533 bytes")
    );
}
