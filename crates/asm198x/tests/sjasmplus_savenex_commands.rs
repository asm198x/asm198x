//! Every `SAVENEX` command, against what SjASMPlus 1.24.0 did with each
//! program: whether it took it, what it warned of and the file it wrote. The
//! fixture keeps a file's header, length and a checksum of the whole.

use asm198x::source::MemoryLoader;
use asm198x::{AssemblyResult, MultiFileError, assemble_sjasmplus_bytes};
use format198x_specnext_zx_spectrum_next_nex::checksum;
use serde_json::Value;

/// How a picture differs from an ordinary one.
struct Picture {
    name: &'static str,
    size: (i32, i32),
    info: u32,
    planes: u16,
    bits: u16,
    compression: u32,
    /// Where the pixels start.
    pixels: usize,
    /// How many bytes are missing from the end.
    missing: usize,
}

const PLAIN: Picture = Picture {
    name: "",
    size: (256, 192),
    info: 40,
    planes: 1,
    bits: 8,
    compression: 0,
    pixels: 54 + 1024,
    missing: 0,
};

impl Picture {
    fn file(&self) -> Vec<u8> {
        let (width, height) = self.size;
        let (w, h) = (width.unsigned_abs(), height.unsigned_abs());
        let mut file = b"BM".to_vec();
        for value in [self.pixels as u32 + w * h, 0, self.pixels as u32, self.info] {
            file.extend(value.to_le_bytes());
        }
        file.extend(width.to_le_bytes());
        file.extend(height.to_le_bytes());
        file.extend(self.planes.to_le_bytes());
        file.extend(self.bits.to_le_bytes());
        file.extend(self.compression.to_le_bytes());
        file.extend((w * h).to_le_bytes());
        file.extend([0; 16]);
        for i in 0..256_u32 {
            file.extend([i * 7 + 1, i * 13 + 1, i * 29 + 1, 0].map(|value| value as u8));
        }
        file.resize(self.pixels, 0);
        for y in 0..h {
            file.extend((0..w).map(|x| (x * 3 + y * 5 + (x >> 4) * 17 + 1) as u8));
        }
        file.truncate(file.len() - self.missing);
        file
    }
}

#[rustfmt::skip]
fn pictures() -> MemoryLoader {
    let sized = |name, width, height| Picture { name, size: (width, height), ..PLAIN };
    [
        sized("l2", 256, 192), sized("l2t", 256, -192),
        sized("lr", 128, 96), sized("lrt", 128, -96),
        sized("w3", 320, 256), sized("w3t", 320, -256),
        sized("w6", 640, 256), sized("w6t", 640, -256),
        sized("odd", 256, 191), sized("small", 16, 16), sized("neg", -256, 192),
        sized("used", 256, 192),
        Picture { name: "off", pixels: 1200, ..PLAIN },
        Picture { name: "short", missing: 10, ..PLAIN },
        Picture { name: "p2", planes: 2, ..PLAIN },
        Picture { name: "b4", bits: 4, ..PLAIN },
        Picture { name: "rle", compression: 1, ..PLAIN },
        Picture { name: "v5", info: 124, ..PLAIN },
    ]
    .iter()
    .fold(MemoryLoader::new(), |loader, picture| {
        loader.binary(format!("{}.bmp", picture.name), picture.file())
    })
}

fn assemble(source: &str, files: &MemoryLoader) -> Result<AssemblyResult, MultiFileError> {
    assemble_sjasmplus_bytes(source.as_bytes(), "p.asm", files)
}

fn savenex_warnings(result: &AssemblyResult) -> Vec<&str> {
    let messages = result.warnings.iter().map(|w| w.message.as_str());
    messages.filter(|m| m.starts_with("[SAVENEX]")).collect()
}

/// The start of the warning that SjASMPlus's checksum is wrong, which it does
/// not give itself.
const CHECKSUM: &str = "[SAVENEX] the checksum is SjASMPlus's";

#[test]
fn every_command_does_what_sjasmplus_does() {
    let facts: Value =
        serde_json::from_str(include_str!("fixtures/sjasmplus-savenex-commands.json"))
            .expect("the fixture");
    let files = pictures();
    let mut compared = 0;
    for case in facts["cases"].as_array().expect("cases") {
        let source = case["source"].as_str().expect("a source");
        // SjASMPlus reads what is before its own copy of memory here.
        if ["screen l2 0,-1\n", "copper 0,-1\n"]
            .iter()
            .any(|line| source.contains(line))
        {
            assert!(assemble(source, &files).is_err(), "{source}");
            continue;
        }
        let result = assemble(source, &files);
        if case["accepted"] == false {
            assert!(result.is_err(), "{source}: taken");
            continue;
        }
        let result = result.unwrap_or_else(|failed| panic!("{source}: {failed}"));
        let mut warnings = savenex_warnings(&result);
        let checked = warnings.iter().any(|w| w.starts_with(CHECKSUM));
        warnings.retain(|w| !w.starts_with(CHECKSUM));
        let mut expected: Vec<&str> = case["warnings"]
            .as_array()
            .expect("warnings")
            .iter()
            .filter_map(Value::as_str)
            .collect();
        warnings.sort_unstable();
        expected.sort_unstable();
        assert_eq!(warnings, expected, "{source}");

        let written = case["files"].as_array().expect("files");
        assert_eq!(result.artifacts.len(), written.len(), "{source}");
        for (ours, theirs) in result.artifacts.iter().zip(written) {
            assert_eq!(theirs["name"], ours.name.as_str(), "{source}");
            assert_eq!(theirs["len"], ours.bytes.len(), "{source}");
            let header = [&ours.bytes[..159], &ours.bytes[508..512]].concat();
            let header: String = header.iter().map(|byte| format!("{byte:02x}")).collect();
            assert_eq!(theirs["header"], header, "{source}");
            assert_eq!(
                theirs["sum"].as_u64(),
                checksum(&ours.bytes).map(u64::from),
                "{source}"
            );
            assert_eq!(checked, ours.bytes[143] == 1, "{source}: checksum warning");
            compared += 1;
        }
    }
    assert!(compared > 150, "only {compared} files compared");
}

#[test]
fn the_checksum_is_sjasmplus_s_and_the_warning_says_so() {
    let source = " device zxspectrumnext\n org $8000\n nop\n savenex open \"a.nex\",$8000\n \
                  savenex cfg3 1\n savenex auto\n savenex close\n";
    let result = assemble(source, &MemoryLoader::new()).expect("a program");
    let file = &result.artifacts[0].bytes;
    let stored = u32::from_le_bytes([file[508], file[509], file[510], file[511]]);
    assert_ne!(Some(stored), checksum(file));
    assert!(savenex_warnings(&result)[0].starts_with(CHECKSUM));
}
