//! `EMPTYTRD` and `SAVETRD`, against what SjASMPlus 1.24.0 gave each program
//! with `--raw`: the disks it wrote and its warnings, or its first error.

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
    (" emptytrd \"o\"\n", &[("o", 655360, 0x505FDB53)], &[]),
    (
        " emptytrd \"o\",\"label\"\n",
        &[("o", 655360, 0x7B74758D)],
        &[],
    ),
    (
        " emptytrd \"o\",\"12345678\"\n",
        &[("o", 655360, 0x57BBA11C)],
        &[],
    ),
    (
        " emptytrd \"o\",\"123456789\"\n",
        &[("o", 655360, 0x57BBA11C)],
        &[(
            1,
            "[EMPTYTRD] label will be truncated to 8 characters: 12345678",
        )],
    ),
    (" emptytrd \"o\",lab\n", &[("o", 655360, 0x7ED92160)], &[]),
    (" emptytrd o\n", &[("o", 655360, 0x505FDB53)], &[]),
    (" emptytrd \"o\",'x'\n", &[("o", 655360, 0x5EA56BA6)], &[]),
    (" emptytrd \"o\",<x>\n", &[("o", 655360, 0x5EA56BA6)], &[]),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n",
        &[("o", 655360, 0x505FDB53)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,3\n",
        &[("o", 655360, 0x7796395A)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"abcdefgh.C\",$8000,3\n",
        &[("o", 655360, 0x6D9C8D7C)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"abcdefghij.C\",$8000,3\n",
        &[("o", 655360, 0x6D9C8D7C)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.B\",$8000,3\n",
        &[("o", 655360, 0x24021628)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.B\",$8000,3,10\n",
        &[("o", 655360, 0xFA895772)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.B\",$8000,3,0\n",
        &[("o", 655360, 0x7ECDB46A)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.B\",$8000,3,9999\n",
        &[("o", 655360, 0x8E89140A)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.B\",$8000,3,10000\n",
        &[("o", 655360, 0x24021628)],
        &[(
            5,
            "zx.trdimage_add_file: autostart value is BASIC program line number (0..9999) (in lua use -1 otherwise).",
        )],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.B\",$8000,3,-1\n",
        &[("o", 655360, 0x24021628)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.B\",$8000,3,10,2\n",
        &[("o", 655360, 0x146668FF)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.B\",$8000,3,10,3\n",
        &[("o", 655360, 0xFA895772)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.B\",$8000,3,10,-1\n",
        &[("o", 655360, 0xFA895772)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,3,10\n",
        &[("o", 655360, 0x7796395A)],
        &[(
            5,
            "zx.trdimage_add_file: autostart value is BASIC program line number (0..9999) (in lua use -1 otherwise).",
        )],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.D\",$8000,3\n",
        &[("o", 655360, 0x45E7A440)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.#\",$8000,3\n",
        &[("o", 655360, 0x933517B5)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.X\",$8000,3\n",
        &[("o", 655360, 0x8C21D028)],
        &[(
            5,
            "invalid file extension, TRDOS official extensions are B, C, D and #.: a.X",
        )],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a\",$8000,3\n",
        &[("o", 655360, 0xCACEF7CC)],
        &[(
            5,
            "invalid file extension, TRDOS official extensions are B, C, D and #.: a",
        )],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.c\",$8000,3\n",
        &[("o", 655360, 0x9D27DEC0)],
        &[(
            5,
            "invalid file extension, TRDOS official extensions are B, C, D and #.: a.c",
        )],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.\",$8000,3\n",
        &[("o", 655360, 0xCACEF7CC)],
        &[(
            5,
            "invalid file extension, TRDOS official extensions are B, C, D and #.: a.",
        )],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.CO\",$8000,3\n",
        &[("o", 655360, 0x5FCAF760)],
        &[(
            5,
            "3-letter extension of TRDOS file (unofficial extension): a.CO",
        )],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.COD\",$8000,3\n",
        &[("o", 655360, 0xFBA97541)],
        &[(
            5,
            "3-letter extension of TRDOS file (unofficial extension): a.COD",
        )],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.CODE\",$8000,3\n",
        &[("o", 655360, 0xFBA97541)],
        &[(
            5,
            "3-letter extension of TRDOS file (unofficial extension): a.CODE",
        )],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.BAS\",$8000,3\n",
        &[("o", 655360, 0x24021628)],
        &[
            (
                5,
                "3-letter extension of TRDOS file (unofficial extension): a.BAS",
            ),
            (5, "the \"B\" extension is always single letter: a.BAS"),
        ],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.b.C\",$8000,3\n",
        &[("o", 655360, 0x3EADF0C7)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\".C\",$8000,3\n",
        &[("o", 655360, 0x6DD5B943)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",0,$FF00\n",
        &[("o", 655360, 0xA5C4EF23)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.B\",0,$FEFC,1\n",
        &[("o", 655360, 0xC1F1A7A2)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",<a.C>,$8000,3\n",
        &[("o", 655360, 0x7796395A)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,$100\n",
        &[("o", 655360, 0x7E88DE8E)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,$101\n",
        &[("o", 655360, 0x9949E6C9)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",|\"a.C\",$8000,3\n",
        &[("o", 655360, 0x7796395A)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",| \"a.C\",$8000,3\n",
        &[("o", 655360, 0x7796395A)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.B\",$8000,256\n",
        &[("o", 655360, 0xF6268F22)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.B\",$8000,253,1\n",
        &[("o", 655360, 0xF532F8DA)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.B\",$8000,252,1\n",
        &[("o", 655360, 0x8821548C)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",x,y\nx equ $8000\ny equ 3\n;\n",
        &[("o", 655360, 0x7796395A)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,3\n savetrd \"o\",\"a.C\",$8000,3\n",
        &[("o", 655360, 0xAD1E4289)],
        &[(6, "TRD file already exists, creating one more!: o")],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,3\n savetrd \"o\",\"b.C\",$8001,300\n savetrd \"o\",\"a.C\",$8000,3\n",
        &[("o", 655360, 0x785AC869)],
        &[(7, "TRD file already exists, creating one more!: o")],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,3\n savetrd \"o\",\"b.C\",$8001,300\n savetrd \"o\",\"c.C\",$8000,2\n",
        &[("o", 655360, 0xD913DCBA)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,3\n savetrd \"o\",|\"a.C\",$8000,5\n",
        &[("o", 655360, 0x7C67B2B7)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,3\n savetrd \"o\",\"b.C\",$8001,300\n savetrd \"o\",|\"a.C\",$8000,5\n",
        &[("o", 655360, 0x39C1708C)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,3\n savetrd \"o\",\"b.C\",$8001,300\n savetrd \"o\",|\"b.C\",$8000,5\n",
        &[("o", 655360, 0xC43A6B47)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,3\n savetrd \"o\",\"b.C\",$8001,300\n savetrd \"o\",|\"b.C\",$8000,700\n",
        &[("o", 655360, 0x84497330)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,3\n savetrd \"o\",\"b.C\",$8001,300\n savetrd \"o\",\"a.C\",$8000,3\n savetrd \"o\",|\"a.C\",$8000,9\n",
        &[("o", 655360, 0xDB651FFB)],
        &[(7, "TRD file already exists, creating one more!: o")],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,3\n savetrd \"o\",\"a.C\",$8000,3\n savetrd \"o\",\"b.C\",$8001,300\n savetrd \"o\",|\"a.C\",$8000,9\n",
        &[("o", 655360, 0xD4BC9A8A)],
        &[(6, "TRD file already exists, creating one more!: o")],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",|\"a.C\",$8000,3\n",
        &[("o", 655360, 0x7796395A)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,3\n savetrd \"o\",\"b.C\",$8001,300\n savetrd \"o\",|\"a.C\",$8000,5\n savetrd \"o\",|\"a.C\",$8000,6\n savetrd \"o\",|\"b.C\",$8000,1\n",
        &[("o", 655360, 0xA0C716C0)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,3\n savetrd \"o\",&\"a.C\",$8000,5\n",
        &[("o", 655360, 0x7F57230B)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,3\n savetrd \"o\",\"b.C\",$8001,300\n savetrd \"o\",&\"a.C\",$8000,5\n",
        &[("o", 655360, 0x1B8D2A3B)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,3\n savetrd \"o\",\"b.C\",$8001,300\n savetrd \"o\",\"c.C\",$8000,2\n savetrd \"o\",&\"a.C\",$8000,600\n",
        &[("o", 655360, 0xBD06A41B)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,3\n savetrd \"o\",\"b.C\",$8001,300\n savetrd \"o\",\"c.C\",$8000,2\n savetrd \"o\",&\"b.C\",$8000,1\n",
        &[("o", 655360, 0x7BB66493)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,3\n savetrd \"o\",\"b.C\",$8001,300\n savetrd \"o\",\"a.C\",$8000,3\n savetrd \"o\",\"c.C\",$8000,2\n savetrd \"o\",&\"a.C\",$8000,5\n",
        &[("o", 655360, 0x64D8D46E)],
        &[(7, "TRD file already exists, creating one more!: o")],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,3\n savetrd \"o\",\"a.C\",$8000,3\n savetrd \"o\",\"a.C\",$8000,3\n savetrd \"o\",&\"a.C\",$8000,5\n",
        &[("o", 655360, 0x7FAE7037)],
        &[
            (6, "TRD file already exists, creating one more!: o"),
            (7, "TRD file already exists, creating one more!: o"),
        ],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,3\n savetrd \"o\",\"b.C\",$8001,300\n savetrd \"o\",|\"a.C\",$8000,5\n savetrd \"o\",&\"b.C\",$8000,5\n",
        &[("o", 655360, 0x4CCF3AA2)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.B\",$8000,3,1\n savetrd \"o\",&\"a.B\",$8000,3\n",
        &[("o", 655360, 0xB899E26D)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.COD\",$8000,3\n savetrd \"o\",\"a.COX\",$8000,3\n",
        &[("o", 655360, 0x88F77B36)],
        &[
            (
                5,
                "3-letter extension of TRDOS file (unofficial extension): a.COD",
            ),
            (
                6,
                "3-letter extension of TRDOS file (unofficial extension): a.COX",
            ),
        ],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.COD\",$8000,3\n savetrd \"o\",\"a.C\",$8000,3\n",
        &[("o", 655360, 0x21210E92)],
        &[
            (
                5,
                "3-letter extension of TRDOS file (unofficial extension): a.COD",
            ),
            (6, "TRD file already exists, creating one more!: o"),
        ],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.COD\",$8000,3\n savetrd \"o\",|\"a.COD\",$8000,7\n",
        &[("o", 655360, 0xF6F787F7)],
        &[
            (
                5,
                "3-letter extension of TRDOS file (unofficial extension): a.COD",
            ),
            (
                6,
                "3-letter extension of TRDOS file (unofficial extension): a.COD",
            ),
        ],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.COD\",$8000,3\n savetrd \"o\",|\"a.COX\",$8000,7\n",
        &[("o", 655360, 0x5AEAF3E6)],
        &[
            (
                5,
                "3-letter extension of TRDOS file (unofficial extension): a.COD",
            ),
            (
                6,
                "3-letter extension of TRDOS file (unofficial extension): a.COX",
            ),
        ],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.BAS\",$8000,3\n savetrd \"o\",\"a.BAX\",$8000,3\n",
        &[("o", 655360, 0xCA07C733)],
        &[
            (
                5,
                "3-letter extension of TRDOS file (unofficial extension): a.BAS",
            ),
            (5, "the \"B\" extension is always single letter: a.BAS"),
            (
                6,
                "3-letter extension of TRDOS file (unofficial extension): a.BAX",
            ),
            (6, "the \"B\" extension is always single letter: a.BAX"),
            (6, "TRD file already exists, creating one more!: o"),
        ],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,3\n savetrd \"o\",|\"a.COD\",$8000,7\n",
        &[("o", 655360, 0xF232DFEB)],
        &[(
            6,
            "3-letter extension of TRDOS file (unofficial extension): a.COD",
        )],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.X\",$8000,3\n savetrd \"o\",&\"a.X\",$8000,3\n",
        &[("o", 655360, 0x84E0CA79)],
        &[(
            5,
            "invalid file extension, TRDOS official extensions are B, C, D and #.: a.X",
        )],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"f0.C\",0,$FF00\n savetrd \"o\",\"f1.C\",0,$FF00\n savetrd \"o\",\"f2.C\",0,$FF00\n savetrd \"o\",\"f3.C\",0,$FF00\n savetrd \"o\",\"f4.C\",0,$FF00\n savetrd \"o\",\"f5.C\",0,$FF00\n savetrd \"o\",\"f6.C\",0,$FF00\n savetrd \"o\",\"f7.C\",0,$FF00\n savetrd \"o\",\"f8.C\",0,$FF00\n",
        &[("o", 655360, 0x4B10D434)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"f0.C\",0,$FF00\n savetrd \"o\",\"f1.C\",0,$FF00\n savetrd \"o\",\"f2.C\",0,$FF00\n savetrd \"o\",\"f3.C\",0,$FF00\n savetrd \"o\",\"f4.C\",0,$FF00\n savetrd \"o\",\"f5.C\",0,$FF00\n savetrd \"o\",\"f6.C\",0,$FF00\n savetrd \"o\",\"f7.C\",0,$FF00\n savetrd \"o\",\"f8.C\",0,$FF00\n savetrd \"o\",\"z.C\",0,$F900\n",
        &[("o", 655360, 0x8240C5AE)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n dup 128\n savetrd \"o\",\"a.C\",$8000,3\n edup\n",
        &[("o", 655360, 0xF3C94978)],
        &[
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
            (6, "TRD file already exists, creating one more!: o"),
        ],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,3 ; trdext-ok\n",
        &[("o", 655360, 0x7796395A)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.X\",$8000,3 ; trdext-ok\n",
        &[("o", 655360, 0x8C21D028)],
        &[],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.X\",$8000,3 ; ok\n",
        &[("o", 655360, 0x8C21D028)],
        &[(
            5,
            "invalid file extension, TRDOS official extensions are B, C, D and #.: a.X",
        )],
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,3\n emptytrd \"o\"\n savetrd \"o\",\"b.C\",$8000,3\n",
        &[("o", 655360, 0x8D7F5196)],
        &[],
    ),
];

/// A program, and the line and start of its first error.
const REFUSED: &[(&str, usize, &str)] = &[
    (
        " emptytrd \"o\",\"\"\n",
        1,
        "[EMPTYTRD] Syntax error, empty label",
    ),
    (
        " emptytrd \"o\",\n",
        1,
        "[EMPTYTRD] Syntax error, empty label",
    ),
    (" emptytrd \n", 1, "[EMPTYTRD] Syntax error"),
    (" emptytrd \"\"\n", 1, "[EMPTYTRD] Syntax error"),
    (" emptytrd \"o\",\"a\",1\n", 1, "Unexpected: ,1"),
    (" emptytrd \"o\" 1\n", 1, "Unexpected: 1"),
    (
        "  emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,3\n",
        2,
        "SAVETRD only allowed in real device emulation mode (See DEVICE)",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.B\",$8000,3,10,4\n",
        5,
        "zx.trdimage_add_file: length without variables is not in <0..length> range.",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.B\",$8000,3,10,-2\n",
        5,
        "zx.trdimage_add_file: length without variables is not in <0..length> range.",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,3,10,2\n",
        5,
        "zx.trdimage_add_file: length without variables is for BASIC files only.",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"\",$8000,3\n",
        5,
        "[SAVETRD] No filename",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\"\n",
        5,
        "[SAVETRD] Syntax error. No parameters",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\n",
        5,
        "[SAVETRD] No filename",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",,$8000,3\n",
        5,
        "[SAVETRD] No filename",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\"\n",
        5,
        "[SAVETRD] Syntax error. No address",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",\n",
        5,
        "[SAVETRD] Syntax error. No length",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000\n",
        5,
        "[SAVETRD] Syntax error. No length",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,\n",
        5,
        "zx.trdimage_add_file: length must be in 0001..FF00 range",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,0\n",
        5,
        "zx.trdimage_add_file: length must be in 0001..FF00 range",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,-1\n",
        5,
        "zx.trdimage_add_file: length must be in 0001..FF00 range",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",-1,3\n",
        5,
        "zx.trdimage_add_file: start address must be in 0000..FFFF range",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$10000,3\n",
        5,
        "zx.trdimage_add_file: start address must be in 0000..FFFF range",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$FFFF,2\n",
        5,
        "zx.trdimage_add_file: provided start+length will run out of device memory",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",0,$FF01\n",
        5,
        "zx.trdimage_add_file: length must be in 0001..FF00 range",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.B\",0,$FF00,1\n",
        5,
        "zx.trdimage_add_file: sector length over 0xFF max",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.B\",0,$FEFD,1\n",
        5,
        "zx.trdimage_add_file: sector length over 0xFF max",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,3,\n",
        5,
        "[SAVETRD] Syntax error",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.B\",$8000,3,\n",
        5,
        "[SAVETRD] Syntax error",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.B\",$8000,3,1,\n",
        5,
        "[SAVETRD] Syntax error",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.B\",$8000,3,1,2,3\n",
        5,
        "Unexpected: ,3",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",a.C,$8000,3\n",
        5,
        "[SAVETRD] Syntax error. No address",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",&\"a.C\",$8000,3\n",
        5,
        "TRD image does not have a specified file to add data",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\" $8000,3\n",
        5,
        "[SAVETRD] Syntax error. No address",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,3\n savetrd \"o\",&\"a.C\",$8000,5,1\n",
        6,
        "[SAVETRD] Autostart is not used here",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"a.C\",$8000,3\n savetrd \"o\",&\"b.C\",$8000,5\n",
        6,
        "TRD image does not have a specified file to add data",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"f0.C\",0,$FF00\n savetrd \"o\",\"f1.C\",0,$FF00\n savetrd \"o\",\"f2.C\",0,$FF00\n savetrd \"o\",\"f3.C\",0,$FF00\n savetrd \"o\",\"f4.C\",0,$FF00\n savetrd \"o\",\"f5.C\",0,$FF00\n savetrd \"o\",\"f6.C\",0,$FF00\n savetrd \"o\",\"f7.C\",0,$FF00\n savetrd \"o\",\"f8.C\",0,$FF00\n savetrd \"o\",\"f9.C\",0,$FF00\n",
        14,
        "TRD image has not enough free space",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n savetrd \"o\",\"f0.C\",0,$FF00\n savetrd \"o\",\"f1.C\",0,$FF00\n savetrd \"o\",\"f2.C\",0,$FF00\n savetrd \"o\",\"f3.C\",0,$FF00\n savetrd \"o\",\"f4.C\",0,$FF00\n savetrd \"o\",\"f5.C\",0,$FF00\n savetrd \"o\",\"f6.C\",0,$FF00\n savetrd \"o\",\"f7.C\",0,$FF00\n savetrd \"o\",\"f8.C\",0,$FF00\n savetrd \"o\",\"z.C\",0,$F901\n",
        14,
        "TRD image has not enough free space",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n savebin \"o\",0,3\n savetrd \"o\",\"a.C\",$8000,3\n",
        5,
        "TRD image read error",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n savebin \"o\",0,$FFFF\n savetrd \"o\",\"a.C\",$8000,3\n",
        5,
        "TRD image read error",
    ),
    (
        " device zxspectrum48\n org $8000\n db 1,2,3\n emptytrd \"o\"\n dup 129\n savetrd \"o\",\"a.C\",$8000,3\n edup\n",
        6,
        "TRD image is full of files",
    ),
];

/// A disk is 655,360 bytes, so this goes a byte at a time.
fn crc32(bytes: &[u8]) -> u32 {
    let table: [u32; 256] = std::array::from_fn(|byte| {
        (0..8).fold(byte as u32, |crc, _| (crc >> 1) ^ (0xEDB8_8320 * (crc & 1)))
    });
    !bytes.iter().fold(!0, |crc, byte| {
        (crc >> 8) ^ table[usize::from(crc as u8 ^ byte)]
    })
}

fn assemble(program: &str) -> Result<asm198x::AssemblyResult, asm198x::MultiFileError> {
    assemble_sjasmplus_files(program, "p.asm", &MemoryLoader::new())
}

#[test]
fn disks_match_sjasmplus() {
    for (program, files, warnings) in WRITES {
        let done = assemble(program).unwrap_or_else(|e| panic!("{program}: {}", e.error.message));
        let mut wrote: Vec<(&str, usize, u32)> = done
            .artifacts
            .iter()
            .map(|a| (a.name.as_str(), a.bytes.len(), crc32(&a.bytes)))
            .collect();
        wrote.sort_unstable();
        assert_eq!(wrote, *files, "{program}");
        let given: Vec<_> = done
            .warnings
            .iter()
            .map(|w| (w.line, w.message.as_str()))
            .collect();
        assert_eq!(given, *warnings, "{program}");
    }
}

#[test]
fn lines_sjasmplus_refuses_are_refused() {
    for (program, line, message) in REFUSED {
        let Err(refused) = assemble(program) else {
            panic!("{program} is not refused");
        };
        let given = refused.error.message;
        assert!(
            given.starts_with(message),
            "{program}: {given} is not {message}"
        );
        assert_eq!(refused.error.line, *line, "{program}");
    }
}

/// SjASMPlus changes whatever disk is there, or can't open one that isn't.
#[test]
fn only_a_disk_the_program_wrote_is_changed() {
    let program = " device zxspectrum48\n org $8000\n db 1\n savetrd \"o\",\"a.C\",$8000,1\n";
    let Err(refused) = assemble(program) else {
        panic!("a disk from outside is not refused");
    };
    let given = refused.error.message;
    assert!(
        given.starts_with("`SAVETRD` onto a file this program"),
        "{given}"
    );
}
