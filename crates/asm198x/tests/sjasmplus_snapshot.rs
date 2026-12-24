//! `SAVESNA`, `DEVICE`'s RAMTOP, and a device opened again, against what
//! SjASMPlus 1.24.0 gave each program with `--raw`: the files it wrote and
//! its warnings, or the start of its first error.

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
        " device zxspectrum48\n org $8000\ns: nop\n savesna \"a.sna\",s\n",
        &[("a.sna", 49179, 0x8a6e996b)],
        &[],
    ),
    (
        " device zxspectrum128\n org $8000\ns: nop\n savesna \"a.sna\",s\n",
        &[("a.sna", 131103, 0xa4195c1e)],
        &[],
    ),
    (
        " device zxspectrum128\n page 4\n org $c000\n db 9\n savesna \"a.sna\",$8000\n",
        &[("a.sna", 131103, 0xa7a1f982)],
        &[],
    ),
    (
        " device zxspectrum48\n org $ff50\n ds 100,1\n savesna \"a.sna\",$8000\n",
        &[("a.sna", 49179, 0x55e545b7)],
        &[],
    ),
    (
        " device zxspectrum128\n org $ff50\n ds 100,1\n savesna \"a.sna\",$8000\n",
        &[("a.sna", 131103, 0x53e6fdcb)],
        &[],
    ),
    (
        " device zxspectrum48,$7fff\n savesna \"a.sna\",$8000\n",
        &[("a.sna", 49179, 0xaf86c266)],
        &[],
    ),
    (
        " device zxspectrum48\n savesna \"a.sna\"\n end $8000\n",
        &[("a.sna", 49179, 0x8a6e996b)],
        &[],
    ),
    (
        " device zxspectrum48\n savesna \"a.sna\",$9000\n end $8000\n",
        &[("a.sna", 49179, 0x36839d4a)],
        &[(
            2,
            "[SAVESNA] Start address was also defined by END, SAVESNA argument used instead",
        )],
    ),
    (
        " device zxspectrum48\n savesna \"a.sna\",$12345\n",
        &[("a.sna", 49179, 0x31c016af)],
        &[],
    ),
    (
        " device zxspectrum256\n savesna \"a.sna\",$8000\n",
        &[("a.sna", 131103, 0xa4195c1e)],
        &[(2, "only 128kb will be written to snapshot: a.sna")],
    ),
    (
        " device zxspectrum1024\n savesna \"a.sna\",$8000\n",
        &[("a.sna", 131103, 0xa4195c1e)],
        &[(2, "only 128kb will be written to snapshot: a.sna")],
    ),
    (
        " device zxspectrum48\n savesna \"a.sna\",$8000\n savesna \"b.sna\",$9000\n savebin \"c\",$ff00,256\n",
        &[
            ("a.sna", 49179, 0x8a6e996b),
            ("b.sna", 49179, 0xe9eea3e2),
            ("c", 256, 0x4490561b),
        ],
        &[(
            3,
            "[SAVESNA] RAM <0x4000-0x4001> will be overwritten due to 48k snapshot imperfect format.",
        )],
    ),
    (
        " device zxspectrum128\n slot 1\n page 7\n org $4000\n db 1\n savesna \"a.sna\",$8000\n",
        &[("a.sna", 131103, 0x398875a1)],
        &[],
    ),
    (
        " device zxspectrum48\n savesna \"a.sna\",$8000 ; snapshot-ok\n",
        &[("a.sna", 49179, 0x8a6e996b)],
        &[],
    ),
    (
        " device zxspectrum48\n savesna \"a.sna\",x\nx equ $8123\n",
        &[("a.sna", 49179, 0xa8e1a1ff)],
        &[],
    ),
    (
        " device zxspectrum48\n org $5d58\n db 1\n savesna \"a.sna\",$8123\n",
        &[("a.sna", 49179, 0x1db5e326)],
        &[(
            4,
            "[SAVESNA] RAM <0x4000-0x4001> will be overwritten due to 48k snapshot imperfect format.",
        )],
    ),
    (
        " device zxspectrum48\n org $5d56\n db 1\n savesna \"a.sna\",$8123\n",
        &[("a.sna", 49179, 0xc5fb0311)],
        &[(
            4,
            "[SAVESNA] RAM <0x4000-0x4001> will be overwritten due to 48k snapshot imperfect format.",
        )],
    ),
    (
        " device zxspectrum48\n org $5d57\n db 0\n savesna \"a.sna\",$8123\n",
        &[("a.sna", 49179, 0xa8e1a1ff)],
        &[],
    ),
    (
        " device zxspectrum128\n org $5d58\n db 1\n savesna \"a.sna\",$8123\n",
        &[("a.sna", 131103, 0xfcc5b770)],
        &[],
    ),
    (
        " device zxspectrum128\n org $4000\n db 7,8\n org $5d5a\n db 9\n savesna \"a.sna\",$8123\n",
        &[("a.sna", 131103, 0xdfebad08)],
        &[(
            4,
            "ORG does not pad output file to reach target address, bytes skipped: 7512",
        )],
    ),
    (
        " device zxspectrum48\n savesna \"a.sna\",$8000\n savesna \"a.sna\",$9000\n",
        &[("a.sna", 49179, 0xe9eea3e2)],
        &[(
            3,
            "[SAVESNA] RAM <0x4000-0x4001> will be overwritten due to 48k snapshot imperfect format.",
        )],
    ),
    (
        " device zxspectrum48\n savesna \"a.sna\",$8000\n savebin \"b\",$5d50,16\n",
        &[("a.sna", 49179, 0x8a6e996b), ("b", 16, 0x4c46cc4d)],
        &[],
    ),
    (
        " device zxspectrum48\n org $5d58\n db 1\n savesna \"a.sna\",$8000 ; sna48-ok\n",
        &[("a.sna", 49179, 0x2c90b4f5)],
        &[],
    ),
    (
        " device zxspectrum128\n slot 3\n page 5\n org $c000\n db 3\n savesna \"a.sna\",$8000\n",
        &[("a.sna", 147487, 0xaae963e2)],
        &[],
    ),
    (
        " device zxspectrum256\n page 12\n org $c000\n db 3\n savesna \"a.sna\",$8000 ; sna128-ok\n",
        &[("a.sna", 147487, 0xbabc3d66)],
        &[],
    ),
    (
        " device zxspectrum128\n slot 1\n page 3\n org $4000\n db 1\n org $5d58\n db 2\n savesna \"a.sna\",$8000\n",
        &[("a.sna", 131103, 0x8bb1e22d)],
        &[(
            6,
            "ORG does not pad output file to reach target address, bytes skipped: 7511",
        )],
    ),
    (
        " device zxspectrum128\n mmu 3,1\n org $c000\n db 7\n mmu 3,6\n db 8\n savesna \"a.sna\",$8000\n",
        &[("a.sna", 131103, 0x54ab11bf)],
        &[],
    ),
    (
        " device zxspectrum48\n end $8000\n savesna \"a.sna\"\n",
        &[],
        &[],
    ),
    (
        " device zxspectrum48\nx: savesna \"a.sna\",x\n",
        &[("a.sna", 49179, 0x6d51aba4)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1\n savesna \"a.sna\",$8000\n org $8000\n db 2\n savesna \"b.sna\",$8000\n",
        &[("a.sna", 49179, 0xa48aa347), ("b.sna", 49179, 0x13ec606f)],
        &[
            (
                5,
                "ORG does not pad output file to reach target address, bytes skipped: -1",
            ),
            (
                7,
                "[SAVESNA] RAM <0x4000-0x4001> will be overwritten due to 48k snapshot imperfect format.",
            ),
        ],
    ),
    (
        " device zxspectrum48\n org $8000\n db 5\n device zxspectrum48\n savebin \"o\",$8000,1\n",
        &[("o", 1, 0xd202ef8d)],
        &[],
    ),
    (
        " DEVICE ZXSPECTRUM48\n org $8000\n db 5\n DEVICE ZXSPECTRUM48\n savebin \"o\",$8000,1\n",
        &[("o", 1, 0xa2681b02)],
        &[],
    ),
    (
        " DEVICE ZXSPECTRUM48\n org $8000\n db 5\n DEVICE NONE\n DEVICE ZXSPECTRUM48\n savebin \"o\",$8000,1\n",
        &[("o", 1, 0xa2681b02)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 5\n DEVICE ZXSPECTRUM48\n savebin \"o\",$8000,1\n",
        &[("o", 1, 0xa2681b02)],
        &[],
    ),
    (
        " DEVICE ZXSPECTRUM48\n org $8000\n db 5\n device zxspectrum48\n savebin \"o\",$8000,1\n",
        &[("o", 1, 0xd202ef8d)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 5\n device zxspectrum48\n org $8000\n db 6\n DEVICE ZXSPECTRUM48\n savebin \"o\",$8000,1\n",
        &[("o", 1, 0x3b614ab8)],
        &[(
            5,
            "ORG does not pad output file to reach target address, bytes skipped: -1",
        )],
    ),
    (
        " device zxspectrum48\n org $8000\n db 5\n device zxspectrum48\n org $8000\n db 6\n device none\n DEVICE ZXSPECTRUM48\n savebin \"o\",$8000,1\n",
        &[("o", 1, 0xa2681b02)],
        &[(
            5,
            "ORG does not pad output file to reach target address, bytes skipped: -1",
        )],
    ),
    (
        " DEVICE ZXSPECTRUM128\n slot 1\n page 3\n DEVICE NONE\n DEVICE ZXSPECTRUM128\n org $4000\n db $$,7\n savebin \"o\",$4000,2\n page 6\n savebin \"p\",$4000,2\n",
        &[("o", 2, 0xf490d49f), ("p", 2, 0x41d912ff)],
        &[],
    ),
    (
        " device zxspectrum128\n slot 1\n page 3\n device none\n device zxspectrum128\n org $4000\n db $$,7\n savebin \"o\",$4000,2\n",
        &[("o", 2, 0xa2ca7319)],
        &[],
    ),
    (
        " DEVICE ZXSPECTRUM128\n slot 1\n page 3\n DEVICE ZXSPECTRUM128\n org $4000\n db $$\n page 6\n db $$\n savebin \"o\",$4001,1\n",
        &[("o", 1, 0x3b614ab8)],
        &[],
    ),
    (
        " DEVICE ZXSPECTRUMNEXT\n mmu 6 n,20,$dfff\n DEVICE ZXSPECTRUMNEXT\n db 1,2\n savebin \"o\",$c000,1\n",
        &[("o", 1, 0x3c0c8ea1)],
        &[],
    ),
    (
        " device zxspectrum48,$7fff\n savebin \"o\",$5c00,$2400\n",
        &[("o", 9216, 0xd1241a76)],
        &[],
    ),
    (
        " device zxspectrum48,-1\n savebin \"o\",$4000,$c000\n",
        &[("o", 49152, 0x16d13407)],
        &[],
    ),
    (
        " device zxspectrum128,$5d00\n savebin \"o\",$5c00,$200\n",
        &[("o", 512, 0xbd3bf92d)],
        &[],
    ),
    (
        " device zxspectrum48,$ffff\n savebin \"o\",$5c00,$a400\n",
        &[("o", 41984, 0x1bdb197f)],
        &[],
    ),
    (
        " device zxspectrum48,$7fff\n savesna \"a.sna\",$8000\n",
        &[("a.sna", 49179, 0xaf86c266)],
        &[],
    ),
    (
        " device zxspectrum48,-1\n savesna \"a.sna\",$8000\n",
        &[("a.sna", 49179, 0xf2ba802a)],
        &[(
            2,
            "[SAVESNA] RAM <0x4000-0x4001> will be overwritten due to 48k snapshot imperfect format.",
        )],
    ),
    (
        " device zxspectrum128,-1\n savesna \"a.sna\",$8000\n",
        &[("a.sna", 131103, 0x15ff8dad)],
        &[],
    ),
    (
        " device zxspectrum48,$5d00\n savesna \"a.sna\",$8000\n",
        &[("a.sna", 49179, 0x305919b0)],
        &[],
    ),
    (
        " device zxspectrum128,$ffff\n page 3\n savesna \"a.sna\",$8000\n",
        &[("a.sna", 131103, 0x3c0a2147)],
        &[],
    ),
    (
        " DEVICE ZXSPECTRUM48,$7fff\n DEVICE ZXSPECTRUM48,$6fff\n savebin \"o\",$5c00,$2400\n",
        &[("o", 9216, 0xd1241a76)],
        &[(
            2,
            "[DEVICE] this device was already opened with different RAMTOP value",
        )],
    ),
    (
        " device zxspectrum48,$7fff\n device zxspectrum48,$6fff\n savebin \"o\",$5c00,$2400\n",
        &[("o", 9216, 0xfd1b233d)],
        &[],
    ),
    (
        " device zxspectrum48,$7fff\n DEVICE NONE\n DEVICE ZXSPECTRUM48\n savesna \"a.sna\",$8000\n",
        &[("a.sna", 49179, 0xaf86c266)],
        &[],
    ),
];

const REFUSED: &[(&str, &str)] = &[
    (
        " device zxspectrum48\n savesna \"a.sna\"\n",
        "[SAVESNA] No start address defined",
    ),
    (
        " device zxspectrum48\n savesna \"a.sna\",-1\n",
        "[SAVESNA] Negative values are not allowed",
    ),
    (
        " device zxspectrum48\n savesna\n",
        "[SAVESNA] No start address defined",
    ),
    (
        " device zxspectrumnext\n savesna \"a.sna\",$8000\n",
        "[SAVESNA] Device must be ZXSPECTRUM48 or ZXSPECTRUM128.",
    ),
    (
        " device noslot64k\n savesna \"a.sna\",$8000\n",
        "[SAVESNA] Device must be ZXSPECTRUM48 or ZXSPECTRUM128.",
    ),
    (
        " savesna \"a.sna\",$8000\n",
        "SAVESNA only allowed in real device emulation mode (See DEVICE)",
    ),
    (
        " device zxspectrum48\n savesna \"a.sna\",$8000,1\n",
        "Unexpected",
    ),
    (
        " device zxspectrum48\n opt --syntax=w\n org $5d58\n db 1\n savesna \"a.sna\",$8000\n",
        "[SAVESNA] RAM <0x4000-0x4001> will be overwritten due to 48k snapshot imperfect format.",
    ),
    (
        " device zxspectrum48\n savesna \"a.sna\",nope\n",
        "Label not found",
    ),
    (
        " device zxspectrum48\n savesna \"a.sna\" $8000\n",
        "[SAVESNA] No start address defined",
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
fn snapshots_and_devices_match_sjasmplus() {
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
fn snapshots_sjasmplus_refuses_are_refused() {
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

/// SjASMPlus writes these, but the file's paging byte then names bank 2 or 5
/// while its paged bank holds page 10 or 13.
#[test]
fn a_snapshot_that_would_contradict_itself_is_refused() {
    for page in [10, 13] {
        let program = format!(
            " device zxspectrum256\n org $c000,{page}\n db 1\n org $8000\n nop\n savesna \"a.sna\",$8000\n"
        );
        let failed = asm198x::assemble_sjasmplus_files(
            &program,
            "p.asm",
            &asm198x::source::MemoryLoader::new(),
        )
        .expect_err("two different copies of a bank");
        assert!(failed.to_string().contains("[SAVESNA]"), "{failed}");
    }
}
