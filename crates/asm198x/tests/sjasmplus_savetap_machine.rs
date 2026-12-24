//! `SAVETAP` of the whole machine, against what SjASMPlus 1.24.0 gave each
//! program with `--raw`: the tapes it wrote and the lines it warned of, or
//! that it refused the program.

use asm198x::assemble_sjasmplus_files;
use asm198x::source::MemoryLoader;

/// A program, the length and CRC-32 of each file it writes, and the lines
/// with the warning about what a tape leaves out.
type Measured = (
    &'static str,
    &'static [(&'static str, usize, u32)],
    &'static [usize],
);

const WRITES: &[Measured] = &[
    (
        " device zxspectrum48\n org $8000\ns: ld a,1\n ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 32905, 0x59F896C6)],
        &[5],
    ),
    (
        " device zxspectrum48\n org $8000\ns: ld a,1\n ret\n savetap \"o.tap\"\n end s\n",
        &[("o.tap", 32905, 0x59F896C6)],
        &[5],
    ),
    (
        " device zxspectrum48\n org $8000\ns: ret\n end s\n savetap \"o.tap\"\n",
        &[],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\ns: ret\n savetap \"o.tap\",$9000\n end s\n",
        &[("o.tap", 32905, 0xB0A041C7)],
        &[4],
    ),
    (
        " device zxspectrum48\n org $4000\n db 1\n org $8000\ns: ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 39821, 0x43C419A0)],
        &[6],
    ),
    (
        " device zxspectrum48\n org $5800\n db 0\n org $8000\ns: ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 39821, 0x3386635F)],
        &[6],
    ),
    (
        " device zxspectrum48\n org $5B00\n db 1\n org $5D00\n db 5\n org $8000\ns: ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 32905, 0xF33550BB)],
        &[8],
    ),
    (
        " device zxspectrum48\n org $5C00\n db 7\n org $8000\ns: ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 32905, 0xF33550BB)],
        &[6],
    ),
    (
        " device zxspectrum48\n org $5E00\n db 7\n org $FFFF\ns: ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 41610, 0x8F0A50CB)],
        &[6],
    ),
    (
        " device zxspectrum48\n savetap \"o.tap\",0\n",
        &[("o.tap", 304, 0x48A1284E)],
        &[2],
    ),
    (
        " device zxspectrum48,$7FFF\n org $9000\ns: ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 32909, 0x508AA2DE)],
        &[4],
    ),
    (
        " device zxspectrum48,-1\n org $9000\ns: ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 7055, 0xFA5EA441)],
        &[4],
    ),
    (
        " device zxspectrum48\n org $FF57\n db 1\n org $9000\ns: ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 28809, 0x18ED5AE1)],
        &[6],
    ),
    (
        " device zxspectrum128\n org $8000\ns: ld a,1\n ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 405, 0xB3E72F6D)],
        &[5],
    ),
    (
        " device zxspectrum128\n org $8000\ns: ret\n page 3\n org $c000\n db 1,2,3\n page 7\n org $D000\n db 4\n savetap \"o.tap\",s\n",
        &[("o.tap", 415, 0x9ADB15FE)],
        &[10],
    ),
    (
        " device zxspectrum128\n org $4001\n db 9\n org $8000\ns: ret\n page 3\n org $c000\n ds $4000,7\n savetap \"o.tap\",s\n",
        &[("o.tap", 23707, 0xC2B5AB1B)],
        &[9],
    ),
    (
        " device zxspectrum128\n slot 2\n page 4\n org $8000\ns: ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 403, 0x92F7344C)],
        &[6],
    ),
    (
        " device zxspectrum128\n slot 1\n page 6\n org $4000\n db 1\n org $6000\ns: ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 8695, 0xBA8CAD6F)],
        &[8],
    ),
    (
        " device zxspectrum128\n slot 3\n page 5\n org $8000\ns: ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 403, 0x6806ED16)],
        &[6],
    ),
    (
        " device zxspectrum128\n savetap \"o.tap\",0\n",
        &[("o.tap", 402, 0xAB271610)],
        &[2],
    ),
    (
        " device zxspectrum256\n org $8000\ns: ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 1084, 0xB9CA18FB)],
        &[4],
    ),
    (
        " device zxspectrum1024\n org $8000\ns: ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 1324, 0xF8E81E74)],
        &[4],
    ),
    (
        " device zxspectrum48\n savetap \"o.tap\",$10000\n",
        &[("o.tap", 304, 0x48A1284E)],
        &[2],
    ),
    (
        " device zxspectrum48\n savetap \"o.tap\",$18005\n",
        &[("o.tap", 304, 0x970C2F5B)],
        &[2],
    ),
    (
        " device zxspectrum48\ncode: nop\n savetap \"o.tap\",code\n",
        &[("o.tap", 304, 0x48A1284E)],
        &[3],
    ),
    (
        " device zxspectrum48\ncode: nop\n savetap \"o.tap\",code+1\n",
        &[("o.tap", 304, 0xC8E6F627)],
        &[3],
    ),
    (
        " device zxspectrum48\n emptytap \"o.tap\"\n savetap \"o.tap\",CODE,\"x\",0,5\n savetap \"o.tap\",$8000\n savetap \"o.tap\",CODE,\"y\",0,5\n",
        &[("o.tap", 334, 0xBC97A3D1)],
        &[4],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1\n savetap \"o.tap\",$8000\n org $8000\n db 2\n",
        &[("o.tap", 32905, 0x6DA83249)],
        &[4],
    ),
    (
        " device zxspectrum48\n savetap \"o.tap\",later\n org $8000\nlater: nop\n",
        &[("o.tap", 304, 0x7BC78255)],
        &[2],
    ),
    (
        " device zxspectrum48,$FF57\n org $9000\ns: ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 28809, 0xF0AFDE1F)],
        &[],
    ),
    (
        " device zxspectrum48,$FF57\n org $5C80\n db 1\n org $9000\ns: ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 28809, 0xF0AFDE1F)],
        &[6],
    ),
    (
        " device zxspectrum128,$FF57\n org $9000\ns: ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 408, 0xF3CAF29D)],
        &[],
    ),
    (
        " device zxspectrum128,-1\n org $9000\ns: ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 7149, 0xE2F80261)],
        &[4],
    ),
    (
        " device zxspectrum48,$FFFF\n org $9000\ns: ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 28806, 0x4F0E8C78)],
        &[4],
    ),
    (
        " device zxspectrum48,$FFFF\n org $FFFF\n db 9\n org $9000\ns: ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 28810, 0x7339112D)],
        &[6],
    ),
    (
        " device zxspectrum48\n org $FFFC\n db 3,$13,0,$3e\n org $9000\ns: ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 28806, 0x4F0E8C78)],
        &[6],
    ),
    (
        " device zxspectrum128\n org $FFFC\n db 3,$13,0,$3e\n org $9000\ns: ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 404, 0xC8556305)],
        &[6],
    ),
    (
        " device zxspectrum48\n org $5AFF\n db 1\n org $9000\ns: ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 35725, 0xB35E9D79)],
        &[6],
    ),
    (
        " device zxspectrum48\n org $57FF\n db 1\n org $9000\ns: ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 35725, 0x049377E2)],
        &[6],
    ),
    (
        " device zxspectrum48\n org $5DFF\n db 1,2,3\ns: ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 41609, 0x07898636)],
        &[5],
    ),
    (
        " device zxspectrum1024\n org $8000\ns: ret\n page 9\n org $c100\n db 1,0,2\n page 40\n org $FFFF\n db 7\n savetap \"o.tap\",s\n",
        &[("o.tap", 1336, 0x4EB202C6)],
        &[10],
    ),
    (
        " device zxspectrum256\n org $8000\ns: ret\n slot 3\n page 15\n org $c000\n ds $4000,1\n savetap \"o.tap\",s\n",
        &[("o.tap", 17472, 0x5EE410C1)],
        &[8],
    ),
    (
        " device zxspectrum2048\n org $8000\ns: ret\n page 127\n org $c000\n db 1\n savetap \"o.tap\",s\n",
        &[("o.tap", 1649, 0x0E6021E3)],
        &[7],
    ),
    (
        " device zxspectrum128\n slot 0\n page 3\n org 0\n db 5\n org $8000\ns: ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 408, 0x1F0DDEBF)],
        &[8],
    ),
    (
        " device zxspectrum48\n org $8000\ns: ret\n savetap \"o.tap\",s\n savetap \"o.tap\",s+1\n",
        &[("o.tap", 32905, 0xA08FDB14)],
        &[4, 5],
    ),
    (
        " device zxspectrum48\n org $8000\ns: ret\n savetap \"o.tap\"\n org $8000\n ld a,1\n end s\n",
        &[("o.tap", 32905, 0xF33550BB)],
        &[4],
    ),
    (
        " device zxspectrum48\n org $8000\ns: ret\n savetap <o.tap>,s ; savetap-ok\n",
        &[("o.tap", 32905, 0xF33550BB)],
        &[4],
    ),
    (
        " device zxspectrum48\n org $8000\nx: savetap \"o.tap\",x\n dw x\n",
        &[("o.tap", 304, 0x7BC78255)],
        &[3],
    ),
    (
        " device zxspectrum48\n org $8000\n savetap \"o.tap\",$\n db 1\n",
        &[("o.tap", 304, 0x7BC78255)],
        &[3],
    ),
    (
        " device zxspectrum128\n if 0\n savetap \"o.tap\"\n endif\n db 1\n",
        &[],
        &[],
    ),
    (
        " device zxspectrum4096\n org $8000\ns: ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 2284, 0xCF6F016E)],
        &[4],
    ),
    (
        " device zxspectrum8192\n org $8000\ns: ret\n savetap \"o.tap\",s\n",
        &[("o.tap", 3564, 0xA4E2217D)],
        &[4],
    ),
];

const REFUSES: &[&str] = &[
    " device zxspectrum48\n org $8000\n ret\n savetap \"o.tap\"\n",
    " device zxspectrumnext\n org $8000\ns: ret\n savetap \"o.tap\",s\n",
    " device amstradcpc464\n org $8000\ns: ret\n savetap \"o.tap\",s\n",
    " device noslot64k\n org $8000\ns: ret\n savetap \"o.tap\",s\n",
    " org $8000\ns: ret\n savetap \"o.tap\",s\n",
    " device zxspectrum48\n savetap \"o.tap\",-1\n",
    " device zxspectrum48\n savetap \"o.tap\",nope\n",
    " device zxspectrum48\n savetap \"o.tap\",1 2\n",
    " device zxspectrum48\n savetap \"o.tap\",1,2\n",
    " device zxspectrum48\n savetap \"o.tap\",\n",
    " device zxspectrum48\n savetap \"o.tap\",,\n",
    " device zxspectrum48\n savetap \"\"\n",
    " device zxspectrum48\nbasic equ 5\n savetap \"o.tap\",basic,1\n",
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
    for (program, files, lines) in WRITES {
        let done = assemble_sjasmplus_files(program, "p.asm", &MemoryLoader::default())
            .unwrap_or_else(|failure| panic!("{program}: {}", failure.error.message));
        let mut wrote: Vec<_> = done
            .artifacts
            .iter()
            .map(|file| (file.name.as_str(), file.bytes.len(), crc(&file.bytes)))
            .collect();
        wrote.sort_unstable();
        assert_eq!(wrote, *files, "{program}");
        // `ORG` has a warning of its own.
        let warned: Vec<_> = done
            .warnings
            .iter()
            .filter(|w| !w.message.starts_with("ORG "))
            .map(|w| (w.line, w.message.as_str()))
            .collect();
        let leaves_out = "[SAVETAP] Tape file will not contain data from 0x5B00 to 0x5E00";
        let lines: Vec<_> = lines.iter().map(|line| (*line, leaves_out)).collect();
        assert_eq!(warned, lines, "{program}");
    }
}

#[test]
fn what_sjasmplus_refuses_is_refused() {
    for program in REFUSES {
        let done = assemble_sjasmplus_files(program, "p.asm", &MemoryLoader::default());
        assert!(done.is_err(), "{program}");
    }
}
