//! `SAVECDT`, against what SjASMPlus 1.24.0 gave each program with `--raw`: the
//! tape it wrote and its warnings, or the start of its first error.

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
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n",
        &[("o", 10, 0xD29AE4AA)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt EMPTY \"o\"\n",
        &[("o", 10, 0xD29AE4AA)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty o\n",
        &[("o", 10, 0xD29AE4AA)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt basic \"o\",\"n\",$8000,3\n",
        &[("o", 574, 0x71A1ED19)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt basic \"o\",\"\",$8000,3\n",
        &[("o", 574, 0xC4137AE8)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt basic \"o\",<n>,$8000,3\n",
        &[("o", 574, 0x71A1ED19)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt basic \"o\",\"b\",0,$FFFF\n",
        &[("o", 75850, 0x2F3297A8)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt basic \"o\",\"12345678901234567890\",$8000,3\n",
        &[("o", 574, 0x61DF1A40)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt code \"o\",\"n\",$8000,3\n",
        &[("o", 574, 0xAA79EB85)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt code \"o\",\"n\",$8000,3,$8001\n",
        &[("o", 574, 0x3A3EA9B8)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt code \"o\",\"n\",$8000,3,-1\n",
        &[("o", 574, 0xAA79EB85)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt code \"o\",\"n\",$8000,3,-2\n",
        &[("o", 574, 0xAA79EB85)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt code \"o\",\"n\",$8000,3,$12345\n",
        &[("o", 574, 0xC2102123)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt code \"o\",\"n\",$8000,$800\n",
        &[("o", 2380, 0x8C3A5898)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt code \"o\",\"n\",$8000,$801\n",
        &[("o", 2944, 0x6252CE5B)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt code \"o\",'n',$8000,3\n",
        &[("o", 574, 0xAA79EB85)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt code \"o\",\"a\\0b\",$8000,3\n",
        &[("o", 574, 0x64C999F6)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt headless \"o\",$8000,3\n",
        &[("o", 292, 0x5A13039A)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt headless \"o\",$8000,3,$aa\n",
        &[("o", 292, 0xF7E6A17A)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt headless \"o\",$8000,3,$aa,0\n",
        &[("o", 292, 0xF7E6A17A)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt headless \"o\",$8000,3,$aa,1\n",
        &[("o", 20, 0x5E403F8A)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt headless \"o\",$8000,3,$1aa\n",
        &[("o", 292, 0xF7E6A17A)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt headless \"o\",$8000,3,-1\n",
        &[("o", 292, 0x66DDDDA2)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt headless \"o\",$8000,$FF\n",
        &[("o", 292, 0x5A13039A)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt headless \"o\",$8000,$100\n",
        &[("o", 292, 0x5A13039A)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt headless \"o\",$8000,$101\n",
        &[("o", 550, 0x8E423E06)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt empty \"o\"\n",
        &[("o", 10, 0xD29AE4AA)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt code \"o\",\"n\",$8000,3\n savecdt empty \"o\"\n savecdt code \"o\",\"m\",$8000,3\n",
        &[("o", 574, 0xF719E106)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt code \"o\",\"n\",x,y\nx equ $8000\ny equ 3\n",
        &[("o", 574, 0xAA79EB85)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt code \"o\",\"n\",$8000,3\n org $8000\n db 9\n",
        &[("o", 574, 0xAA79EB85)],
        &[(
            6,
            "ORG does not pad output file to reach target address, bytes skipped: -3",
        )],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt full \"o\"\n",
        &[("o", 1423, 0x35DA2089)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt full \"o\",$8001\n",
        &[("o", 1423, 0xD590DE07)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt full \"o\",$8001,0\n",
        &[("o", 1423, 0x6C941DC9)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt full \"o\",$8001,1\n",
        &[("o", 1423, 0x9BC5E473)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt full \"o\",$8001,2\n",
        &[("o", 1423, 0x6A6D704C)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt full \"o\",$8001,255\n",
        &[("o", 1423, 0xD590DE07)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt full \"o\",$8001,2,5\n",
        &[("o", 1423, 0x21E0708E)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt full \"o\",$8001,0,1,2,3\n",
        &[("o", 1423, 0xB751CF41)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt full \"o\",$8001,0,26,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16\n",
        &[("o", 1423, 0x62021707)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt full \"o\",$8001,0,300,200,99,100\n",
        &[("o", 1423, 0x874C2C07)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt full \"o\",-1\n",
        &[("o", 1423, 0x35DA2089)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt full \"o\",$12345\n",
        &[("o", 1423, 0xD97C929F)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt full \"o\",$8001,256\n",
        &[("o", 1423, 0x6C941DC9)],
        &[],
    ),
    (
        " device amstradcpc6128\n org $8000\n db 1,2,3\n savecdt full \"o\"\n",
        &[("o", 1423, 0x2C83A117)],
        &[],
    ),
    (
        " device amstradcpc6128\n org $8000\n db 1,2,3\n savecdt full \"o\",$8001\n",
        &[("o", 1423, 0x8A92EAE5)],
        &[],
    ),
    (
        " device amstradcpc6128\n org $8000\n db 1,2,3\n savecdt full \"o\",$8001,0\n",
        &[("o", 1423, 0x3396292B)],
        &[],
    ),
    (
        " device amstradcpc6128\n org $8000\n db 1,2,3\n savecdt full \"o\",$8001,1\n",
        &[("o", 1423, 0xC4C7D091)],
        &[],
    ),
    (
        " device amstradcpc464\n org $4000\n db 0,1\n org $c010\n db 1\n org $bfff\n db 7\n savecdt full \"o\"\n",
        &[("o", 50725, 0x4A9E20C7)],
        &[
            (
                4,
                "ORG does not pad output file to reach target address, bytes skipped: 32782",
            ),
            (
                6,
                "ORG does not pad output file to reach target address, bytes skipped: -18",
            ),
        ],
    ),
    (
        " device amstradcpc464\n org 0\n db 5\n org $8000\n db 1\n savecdt full \"o\"\n end $8000\n",
        &[("o", 34447, 0x721F85C0)],
        &[(
            4,
            "ORG does not pad output file to reach target address, bytes skipped: 32767",
        )],
    ),
    (
        " device amstradcpc464\n org 0\n db 5\n savecdt full \"o\",$9000\n end $8000\n",
        &[("o", 1423, 0x0548F3D5)],
        &[],
    ),
    (
        " device amstradcpc464\n mmu 3,1\n org $c000\n db 5,6\n savecdt full \"o\"\n",
        &[("o", 1423, 0x41F46DE9)],
        &[],
    ),
    (
        " device amstradcpc6128\n org $4000\n db 0,1\n org $c010\n db 1\n org $bfff\n db 7\n savecdt full \"o\"\n",
        &[("o", 50725, 0xC267744E)],
        &[
            (
                4,
                "ORG does not pad output file to reach target address, bytes skipped: 32782",
            ),
            (
                6,
                "ORG does not pad output file to reach target address, bytes skipped: -18",
            ),
        ],
    ),
    (
        " device amstradcpc6128\n org 0\n db 5\n org $8000\n db 1\n savecdt full \"o\"\n end $8000\n",
        &[("o", 34447, 0x4159684D)],
        &[(
            4,
            "ORG does not pad output file to reach target address, bytes skipped: 32767",
        )],
    ),
    (
        " device amstradcpc6128\n org 0\n db 5\n savecdt full \"o\",$9000\n end $8000\n",
        &[("o", 1423, 0x14C91F2B)],
        &[],
    ),
    (
        " device amstradcpc6128\n mmu 3,1\n org $c000\n db 5,6\n savecdt full \"o\"\n",
        &[("o", 1423, 0x4D9487D5)],
        &[],
    ),
    (
        " device amstradcpc6128\n org $8000\n db 1\n mmu 3,4\n org $c000\n db 0,4,4\n mmu 3,6\n org $ffff\n db 9\n savecdt full \"o\"\n",
        &[("o", 18241, 0x0F2A69D5)],
        &[
            (
                5,
                "ORG does not pad output file to reach target address, bytes skipped: 16383",
            ),
            (
                8,
                "ORG does not pad output file to reach target address, bytes skipped: 16380",
            ),
        ],
    ),
    (
        " device amstradcpc6128\n org $8000\n db 1\n mmu 3,4\n org $c000\n db 1\n mmu 3,5\n org $c000\n db 2\n mmu 3,6\n org $c000\n db 3\n mmu 3,7\n org $c000\n db 4\n savecdt full \"o\",$8000,2,0,1,2\n",
        &[("o", 2551, 0x62B4D801)],
        &[
            (
                5,
                "ORG does not pad output file to reach target address, bytes skipped: 16383",
            ),
            (
                8,
                "ORG does not pad output file to reach target address, bytes skipped: -1",
            ),
            (
                11,
                "ORG does not pad output file to reach target address, bytes skipped: -1",
            ),
            (
                14,
                "ORG does not pad output file to reach target address, bytes skipped: -1",
            ),
        ],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1\n savecdt full \"o\"\n savecdt full \"o\"\n",
        &[("o", 1423, 0x8FE65EF7)],
        &[],
    ),
    (
        " device amstradcpc464\n org $8000\n db 1\n savecdt full \"o\"\n savecdt code \"o\",\"x\",$8000,1\n",
        &[("o", 1987, 0xA0094DD8)],
        &[],
    ),
];

const REFUSED: &[(&str, &str)] = &[
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt Empty \"o\"\n",
        "[SAVECDT] unknown command (commands: FULL, EMPTY, BASIC, CODE, HEADLESS)",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty\n",
        "[SAVECDT] CDT file name is empty",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"\"\n",
        "[SAVECDT] CDT file name is empty",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\",1\n",
        "Unexpected: ,1",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt\n",
        "[SAVECDT] unknown command (commands: FULL, EMPTY, BASIC, CODE, HEADLESS)",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt foo \"o\"\n",
        "[SAVECDT] unknown command (commands: FULL, EMPTY, BASIC, CODE, HEADLESS)",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt full\n",
        "[SAVECDT] CDT file name is empty",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt basic\n",
        "[SAVECDT] CDT file name is empty",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt basic \"\"\n",
        "[SAVECDT] CDT file name is empty",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt \"o\"\n",
        "[SAVECDT] unknown command (commands: FULL, EMPTY, BASIC, CODE, HEADLESS)",
    ),
    (
        " savecdt empty \"o\"\n",
        "[SAVECDT] is allowed only in AMSTRADCPC464 or AMSTRADCPC6128 device mode",
    ),
    (
        " device zxspectrum48\n savecdt empty \"o\"\n",
        "[SAVECDT] is allowed only in AMSTRADCPC464 or AMSTRADCPC6128 device mode",
    ),
    (
        " device amstradcpcplus\n savecdt empty \"o\"\n",
        "[SAVECDT] is allowed only in AMSTRADCPC464 or AMSTRADCPC6128 device mode",
    ),
    (
        " device zxspectrum48\n savecdt foo\n",
        "[SAVECDT] is allowed only in AMSTRADCPC464 or AMSTRADCPC6128 device mode",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt basic \"o\",\"n\",$8000,3,1\n",
        "[SAVECDT] Invalid args. SAVECDT BASIC <cdtname>,<name>,<start>,<length>",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt basic \"o\"\n",
        "[SAVECDT] Invalid args. SAVECDT BASIC <cdtname>,<name>,<start>,<length>",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt basic \"o\",\n",
        "[SAVECDT] Invalid args. SAVECDT BASIC <cdtname>,<name>,<start>,<length>",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt basic \"o\",\"\"\n",
        "[SAVECDT] Invalid args. SAVECDT BASIC <cdtname>,<name>,<start>,<length>",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt basic \"o\",\"\",\n",
        "[SAVECDT] Invalid args. SAVECDT BASIC <cdtname>,<name>,<start>,<length>",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt basic \"o\",\"\",0\n",
        "[SAVECDT] Invalid args. SAVECDT BASIC <cdtname>,<name>,<start>,<length>",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt basic \"o\",\"\",0,\n",
        "[SAVECDT] Invalid args. SAVECDT BASIC <cdtname>,<name>,<start>,<length>",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt basic \"o\",\"\",0,1,\n",
        "[SAVECDT] Invalid args. SAVECDT BASIC <cdtname>,<name>,<start>,<length>",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt basic \"o\",n,$8000,3\n",
        "[SAVECDT] Invalid args. SAVECDT BASIC <cdtname>,<name>,<start>,<length>",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt basic \"o\",\"b\",-1,1\n",
        "[SAVECDT] Invalid args. SAVECDT BASIC <cdtname>,<name>,<start>,<length>",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt basic \"o\",\"b\",$1234,0\n",
        "[SAVECDT] Invalid args. SAVECDT BASIC <cdtname>,<name>,<start>,<length>",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt basic \"o\",\"b\",$FFFF,2\n",
        "[SAVECDT] Invalid args. SAVECDT BASIC <cdtname>,<name>,<start>,<length>",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt basic \"o\",\"b\",0,$10000\n",
        "[SAVECDT] Invalid args. SAVECDT BASIC <cdtname>,<name>,<start>,<length>",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt code \"o\",\"n\",$8000,3,\n",
        "[SAVECDT] Invalid args. SAVECDT CODE <cdtname>,<name>,<start>,<length>[,<customstartaddress>]",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt code \"o\",\"n\",$8000,3,1,2\n",
        "[SAVECDT] Invalid args. SAVECDT CODE <cdtname>,<name>,<start>,<length>[,<customstartaddress>]",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt code \"o\",\"n\",$8000\n",
        "[SAVECDT] Invalid args. SAVECDT CODE <cdtname>,<name>,<start>,<length>[,<customstartaddress>]",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt code \"o\"\n",
        "[SAVECDT] Invalid args. SAVECDT CODE <cdtname>,<name>,<start>,<length>[,<customstartaddress>]",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt code \"o\",\"c\",$1234,0\n",
        "[SAVECDT] Invalid args. SAVECDT CODE <cdtname>,<name>,<start>,<length>[,<customstartaddress>]",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt code \"o\",\"c\",0,$10000\n",
        "[SAVECDT] Invalid args. SAVECDT CODE <cdtname>,<name>,<start>,<length>[,<customstartaddress>]",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt headless \"o\",$8000,3,$aa,2\n",
        "[SAVECDT HEADLESS] invalid format flag. Expected 0 (AMSTRAD) or 1 (SPECTRUM).",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt headless \"o\",$8000,3,,1\n",
        "Unexpected: ,,1",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt headless \"o\",$8000,3,\n",
        "[SAVECDT] Invalid args. SAVECDT HEADLESS <cdtname>,<start>,<length>[,<sync>[,<format>]]",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt headless \"o\",$8000,3,1,\n",
        "[SAVECDT] Invalid args. SAVECDT HEADLESS <cdtname>,<start>,<length>[,<sync>[,<format>]]",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt headless \"o\",$8000,3,1,0,\n",
        "[SAVECDT] Invalid args. SAVECDT HEADLESS <cdtname>,<start>,<length>[,<sync>[,<format>]]",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt headless \"o\",$8000,3,1,0,5\n",
        "[SAVECDT] Invalid args. SAVECDT HEADLESS <cdtname>,<start>,<length>[,<sync>[,<format>]]",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt headless \"o\",$8000\n",
        "[SAVECDT] Invalid args. SAVECDT HEADLESS <cdtname>,<start>,<length>[,<sync>[,<format>]]",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt headless \"o\"\n",
        "[SAVECDT] Invalid args. SAVECDT HEADLESS <cdtname>,<start>,<length>[,<sync>[,<format>]]",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt headless \"o\",-1,1\n",
        "[SAVECDT] Invalid args. SAVECDT HEADLESS <cdtname>,<start>,<length>[,<sync>[,<format>]]",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt headless \"o\",$1234,0\n",
        "[SAVECDT] Invalid args. SAVECDT HEADLESS <cdtname>,<start>,<length>[,<sync>[,<format>]]",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt headless \"o\",$FFFF,2\n",
        "[SAVECDT] Invalid args. SAVECDT HEADLESS <cdtname>,<start>,<length>[,<sync>[,<format>]]",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt headless \"o\",0,$10000\n",
        "[SAVECDT] Invalid args. SAVECDT HEADLESS <cdtname>,<start>,<length>[,<sync>[,<format>]]",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt empty \"o\"\n savecdt headless \"o\",$8000,3,1,-1\n",
        "[SAVECDT HEADLESS] invalid format flag. Expected 0 (AMSTRAD) or 1 (SPECTRUM).",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt full \"o\",\n",
        "[SAVECDT] Invalid args. SAVECDT FULL <cdtname>[,<startaddr>[,<screenmode>[,<border>[,<ink0>...<ink15>]]]]",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt full \"o\",$8001,\n",
        "[SAVECDT] Invalid args. SAVECDT FULL <cdtname>[,<startaddr>[,<screenmode>[,<border>[,<ink0>...<ink15>]]]]",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt full \"o\",$8001,0,26,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17\n",
        "[SAVECDT] Invalid args. SAVECDT FULL <cdtname>[,<startaddr>[,<screenmode>[,<border>[,<ink0>...<ink15>]]]]",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt full \"o\",$8001,,1\n",
        "Unexpected: ,,1",
    ),
    (
        " device amstradcpc464\n org $8000\n db 1,2,3\n savecdt full \"o\",$8001,1,\n",
        "[SAVECDT] Invalid args. SAVECDT FULL <cdtname>[,<startaddr>[,<screenmode>[,<border>[,<ink0>...<ink15>]]]]",
    ),
    (
        " device amstradcpc6128\n org $8000\n db 1,2,3\n savecdt full \"o\",\n",
        "[SAVECDT] Invalid args. SAVECDT FULL <cdtname>[,<startaddr>[,<screenmode>[,<border>[,<ink0>...<ink15>]]]]",
    ),
    (
        " device amstradcpc6128\n org $8000\n db 1,2,3\n savecdt full \"o\",$8001,\n",
        "[SAVECDT] Invalid args. SAVECDT FULL <cdtname>[,<startaddr>[,<screenmode>[,<border>[,<ink0>...<ink15>]]]]",
    ),
    (
        " device amstradcpc464\n savecdt full \"o\"\n",
        "[SAVECDT] Could not determine the start and end of the program",
    ),
    (
        " device amstradcpc464\n org $c000\n db 1\n savecdt full \"o\"\n",
        "[SAVECDT] Could not determine the start and end of the program",
    ),
    (
        " device amstradcpc6128\n savecdt full \"o\"\n",
        "[SAVECDT] Could not determine the start and end of the program",
    ),
    (
        " device amstradcpc6128\n org $c000\n db 1\n savecdt full \"o\"\n",
        "[SAVECDT] Could not determine the start and end of the program",
    ),
];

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
fn tapes_match_sjasmplus() {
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
fn lines_sjasmplus_refuses_are_refused() {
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

/// SjASMPlus accepts these. It adds to whatever file is on the disk, and
/// reads past the end of a table for the screen mode.
#[test]
fn tapes_that_would_not_load_are_refused() {
    let start = " device amstradcpc464\n org $8000\n db 1\n savecdt ";
    for (words, message) in [
        (
            "code \"o\",\"n\",$8000,1",
            "`SAVECDT` onto a file this program",
        ),
        (
            "headless \"o\",$8000,1",
            "`SAVECDT` onto a file this program",
        ),
        ("full \"o\",$8000,3", "[SAVECDT] FULL needs a screen mode"),
        ("full \"o\",$8000,-1", "[SAVECDT] FULL needs a screen mode"),
    ] {
        let Err(refused) = assemble(&format!("{start}{words}\n")) else {
            panic!("{words} is not refused");
        };
        let given = refused.error.message;
        assert!(given.starts_with(message), "{words}: {given}");
    }
}
