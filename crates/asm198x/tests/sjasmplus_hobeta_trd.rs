//! `SAVEHOB` and `INCTRD`, against what SjASMPlus 1.24.0 gave each program.

use asm198x::source::MemoryLoader;
use asm198x::{AssemblyResult, assemble_sjasmplus_files};

fn assemble(program: &str, loader: &MemoryLoader) -> Result<AssemblyResult, String> {
    assemble_sjasmplus_files(program, "p.asm", loader).map_err(|failure| failure.error.message)
}

/// The one file `program` writes.
fn saved(program: &str) -> Vec<u8> {
    let done = assemble(program, &MemoryLoader::new());
    let mut files = done
        .unwrap_or_else(|error| panic!("{program}: {error}"))
        .artifacts;
    assert_eq!(files.len(), 1, "{program}");
    files.remove(0).bytes
}

#[test]
fn savehob_writes_a_header_and_whole_sectors() {
    // Each program, the header, and how many bytes follow it.
    for (program, header, data) in [
        (
            " org $8000\n db \"hello\"\n savehob \"a\",\"name.C\",$8000,5\n",
            b"name    C\x00\x80\x05\x00\x00\x01\x53\xED",
            256,
        ),
        // Type `B` has the length where others have the start.
        (
            " org $8000\n db \"hello\"\n savehob \"a\",\"prog.B\",$8000,5\n",
            b"prog    B\x05\x00\x05\x00\x00\x01\xEE\x87",
            256,
        ),
        (
            " org $8000\n ds 300,1\n savehob \"a\",\"verylongname.Code\",$8000,300\n",
            b"verylongC\x00\x80\x2C\x01\x00\x02\xD1\x6C",
            512,
        ),
        // With no length, and with too much, all there is.
        (
            " savehob \"a\",\"n.\",$8000\n",
            b"n.       \x00\x80\x00\x80\x00\x80\x65\xFF",
            0x8000,
        ),
        // The last sector stops at the end of memory.
        (
            " savehob \"a\",\"n.C\",$FFFF,5\n",
            b"n       C\xFF\xFF\x01\x00\x00\x01\xFA\x94",
            1,
        ),
        (
            " savehob \"a\",\"n.C\",$FFF0,5\n",
            b"n       C\xF0\xFF\x05\x00\x00\x01\xEF\x89",
            16,
        ),
    ] {
        let file = saved(&format!(" device zxspectrum48\n{program}"));
        assert_eq!(&file[..17], header, "{program}");
        assert_eq!(file.len(), 17 + data, "{program}");
    }
}

#[test]
fn savehob_saves_memory_as_it_stands() {
    let file = saved(
        " device zxspectrum48\n org $8000\n db 1,2,3\n savehob \"a\",\"n.C\",$8000,2\n org $8000\n db 9\n",
    );
    // The rest of the sector is what follows the span in memory.
    assert_eq!(file[17..22], [1, 2, 3, 0, 0]);
}

#[test]
fn savehob_refuses_a_span_sjasmplus_refuses() {
    for (span, message) in [
        (
            "$3FFF,5",
            "[SAVEHOB] Values less than 4000h are not allowed",
        ),
        (
            "$10000,5",
            "[SAVEHOB] Values more than FFFFh are not allowed",
        ),
        ("$8000,-1", "[SAVEHOB] Negative values are not allowed"),
    ] {
        let program = format!(" device zxspectrum48\n savehob \"a\",\"n.C\",{span}\n");
        let refused = assemble(&program, &MemoryLoader::new()).err();
        assert_eq!(refused.as_deref(), Some(message), "{span}");
    }
}

/// A disk with `a.C`, of 300 bytes, and `b.dat`, of 3.
fn disk() -> Vec<u8> {
    saved(
        " device zxspectrum48\n org $8000\n ds 299,7\n db 8\n db 1,2,3\n emptytrd \"d\"\n \
         savetrd \"d\",\"a.C\",$8000,300\n savetrd \"d\",\"b.dat\",$812C,3\n",
    )
}

fn included(line: &str, disk: Vec<u8>) -> Result<Vec<u8>, String> {
    let loader = MemoryLoader::new().binary("d", disk);
    assemble(&format!(" {line}\n"), &loader).map(|done| done.bytes)
}

#[test]
fn inctrd_takes_a_file_off_a_disk() {
    let mut whole = vec![7; 299];
    whole.push(8);
    // Up to the end of the last file: many images leave out the rest.
    let short = disk()[..19 * 256].to_vec();
    for (line, bytes) in [
        ("inctrd \"d\",\"a.C\"", whole),
        ("inctrd \"d\",\"a.C\",298", vec![7, 8]),
        ("inctrd \"d\",\"a.C\",298,1", vec![7]),
        ("inctrd \"d\",\"b.dat\",,2", vec![1, 2]),
        // Only as much of the name as is given has to match.
        ("inctrd \"d\",\"b.d\"", vec![1, 2, 3]),
    ] {
        assert_eq!(included(line, disk()).as_ref(), Ok(&bytes), "{line}");
        assert_eq!(included(line, short.clone()).as_ref(), Ok(&bytes), "{line}");
    }
}

#[test]
fn inctrd_refuses_what_is_not_there() {
    for (line, disk, message) in [
        (
            "inctrd \"d\",\"c.C\"",
            disk(),
            "[INCTRD] File not found in TRD image: c.C",
        ),
        (
            "inctrd \"d\",\"b.dat\",1,3",
            disk(),
            "[INCTRD] File too short to cover requested offset and length",
        ),
        (
            "inctrd \"d\",\"a.C\"",
            vec![0; 655_360],
            "TRD image read error: d",
        ),
        (
            "inctrd \"d\",\"a.C\"",
            disk()[..4096].to_vec(),
            "file too short: d",
        ),
    ] {
        assert_eq!(included(line, disk), Err(message.to_owned()), "{line}");
    }
}

#[test]
fn binary_and_insert_are_incbin() {
    for line in ["binary \"d\",1,2", "insert \"d\",1,2"] {
        assert_eq!(included(line, vec![1, 2, 3, 4]), Ok(vec![2, 3]), "{line}");
    }
}
