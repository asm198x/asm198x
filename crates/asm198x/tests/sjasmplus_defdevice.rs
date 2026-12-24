//! `DEFDEVICE`, against what SjASMPlus 1.24.0 gave each program: the files it
//! wrote and its warnings, or its first error.

use asm198x::assemble_sjasmplus_files;
use asm198x::source::MemoryLoader;

/// A program, the files it writes in hex, and its warnings by line.
type Measured = (
    &'static str,
    &'static [(&'static str, &'static str)],
    &'static [(usize, &'static str)],
);

const WRITES: &[Measured] = &[
    (
        " defdevice a,$4000,4\n device a\n org $4000\n db $$\n savebin \"o\",$4000,1\n",
        &[("o", "01")],
        &[],
    ),
    (
        " defdevice a,$4000,4,3,1\n device a\n org $C000\n db $$\n savebin \"p\",$C000,1\n",
        &[("p", "03")],
        &[],
    ),
    (
        " defdevice a,$4000,4,,2\n device a\n org $4000\n db $$\n savebin \"o\",$4000,1\n",
        &[("o", "01")],
        &[],
    ),
    (
        " device a\n db $$\n savebin \"o\",0,1\n defdevice a,$4000,4,3\n",
        &[("o", "03")],
        &[],
    ),
    (
        " device a\n org $C000,2\n db {b $C000}+7\n savebin \"o\",$C000,1\n defdevice a,$4000,4\n",
        &[("o", "07")],
        &[],
    ),
    (
        " defdevice a,$3000,9\n device a\n org $FFFE\n db 1,2\n savebin \"o\",$FFFE,2\n",
        &[("o", "0102")],
        &[],
    ),
    (
        " defdevice Ab,$4000,4\n device ab\n db 5\n device none\n device ab\n savebin \"o\",0,1\n",
        &[("o", "00")],
        &[],
    ),
    (
        " defdevice Ab,$4000,4\n device ab\n db 5\n device none\n device Ab\n savebin \"o\",0,1\n",
        &[("o", "05")],
        &[],
    ),
    (
        " defdevice a,$2000,9\n device a\n page 8\n org $E000\n db 7\n page 0\n savebin \"o\",$E000,1\n page 8\n savebin \"p\",$E000,1\n",
        &[("o", "00"), ("p", "07")],
        &[],
    ),
    (
        " defdevice zxspectrum48,$2000,8\n device zxspectrum48\n org $4000\n db $$\n savebin \"o\",$4000,1\n",
        &[("o", "01")],
        &[],
    ),
    (" defdevice a,$4000,4\n device a,$8000\n", &[], &[]),
    (
        " defdevice a,$4000,4\n device a,$8000\n device none\n",
        &[],
        &[(
            2,
            "current device doesn't init memory in any way (RAMTOP is ignored)",
        )],
    ),
];

const REFUSED: &[(&str, &str)] = &[
    (" device a\n", "[DEVICE] Invalid parameter: a"),
    (
        " defdevice a,$4000,4,7\n",
        "[DEFDEVICE] invalid initial page: 7",
    ),
    (
        " defdevice a,$ff,4\n",
        "[DEFDEVICE] valid slot_size: 256..64ki, page_count: 1..30000",
    ),
    (
        " defdevice a,$4000,4\n defdevice A,$4000,4\n",
        "[DEFDEVICE] device with such ID is already defined: A",
    ),
    (
        " if 0\n defdevice a,$4000,4\n endif\n device a\n",
        "[DEVICE] Invalid parameter: a",
    ),
    (
        " defdevice a,$4000,4\n device a\n savesna \"s\",0\n",
        "[SAVESNA] Device must be ZXSPECTRUM48 or ZXSPECTRUM128.",
    ),
    (
        " defdevice a,$100,2\n device a\n org $FFFF\n dw 1\n",
        "Write outside of device memory at: 65536",
    ),
];

fn assemble(program: &str) -> Result<asm198x::AssemblyResult, asm198x::MultiFileError> {
    assemble_sjasmplus_files(program, "p.asm", &MemoryLoader::new())
}

#[test]
fn defined_devices_match_sjasmplus() {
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
fn definitions_sjasmplus_refuses_are_refused() {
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
