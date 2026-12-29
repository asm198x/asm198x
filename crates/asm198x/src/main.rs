//! `asm198x` — the command-line assembler.
//!
//! Usage: `asm198x [--dialect <name>] <input> [-o <output.bin>]`. Assembles
//! retro CPU source to a flat binary. The engine lives in the library crate of
//! the same name; this is a thin shell over its per-dialect entry points.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

mod recovery_cli;

/// A resolved assembler: a syntax dialect plus, for Z80, a target instruction
/// set. Dialect (`--dialect`, syntax) and target (`--cpu`/`--target`, the chip)
/// are orthogonal; Z80N availability is a target property, not a syntax one.
#[derive(Clone, Copy)]
enum Assembler {
    Acme,
    /// ca65 — assembled and linked to a `.nes` ROM, or under a project's
    /// own ld65 config with `-C`, handled separately from the flat-binary
    /// dialects. `cpu` is the CPU a program starts on, as `ca65 --cpu` sets
    /// it; the source can still change it with `.setcpu`.
    Ca65 {
        cpu: lang198x_ca65::Cpu,
    },
    /// vasm Motorola-syntax 68000 — a flat big-endian code image (Stage 1),
    /// handled directly in `run` like ca65.
    Vasm,
    /// lwasm Motorola-syntax 6809 — a flat big-endian binary.
    Lwasm,
    /// ca65-syntax 65816 (native mode) — a flat little-endian binary.
    Ca65_816,
    /// ca65-syntax HuC6280 (PC Engine) — a flat little-endian binary.
    Ca65Huc6280,
    /// rgbasm-syntax SM83 (Game Boy) — a flat binary.
    Rgbasm,
    /// Intel-syntax 8080 — a flat binary.
    I8080,
    /// Motorola-syntax 6800 — a flat big-endian binary.
    M6800,
    /// asl-syntax RCA CDP1802 (COSMAC) — a flat big-endian binary.
    Cdp1802,
    /// asl-syntax Intel 8048 (MCS-48) — a flat binary. `romless` selects the
    /// 8035/8039/8040 kin, which forbid the four BUS-port instructions.
    I8048 {
        romless: bool,
    },
    /// asl-syntax National SC/MP (INS8060) — a flat binary.
    Scmp,
    /// asl-syntax Fairchild F8 (3850) — a flat big-endian binary.
    F8,
    /// asl-syntax Signetics 2650 — a flat big-endian binary.
    S2650,
    /// asl-syntax TI TMS7000 — a flat big-endian binary.
    Tms7000,
    /// asl-syntax DEC PDP-11 — a flat little-endian binary.
    Pdp11,
    /// asl-syntax TI TMS9900 — a flat big-endian binary.
    Tms9900,
    /// asl-syntax GI CP1610 (Intellivision) — a flat big-endian binary.
    Cp1610,
    /// asl-syntax Zilog Z8000 (non-segmented) — a flat big-endian binary.
    Z8000,
    /// asl-syntax Zilog Z8001 (segmented) — a flat big-endian binary.
    Z8001,
    Pasmo {
        z80n: bool,
    },
    Sjasmplus {
        z80n: bool,
    },
}

impl Assembler {
    fn resolve(dialect: Option<&str>, target: Option<&str>) -> Result<Self, String> {
        // Resolve the CPU independently: an explicit syntax must not hide an
        // unknown chip, nor silently ignore a target it cannot apply.
        let cpu = target.map(Self::from_cpu).transpose()?;
        let Some(name) = dialect else {
            return Ok(cpu.unwrap_or(Self::Acme));
        };
        let assembler = Self::from_dialect(name)?;
        // ca65 starts on any CPU it knows, as `ca65 --cpu` does, whatever
        // dialect that name selects on its own.
        if let (Self::Ca65 { .. }, Some(cpu)) =
            (assembler, target.and_then(lang198x_ca65::Cpu::named))
        {
            return Ok(Self::Ca65 { cpu });
        }
        if let (Some(cpu), Some(target)) = (cpu, target) {
            return match (assembler, cpu) {
                (Self::Pasmo { .. }, Self::Pasmo { z80n } | Self::Sjasmplus { z80n }) => {
                    Ok(Self::Pasmo { z80n })
                }
                (Self::Sjasmplus { .. }, Self::Pasmo { z80n } | Self::Sjasmplus { z80n }) => {
                    Ok(Self::Sjasmplus { z80n })
                }
                _ if assembler.identity().0 == cpu.identity().0 => Ok(assembler),
                _ => Err(format!(
                    "CPU target `{target}` is incompatible with dialect `{name}`"
                )),
            };
        }
        Ok(assembler)
    }

    fn from_cpu(name: &str) -> Result<Self, String> {
        match name.to_ascii_lowercase().as_str() {
            "z80" => Ok(Self::Pasmo { z80n: false }),
            "z80n" | "next" => Ok(Self::Pasmo { z80n: true }),
            // Preserve the documented CPU-only dialect names and aliases as
            // shorthand for that frontend's initial instruction set. A CPU
            // only ca65 assembles, such as the M740, selects ca65 on it.
            _ => Self::from_dialect(name).or_else(|_| {
                lang198x_ca65::Cpu::named(name)
                    .map(|cpu| Self::Ca65 { cpu })
                    .ok_or_else(|| format!("unknown CPU target `{name}`"))
            }),
        }
    }

    fn from_dialect(name: &str) -> Result<Self, String> {
        let key = asm198x::dialect_table::canonical(name).ok_or_else(|| {
            format!("unknown dialect `{name}` (try acme, ca65, pasmonext, or sjasmplus)")
        })?;
        match key {
            // ACME is the default 6502 dialect (C64); ca65 targets the NES.
            "acme" => Ok(Self::Acme),
            "ca65" => Ok(Self::Ca65 {
                cpu: lang198x_ca65::Cpu::Mos6502,
            }),
            "vasm" => Ok(Self::Vasm),
            "lwasm" => Ok(Self::Lwasm),
            "65816" => Ok(Self::Ca65_816),
            "huc6280" => Ok(Self::Ca65Huc6280),
            "rgbasm" => Ok(Self::Rgbasm),
            "8080" => Ok(Self::I8080),
            "6800" => Ok(Self::M6800),
            "1802" => Ok(Self::Cdp1802),
            // The ROM'd MCS-48 parts share the 8048's full set; the ROM-less kin
            // (8035/8039/8040, incl. CMOS) forbid the four BUS-port instructions.
            "8048" => Ok(Self::I8048 { romless: false }),
            "8035" => Ok(Self::I8048 { romless: true }),
            "scmp" => Ok(Self::Scmp),
            "f8" => Ok(Self::F8),
            "2650" => Ok(Self::S2650),
            "tms7000" => Ok(Self::Tms7000),
            "pdp11" => Ok(Self::Pdp11),
            "tms9900" => Ok(Self::Tms9900),
            "cp1610" => Ok(Self::Cp1610),
            "z8000" => Ok(Self::Z8000),
            "z8001" => Ok(Self::Z8001),
            // The legacy spelling keeps its plain Z80 default. An explicit
            // --cpu/--target is applied by resolve.
            "pasmonext" => Ok(Self::Pasmo {
                z80n: !name.eq_ignore_ascii_case("pasmo"),
            }),
            "sjasmplus" => Ok(Self::Sjasmplus { z80n: false }),
            // Unreachable: `canonical` already refused anything with no row,
            // so this arm fires only if the table gains an entry that
            // resolution does not handle — which a test catches first.
            other => Err(format!("dialect `{other}` has no assembler wired up")),
        }
    }

    /// The `(cpu, dialect)` identity for a `.debug198x` sidecar header —
    /// the target chip and the source syntax, per the format's `Header` docs.
    fn identity(self) -> (&'static str, &'static str) {
        match self {
            Self::Acme => ("6502", "acme"),
            Self::Ca65 { cpu } => (ca65_cpu_id(cpu), "ca65"),
            Self::Vasm => ("68000", "vasm"),
            Self::Lwasm => ("6809", "lwasm"),
            Self::Ca65_816 => ("65816", "ca65"),
            Self::Ca65Huc6280 => ("huc6280", "ca65"),
            Self::Rgbasm => ("sm83", "rgbasm"),
            Self::I8080 => ("8080", "intel"),
            Self::M6800 => ("6800", "motorola"),
            Self::Cdp1802 => ("1802", "asl"),
            Self::I8048 { romless: false } => ("8048", "asl"),
            Self::I8048 { romless: true } => ("8039", "asl"),
            Self::Scmp => ("scmp", "asl"),
            Self::F8 => ("f8", "asl"),
            Self::S2650 => ("2650", "asl"),
            Self::Tms7000 => ("tms7000", "asl"),
            Self::Pdp11 => ("pdp11", "asl"),
            Self::Tms9900 => ("tms9900", "asl"),
            Self::Cp1610 => ("cp1610", "asl"),
            Self::Z8000 => ("z8000", "asl"),
            Self::Z8001 => ("z8001", "asl"),
            Self::Pasmo { z80n: false } => ("z80", "pasmonext"),
            Self::Pasmo { z80n: true } => ("z80n", "pasmonext"),
            Self::Sjasmplus { z80n: false } => ("z80", "sjasmplus"),
            Self::Sjasmplus { z80n: true } => ("z80n", "sjasmplus"),
        }
    }

    /// Bytes per address unit — 2 for the word-addressed CP1610 (a decle is two
    /// bytes; labels and spans count decles), 1 for every byte-addressed CPU.
    /// The listing's bytes column indexes raw bytes, so it needs the unit.
    fn addr_unit(self) -> u64 {
        match self {
            Self::Cp1610 => 2,
            _ => 1,
        }
    }

    /// The multi-file library entry for an include-capable dialect — every
    /// flat dialect assembles through its `assemble_*_files` entry (the U2–U4
    /// rollout: the z80 family, acme, the ca65-flat family, rgbasm, lwasm,
    /// and the twelve asl chips). Only the two non-flat paths — ca65's
    /// assemble+link and vasm's multipass — sit outside the table; both are
    /// handled by their own arms in `run`/`emit_json` before this is asked.
    fn multi_entry(self) -> Option<MultiEntry> {
        match self {
            Self::Acme => Some(asm198x::assemble_acme_files),
            Self::Ca65_816 => Some(asm198x::assemble_ca65_816_files),
            Self::Ca65Huc6280 => Some(asm198x::assemble_ca65_huc6280_files),
            Self::I8080 => Some(asm198x::assemble_i8080_files),
            Self::M6800 => Some(asm198x::assemble_m6800_files),
            Self::Cdp1802 => Some(asm198x::assemble_1802_files),
            Self::I8048 { romless: false } => Some(asm198x::assemble_8048_files),
            Self::I8048 { romless: true } => Some(asm198x::assemble_8039_files),
            Self::Scmp => Some(asm198x::assemble_scmp_files),
            Self::F8 => Some(asm198x::assemble_f8_files),
            Self::S2650 => Some(asm198x::assemble_2650_files),
            Self::Tms7000 => Some(asm198x::assemble_tms7000_files),
            Self::Pdp11 => Some(asm198x::assemble_pdp11_files),
            Self::Tms9900 => Some(asm198x::assemble_tms9900_files),
            Self::Cp1610 => Some(asm198x::assemble_cp1610_files),
            Self::Z8000 => Some(asm198x::assemble_z8000_files),
            Self::Z8001 => Some(asm198x::assemble_z8001_files),
            // Dispatched separately for non-flat assembly or dialect options.
            Self::Ca65 { .. }
            | Self::Vasm
            | Self::Lwasm
            | Self::Rgbasm
            | Self::Pasmo { .. }
            | Self::Sjasmplus { .. } => None,
        }
    }
}

struct FlatOptions<'a> {
    pasmo: &'a asm198x::PasmoNextOptions,
    rgblink: asm198x::RgblinkOptions,
    timestamp: Option<asm198x::LwasmTimestamp>,
}

fn build_timestamp(explicit: Option<&str>) -> Result<Option<asm198x::LwasmTimestamp>, String> {
    let parse = |name: &str, value: Option<&str>| {
        value
            .and_then(|text| text.parse::<i64>().ok())
            .and_then(asm198x::LwasmTimestamp::from_unix_seconds)
            .ok_or_else(|| format!("`{name}` needs Unix seconds for a UTC date in 1900–2155"))
    };
    if let Some(value) = explicit {
        return parse("--timestamp", Some(value)).map(Some);
    }
    std::env::var_os("SOURCE_DATE_EPOCH")
        .map(|value| parse("SOURCE_DATE_EPOCH", value.to_str()))
        .transpose()
}

/// The local date and time, which SjASMPlus gives `__DATE__` and `__TIME__`.
/// The fields are the wall clock's own, so a UTC timestamp carries them.
#[cfg(not(target_arch = "wasm32"))]
fn local_clock() -> Option<asm198x::SjasmplusTimestamp> {
    let now = chrono::Local::now().naive_local().and_utc().timestamp();
    asm198x::SjasmplusTimestamp::from_unix_seconds(now)
}

#[cfg(target_arch = "wasm32")]
fn local_clock() -> Option<asm198x::SjasmplusTimestamp> {
    None
}

fn assemble_flat(
    assembler: &Assembler,
    (source, raw): (&str, &[u8]),
    input: &str,
    loader: &dyn asm198x::source::SourceLoader,
    options: &FlatOptions<'_>,
    machine: Option<&'static asm198x::machine198x::MemoryTiming>,
) -> Result<asm198x::AssemblyResult, asm198x::MultiFileError> {
    match assembler {
        Assembler::Tms9900 if machine.is_some() => {
            let machine = machine.expect("guarded by the arm");
            asm198x::assemble_tms9900_files_on(source, input, loader, machine)
        }
        Assembler::Cp1610 if machine.is_some() => {
            let machine = machine.expect("guarded by the arm");
            asm198x::assemble_cp1610_files_on(source, input, loader, machine)
        }
        Assembler::Pasmo { z80n } => {
            asm198x::assemble_pasmo_files_with(source, input, loader, *z80n, options.pasmo)
        }
        Assembler::Sjasmplus { z80n } => asm198x::assemble_sjasmplus_bytes_with_timestamp(
            raw,
            input,
            loader,
            *z80n,
            options.timestamp,
        ),
        Assembler::Rgbasm => {
            asm198x::assemble_rgbasm_files_with(source, input, loader, &options.rgblink)
        }
        Assembler::Lwasm => {
            asm198x::assemble_lwasm_files_with_timestamp(source, input, loader, options.timestamp)
        }
        other => {
            let entry = other
                .multi_entry()
                .expect("ca65/vasm handled before flat assembly");
            entry(source, input, loader)
        }
    }
}

/// The machines `--machine` accepts, by their `machine198x` slug.
const MACHINES: [&str; 4] = ["amiga500", "amiga500-any-dma", "intellivision", "ti-99-4a"];

/// One machine `--machine` accepts: its memory timing, its CPU, and the
/// dialect that assembles for that CPU.
struct KnownMachine {
    timing: &'static asm198x::machine198x::MemoryTiming,
    cpu: &'static str,
    dialect: &'static str,
    fits: fn(&Assembler) -> bool,
}

fn known_machine(name: &str) -> Option<KnownMachine> {
    match name {
        "amiga500" => Some(KnownMachine {
            timing: &asm198x::machine198x::amiga500::MEMORY_TIMING_QUIET,
            cpu: "68000",
            dialect: "vasm",
            fits: |a| matches!(a, Assembler::Vasm),
        }),
        "amiga500-any-dma" => Some(KnownMachine {
            timing: &asm198x::machine198x::amiga500::MEMORY_TIMING,
            cpu: "68000",
            dialect: "vasm",
            fits: |a| matches!(a, Assembler::Vasm),
        }),
        "intellivision" => Some(KnownMachine {
            timing: &asm198x::machine198x::intellivision::MEMORY_TIMING,
            cpu: "CP1610",
            dialect: "cp1610",
            fits: |a| matches!(a, Assembler::Cp1610),
        }),
        "ti-99-4a" => Some(KnownMachine {
            timing: &asm198x::machine198x::ti99_4a::MEMORY_TIMING,
            cpu: "TMS9900",
            dialect: "tms9900",
            fits: |a| matches!(a, Assembler::Tms9900),
        }),
        _ => None,
    }
}

/// The shape every multi-file library entry shares (`assemble_*_files`):
/// root source, root path, and the loader seam (KTD8).
type MultiEntry = fn(
    &str,
    &str,
    &dyn asm198x::source::SourceLoader,
) -> Result<asm198x::AssemblyResult, asm198x::MultiFileError>;

/// A debug-artifact flag's value: `None` = flag absent, `Some(None)` = default
/// path (the input with the artifact's extension), `Some(Some(p))` = explicit.
type ArtifactPath = Option<Option<PathBuf>>;

#[derive(Clone, Copy)]
struct SourceWrites<'a> {
    enabled: bool,
    prefix: Option<&'a Path>,
}

impl SourceWrites<'_> {
    fn artifacts(self, result: &asm198x::AssemblyResult) -> &[asm198x::Artifact] {
        if self.enabled { &result.artifacts } else { &[] }
    }
}

/// One recorded include load: what `--listing` needs to splice an included
/// file into the multi-file listing — its canonical path (the file-table key),
/// its text, and the include point (requesting file + directive line).
struct IncludeLoad {
    canonical: String,
    contents: String,
    from: Option<String>,
    line: u32,
}

/// A [`SourceLoader`](asm198x::source::SourceLoader) wrapper that records
/// every **include** load (the line-carrying `load_text_at` entry the source
/// map's registration uses) while delegating all resolution to the wrapped
/// loader. The success path of the `assemble_*_files` entries returns only
/// the file table, so this is how the CLI keeps each included file's contents
/// and include point for `--listing` (language-surface U9). Un-lined
/// `load_text` probes and binary loads are tracked separately as consumed
/// inputs for output preflight; they are not include registrations.
struct RecordingLoader<'a> {
    inner: &'a dyn asm198x::source::SourceLoader,
    log: std::cell::RefCell<Vec<IncludeLoad>>,
    inputs: std::cell::RefCell<Vec<PathBuf>>,
}

impl<'a> RecordingLoader<'a> {
    fn new(inner: &'a dyn asm198x::source::SourceLoader) -> Self {
        Self {
            inner,
            log: std::cell::RefCell::new(Vec::new()),
            inputs: std::cell::RefCell::new(Vec::new()),
        }
    }

    /// Drain the recorded include loads, in load order (first inclusion of a
    /// file first — matching the source map's first-inclusion-wins graph).
    fn take(&self) -> Vec<IncludeLoad> {
        self.log.take()
    }
}

impl asm198x::source::SourceLoader for RecordingLoader<'_> {
    fn load_text(
        &self,
        request: &str,
        from: Option<&str>,
    ) -> Result<(String, String), asm198x::source::LoadError> {
        let loaded = self.inner.load_text(request, from)?;
        self.inputs.borrow_mut().push(PathBuf::from(&loaded.0));
        Ok(loaded)
    }

    fn load_text_at(
        &self,
        request: &str,
        from: Option<&str>,
        line: u32,
    ) -> Result<(String, String), asm198x::source::LoadError> {
        let (canonical, contents) = self.inner.load_text_at(request, from, line)?;
        self.inputs.borrow_mut().push(PathBuf::from(&canonical));
        self.log.borrow_mut().push(IncludeLoad {
            canonical: canonical.clone(),
            contents: contents.clone(),
            from: from.map(str::to_owned),
            line,
        });
        Ok((canonical, contents))
    }

    fn load_bytes_at(
        &self,
        request: &str,
        from: Option<&str>,
        line: u32,
    ) -> Result<(String, Vec<u8>), asm198x::source::LoadError> {
        let (canonical, bytes) = self.inner.load_bytes_at(request, from, line)?;
        self.inputs.borrow_mut().push(PathBuf::from(&canonical));
        self.log.borrow_mut().push(IncludeLoad {
            canonical: canonical.clone(),
            contents: asm198x::source::shown(&bytes),
            from: from.map(str::to_owned),
            line,
        });
        Ok((canonical, bytes))
    }

    fn load_binary(
        &self,
        request: &str,
        from: Option<&str>,
    ) -> Result<Vec<u8>, asm198x::source::LoadError> {
        let bytes = self.inner.load_binary(request, from)?;
        // The CLI's FsLoader resolves text and binary requests identically,
        // and this probe canonicalizes the path without interpreting bytes.
        let canonical =
            self.inner
                .resolve_text(request, from)
                .ok_or_else(|| asm198x::source::LoadError {
                    request: request.to_owned(),
                    from: from.map(str::to_owned),
                    message: "cannot resolve consumed binary input".to_owned(),
                })?;
        self.inputs.borrow_mut().push(PathBuf::from(canonical));
        Ok(bytes)
    }

    fn resolve_text(&self, request: &str, from: Option<&str>) -> Option<String> {
        // Forward to the wrapped loader's cheap probe — the trait default
        // resolves by reading and discarding, which would defeat the source
        // map's read-once dedup on every CLI assemble.
        self.inner.resolve_text(request, from)
    }
}

/// Build the `--listing` source set from a successful assemble: the file table
/// (`FileId` order), the root's already-read text, and the recorded include
/// loads supplying each included file's contents and include point. A table
/// entry with no recorded load (unreachable from the include walk) degrades to
/// an empty, unspliced entry rather than failing the listing.
fn listing_sources(
    input: &str,
    source: &str,
    files: &[String],
    loads: &[IncludeLoad],
) -> Vec<asm198x::ListingFile> {
    if files.is_empty() {
        // A single-source result (no file table): the root is the whole set.
        return vec![asm198x::ListingFile {
            path: input.to_string(),
            contents: source.to_string(),
            included_from: None,
        }];
    }
    files
        .iter()
        .enumerate()
        .map(|(i, path)| {
            if i == 0 {
                return asm198x::ListingFile {
                    path: path.clone(),
                    contents: source.to_string(),
                    included_from: None,
                };
            }
            // The first recorded load is the first inclusion — the one the
            // source map's include graph records. A walk that learns where an
            // include was written after reading it records line 0 first.
            let mut of_path = loads.iter().filter(|l| l.canonical == *path);
            let first = of_path.clone().next();
            match of_path.find(|l| l.line != 0).or(first) {
                Some(l) => {
                    let parent = l
                        .from
                        .as_deref()
                        .and_then(|f| files.iter().position(|p| p == f))
                        .unwrap_or(0);
                    asm198x::ListingFile {
                        path: path.clone(),
                        contents: l.contents.clone(),
                        included_from: Some((asm198x::FileId(parent as u32), l.line)),
                    }
                }
                None => asm198x::ListingFile {
                    path: path.clone(),
                    contents: String::new(),
                    included_from: None,
                },
            }
        })
        .collect()
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(summary) => {
            // Diagnostics go to stderr so stdout carries only real output
            // (the disassembly listing); assembly writes its bytes to a file. An
            // empty summary means the command already emitted its output (the
            // `--message-format=json` path prints JSON to stdout itself).
            if !summary.is_empty() {
                eprintln!("{summary}");
            }
            ExitCode::SUCCESS
        }
        Err(message) => {
            // Likewise, an empty message means the failure was already reported
            // (JSON diagnostics on stdout) — just set the exit code.
            if !message.is_empty() {
                eprintln!("asm198x: {message}");
            }
            ExitCode::FAILURE
        }
    }
}

const NINTENDO_LOGO: [u8; 48] = [
    0xCE, 0xED, 0x66, 0x66, 0xCC, 0x0D, 0x00, 0x0B, 0x03, 0x73, 0x00, 0x83, 0x00, 0x0C, 0x00, 0x0D,
    0x00, 0x08, 0x11, 0x1F, 0x88, 0x89, 0x00, 0x0E, 0xDC, 0xCC, 0x6E, 0xE6, 0xDD, 0xDD, 0xD9, 0x99,
    0xBB, 0xBB, 0x67, 0x63, 0x6E, 0x0E, 0xEC, 0xCC, 0xDD, 0xDC, 0x99, 0x9F, 0xBB, 0xB9, 0x33, 0x3E,
];

/// Apply the cartridge framing performed by `rgbfix -v -p 0xff`: install the
/// Nintendo logo, pad to the next valid power-of-two ROM size (32 KiB minimum),
/// record that size in the header, then write the header and global checksums.
/// The flag reports RGBFIX's `-Woverwrite` condition for a replaced non-zero
/// logo byte.
fn game_boy_rom(bytes: &[u8]) -> Result<(Vec<u8>, bool), String> {
    if bytes.len() < 0x150 {
        return Err("a Game Boy ROM must contain the complete $0100-$014f header".into());
    }
    let linked_size = bytes.len().div_ceil(0x4000) * 0x4000;
    let size = linked_size.max(0x8000).next_power_of_two();
    if size > 0x80_0000 {
        return Err("Game Boy ROM exceeds the 8 MiB header limit".into());
    }
    let mut rom = bytes.to_vec();
    // RGBLINK materialises the rest of the highest used bank with its zero
    // fill; rgbfix's requested $ff padding begins only after that linked ROM.
    rom.resize(linked_size, 0x00);
    rom.resize(size, 0xFF);
    let overwrote_logo = rom[0x104..0x134]
        .iter()
        .zip(NINTENDO_LOGO)
        .any(|(&old, new)| old != 0 && old != new);
    rom[0x104..0x134].copy_from_slice(&NINTENDO_LOGO);
    rom[0x148] = (size / 0x8000).ilog2() as u8;

    let header = rom[0x134..=0x14C]
        .iter()
        .fold(0u8, |sum, &byte| sum.wrapping_sub(byte).wrapping_sub(1));
    rom[0x14D] = header;
    rom[0x14E] = 0;
    rom[0x14F] = 0;
    let global = rom
        .iter()
        .fold(0u16, |sum, &byte| sum.wrapping_add(u16::from(byte)));
    rom[0x14E..=0x14F].copy_from_slice(&global.to_be_bytes());
    Ok((rom, overwrote_logo))
}

/// Materialise the complete highest ROM bank, matching RGBLINK without `-x`.
/// The library keeps its compact `rgblink -x` byte view for expression and
/// differential tests; the CLI's raw linked artifact has bank extent.
fn rgbasm_raw_image(bytes: &[u8]) -> Vec<u8> {
    let size = bytes.len().div_ceil(0x4000).max(1) * 0x4000;
    let mut image = bytes.to_vec();
    image.resize(size, 0);
    image
}

/// The 32 KiB ROM `rgblink -t` always writes: the linked program, then `$00`
/// to the end. There are no banks to pad, so `rgbfix -p` adds nothing after it.
fn rgbasm_tiny_image(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if bytes.len() > 0x8000 {
        return Err("a `--tiny` Game Boy ROM must fit in 32 KiB".into());
    }
    let mut image = bytes.to_vec();
    image.resize(0x8000, 0);
    Ok(image)
}

/// Which operation the invocation asks for. Named as a subcommand
/// (`asm198x disasm …`), git/cargo style, per
/// `decisions/packaging-and-cpu-roadmap.md`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Assemble,
    Disassemble,
    Format,
    Convert,
}

fn run(args: &[String]) -> Result<String, String> {
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        return Ok(usage());
    }

    // Before the subcommand dispatch, so a bare `version` is answered rather
    // than falling through to the default operation and being read as an input
    // filename. git and cargo both accept the word and the flags; so do we.
    if args[0] == "version" || args.iter().any(|a| a == "-V" || a == "--version") {
        return Ok(version());
    }

    if args[0] == "--explain" || args[0].starts_with("--explain=") {
        let name = if args[0] == "--explain" && args.len() == 2 {
            args[1].as_str()
        } else if args.len() == 1 {
            args[0].strip_prefix("--explain=").unwrap_or("")
        } else {
            return Err("usage: asm198x --explain <code> (without assembly options)".into());
        };
        let code = asm198x::Code::from_name(name).ok_or_else(|| {
            let known = asm198x::Code::ALL
                .iter()
                .map(|code| code.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            format!("unknown diagnostic code `{name}`; available codes: {known}")
        })?;
        print!("{}", code.explanation());
        return Ok(String::new());
    }

    // `dialects` prints the table `--dialect` resolves against, `--markdown`
    // in the shape the CLI reference wants. The reference lives in another
    // repo and had drifted — five dialects missing, and the ROM-less MCS-48
    // parts described as aliases of the 8048 when they refuse instructions it
    // accepts. Generating the page's table from here is what stops that
    // happening again; see `../docs/cli.md`.
    if args[0] == "dialects" {
        // Straight to stdout, not through the summary: this is the command's
        // *output*, and `dialects --markdown` exists to be redirected into the
        // reference. The summary channel is stderr, which is right for a
        // usage screen and wrong for something meant to be piped.
        if args.iter().any(|a| a == "--markdown") {
            print!("{}", asm198x::dialect_table::markdown());
        } else {
            println!("{}", dialect_help());
        }
        return Ok(String::new());
    }

    if args[0] == "disasm"
        && args[1..]
            .iter()
            .any(|arg| matches!(arg.as_str(), "--recover" | "--code" | "--data" | "--label"))
    {
        return recovery_cli::run(&args[1..]);
    }

    if args[0] == "share" {
        return run_share(&args[1..]);
    }

    // Assembling is the default when no subcommand is given, so `asm198x
    // prog.asm` keeps working. That is the overwhelmingly common invocation and
    // the only one external callers use (Code198x's capture harness drives it
    // that way), and the packaging decision rules out the `--disasm` *flag*, not
    // a default operation.
    let (mode, args) = match args[0].as_str() {
        "asm" => (Mode::Assemble, &args[1..]),
        "disasm" => (Mode::Disassemble, &args[1..]),
        "fmt" => (Mode::Format, &args[1..]),
        "convert" => (Mode::Convert, &args[1..]),
        _ => (Mode::Assemble, args),
    };
    if args.is_empty() {
        return Ok(usage());
    }
    if let Mode::Convert = mode {
        return run_convert(args);
    }
    let disassemble = mode == Mode::Disassemble;
    let format = mode == Mode::Format;

    let mut input: Option<&str> = None;
    let mut output: Option<PathBuf> = None;
    let mut dialect: Option<&str> = None;
    let mut target: Option<&str> = None;
    let mut exe = false;
    let mut tos = false;
    let mut sna = false;
    let mut prg = false;
    let mut gb_rom = false;
    // `--tiny` links the `--gb-rom` cartridge as `rgblink -t` does.
    let mut tiny = false;
    let mut timestamp = None;
    // `--machine` adds a machine's memory wait states to cycle figures.
    let mut machine: Option<&str> = None;
    // `--tap`/`--tzx` frame the program for tape; the `bas` spellings put
    // pasmo's auto-run BASIC loader in front of it.
    let mut tape: Option<(asm198x::TapeFormat, bool)> = None;
    // Presence matters for mode validation: an explicit zero is still --org.
    let mut origin: Option<&str> = None;
    let mut message_format = MessageFormat::Human;
    let mut message_format_explicit = false;
    // Debug198x artifacts (U3): `None` = flag absent; `Some(None)` = default
    // path (input with the artifact's extension); `Some(Some(p))` = explicit.
    let mut debug: ArtifactPath = None;
    let mut sym: ArtifactPath = None;
    let mut sym_format = asm198x::SymbolFormat::Native;
    let mut sym_format_explicit = false;
    let mut listing: ArtifactPath = None;
    let mut listing_json: ArtifactPath = None;
    let mut linker_config: Option<PathBuf> = None;
    let mut map_report: ArtifactPath = None;
    // Repeatable `-I <dir>` include-search directories, in command-line order —
    // the order is the search order (language-surface U1/KTD8). The
    // include-capable entry points (U2) feed them to the filesystem loader.
    let mut include_dirs: Vec<PathBuf> = Vec::new();
    // PasmoNext 0.1.3's own options that change what source means: each
    // `--equ` text (PasmoNext also spells it `-E`), `--nocase`, `--alocal`,
    // `--bracket`, `--w8080` and `--pass3`. The first one given names them
    // all in the dialect check below.
    let mut pasmo_options = asm198x::PasmoNextOptions::default();
    let mut pasmo_option: Option<&str> = None;
    // sjasmplus's own flag: "Prefix for save/output/.. filenames in
    // directives". It is the reference conceding the host gets a say over
    // source-named writes without changing the language.
    let mut outprefix: Option<PathBuf> = None;
    let mut no_save = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--debug" => debug = Some(None),
            f if f.starts_with("--debug=") => {
                debug = Some(Some(PathBuf::from(&f["--debug=".len()..])));
            }
            "--sym" => sym = Some(None),
            "--sym-format" => {
                sym_format_explicit = true;
                i += 1;
                sym_format =
                    parse_symbol_format(args.get(i).ok_or("`--sym-format` needs a format")?)?;
            }
            f if f.starts_with("--sym-format=") => {
                sym_format_explicit = true;
                sym_format = parse_symbol_format(&f["--sym-format=".len()..])?;
            }
            f if f.starts_with("--sym=") => {
                sym = Some(Some(PathBuf::from(&f["--sym=".len()..])));
            }
            "--no-save" => no_save = true,
            "--outprefix" => {
                i += 1;
                let path = args.get(i).ok_or("`--outprefix` needs a path")?;
                outprefix = Some(PathBuf::from(path));
            }
            f if f.starts_with("--outprefix=") => {
                outprefix = Some(PathBuf::from(&f["--outprefix=".len()..]));
            }
            "--listing" => listing = Some(None),
            f if f.starts_with("--listing=") => {
                listing = Some(Some(PathBuf::from(&f["--listing=".len()..])));
            }
            "-C" => {
                i += 1;
                let value = args.get(i).ok_or("`-C` needs a linker config path")?;
                linker_config = Some(PathBuf::from(value));
            }
            "--map" => map_report = Some(None),
            f if f.starts_with("--map=") => {
                map_report = Some(Some(PathBuf::from(&f["--map=".len()..])));
            }
            "--listing-json" => listing_json = Some(None),
            f if f.starts_with("--listing-json=") => {
                listing_json = Some(Some(PathBuf::from(&f["--listing-json=".len()..])));
            }
            "--message-format" => {
                message_format_explicit = true;
                i += 1;
                let value = args.get(i).ok_or("`--message-format` needs a value")?;
                message_format = parse_message_format(value)?;
            }
            f if f.starts_with("--message-format=") => {
                message_format_explicit = true;
                message_format = parse_message_format(&f["--message-format=".len()..])?;
            }
            "-o" | "--output" => {
                i += 1;
                let path = args.get(i).ok_or("`-o` needs a path")?;
                output = Some(PathBuf::from(path));
            }
            "-d" | "--dialect" => {
                i += 1;
                dialect = Some(args.get(i).ok_or("`--dialect` needs a value")?);
            }
            "--cpu" | "--target" => {
                i += 1;
                target = Some(args.get(i).ok_or("`--target` needs a value")?);
            }
            "-I" => {
                i += 1;
                let dir = args.get(i).ok_or("`-I` needs a directory")?;
                include_dirs.push(PathBuf::from(dir));
            }
            "--equ" | "-E" => {
                i += 1;
                let text = args.get(i).ok_or("`--equ` needs NAME=VALUE")?;
                pasmo_options.predefined.push(text.clone());
                pasmo_option.get_or_insert("--equ");
            }
            f if f.starts_with("--equ=") => {
                pasmo_options
                    .predefined
                    .push(f["--equ=".len()..].to_owned());
                pasmo_option.get_or_insert("--equ");
            }
            "--nocase" => {
                pasmo_options.names_in_any_case = true;
                pasmo_option.get_or_insert("--nocase");
            }
            "--alocal" => {
                pasmo_options.automatic_locals = true;
                pasmo_option.get_or_insert("--alocal");
            }
            "--bracket" => {
                pasmo_options.brackets_only = true;
                pasmo_option.get_or_insert("--bracket");
            }
            "--w8080" => {
                pasmo_options.warns_8080 = true;
                pasmo_option.get_or_insert("--w8080");
            }
            "--pass3" => {
                pasmo_options.three_passes = true;
                pasmo_option.get_or_insert("--pass3");
            }
            "--disasm" | "--disassemble" => {
                return Err("`--disasm` is now a subcommand: `asm198x disasm <input.bin>`".into());
            }
            "--fmt" | "--format" => {
                return Err("`--fmt` is now a subcommand: `asm198x fmt <input.asm>`".into());
            }
            "--exe" | "--hunkexe" => exe = true,
            "--tos" => tos = true,
            "--sna" => sna = true,
            "--prg" => prg = true,
            "--gb-rom" => gb_rom = true,
            "--tiny" => tiny = true,
            "--machine" => {
                i += 1;
                machine = Some(args.get(i).ok_or("`--machine` needs a machine")?);
            }
            "--tap" => tape = Some((asm198x::TapeFormat::Tap, false)),
            "--tapbas" => tape = Some((asm198x::TapeFormat::Tap, true)),
            "--tzx" => tape = Some((asm198x::TapeFormat::Tzx, false)),
            "--tzxbas" => tape = Some((asm198x::TapeFormat::Tzx, true)),
            "--timestamp" => {
                i += 1;
                timestamp = Some(
                    args.get(i)
                        .ok_or("`--timestamp` needs Unix seconds")?
                        .as_str(),
                );
            }
            f if f.starts_with("--timestamp=") => {
                timestamp = Some(&f["--timestamp=".len()..]);
            }
            "--org" => {
                i += 1;
                let value = args.get(i).ok_or("`--org` needs an address")?;
                // Width depends on the resolved disassembler, which may be
                // selected after --org. Other modes retain their u16 check.
                if disassemble {
                    parse_u32(value)?;
                } else {
                    parse_u16(value)?;
                }
                origin = Some(value);
            }
            flag if flag.starts_with('-') => return Err(format!("unknown flag `{flag}`")),
            path => {
                if input.is_some() {
                    return Err("only one input file is supported".into());
                }
                input = Some(path);
            }
        }
        i += 1;
    }

    let input = input.ok_or("no input file given (try --help)")?;
    // Ordinary listings write stdout only. Reject requests for effects that
    // this branch would otherwise silently skip, before resolving or reading
    // the input. Recovery has its own parser and supports new-file output.
    if disassemble {
        for (present, option) in [
            (output.is_some(), "-o/--output"),
            (
                exe || tos || sna || prg || tape.is_some() || gb_rom || tiny,
                "container output",
            ),
            (linker_config.is_some(), "-C"),
            (outprefix.is_some(), "--outprefix"),
            (no_save, "--no-save"),
            (timestamp.is_some(), "--timestamp"),
            (!include_dirs.is_empty(), "-I"),
            (pasmo_option.is_some(), pasmo_option.unwrap_or("--equ")),
            (message_format_explicit, "--message-format"),
            (sym_format_explicit, "--sym-format"),
        ] {
            if present {
                return Err(format!("`{option}` is not valid with ordinary `disasm`"));
            }
        }
    }
    if sym_format != asm198x::SymbolFormat::Native && sym.is_none() {
        return Err("`--sym-format` requires `--sym[=path]`".into());
    }
    if format && (exe || tos || sna || prg || tape.is_some() || gb_rom || tiny) {
        return Err("container output options apply to assembly, not `fmt`".into());
    }
    if format && linker_config.is_some() {
        return Err("`-C` is an assembly option, not valid with `fmt`".into());
    }
    if format && outprefix.is_some() {
        return Err("`--outprefix` is an assembly option, not valid with `fmt`".into());
    }
    if format && no_save {
        return Err("`--no-save` is an assembly option, not valid with `fmt`".into());
    }
    if format && origin.is_some() {
        return Err("`--org` is a disassembly option, not valid with `fmt`".into());
    }
    // The FileId→path table for human error rendering: single-file today, so
    // the root input is the whole table. U2's include-capable paths return the
    // real multi-file table (with `include_dirs` wired into the loader).
    let files = [input.to_string()];

    // The debug artifacts render an *assembly's* captured record; there is no
    // record to render under `--fmt` or `--disasm`, so the combination is an
    // error rather than a silent no-op.
    if (debug.is_some()
        || sym.is_some()
        || listing.is_some()
        || listing_json.is_some()
        || map_report.is_some())
        && (format || disassemble)
    {
        return Err(
            "`--debug`/`--sym`/`--listing` apply to an assembly run, not `--fmt`/`--disasm`".into(),
        );
    }

    let assembler = match Assembler::resolve(dialect, target) {
        Ok(assembler) => assembler,
        Err(message) => {
            return match message_format {
                MessageFormat::Json => emit_json_failure(message),
                MessageFormat::Human => Err(message),
            };
        }
    };
    if [dialect, target]
        .into_iter()
        .flatten()
        .any(|name| name.eq_ignore_ascii_case("pasmo"))
    {
        warn_legacy_pasmo("--dialect");
    }
    if disassemble {
        let origin_text = origin.unwrap_or("0");
        let narrow_origin = parse_u16(origin_text);
        // Validate the selected decoder's width before reading input. Keep the
        // checked u16 value for narrow decoders; 68000 receives the full u32.
        let origin = if matches!(assembler, Assembler::Vasm) {
            parse_u32(origin_text)?
        } else {
            u32::from(narrow_origin.clone()?)
        };
        let bytes = std::fs::read(input).map_err(|e| format!("cannot read {input}: {e}"))?;
        // Use the decoder for the resolved dialect and CPU.
        match assembler {
            Assembler::Acme
            | Assembler::Ca65 {
                cpu: lang198x_ca65::Cpu::Mos6502,
            } => {
                print!("{}", asm198x::listing_6502(&bytes, narrow_origin?));
            }
            // Every other CPU ca65 knows, written so ca65 reads it back.
            Assembler::Ca65 { cpu } => {
                let listing = asm198x::listing_ca65_on(&bytes, narrow_origin?, cpu.name())
                    .map_err(|e| e.to_string())?;
                print!("{listing}");
            }
            Assembler::Pasmo { z80n } | Assembler::Sjasmplus { z80n } => {
                print!("{}", asm198x::listing_z80(&bytes, narrow_origin?, z80n));
            }
            Assembler::Vasm => {
                print!("{}", asm198x::listing_68000(&bytes, origin));
            }
            Assembler::Lwasm => {
                print!("{}", asm198x::listing_6809(&bytes, narrow_origin?));
            }
            Assembler::Ca65_816 => {
                print!("{}", asm198x::listing_65816(&bytes, narrow_origin?));
            }
            Assembler::Ca65Huc6280 => {
                print!("{}", asm198x::listing_huc6280(&bytes, narrow_origin?));
            }
            Assembler::Rgbasm => {
                print!("{}", asm198x::listing_sm83(&bytes, narrow_origin?));
            }
            Assembler::I8080 => {
                print!("{}", asm198x::listing_i8080(&bytes, narrow_origin?));
            }
            Assembler::M6800 => {
                print!("{}", asm198x::listing_m6800(&bytes, narrow_origin?));
            }
            Assembler::Cdp1802 => {
                print!("{}", asm198x::listing_1802(&bytes, narrow_origin?));
            }
            Assembler::I8048 { .. } => {
                print!("{}", asm198x::listing_8048(&bytes, narrow_origin?));
            }
            Assembler::Scmp => {
                print!("{}", asm198x::listing_scmp(&bytes, narrow_origin?));
            }
            Assembler::F8 => {
                print!("{}", asm198x::listing_f8(&bytes, narrow_origin?));
            }
            Assembler::S2650 => {
                print!("{}", asm198x::listing_2650(&bytes, narrow_origin?));
            }
            Assembler::Tms7000 => {
                print!("{}", asm198x::listing_tms7000(&bytes, narrow_origin?));
            }
            Assembler::Pdp11 => {
                print!("{}", asm198x::listing_pdp11(&bytes, narrow_origin?));
            }
            Assembler::Tms9900 => {
                print!("{}", asm198x::listing_tms9900(&bytes, narrow_origin?));
            }
            Assembler::Cp1610 => {
                print!("{}", asm198x::listing_cp1610(&bytes, narrow_origin?));
            }
            Assembler::Z8000 => {
                print!("{}", asm198x::listing_z8000(&bytes, narrow_origin?));
            }
            Assembler::Z8001 => {
                print!("{}", asm198x::listing_z8001(&bytes, narrow_origin?));
            }
        }
        return Ok(format!(
            "disassembled {} byte(s) at ${origin:04X}",
            bytes.len()
        ));
    }

    // ca65 and SjASMPlus read source as bytes, so assembling it takes a file in any
    // 8-bit character set, shown as UTF-8 when it is; every other path
    // reads UTF-8 text.
    let reads_bytes = matches!(
        assembler,
        Assembler::Ca65 { .. } | Assembler::Sjasmplus { .. }
    ) && !format;
    let raw = std::fs::read(input)
        .map_err(|e| format!("cannot read {input}: {e}"))
        .and_then(|raw| match String::from_utf8(raw.clone()) {
            Ok(source) => Ok((raw, source)),
            Err(_) if reads_bytes => Ok((raw.clone(), asm198x::source::shown(&raw))),
            Err(_) => Err(format!(
                "cannot read {input}: stream did not contain valid UTF-8"
            )),
        })
        .or_else(|message| match message_format {
            MessageFormat::Json => emit_json_failure(message).and_then(|_| Err(String::new())),
            MessageFormat::Human => Err(message),
        })?;
    let (raw, source) = raw;
    if let Some(option) = pasmo_option
        && (!matches!(mode, Mode::Assemble) || !matches!(assembler, Assembler::Pasmo { .. }))
    {
        return Err(format!(
            "`{option}` is an assembly option for the pasmonext dialect"
        ));
    }
    let takes_timestamp = matches!(mode, Mode::Assemble)
        && matches!(assembler, Assembler::Lwasm | Assembler::Sjasmplus { .. });
    if timestamp.is_some() && !takes_timestamp {
        return Err(
            "`--timestamp` is an assembly option for the lwasm and sjasmplus dialects".into(),
        );
    }
    let timestamp = if takes_timestamp {
        let given = build_timestamp(timestamp).or_else(|message| match message_format {
            MessageFormat::Json => emit_json_failure(message).and_then(|_| Err(String::new())),
            MessageFormat::Human => Err(message),
        })?;
        match assembler {
            Assembler::Sjasmplus { .. } => given.or_else(local_clock),
            _ => given,
        }
    } else {
        None
    };
    let flat_options = FlatOptions {
        pasmo: &pasmo_options,
        rgblink: asm198x::RgblinkOptions { tiny },
        timestamp,
    };
    let machine = match machine {
        None => None,
        Some(name) => {
            let known = known_machine(name).ok_or_else(|| {
                format!(
                    "unknown machine `{name}`; asm198x knows: {}",
                    MACHINES.join(", ")
                )
            })?;
            if !matches!(mode, Mode::Assemble) || !(known.fits)(&assembler) {
                return Err(format!(
                    "`--machine {name}` adds that machine's wait states to the \
                     cycle figures of an assembly, and its CPU is a {}, so it \
                     needs `--dialect {}`",
                    known.cpu, known.dialect
                ));
            }
            if matches!(assembler, Assembler::Vasm) && !exe {
                return Err(format!(
                    "`--machine {name}` prices each section by the memory its hunk loads \
                     into, so it needs `--exe`: a flat binary does not say where it loads"
                ));
            }
            Some(known.timing)
        }
    };
    if tiny && !gb_rom {
        return Err(
            "`--tiny` links a Game Boy ROM as `rgblink -t` does, so it needs `--gb-rom`".into(),
        );
    }
    if gb_rom && !matches!(assembler, Assembler::Rgbasm) {
        return Err("`--gb-rom` is only for the Game Boy dialect (rgbasm)".into());
    }
    if gb_rom && matches!(message_format, MessageFormat::Json) {
        return Err("`--gb-rom` is not yet available with `--message-format=json`".into());
    }

    // Container flags pair with specific dialects — validate before anything is
    // written, so a doomed invocation leaves no files behind.
    if sna
        && !matches!(
            assembler,
            Assembler::Pasmo { .. } | Assembler::Sjasmplus { .. }
        )
    {
        return Err("`--sna` is only for the Spectrum Z80 dialects (pasmonext/sjasmplus)".into());
    }
    if tos && !matches!(assembler, Assembler::Vasm) {
        return Err("`--tos` is only for the 68000 dialect (vasm)".into());
    }
    if tos && exe {
        return Err(
            "`--exe` writes an Amiga program and `--tos` an Atari ST one: choose one".into(),
        );
    }
    if prg && !matches!(assembler, Assembler::Acme) {
        return Err("`--prg` is only for the C64 dialect (acme)".into());
    }
    if tape.is_some()
        && !matches!(
            assembler,
            Assembler::Pasmo { .. } | Assembler::Sjasmplus { .. }
        )
    {
        return Err(
            "`--tap`/`--tzx` are only for the Spectrum Z80 dialects (pasmonext/sjasmplus)".into(),
        );
    }

    // Debug198x artifacts: every path emits them (flat U3, ca65 U4, vasm U5).
    // ca65 supplies the section byte map for listings; vasm still exposes only
    // the record-backed artifacts (`--debug`, `--sym`).
    if linker_config.is_some() && !matches!(assembler, Assembler::Ca65 { .. }) {
        return Err(
            "`-C` selects a ca65 linker configuration; this dialect has no linker config".into(),
        );
    }
    if (listing.is_some() || listing_json.is_some()) && matches!(assembler, Assembler::Vasm) {
        return Err(
            "`--listing` is not yet supported for the vasm path (`--debug` and `--sym` are)".into(),
        );
    }

    // `--fmt`: parse into the semantic AST and emit canonical same-dialect
    // source (the formatter, U5). Prints to stdout, or writes with `-o`.
    if format {
        let formatted = match assembler {
            Assembler::Pasmo { z80n: false } => asm198x::format_pasmo(&source),
            Assembler::Pasmo { z80n: true } => asm198x::format_pasmonext(&source),
            Assembler::Sjasmplus { z80n: false } => asm198x::format_sjasmplus(&source),
            Assembler::Sjasmplus { z80n: true } => asm198x::format_sjasmplus_next(&source),
            Assembler::I8080 => asm198x::format_i8080(&source),
            Assembler::M6800 => asm198x::format_m6800(&source),
            Assembler::Cdp1802 => asm198x::format_1802(&source),
            Assembler::I8048 { romless: false } => asm198x::format_8048(&source),
            Assembler::I8048 { romless: true } => asm198x::format_8039(&source),
            Assembler::F8 => asm198x::format_f8(&source),
            Assembler::S2650 => asm198x::format_2650(&source),
            Assembler::Tms7000 => asm198x::format_tms7000(&source),
            Assembler::Ca65_816 => asm198x::format_ca65_816(&source),
            Assembler::Ca65Huc6280 => asm198x::format_ca65_huc6280(&source),
            Assembler::Pdp11 => asm198x::format_pdp11(&source),
            Assembler::Tms9900 => asm198x::format_tms9900(&source),
            Assembler::Cp1610 => asm198x::format_cp1610(&source),
            Assembler::Z8000 => asm198x::format_z8000(&source),
            Assembler::Z8001 => asm198x::format_z8001(&source),
            Assembler::Scmp => asm198x::format_scmp(&source),
            Assembler::Rgbasm => asm198x::format_rgbasm(&source),
            Assembler::Lwasm => asm198x::format_lwasm(&source),
            Assembler::Acme => asm198x::format_acme(&source),
            Assembler::Vasm => asm198x::format_vasm(&source),
            Assembler::Ca65 {
                cpu: lang198x_ca65::Cpu::Mos6502,
            } => asm198x::format_ca65(&source),
            Assembler::Ca65 { cpu } => asm198x::format_ca65_on(&source, cpu.name()),
            // Every dialect now routes through the semantic AST, so `--fmt`
            // covers them all — no unsupported-dialect fallback remains.
        }
        .map_err(|e| render_error(input, &files, &e))?;
        if let Some(path) = &output {
            std::fs::write(path, &formatted)
                .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            return Ok(format!("formatted {input} -> {}", path.display()));
        }
        print!("{formatted}");
        // Name the destination, as the `-o` arm does. "formatted <input>" alone
        // reads as though the input were rewritten in place, which it is not.
        return Ok(format!("formatted {input} -> stdout"));
    }

    let source_writes = SourceWrites {
        enabled: !no_save,
        prefix: outprefix.as_deref(),
    };

    // `--message-format=json`: emit the machine-consumable result (or its
    // diagnostics) as JSON on stdout, for any dialect, instead of the human
    // summary (U4). Byte output to `-o` still happens; only the reporting format
    // changes. Handled before the per-dialect human output paths below.
    if let MessageFormat::Json = message_format {
        return emit_json(
            &assembler,
            input,
            &source,
            &raw,
            &include_dirs,
            (exe, tos),
            (sna, prg, tape),
            output.as_deref(),
            source_writes,
            (&debug, &sym, &listing, &listing_json, &map_report),
            sym_format,
            linker_config.as_deref(),
            &flat_options,
            machine,
        )
        .or_else(emit_json_failure);
    }

    // vasm (68000): a flat big-endian code image, or an Amiga hunk executable
    // with `--exe` (the curriculum's `-Fhunkexe` target), or an Atari ST
    // program with `--tos` — via the
    // include-capable entries (language-surface U6), so `include`/`incbin`
    // resolve against the input's directory + the `-I` dirs and a failure
    // renders with the real file table and the include-graph notes. With a
    // debug artifact requested, the debug-capturing entries return the
    // section-relative record with per-file line spans — same bytes by
    // construction.
    if let Assembler::Vasm = assembler {
        let fs = fs_loader(assembler, input, &include_dirs);
        let loader = RecordingLoader::new(&fs);
        let debug_requested = debug.is_some() || sym.is_some();
        let (result, info) = if let Some(machine) = machine {
            let (image, info) =
                asm198x::assemble_vasm_exe_files_on(&source, input, &loader, machine)
                    .map_err(|e| render_multi_error(input, &e))?;
            // The figures rest on an assumption about the machine's DMA, so
            // every assembly says which.
            eprintln!(
                "asm198x: note: 68000 cycle figures include the wait states of an {}",
                machine.configuration
            );
            (image, debug_requested.then_some(info))
        } else if tos {
            let (image, info) = asm198x::assemble_vasm_tos_files_debug(&source, input, &loader)
                .map_err(|e| render_multi_error(input, &e))?;
            (image, debug_requested.then_some(info))
        } else if exe && debug_requested {
            let (image, info) = asm198x::assemble_vasm_exe_files_debug(&source, input, &loader)
                .map_err(|e| render_multi_error(input, &e))?;
            (image, Some(info))
        } else if exe {
            (
                asm198x::assemble_vasm_exe_files(&source, input, &loader)
                    .map_err(|e| render_multi_error(input, &e))?,
                None,
            )
        } else if debug_requested {
            let (result, info) = asm198x::assemble_vasm_warned_files_debug(&source, input, &loader)
                .map_err(|e| render_multi_error(input, &e))?;
            (result, Some(info))
        } else {
            (
                asm198x::assemble_vasm_warned_files(&source, input, &loader)
                    .map_err(|e| render_multi_error(input, &e))?,
                None,
            )
        };
        for w in &result.warnings {
            // A warning inside an included file names that file (the
            // multi-file table).
            let file = result
                .files
                .get(w.file.0 as usize)
                .map_or(input, String::as_str);
            eprintln!("asm198x: {file}: {w}");
        }
        // vasm's convention: the executable drops the source extension. An
        // Atari ST program keeps one, because the desktop runs a file by it. A
        // source may name the file itself with `output`, and the flag still
        // wins — `decisions/source-named-output-files.md`, the same three
        // rules ACME's `!to` follows.
        let out_path = match (&output, &result.requested_output) {
            (None, Some(req)) if source_writes.enabled => source_named_path(input, &req.path)?,
            _ => output.unwrap_or_else(|| {
                Path::new(input).with_extension(match (exe, tos) {
                    (true, _) => "",
                    (_, true) => "prg",
                    _ => "bin",
                })
            }),
        };
        preflight_outputs(
            input,
            Some(&out_path),
            &result,
            &loader.inputs.borrow(),
            source_writes,
            [&debug, &sym, &listing, &listing_json, &map_report],
            sym_format,
        )?;
        std::fs::write(&out_path, &result.bytes)
            .map_err(|e| format!("cannot write {}: {e}", out_path.display()))?;
        let artifact_notes = write_artifacts(
            source_writes.artifacts(&result),
            &out_path,
            source_writes.prefix,
        )?
        .join("");
        let debug_notes = match &info {
            Some(info) => write_debug_artifacts(
                input,
                Some(&out_path),
                1,
                &result,
                info,
                &[],
                &debug,
                &sym,
                sym_format,
                &listing,
                &listing_json,
            )?,
            None => String::new(),
        };
        let map_notes = write_map(input, Some(&out_path), &result, &map_report)?;
        return Ok(format!(
            "assembled {} byte(s) -> {}{artifact_notes}{debug_notes}{map_notes}",
            result.bytes.len(),
            out_path.display()
        ));
    }

    // ca65 assembles and links to a `.nes` ROM rather than a flat binary — via
    // the include-capable entries (language-surface U5), so `.include`/`.incbin`
    // resolve against the input's directory + the `-I` dirs and a failure
    // renders with the real file table and the include-graph notes. With a
    // debug artifact requested, the debug-capturing entry returns the record
    // read out of layout (U4), its line records naming each statement's file —
    // same bytes by construction.
    if let Assembler::Ca65 { cpu } = assembler {
        let fs = fs_loader(assembler, input, &include_dirs);
        let loader = RecordingLoader::new(&fs);
        // `-C` selects the project's own ld65 configuration (#483); absent,
        // the curriculum default applies exactly as before.
        let cfg = match &linker_config {
            Some(path) => Some(
                std::fs::read_to_string(path)
                    .map_err(|e| format!("cannot read {}: {e}", path.display()))?,
            ),
            None => None,
        };
        let wants_info =
            debug.is_some() || sym.is_some() || listing.is_some() || listing_json.is_some();
        let (rom, info) =
            asm198x::assemble_ca65_bytes_on(&raw, input, &loader, cpu.name(), cfg.as_deref())
                .map_err(|e| render_multi_error(input, &e))?;
        let info = wants_info.then_some(info);
        for warning in &rom.warnings {
            let file = rom
                .files
                .get(warning.file.0 as usize)
                .map_or(input, String::as_str);
            eprintln!("asm198x: {file}: {warning}");
        }
        if let Some(path) = &linker_config {
            loader.inputs.borrow_mut().push(path.clone());
        }
        let out_path = output.unwrap_or_else(|| Path::new(input).with_extension("nes"));
        preflight_outputs(
            input,
            Some(&out_path),
            &rom,
            &loader.inputs.borrow(),
            source_writes,
            [&debug, &sym, &listing, &listing_json, &map_report],
            sym_format,
        )?;
        std::fs::write(&out_path, &rom.bytes)
            .map_err(|e| format!("cannot write {}: {e}", out_path.display()))?;
        let sources = listing_sources(input, &source, &rom.files, &loader.take());
        let debug_notes = match &info {
            Some(info) => write_debug_artifacts(
                input,
                Some(&out_path),
                1,
                &rom,
                info,
                &sources,
                &debug,
                &sym,
                sym_format,
                &listing,
                &listing_json,
            )?,
            None => String::new(),
        };
        let map_notes = write_map(input, Some(&out_path), &rom, &map_report)?;
        return Ok(format!(
            "assembled + linked {} byte(s) -> {}{debug_notes}{map_notes}",
            rom.bytes.len(),
            out_path.display()
        ));
    }

    // Every flat dialect assembles through its multi-file entry (U2–U4 — the
    // z80 family, acme, the ca65-flat family, rgbasm, lwasm, and the twelve
    // asl chips), with the dialect's search anchor + the `-I` dirs wired into a
    // filesystem loader; a failure renders with the real file table and the
    // include-graph notes. Only the non-flat ca65/vasm paths (handled above)
    // sit outside the table.
    let loader = fs_loader(assembler, input, &include_dirs);
    // The recorder keeps each include's contents + include point so a
    // `--listing` on a multi-file program can splice the files (U9); the
    // resolution behaviour is the wrapped filesystem loader's, unchanged.
    let recorder = RecordingLoader::new(&loader);
    let assembly = assemble_flat(
        &assembler,
        (&source, &raw),
        input,
        &recorder,
        &flat_options,
        machine,
    )
    .map_err(|e| render_multi_error(input, &e))?;
    for w in &assembly.warnings {
        // A warning inside an included file names that file (the multi-file
        // table); single-file results have an empty table and keep naming the
        // input.
        let file = assembly
            .files
            .get(w.file.0 as usize)
            .map_or(input, String::as_str);
        eprintln!("asm198x: {file}: {w}");
    }

    let preflight = |image: &Path| {
        preflight_outputs(
            input,
            Some(image),
            &assembly,
            &recorder.inputs.borrow(),
            source_writes,
            [&debug, &sym, &listing, &listing_json, &map_report],
            sym_format,
        )
    };

    // `--sna`: wrap the assembled Spectrum program in a 48K snapshot; `--prg`:
    // prefix the C64 load address; else a flat binary.
    let (summary, image_path) = if let Some((format, autorun)) = tape {
        // The block name is the output path as pasmo would have been given it,
        // so the default extension has to be settled before the image is built
        // rather than after.
        let extension = match format {
            asm198x::TapeFormat::Tap => "tap",
            asm198x::TapeFormat::Tzx => "tzx",
        };
        let out_path = output.unwrap_or_else(|| Path::new(input).with_extension(extension));
        let image = asm198x::tape(&assembly, format, &out_path.to_string_lossy(), autorun)
            .map_err(|e| render_error(input, &files, &e))?;
        preflight(&out_path)?;
        std::fs::write(&out_path, &image)
            .map_err(|e| format!("cannot write {}: {e}", out_path.display()))?;
        let summary = format!(
            "assembled {} byte(s) -> {} ({} tape{})",
            image.len(),
            out_path.display(),
            extension,
            if autorun { ", auto-run" } else { "" },
        );
        (summary, out_path)
    } else if sna {
        // Only the Z80/Spectrum dialects carry an entry point; a missing
        // `end <addr>` fails here, before any file is written.
        let image = asm198x::sna_48k(&assembly).map_err(|e| render_error(input, &files, &e))?;
        let out_path = output.unwrap_or_else(|| Path::new(input).with_extension("sna"));
        preflight(&out_path)?;
        std::fs::write(&out_path, &image)
            .map_err(|e| format!("cannot write {}: {e}", out_path.display()))?;
        let summary = format!(
            "assembled {} byte(s) -> {} (48K snapshot)",
            image.len(),
            out_path.display(),
        );
        (summary, out_path)
    } else if prg {
        let image = asm198x::prg(&assembly);
        let out_path = output.unwrap_or_else(|| Path::new(input).with_extension("prg"));
        preflight(&out_path)?;
        std::fs::write(&out_path, &image)
            .map_err(|e| format!("cannot write {}: {e}", out_path.display()))?;
        let summary = format!(
            "assembled {} byte(s) -> {} (load ${:04X})",
            image.len(),
            out_path.display(),
            assembly.origin.unwrap_or(0),
        );
        (summary, out_path)
    } else if gb_rom {
        // rgbfix finishes what RGBLINK wrote: whole banks, so a program that
        // ends before the $0100-$014F header still has one to fill in. Under
        // `-t` that is always one 32 KiB ROM.
        let linked = if tiny {
            rgbasm_tiny_image(&assembly.bytes)?
        } else {
            rgbasm_raw_image(&assembly.bytes)
        };
        let (image, overwrote_logo) = game_boy_rom(&linked)?;
        if overwrote_logo {
            eprintln!("asm198x: warning: overwrote a non-zero byte in the Nintendo logo");
        }
        let out_path = output.unwrap_or_else(|| Path::new(input).with_extension("gb"));
        preflight(&out_path)?;
        std::fs::write(&out_path, &image)
            .map_err(|e| format!("cannot write {}: {e}", out_path.display()))?;
        let summary = format!(
            "assembled + finalised {} byte(s) -> {} (Game Boy ROM)",
            image.len(),
            out_path.display(),
        );
        (summary, out_path)
    } else {
        // The source may name its own output with ACME's `!to`. A `-o` still
        // wins — that is ACME's rule, which takes the *first* name chosen and
        // warns that it was "already chosen" for any later one; the flag is
        // chosen before the source is read. So this only applies when no flag
        // was given, and it replaces the derived default rather than adding a
        // second file.
        let framed;
        let linked =
            matches!(assembler, Assembler::Rgbasm).then(|| rgbasm_raw_image(&assembly.bytes));
        let (out_path, image) = match (&output, &assembly.requested_output) {
            (None, Some(req)) if source_writes.enabled => {
                let path = source_named_path(input, &req.path)?;
                framed = frame_output(&assembly, req.format);
                (path, framed.as_slice())
            }
            _ => {
                let image = linked.as_deref().unwrap_or(assembly.bytes.as_slice());
                (
                    output.unwrap_or_else(|| Path::new(input).with_extension("bin")),
                    image,
                )
            }
        };
        preflight(&out_path)?;
        std::fs::write(&out_path, image)
            .map_err(|e| format!("cannot write {}: {e}", out_path.display()))?;
        let summary = format!(
            "assembled {} byte(s) at ${:04X} -> {}",
            image.len(),
            assembly.origin.unwrap_or(0),
            out_path.display(),
        );
        (summary, out_path)
    };
    let artifact_notes = write_artifacts(
        source_writes.artifacts(&assembly),
        &image_path,
        source_writes.prefix,
    )?
    .join("");

    // ACME's `!symbollist` names a symbol dump, on the same terms as `!to`:
    // a request the flag overrides. `--sym` in any form counts as the name
    // already chosen, so this only applies when none was given.
    let sym = match (&sym, &assembly.requested_symbols) {
        (None, Some(named)) if source_writes.enabled => {
            Some(Some(source_named_path(input, named)?))
        }
        _ => sym,
    };

    // Debug artifacts (U3) are written only after the image write succeeded, so
    // a failed run never leaves a sidecar describing an image that was not
    // produced. `--debug` alongside `--sna`/`--prg` emits both artifacts.
    let debug_notes =
        if debug.is_some() || sym.is_some() || listing.is_some() || listing_json.is_some() {
            let (cpu, dialect) = assembler.identity();
            // `debug_info` reads the result's own file table (KTD2), so the
            // sidecar's `sources` and per-file line records are multi-file-true.
            let info = asm198x::debug_info(&assembly, cpu, dialect, input);
            let sources = listing_sources(input, &source, &assembly.files, &recorder.take());
            write_debug_artifacts(
                input,
                Some(&image_path),
                assembler.addr_unit(),
                &assembly,
                &info,
                &sources,
                &debug,
                &sym,
                sym_format,
                &listing,
                &listing_json,
            )?
        } else {
            String::new()
        };
    let map_notes = write_map(input, Some(&image_path), &assembly, &map_report)?;
    Ok(format!("{summary}{artifact_notes}{debug_notes}{map_notes}"))
}

/// Write the requested Debug198x artifacts — the `.debug198x` NDJSON sidecar
/// (`--debug`), the symbol table (`--sym`), and the listing (`--listing`) —
/// and return `wrote …` summary lines (empty when no flag was passed). All
/// three render the one captured record (plan KTD2), passed in as the prebuilt
/// `info` (the flat engine's via [`asm198x::debug_info`], ca65's read out of
/// layout); default paths are the input with the artifact's extension.
/// `sources` is the listing's spliced source set ([`listing_sources`]) — the
/// vasm path, where `--listing` is rejected upstream, passes an empty slice.
/// Resolve a path the **source** named, against the input's directory.
///
/// Source is data, not a command: a `!to "../../elsewhere"` names a file
/// outside the tree being assembled, and assembling a file someone else wrote
/// should not write outside it. So the name is taken relative to the input and
/// refused if it escapes — ACME takes it literally, and this is a deliberate
/// narrowing, recorded in `decisions/source-named-output-files.md`.
fn source_named_path(input: &str, named: &str) -> Result<PathBuf, String> {
    let base = Path::new(input)
        .parent()
        .unwrap_or(Path::new("."))
        .to_path_buf();
    let candidate = Path::new(named);
    if candidate.is_absolute() {
        return Err(format!(
            "the source names the absolute path `{named}`; a source-named output \
             stays beside the source it came from"
        ));
    }
    if candidate
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(format!(
            "the source names `{named}`, which climbs out of its own directory; a \
             source-named output stays beside the source it came from"
        ));
    }
    Ok(base.join(candidate))
}

/// Write the files a source asked for besides the machine code, and say so.
///
/// The rules are `decisions/multi-artifact-output.md`'s, and two of them are
/// deliberate rather than incidental. A name resolves against the **output
/// directory**, so a source's `SAVEBIN "x.bin"` lands beside the binary rather
/// than wherever the process happens to be standing. And an absolute path or
/// one climbing out with `..` is **written and reported**, not refused —
/// refusing would fail source the reference accepts, which is the
/// out-converging the house rule warns against. `--outprefix` is the control
/// for a caller that wants one, mirroring sjasmplus's flag of the same name.
///
/// Every write is reported, so a caller sees the full set of side effects
/// without scraping for them.
fn write_artifacts(
    artifacts: &[asm198x::Artifact],
    out_path: &Path,
    outprefix: Option<&Path>,
) -> Result<Vec<String>, String> {
    let mut notes = Vec::new();
    for artifact in artifacts {
        let path = artifact_destination(&artifact.name, out_path, outprefix);
        std::fs::write(&path, &artifact.bytes)
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        notes.push(format!(
            "\nwrote {} byte(s) -> {}",
            artifact.bytes.len(),
            path.display()
        ));
    }
    Ok(notes)
}

fn artifact_destination(name: &str, image: &Path, prefix: Option<&Path>) -> PathBuf {
    let named = Path::new(name);
    match (prefix, named.is_absolute()) {
        (Some(prefix), _) => prefix.join(named),
        (None, true) => named.to_path_buf(),
        (None, false) => image.parent().unwrap_or(Path::new(".")).join(named),
    }
}

/// Reject predictable destination failures without creating or truncating files.
/// Actual writes must still handle I/O errors: permissions can change, disks can
/// fill, and this check does not make a group of writes atomic.
fn preflight_destination(path: &Path) -> Result<(), String> {
    let check = || -> std::io::Result<()> {
        match std::fs::metadata(path) {
            Ok(metadata) => {
                if metadata.is_dir() {
                    return Err(std::io::ErrorKind::IsADirectory.into());
                }
                if metadata.permissions().readonly() {
                    return Err(std::io::ErrorKind::PermissionDenied.into());
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let parent = path
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or(Path::new("."));
                let metadata = std::fs::metadata(parent)?;
                if !metadata.is_dir() {
                    return Err(std::io::ErrorKind::NotADirectory.into());
                }
                if metadata.permissions().readonly() {
                    return Err(std::io::ErrorKind::PermissionDenied.into());
                }
            }
            Err(error) => return Err(error),
        }
        Ok(())
    };
    check().map_err(|error| format!("cannot write {}: {error}", path.display()))
}

/// Resolve an output name without creating it. Follow an existing symlink even
/// when its final target does not exist yet; canonicalizing just the parent of
/// that symlink would retain the alias instead of the intended destination.
fn resolved_destination(path: &Path) -> std::io::Result<PathBuf> {
    let mut path = path.to_path_buf();
    for _ in 0..40 {
        match std::fs::canonicalize(&path) {
            Ok(path) => return Ok(path),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                match std::fs::read_link(&path) {
                    Ok(target) => {
                        path = if target.is_absolute() {
                            target
                        } else {
                            path.parent().unwrap_or(Path::new(".")).join(target)
                        };
                    }
                    Err(error)
                        if matches!(
                            error.kind(),
                            std::io::ErrorKind::NotFound | std::io::ErrorKind::InvalidInput
                        ) =>
                    {
                        let parent = path
                            .parent()
                            .filter(|p| !p.as_os_str().is_empty())
                            .unwrap_or(Path::new("."));
                        let name = path.file_name().ok_or(std::io::ErrorKind::InvalidInput)?;
                        return Ok(std::fs::canonicalize(parent)?.join(name));
                    }
                    Err(error) => return Err(error),
                }
            }
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::other(
        "too many symbolic links in output destination",
    ))
}

fn paths_collide(left: &Path, right: &Path) -> std::io::Result<bool> {
    let left_resolved = resolved_destination(left)?;
    let right_resolved = resolved_destination(right)?;
    if left_resolved == right_resolved {
        return Ok(true);
    }
    // Canonical names alone cannot detect hard links. Do not use file contents
    // as identity: distinct files may deliberately contain the same bytes.
    let metadata = |path| match std::fs::metadata(path) {
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    };
    let left_metadata = metadata(left)?;
    let right_metadata = metadata(right)?;
    #[cfg(windows)]
    if left_metadata.is_none()
        && right_metadata.is_none()
        && left_resolved
            .as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(&right_resolved.as_os_str().to_string_lossy())
    {
        return Ok(true);
    }
    let (Some(left_metadata), Some(right_metadata)) = (left_metadata, right_metadata) else {
        return Ok(false);
    };
    #[cfg(unix)]
    {
        // Metadata identity also works for write-only files and never opens a
        // FIFO merely to compare it with another destination.
        use std::os::unix::fs::MetadataExt;
        Ok((left_metadata.dev(), left_metadata.ino())
            == (right_metadata.dev(), right_metadata.ino()))
    }
    #[cfg(not(unix))]
    let _ = (left_metadata, right_metadata);
    #[cfg(windows)]
    {
        same_file::is_same_file(left, right)
    }
    #[cfg(not(any(unix, windows)))]
    {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "file identity is unavailable on this platform",
        ))
    }
}

fn output_collides(path: &Path, other: &Path) -> Result<bool, String> {
    paths_collide(path, other).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

fn sidecar_destination(
    input: &str,
    image: Option<&Path>,
    requested: &Option<PathBuf>,
    extension: &str,
    what: &str,
) -> Result<PathBuf, String> {
    let path = requested
        .clone()
        .unwrap_or_else(|| Path::new(input).with_extension(extension));
    if output_collides(&path, Path::new(input))? {
        let hint = if what == "memory map" {
            "pass `--map=<path>`"
        } else {
            "pass an explicit `=<path>`"
        };
        return Err(format!(
            "refusing to overwrite the input with the {what} — {hint}"
        ));
    }
    if image
        .map(|image| output_collides(&path, image))
        .transpose()?
        .unwrap_or(false)
    {
        let hint = if what == "memory map" {
            "pass `--map=<path>`"
        } else {
            "pass a different `=<path>`"
        };
        return Err(format!(
            "refusing to overwrite the output image with the {what} — {hint}"
        ));
    }
    Ok(path)
}

fn preflight_outputs(
    input: &str,
    image: Option<&Path>,
    assembly: &asm198x::AssemblyResult,
    consumed_inputs: &[PathBuf],
    source_writes: SourceWrites<'_>,
    [debug, sym, listing, listing_json, map]: [&ArtifactPath; 5],
    sym_format: asm198x::SymbolFormat,
) -> Result<(), String> {
    if let Some(image) = image {
        // The root is read before the recording loader; its inputs contain
        // includes, binary data and linker configuration, not the root itself.
        for source in
            std::iter::once(Path::new(input)).chain(consumed_inputs.iter().map(PathBuf::as_path))
        {
            if output_collides(image, source)? {
                return Err(format!(
                    "refusing to overwrite input {} with the primary image at {}",
                    source.display(),
                    image.display()
                ));
            }
        }
        preflight_destination(image)?;
    }
    let default_image = Path::new(input).with_extension("bin");
    for artifact in source_writes.artifacts(assembly) {
        let destination = artifact_destination(
            &artifact.name,
            image.unwrap_or(&default_image),
            source_writes.prefix,
        );
        preflight_destination(&destination)?;
        for source in
            std::iter::once(Path::new(input)).chain(consumed_inputs.iter().map(PathBuf::as_path))
        {
            if output_collides(&destination, source)? {
                return Err(format!(
                    "refusing to overwrite input {} with the output artifact at {}",
                    source.display(),
                    destination.display()
                ));
            }
        }
        if let Some(image) = image
            && output_collides(&destination, image)?
        {
            return Err(format!(
                "refusing to overwrite the primary image {} with the output artifact at {}",
                image.display(),
                destination.display()
            ));
        }
    }
    let requested_sym = match (sym, &assembly.requested_symbols) {
        (None, Some(named)) if source_writes.enabled => {
            Some(Some(source_named_path(input, named)?))
        }
        _ => None,
    };
    let sym = if sym.is_some() { sym } else { &requested_sym };
    let sym_ext = if sym_format == asm198x::SymbolFormat::Vice {
        "vs"
    } else {
        "sym"
    };
    let mut destinations: Vec<(&str, PathBuf)> = Vec::new();
    for (flag, ext, what) in [
        (debug, "debug198x", "debug sidecar"),
        (sym, sym_ext, "symbol table"),
        (listing, "lst", "listing"),
        (listing_json, "lst.json", "JSON listing"),
        (map, "map", "memory map"),
    ] {
        if let Some(requested) = flag {
            let destination = sidecar_destination(input, image, requested, ext, what)?;
            preflight_destination(&destination)?;
            for (previous_kind, previous_path) in &destinations {
                if output_collides(&destination, previous_path)? {
                    return Err(format!(
                        "conflicting sidecar destinations: {previous_kind} at {} and {what} at {} refer to the same file",
                        previous_path.display(),
                        destination.display()
                    ));
                }
            }
            for source in consumed_inputs {
                if output_collides(&destination, source)? {
                    return Err(format!(
                        "refusing to overwrite input {} with the {what} at {}",
                        source.display(),
                        destination.display()
                    ));
                }
            }
            for artifact in source_writes.artifacts(assembly) {
                let artifact_path = artifact_destination(
                    &artifact.name,
                    image.unwrap_or(&default_image),
                    source_writes.prefix,
                );
                if output_collides(&destination, &artifact_path)? {
                    return Err(format!(
                        "refusing to overwrite output artifact {} with the {what} at {}",
                        artifact_path.display(),
                        destination.display()
                    ));
                }
            }
            destinations.push((what, destination));
        }
    }
    Ok(())
}

/// Frame the image the way `!to`'s format asks.
fn frame_output(assembly: &asm198x::AssemblyResult, format: asm198x::OutputFormat) -> Vec<u8> {
    let origin = assembly.origin.unwrap_or(0);
    let mut out = Vec::new();
    match format {
        asm198x::OutputFormat::Plain => {}
        // A C64 `.prg`: the load address, little-endian.
        asm198x::OutputFormat::Cbm => out.extend_from_slice(&origin.to_le_bytes()),
        // Apple: the load address, then the length.
        asm198x::OutputFormat::Apple => {
            out.extend_from_slice(&origin.to_le_bytes());
            let len = u16::try_from(assembly.bytes.len()).unwrap_or(u16::MAX);
            out.extend_from_slice(&len.to_le_bytes());
        }
    }
    out.extend_from_slice(&assembly.bytes);
    out
}

fn parse_symbol_format(value: &str) -> Result<asm198x::SymbolFormat, String> {
    match value {
        "native" => Ok(asm198x::SymbolFormat::Native),
        "vice" => Ok(asm198x::SymbolFormat::Vice),
        "nocash" => Ok(asm198x::SymbolFormat::NoCash),
        _ => Err(format!(
            "unknown symbol format `{value}` (expected native, vice, or nocash)"
        )),
    }
}

#[allow(clippy::too_many_arguments)]
fn write_debug_artifacts(
    input: &str,
    image: Option<&Path>,
    addr_unit: u64,
    assembly: &asm198x::AssemblyResult,
    info: &asm198x::debug198x::DebugInfo,
    sources: &[asm198x::ListingFile],
    debug: &ArtifactPath,
    sym: &ArtifactPath,
    sym_format: asm198x::SymbolFormat,
    listing: &ArtifactPath,
    listing_json: &ArtifactPath,
) -> Result<String, String> {
    let mut notes = String::new();
    let mut emit = |path: &Option<PathBuf>, ext: &str, what: &str, content: String| {
        let path = sidecar_destination(input, image, path, ext, what)?;
        std::fs::write(&path, content)
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        notes.push_str(&format!("\nwrote {} ({what})", path.display()));
        Ok::<(), String>(())
    };
    if let Some(path) = debug {
        emit(path, "debug198x", "debug sidecar", info.to_ndjson())?;
    }
    if let Some(path) = sym {
        let content =
            asm198x::render_symbol_export(assembly, info, sym_format).map_err(|e| e.to_string())?;
        let ext = if sym_format == asm198x::SymbolFormat::Vice {
            "vs"
        } else {
            "sym"
        };
        emit(path, ext, "symbol table", content)?;
    }
    if let Some(path) = listing {
        let text = asm198x::render_listing_files(sources, assembly, addr_unit);
        emit(path, "lst", "listing", text)?;
    }
    if let Some(path) = listing_json {
        let text = asm198x::render_listing_json(input, assembly, addr_unit);
        emit(path, "lst.json", "JSON listing", text)?;
    }
    Ok(notes)
}

/// Render an assembly failure for humans. An error carrying a span whose file
/// resolves in `files` (the FileId→path table, index ⇔ `FileId`) renders
/// rustc-style — `file:line:col: error: message`, or `file:line: error:
/// message` when the span is line-granular (col 0) — so a failure inside an
/// included file names *that* file, not the root input. An error with no span
/// (or an unresolvable file id) falls back to the pre-multi-file
/// `input: <error>` shape.
///
/// A dialect that carries on past an error, as its reference assembler does,
/// fails with every error it found; each is rendered, in order, one after
/// another.
fn render_error(input: &str, files: &[String], e: &asm198x::AsmError) -> String {
    e.all()
        .map(|e| render_one(input, files, e))
        .collect::<Vec<_>>()
        .join("\n")
}

/// One error of a failure, rendered as [`render_error`] describes.
fn render_one(input: &str, files: &[String], e: &asm198x::AsmError) -> String {
    let resolved = e
        .span
        .as_ref()
        .and_then(|span| files.get(span.file.0 as usize).map(|file| (span, file)));
    let mut text = match resolved {
        Some((span, file)) if span.col != 0 => {
            format!(
                "{file}:{}:{}: error: {}{}",
                span.line,
                span.col,
                e.message,
                render_expansion_notes(span, files)
            )
        }
        Some((span, file)) => format!(
            "{file}:{}: error: {}{}",
            span.line,
            e.message,
            render_expansion_notes(span, files)
        ),
        None => format!("{input}: {e}"),
    };
    // Preserve the catch-all's existing rendering. Classified failures carry
    // an actionable command without disrupting source/expansion locations.
    if e.code != asm198x::Code::AssemblyError {
        text.push_str(&format!(
            "\nFor more information: asm198x --explain {}",
            e.code.as_str()
        ));
    }
    text
}

/// One rustc-style note per macro expansion the failing text came through,
/// innermost first — the same order and shape as the `included from` chain.
///
/// Without these, an error in generated code points at an invocation and says
/// nothing about why: the failing text is nowhere in the file the reader has
/// open. The note is the difference between "line 6 is wrong" and "line 6
/// expands a macro whose body is wrong".
///
/// Each location names its file, resolved through the same table as the
/// error's own span, so a definition in an included file (#429, #557) reads
/// `defs.asm:1` rather than a bare `line 1` that could be any file's. `line N`
/// remains only for a file id the table cannot resolve.
fn render_expansion_notes(span: &asm198x::Span, files: &[String]) -> String {
    let span = asm198x::resolve_span_path(span.clone(), files);
    span.expansion_frames
        .iter()
        .map(|frame| {
            let invoked = frame.invoked_at.path.as_deref().map_or_else(
                || format!("line {}", frame.invoked_at.line),
                |path| format!("{path}:{}", frame.invoked_at.line),
            );
            let defined = frame.defined_at.as_deref().map(|span| {
                span.path.as_deref().map_or_else(
                    || format!("line {}", span.line),
                    |path| format!("{path}:{}", span.line),
                )
            });
            match defined {
                Some(defined) => format!(
                    "\nin expansion of macro `{}` defined at {defined}, invoked at {invoked}",
                    frame.macro_name
                ),
                None => format!(
                    "\nin expansion of macro `{}` invoked at {invoked}",
                    frame.macro_name
                ),
            }
        })
        .collect()
}

/// One rustc-style `included from <file>:<line>` note per include-graph hop,
/// innermost first, each on its own line — appended to a rendered error so a
/// failure deep in an include chain shows how it was reached. Empty for the
/// root input (included from nowhere).
fn render_include_notes(map: &asm198x::source::SourceMap, file: asm198x::FileId) -> String {
    map.include_chain(file)
        .iter()
        .map(|(path, line)| format!("\nincluded from {path}:{line}"))
        .collect()
}

/// Render a multi-file assembly failure for humans: the rustc-style
/// `file:line:col` render against the failure-path file table (KTD2), plus
/// the `included from` chain when the error sits inside an include.
fn render_multi_error(input: &str, e: &asm198x::MultiFileError) -> String {
    let table = e.source_map.file_table();
    e.error
        .all()
        .map(|error| {
            let mut message = render_one(input, &table, error);
            if let Some(span) = &error.span {
                message.push_str(&render_include_notes(&e.source_map, span.file));
            }
            message
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A filesystem loader with the CLI's dialect-specific anchor and `-I` order.
fn fs_loader(
    assembler: Assembler,
    input: &str,
    include_dirs: &[PathBuf],
) -> asm198x::source::FsLoader {
    if matches!(assembler, Assembler::Acme) {
        // Native ACME searches the working directory for both !source and
        // !binary, even when the requesting file is in a subdirectory (#967).
        return asm198x::source::FsLoader::with_fixed_base(".", include_dirs.to_vec());
    }
    let base = Path::new(input)
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    if matches!(assembler, Assembler::Vasm) {
        // Native vasm searches the working directory, then the top-level
        // source directory, then -I, even for requests inside an include.
        let search = std::iter::once(base)
            .chain(include_dirs.iter().cloned())
            .collect();
        return asm198x::source::FsLoader::with_fixed_base(".", search);
    }
    let mut search = include_dirs.to_vec();
    if matches!(assembler, Assembler::Sjasmplus { .. }) {
        // SjASMPlus looks in the working directory after every -I.
        search.push(PathBuf::from("."));
    }
    asm198x::source::FsLoader::new(base, search)
}

/// Parse an address: `$hhhh`, `0xhhhh`, or decimal.
fn parse_u32(value: &str) -> Result<u32, String> {
    let parsed = if let Some(hex) = value.strip_prefix('$').or_else(|| value.strip_prefix("0x")) {
        u32::from_str_radix(hex, 16)
    } else {
        value.parse::<u32>()
    };
    parsed.map_err(|_| format!("invalid address `{value}`"))
}

fn parse_u16(value: &str) -> Result<u16, String> {
    let parsed = if let Some(hex) = value.strip_prefix('$').or_else(|| value.strip_prefix("0x")) {
        u16::from_str_radix(hex, 16)
    } else {
        value.parse::<u16>()
    };
    parsed.map_err(|_| format!("invalid address `{value}`"))
}

fn warn_legacy_pasmo(selector: &str) {
    eprintln!(
        "asm198x: warning: `pasmo` means Julian Albo's Pasmo, which Asm198x does not assemble yet, and a later release refuses it. For PasmoNext source, use `{selector} pasmonext --cpu z80`, which assembles the same."
    );
}

/// `asm198x convert --from <dialect> --to <dialect> [--cpu <target>] <input> [-o <out>]`
/// (#502): parse-and-re-emit conversion between dialects of one CPU,
/// self-verified — output is written only when both sides assemble to
/// byte-identical images.
fn run_convert(args: &[String]) -> Result<String, String> {
    let mut from = None;
    let mut to = None;
    let mut target = None;
    let mut input = None;
    let mut output: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--from" => {
                i += 1;
                from = Some(args.get(i).ok_or("`--from` needs a dialect")?.clone());
            }
            "--to" => {
                i += 1;
                to = Some(args.get(i).ok_or("`--to` needs a dialect")?.clone());
            }
            "--cpu" | "--target" => {
                let flag = &args[i];
                i += 1;
                target = Some(args.get(i).ok_or_else(|| format!("`{flag}` needs a CPU"))?);
            }
            "-o" => {
                i += 1;
                output = Some(PathBuf::from(args.get(i).ok_or("`-o` needs a path")?));
            }
            flag if flag.starts_with('-') => {
                return Err(format!("unknown convert flag `{flag}`"));
            }
            path if input.is_none() => input = Some(path.to_string()),
            extra => return Err(format!("unexpected argument `{extra}`")),
        }
        i += 1;
    }
    let (Some(from), Some(to), Some(input)) = (from, to, input) else {
        return Err("convert needs `--from <dialect> --to <dialect> <input>`".into());
    };
    let target = target.map(String::as_str);
    let source_profile = if asm198x::dialect_table::canonical(&from) == Some("pasmonext") {
        if from.eq_ignore_ascii_case("pasmo")
            || target.is_some_and(|cpu| cpu.eq_ignore_ascii_case("pasmo"))
        {
            warn_legacy_pasmo("--from");
        }
        // The existing conversion library selects the PasmoNext profile by
        // these two spellings. Keep that API while exposing the CPU separately.
        match Assembler::resolve(Some(&from), target)? {
            Assembler::Pasmo { z80n: true } => "pasmonext",
            Assembler::Pasmo { z80n: false } => "pasmo",
            _ => unreachable!("resolved the PasmoNext dialect"),
        }
    } else if target.is_some() {
        return Err("`--cpu` is only supported for conversions from PasmoNext".into());
    } else {
        &from
    };
    let source =
        std::fs::read_to_string(&input).map_err(|e| format!("cannot read {input}: {e}"))?;
    let conversion = asm198x::convert(source_profile, &to, &source)
        .map_err(|e| render_error(&input, &[], &e))?;
    match output {
        Some(path) => {
            std::fs::write(&path, &conversion.output)
                .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            Ok(format!(
                "converted {input} ({from} -> {to}, verified byte-identical) -> {}",
                path.display()
            ))
        }
        None => {
            print!("{}", conversion.output);
            Ok(format!(
                "converted {input} ({from} -> {to}, verified byte-identical) -> stdout"
            ))
        }
    }
}

/// The machines `share` accepts, by their `machine198x` slug.
const SHARED_MEMORY: &[asm198x::machine198x::MemoryViews] =
    &[asm198x::machine198x::mega_drive::MEMORY_VIEWS];

/// `asm198x share --machine <machine> --to <cpu> [--prefix <text>] <sidecar> [-o <out>]`
/// (#949): the labels of one CPU's program as source for another CPU's.
fn run_share(args: &[String]) -> Result<String, String> {
    let mut machine = None;
    let mut to = None;
    let mut prefix = "";
    let mut input = None;
    let mut output = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let mut value = |what: &str| {
            args.next()
                .map(String::as_str)
                .ok_or_else(|| format!("`{arg}` needs {what}"))
        };
        match arg.as_str() {
            "--machine" => machine = Some(value("a machine")?),
            "--to" => to = Some(value("a CPU")?),
            "--prefix" => prefix = value("some text")?,
            "-o" => output = Some(Path::new(value("a path")?)),
            flag if flag.starts_with('-') => return Err(format!("unknown share flag `{flag}`")),
            path if input.is_none() => input = Some(path),
            extra => return Err(format!("unexpected argument `{extra}`")),
        }
    }
    let (Some(machine), Some(to), Some(input)) = (machine, to, input) else {
        return Err("share needs `--machine <machine> --to <cpu> <program.debug198x>`".into());
    };
    let views = SHARED_MEMORY
        .iter()
        .find(|v| v.machine == machine)
        .ok_or_else(|| {
            let known: Vec<_> = SHARED_MEMORY.iter().map(|v| v.machine).collect();
            format!(
                "`share` does not know how the CPUs of `{machine}` share memory; it knows {}",
                known.join(", ")
            )
        })?;
    let text = std::fs::read_to_string(input).map_err(|e| format!("cannot read {input}: {e}"))?;
    let info = asm198x::debug198x::DebugInfo::read(&text).map_err(|e| {
        format!("{input} is not a debug sidecar, which `--debug` writes when assembling: {e}")
    })?;
    let shared =
        asm198x::share_symbols(&info, views, to, prefix).map_err(|e| format!("{input}: {e}"))?;
    if !shared.out_of_reach.is_empty() {
        eprintln!(
            "warning: left out {} label(s) that the {to} has no fixed address for: {}",
            shared.out_of_reach.len(),
            shared.out_of_reach.join(", ")
        );
    }
    let destination = match output {
        Some(path) => {
            if output_collides(path, Path::new(input))? {
                return Err("refusing to overwrite the debug sidecar with the labels".into());
            }
            std::fs::write(path, &shared.source)
                .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            path.display().to_string()
        }
        None => {
            print!("{}", shared.source);
            "stdout".into()
        }
    };
    Ok(format!(
        "shared {} label(s) from {input} with the {to} -> {destination}",
        shared.shared
    ))
}

/// Write the memory map (#499) when `--map` asked for it, with the same
/// input/image overwrite guards the other artifacts have. Returns the summary
/// note, empty when the flag is absent.
fn write_map(
    input: &str,
    image: Option<&Path>,
    result: &asm198x::AssemblyResult,
    map_report: &ArtifactPath,
) -> Result<String, String> {
    let Some(path) = map_report else {
        return Ok(String::new());
    };
    let path = sidecar_destination(input, image, path, "map", "memory map")?;
    std::fs::write(&path, asm198x::render_map(result))
        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(format!("\nwrote {} (memory map)", path.display()))
}

/// The name a `.debug198x` header and the verdict corpus give a ca65 CPU:
/// ca65's own name, in lower case.
fn ca65_cpu_id(cpu: lang198x_ca65::Cpu) -> &'static str {
    use lang198x_ca65::Cpu;
    match cpu {
        Cpu::Mos6502 => "6502",
        Cpu::Nmos6502X => "6502x",
        Cpu::Dtv6502 => "6502dtv",
        Cpu::Mos65sc02 => "65sc02",
        Cpu::Mos65c02 => "65c02",
        Cpu::Wdc65c02 => "w65c02",
        Cpu::Csg65ce02 => "65ce02",
        Cpu::Csg4510 => "4510",
        Cpu::Mega45gs02 => "45gs02",
        Cpu::Wdc65816 => "65816",
        Cpu::HuC6280 => "huc6280",
        Cpu::M740 => "m740",
        Cpu::Sweet16 => "sweet16",
        other => other.name(),
    }
}

fn usage() -> String {
    "asm198x — 198x family assembler\n\n\
     usage: asm198x [asm|disasm|fmt] [options] <input>\n\
     \x20      (the operation is a subcommand; with none given, asm198x assembles)\n\n\
     assemble:    asm198x [asm] [--dialect <name>] [--cpu <target>] [-I <dir>]... <input> [-o <out.bin>]\n\
     \x20            (add --message-format=json for a machine-readable result +\n\
     \x20             diagnostics on stdout; --message-format=human is the default;\n\
     \x20             -I adds an include-search directory, repeatable, in order)\n\
     \x20            (--equ NAME=VALUE, or -E, defines a repeatable PasmoNext\n\
     \x20             constant before conditional assembly; its\n\
     \x20             --nocase, --alocal, --bracket, --w8080 and --pass3 work too)\n\
     snapshot:    asm198x --dialect pasmonext --sna <input> [-o <out.sna>]\n\
     \x20            (Spectrum Z80 only; needs `end <addr>` for the entry point)\n\
     tape:        asm198x --dialect pasmonext --tap|--tzx <input> [-o <out.tap>]\n\
     \x20            (Spectrum Z80 only; the `bas` spellings — --tapbas/--tzxbas —\n\
     \x20             put an auto-run BASIC loader in front, which needs `end <addr>`\n\
     \x20             for its RANDOMIZE USR line)\n\
     Amiga program: asm198x --dialect vasm --exe <input> [-o <out>]\n\
     Atari ST program: asm198x --dialect vasm --tos <input> [-o <out.prg>]\n\
     \x20            (sections of a type become one text, data or bss segment;\n\
     \x20             TOS loads the program anywhere and fixes up its addresses)\n\
     C64 program: asm198x --dialect acme --prg <input> [-o <out.prg>]\n\
     \x20            (prepends the 2-byte load address)\n\
     Game Boy ROM: asm198x --dialect rgbasm --gb-rom [--tiny] <input> [-o <out.gb>]\n\
     \x20            (links as rgblink does, then finishes as rgbfix -v -p 0xFF:\n\
     \x20             ROM0 is $0000-$3FFF and the ROM pads with $FF to a power\n\
     \x20             of two; --tiny links as rgblink -t instead: one 32 KiB\n\
     \x20             ROM0 at $0000-$7FFF that ROMX joins, its gaps left $00)\n\
     machine:     asm198x --dialect tms9900 --machine ti-99-4a --listing <input>\n\
     \x20            asm198x --dialect cp1610 --machine intellivision --listing <input>\n\
     \x20            asm198x --dialect vasm --exe --machine amiga500[-any-dma] <input>\n\
     \x20            (cycle figures and `cycles(label) <=` budgets include the\n\
     \x20             machine's memory wait states; an access whose address the\n\
     \x20             assembler cannot tell takes the machine's whole range)\n\
     convert:     asm198x convert --from pasmonext --to sjasmplus [--cpu <target>] <input> [-o <out>]\n\
     \x20            (parse-and-re-emit dialect conversion, same CPU; output is\n\
     \x20             written only when both sides assemble byte-identically)\n\
     share:       asm198x share --machine mega-drive --to 68000 [--prefix z80_] <program.debug198x> [-o <out>]\n\
     \x20            (one CPU's labels as an include file for another CPU's program,\n\
     \x20             at the addresses the other CPU sees)\n\
     NES project: asm198x --dialect ca65 -C <project.cfg> <input> [-o <out.nes>]\n\
     \x20            (-C reads a bounded ld65 config; absent, the curriculum\n\
     \x20             NROM layout applies as before)\n\
     ca65 CPU:    asm198x --dialect ca65 --cpu <cpu> [-C <project.cfg>] <input>\n\
     \x20            (starts on any CPU ca65 names, as `ca65 --cpu` does:\n\
     \x20             6502, 6502x, 6502dtv, 65sc02, 65c02, w65c02, 65ce02,\n\
     \x20             4510, 45gs02, huc6280, m740, 65816, sweet16; a CPU only\n\
     \x20             ca65 assembles selects ca65 without --dialect)\n\
     source outputs: --no-save skips output files requested by source directives\n\
     symbols:     asm198x --sym[=path] --sym-format=native|vice|nocash <input>\n\
     \x20            (native preserves --sym output; vice writes .vs monitor labels;\n\
     \x20             nocash writes .sym Game Boy bank:address labels)\n\
     debug info:  asm198x [--debug[=path]] [--sym[=path]] [--listing[=path]]\n\
     \x20            [--listing-json[=path]] [--map[=path]] <input>\n\
     \x20            (--debug writes the .debug198x NDJSON sidecar; --sym a sorted\n\
     \x20             `name = $hex` table; --listing address/bytes/cycles/source rows\n\
     \x20             with per-label cycle totals; --listing-json the same data as\n\
     \x20             JSON — defaults: input with .debug198x/.sym/.lst/.lst.json;\n\
     \x20             flat dialects and ca65; vasm supports --debug/--sym only)\n\
     build date:  asm198x -d lwasm|sjasmplus [--timestamp <seconds>] <input>\n\
     \x20            (UTC for lwasm's dtb/dts and SjASMPlus's __DATE__/__TIME__,\n\
     \x20             years 1900–2155; defaults to SOURCE_DATE_EPOCH, then for\n\
     \x20             SjASMPlus to the local clock)\n\
     disassemble: asm198x disasm [-d <dialect>] [--org <addr>] <input.bin>\n\
     \x20            (CPU selected by --dialect or --cpu)\n\
     recover:     asm198x disasm --recover [-d acme] [--org <addr>]\n\
     \x20            [--code START:END]... [--data START:END]...\n\
     \x20            [--label ADDRESS:NAME]... <input.bin> [-o <new-source.a>]\n\
     \x20            (raw 6502, end-exclusive CPU ranges; unmarked bytes are data;\n\
     \x20             data overrides code; output is verified by reassembly)\n\
     format:      asm198x fmt [-d <dialect>] [--cpu <target>] <input.asm> [-o <out.asm>]\n\
     \x20            (canonical layout, comments + operand spelling preserved; see dialects below)\n\
     explain:     asm198x --explain <code>\n\
     version:     asm198x --version (also -V, or `asm198x version`)\n\n\
     targets (--cpu):   z80 (plain Z80), z80n (Spectrum Next; default\n\
     \x20                 for pasmonext) — Z80N opcodes follow the target, not\n\
     \x20                 the dialect. --cpu also names a chip directly when\n\
     \x20                 --dialect is absent (`--cpu 6809` is lwasm syntax).\n\
     \x20                 `pasmo` means Julian Albo's Pasmo, not assembled yet;\n\
     \x20                 it works as `pasmonext --cpu z80` until refused.\n\
     \x20                 Unknown CPUs and incompatible pairs are errors.\n\n"
        .to_string()
        + &dialect_help()
        + "\nAssembles retro CPU source to a flat binary, or disassembles one back."
}

/// The `--help` dialect list, wrapped, from the one table resolution uses.
///
/// It used to be prose, and had drifted: five dialects were missing and the
/// ROM-less MCS-48 parts were folded into the 8048's entry. Rendering it means
/// `--help` cannot say something `--dialect` does not do.
fn dialect_help() -> String {
    const INDENT: &str = "                   ";
    let mut lines = vec![String::from("dialects (--dialect):")];
    for entry in asm198x::dialect_table::DIALECTS {
        let aliases = if entry.aliases.is_empty() {
            String::new()
        } else {
            format!("; also {}", entry.aliases.join("/"))
        };
        lines.push(format!(
            "{INDENT}{:<10} {}{}",
            entry.name, entry.blurb, aliases
        ));
    }
    lines.join("\n")
}

/// Name and version, as `asm198x 0.0.12`.
///
/// Read from the crate version at compile time rather than a string kept by
/// hand, so it reports what was actually built. A version a binary states about
/// itself is only worth having if it cannot drift from the binary.
///
/// The `v` prefix is house style across every surface that shows a version —
/// the site, the docs, the release tags (`asm198x-v0.0.14`) — and the binary
/// matches them so a reader never has to reconcile two spellings of the same
/// build.
fn version() -> String {
    format!("{} v{}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
}

/// The `--message-format` mode: human summary (default) or machine-consumable
/// JSON (U4).
#[derive(Clone, Copy)]
enum MessageFormat {
    Human,
    Json,
}

fn parse_message_format(value: &str) -> Result<MessageFormat, String> {
    match value {
        "human" => Ok(MessageFormat::Human),
        "json" => Ok(MessageFormat::Json),
        other => Err(format!(
            "invalid --message-format `{other}` (expected `human` or `json`)"
        )),
    }
}

/// Unwrap a multi-file failure: keep its file table for span-path resolution
/// (KTD2's failure-path leg) and pass the inner error on. Every include-capable
/// route funnels its `map_err` through here so the capture cannot drift
/// per-arm.
fn capture_failure(
    failure_files: &mut Vec<String>,
    e: asm198x::MultiFileError,
) -> asm198x::AsmError {
    *failure_files = e.source_map.file_table();
    e.error
}

/// Report failures outside the assembler through the same diagnostic channel.
fn emit_json_failure(message: String) -> Result<String, String> {
    // Assembly failures have already emitted their diagnostic, then return an
    // empty message to suppress the terminal summary.
    if message.is_empty() {
        return Err(message);
    }
    let diagnostic = asm198x::Diagnostic::new(
        asm198x::Severity::Error,
        asm198x::Code::AssemblyError,
        message,
    );
    let json =
        serde_json::to_string(&[diagnostic]).map_err(|e| format!("json encode failed: {e}"))?;
    println!("{json}");
    Err(String::new())
}

/// Emit the assembly result (or its diagnostics) as JSON on stdout — the
/// `--message-format=json` path (U4, R3). Byte output to `-o` still happens; only
/// the reporting format changes. The shape is CPU-agnostic (R8): every dialect's
/// `AssemblyResult` and every `AsmError`-derived `Diagnostic` serialize the same,
/// so a new CPU inherits JSON output with no extra work. Returns an empty summary
/// so the caller prints nothing further — the JSON is already on stdout.
#[allow(clippy::too_many_arguments)]
fn emit_json(
    assembler: &Assembler,
    input: &str,
    source: &str,
    raw: &[u8],
    include_dirs: &[PathBuf],
    (exe, tos): (bool, bool),
    (sna, prg, tape): (bool, bool, Option<(asm198x::TapeFormat, bool)>),
    output: Option<&Path>,
    source_writes: SourceWrites<'_>,
    (debug, sym, listing, listing_json, map): (
        &ArtifactPath,
        &ArtifactPath,
        &ArtifactPath,
        &ArtifactPath,
        &ArtifactPath,
    ),
    sym_format: asm198x::SymbolFormat,
    linker_config: Option<&Path>,
    flat_options: &FlatOptions<'_>,
    machine: Option<&'static asm198x::machine198x::MemoryTiming>,
) -> Result<String, String> {
    let debug_requested =
        debug.is_some() || sym.is_some() || listing.is_some() || listing_json.is_some();
    let cfg = linker_config
        .map(std::fs::read_to_string)
        .transpose()
        .map_err(|e| format!("cannot read linker config: {e}"))?;
    // The ca65/vasm debug-capturing entries return the record alongside the
    // image; the flat paths build theirs from the result below.
    let mut linked_info: Option<asm198x::debug198x::DebugInfo> = None;
    let mut capture = |(image, info): (asm198x::AssemblyResult, asm198x::debug198x::DebugInfo)| {
        linked_info = Some(info);
        image
    };
    // The include-capable failure carries the file table (KTD2); it resolves
    // each failure diagnostic's `span.path`, so the bare Diagnostic-array
    // shape needs no change.
    let mut failure_files: Vec<String> = Vec::new();
    // One filesystem loader for every route, wrapped in the include recorder
    // so flat listings splice includes and native ca65 rows show included
    // source. vasm rejects listings upstream and ignores the recording.
    let fs = fs_loader(*assembler, input, include_dirs);
    let loader = RecordingLoader::new(&fs);
    if let Some(path) = linker_config {
        loader.inputs.borrow_mut().push(path.to_path_buf());
    }
    let result = match assembler {
        // vasm goes through its include-capable entries (U6); a failure
        // carries the file table so the diagnostic's span can name an
        // included file.
        Assembler::Vasm => match (exe, debug_requested) {
            (_, debug_requested) if machine.is_some() => {
                let machine = machine.expect("guarded by the arm");
                asm198x::assemble_vasm_exe_files_on(source, input, &loader, machine)
                    .map_err(|e| capture_failure(&mut failure_files, e))
                    .map(|linked| {
                        if debug_requested {
                            capture(linked)
                        } else {
                            linked.0
                        }
                    })
            }
            _ if tos => asm198x::assemble_vasm_tos_files_debug(source, input, &loader)
                .map_err(|e| capture_failure(&mut failure_files, e))
                .map(|linked| {
                    if debug_requested {
                        capture(linked)
                    } else {
                        linked.0
                    }
                }),
            (true, true) => asm198x::assemble_vasm_exe_files_debug(source, input, &loader)
                .map_err(|e| capture_failure(&mut failure_files, e))
                .map(&mut capture),
            (true, false) => asm198x::assemble_vasm_exe_files(source, input, &loader)
                .map_err(|e| capture_failure(&mut failure_files, e)),
            (false, true) => asm198x::assemble_vasm_warned_files_debug(source, input, &loader)
                .map_err(|e| capture_failure(&mut failure_files, e))
                .map(&mut capture),
            (false, false) => asm198x::assemble_vasm_warned_files(source, input, &loader)
                .map_err(|e| capture_failure(&mut failure_files, e)),
        },
        // ca65 goes through its include-capable entries too (U5); a failure
        // carries the file table so the diagnostic's span can name an
        // included file.
        Assembler::Ca65 { cpu } => {
            asm198x::assemble_ca65_bytes_on(raw, input, &loader, cpu.name(), cfg.as_deref())
                .map_err(|e| capture_failure(&mut failure_files, e))
                .map(|linked| {
                    if debug_requested {
                        capture(linked)
                    } else {
                        linked.0
                    }
                })
        }
        // Every flat dialect goes through its multi-file entry (the same
        // table as the human path); ca65/vasm are the arms above.
        other => assemble_flat(other, (source, raw), input, &loader, flat_options, machine)
            .map_err(|e| capture_failure(&mut failure_files, e)),
    };
    // An explicit container is an artifact request even without `-o`. Plain
    // JSON queries retain their existing no-file default. Reporting must not
    // replace the image with raw bytes, or change `AssemblyResult.bytes`.
    let extension = if let Some((format, _)) = tape {
        Some(match format {
            asm198x::TapeFormat::Tap => "tap",
            asm198x::TapeFormat::Tzx => "tzx",
        })
    } else if sna {
        Some("sna")
    } else if prg {
        Some("prg")
    } else {
        None
    };
    let default_output = extension.map(|ext| Path::new(input).with_extension(ext));
    let output = output.or(default_output.as_deref());
    // Framing failures use the same structured diagnostic path as assembly
    // failures, before any artifact or sidecar is written.
    let result = result.and_then(|assembly| {
        let image = if let Some((format, autorun)) = tape {
            let path = output.expect("a tape format supplies a default output path");
            Some(asm198x::tape(
                &assembly,
                format,
                &path.to_string_lossy(),
                autorun,
            )?)
        } else if sna {
            Some(asm198x::sna_48k(&assembly)?)
        } else if prg {
            Some(asm198x::prg(&assembly))
        } else {
            None
        };
        Ok((assembly, image))
    });
    match result {
        Ok((mut assembly, image)) => {
            // Source-named output is an explicit request, just like `-o` or
            // a container flag. Resolve it only when the CLI chose no image,
            // using the same path constraints and framing as human mode.
            let (requested_output, source_image) = match (output, &assembly.requested_output) {
                (None, Some(request)) if source_writes.enabled => (
                    Some(source_named_path(input, &request.path)?),
                    Some(frame_output(&assembly, request.format)),
                ),
                _ => (None, None),
            };
            let output = output.or(requested_output.as_deref());
            // `--sym` in any form wins over a source's `!symbollist`.
            let requested_sym = match (sym, &assembly.requested_symbols) {
                (None, Some(named)) if source_writes.enabled => {
                    Some(Some(source_named_path(input, named)?))
                }
                _ => None,
            };
            let sym = if sym.is_some() { sym } else { &requested_sym };
            preflight_outputs(
                input,
                output,
                &assembly,
                &loader.inputs.borrow(),
                source_writes,
                [debug, sym, listing, listing_json, map],
                sym_format,
            )?;
            if let Some(path) = output {
                std::fs::write(
                    path,
                    image
                        .as_deref()
                        .or(source_image.as_deref())
                        .unwrap_or(&assembly.bytes),
                )
                .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            }
            // A SAVE directive requests an artifact even without a primary
            // image. The default output directory is still beside the input.
            let default_image = Path::new(input).with_extension("bin");
            let artifact_notes = write_artifacts(
                source_writes.artifacts(&assembly),
                output.unwrap_or(&default_image),
                source_writes.prefix,
            )?;
            assembly.warnings.extend(
                artifact_notes
                    .into_iter()
                    .map(|note| asm198x::Warning::note(0, note.trim_start())),
            );
            // Debug artifacts are written in JSON mode too; the notes are
            // dropped — stdout carries only the JSON result.
            if debug_requested || sym.is_some() {
                let info = linked_info.unwrap_or_else(|| {
                    let (cpu, dialect) = assembler.identity();
                    asm198x::debug_info(&assembly, cpu, dialect, input)
                });
                let sources = listing_sources(input, source, &assembly.files, &loader.take());
                write_debug_artifacts(
                    input,
                    output,
                    assembler.addr_unit(),
                    &assembly,
                    &info,
                    &sources,
                    debug,
                    sym,
                    sym_format,
                    listing,
                    listing_json,
                )?;
            }
            let map_note = write_map(input, output, &assembly, map)?;
            if !map_note.is_empty() {
                assembly
                    .warnings
                    .push(asm198x::Warning::note(0, map_note.trim_start()));
            }
            let json =
                serde_json::to_string(&assembly).map_err(|e| format!("json encode failed: {e}"))?;
            println!("{json}");
            Ok(String::new())
        }
        Err(error) => {
            // One diagnostic per error, in order: a dialect that carries on
            // past an error fails with every one it found. On the
            // include-capable path, the span's additive `path` field resolves
            // its file from the failure-path table (KTD2) — the array shape
            // itself is unchanged.
            let diagnostics: Vec<asm198x::Diagnostic> = error
                .into_all()
                .into_iter()
                .map(|error| {
                    let mut diagnostic = asm198x::Diagnostic::from(error);
                    if !failure_files.is_empty() {
                        diagnostic.span = diagnostic
                            .span
                            .map(|span| asm198x::resolve_span_path(span, &failure_files));
                    }
                    diagnostic
                })
                .collect();
            let json = serde_json::to_string(&diagnostics)
                .map_err(|e| format!("json encode failed: {e}"))?;
            println!("{json}");
            Err(String::new())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use asm198x::source::{MemoryLoader, SourceMap};
    use asm198x::{AsmError, FileId, Span};

    /// Every spelling reports the same string, and that string is the crate
    /// version — so a release cannot ship a binary that misstates which build
    /// it is. `version` is checked as a subcommand because it used to fall
    /// through to the input-file argument and fail with "cannot read version".
    #[test]
    fn every_version_spelling_reports_the_crate_version() {
        let expected = format!("asm198x v{}", env!("CARGO_PKG_VERSION"));
        for spelling in ["--version", "-V", "version"] {
            let args = vec![spelling.to_string()];
            assert_eq!(run(&args).as_deref(), Ok(expected.as_str()), "{spelling}");
        }
    }

    #[test]
    fn pasmo_equ_definitions_are_visible_to_conditionals() {
        let source =
            "        if NEXT\n        defb 1\n        else\n        defb 2\n        endif\n";
        let build = |definitions: &[&str]| {
            let options = asm198x::PasmoNextOptions {
                predefined: definitions.iter().map(|d| (*d).to_owned()).collect(),
                ..Default::default()
            };
            asm198x::assemble_pasmo_files_with(
                source,
                "input.s",
                &MemoryLoader::new(),
                false,
                &options,
            )
            .expect("builds")
            .bytes
        };
        assert_eq!(build(&["NEXT=1", "SPECTRANET=0"]), [1]);
        assert_eq!(build(&["NEXT=0", "SPECTRANET=1"]), [2]);
    }

    #[test]
    fn game_boy_rom_matches_rgbfix_header_padding_and_checksums() {
        let mut image = vec![0u8; 0x150];
        image[0x134..0x13A].copy_from_slice(b"RACHEL");
        let (rom, overwrote_logo) = game_boy_rom(&image).expect("complete header");
        assert!(!overwrote_logo);
        assert_eq!(rom.len(), 0x8000);
        assert_eq!(rom[0x104..0x134], NINTENDO_LOGO);
        assert_eq!(&rom[0x134..0x13A], b"RACHEL");
        assert_eq!(rom[0x148], 0);
        assert!(rom[0x150..0x4000].iter().all(|&byte| byte == 0x00));
        assert!(rom[0x4000..].iter().all(|&byte| byte == 0xFF));
        let header = rom[0x134..=0x14C]
            .iter()
            .fold(0u8, |sum, &byte| sum.wrapping_sub(byte).wrapping_sub(1));
        assert_eq!(rom[0x14D], header);
        let expected_global = rom
            .iter()
            .enumerate()
            .filter(|(i, _)| !matches!(i, 0x14E | 0x14F))
            .fold(0u16, |sum, (_, &byte)| sum.wrapping_add(u16::from(byte)));
        assert_eq!(
            u16::from_be_bytes([rom[0x14E], rom[0x14F]]),
            expected_global
        );
    }

    #[test]
    fn game_boy_rom_reports_only_overwritten_nonzero_logo_bytes() {
        let mut image = vec![0u8; 0x150];
        image[0x104] = NINTENDO_LOGO[0];
        assert!(!game_boy_rom(&image).expect("matching logo byte").1);

        image[0x104] ^= 0xFF;
        let (rom, overwrote_logo) = game_boy_rom(&image).expect("custom logo byte");
        assert!(overwrote_logo);
        assert_eq!(rom[0x104..0x134], NINTENDO_LOGO);
    }

    #[test]
    #[ignore = "needs an installed rgbfix reference; run with --ignored"]
    fn game_boy_rom_is_byte_identical_to_rgbfix() {
        let mut image = vec![0u8; 0x4000];
        image[0x100..0x104].copy_from_slice(&[0xC3, 0x50, 0x01, 0x00]);
        image[0x104] = 0xAA;
        image[0x134..0x143].copy_from_slice(b"CUSTOM-TITLE-12");
        image[0x148..0x14C].copy_from_slice(&[7, 0x11, 0x22, 0x33]);

        let path = std::env::temp_dir().join(format!(
            "asm198x-rgbfix-{}-{}.gb",
            std::process::id(),
            line!()
        ));
        std::fs::write(&path, &image).expect("write RGBFIX input");
        let status = std::process::Command::new("rgbfix")
            .args(["-v", "-p", "0xFF"])
            .arg(&path)
            .status()
            .expect("run rgbfix");
        assert!(status.success(), "rgbfix must accept the probe ROM");
        let reference = std::fs::read(&path).expect("read RGBFIX output");
        std::fs::remove_file(&path).expect("remove RGBFIX probe");

        let (ours, overwrote_logo) = game_boy_rom(&image).expect("finalise probe ROM");
        assert!(overwrote_logo);
        assert_eq!(ours, reference);
    }

    #[test]
    fn rgbasm_tiny_images_are_always_32k_of_zero_fill() {
        let image = rgbasm_tiny_image(&[0xAA; 0x101]).expect("fits");
        assert_eq!(image.len(), 0x8000);
        assert_eq!(image[0x100], 0xAA);
        assert!(image[0x101..].iter().all(|&byte| byte == 0));
        assert_eq!(rgbasm_tiny_image(&[]).expect("empty").len(), 0x8000);
        assert!(rgbasm_tiny_image(&vec![0; 0x8001]).is_err());
    }

    #[test]
    fn rgbasm_raw_images_end_at_a_full_bank() {
        assert_eq!(rgbasm_raw_image(&[]).len(), 0x4000);
        let image = rgbasm_raw_image(&[0xAA; 0x101]);
        assert_eq!(image.len(), 0x4000);
        assert_eq!(image[0x100], 0xAA);
        assert!(image[0x101..].iter().all(|&byte| byte == 0));
        assert_eq!(rgbasm_raw_image(&vec![0; 0x8001]).len(), 0xC000);
    }

    /// A span in a non-root file renders that file's name from the table —
    /// `that-file.inc:12:8: error: …` — never the root input's.
    #[test]
    fn render_error_names_the_included_file_not_the_input() {
        let files = vec!["main.s".to_string(), "that-file.inc".to_string()];
        let e = AsmError {
            line: 12,
            code: asm198x::Code::AssemblyError,
            message: "value 300 does not fit in a byte".to_string(),
            span: Some(Span::in_file(FileId(1), 12, 8)),
            further: None,
        };
        assert_eq!(
            render_error("main.s", &files, &e),
            "that-file.inc:12:8: error: value 300 does not fit in a byte"
        );
    }

    /// An expansion note names each location's file through the table, so a
    /// macro defined in an include and invoked from the root reads as two
    /// places, not two bare line numbers.
    #[test]
    fn render_error_names_files_in_expansion_notes() {
        let files = vec!["main.asm".to_string(), "defs.asm".to_string()];
        // The frame type is `#[non_exhaustive]`; the wire shape builds it.
        let span: Span = serde_json::from_str(
            r#"{"file":0,"line":3,"col":0,"expansion_frames":[{"macro_name":"bad",
                "defined_at":{"file":1,"line":1,"col":1,"expansion_frames":[]},
                "invoked_at":{"file":0,"line":3,"col":0,"expansion_frames":[]}}]}"#,
        )
        .expect("a span");
        let e = AsmError {
            line: 3,
            code: asm198x::Code::AssemblyError,
            message: "unknown instruction `frob`".to_string(),
            span: Some(span),
            further: None,
        };
        assert_eq!(
            render_error("main.asm", &files, &e),
            "main.asm:3: error: unknown instruction `frob`\n\
             in expansion of macro `bad` defined at defs.asm:1, invoked at main.asm:3"
        );
    }

    /// A failure carrying further errors renders each, in order, on lines of
    /// their own.
    #[test]
    fn render_error_renders_every_error() {
        let files = vec!["main.s".to_string()];
        let e = AsmError::gather(vec![
            AsmError::at(Span::in_file(FileId(0), 2, 3), "first"),
            AsmError::at(Span::in_file(FileId(0), 5, 0), "second"),
        ])
        .expect("two errors");
        assert_eq!(
            render_error("main.s", &files, &e),
            "main.s:2:3: error: first\nmain.s:5: error: second"
        );
    }

    /// A line-granular span (col 0) drops the column component rather than
    /// printing a meaningless `:0`.
    #[test]
    fn render_error_omits_a_zero_column() {
        let files = vec!["main.s".to_string()];
        let e = AsmError {
            line: 4,
            code: asm198x::Code::AssemblyError,
            message: "boom".to_string(),
            span: Some(Span::in_file(FileId(0), 4, 0)),
            further: None,
        };
        assert_eq!(render_error("main.s", &files, &e), "main.s:4: error: boom");
    }

    /// No span (or a file id outside the table) falls back to the
    /// pre-multi-file `input: <error>` shape.
    #[test]
    fn render_error_falls_back_without_a_resolvable_span() {
        let files = vec!["main.s".to_string()];
        let spanless = AsmError {
            code: asm198x::Code::AssemblyError,
            line: 2,
            message: "no entry point".to_string(),
            span: None,
            further: None,
        };
        assert_eq!(
            render_error("main.s", &files, &spanless),
            "main.s: line 2: no entry point"
        );

        let out_of_table = AsmError {
            code: asm198x::Code::AssemblyError,
            line: 3,
            message: "boom".to_string(),
            span: Some(Span::in_file(FileId(7), 3, 1)),
            further: None,
        };
        assert_eq!(
            render_error("main.s", &files, &out_of_table),
            "main.s: line 3: boom"
        );
    }

    /// A synthetic include graph renders one `included from <file>:<line>`
    /// note per hop, innermost first; the root renders none.
    #[test]
    fn include_notes_render_one_note_per_hop() {
        let loader = MemoryLoader::new()
            .text("a.inc", "        include \"b.inc\"\n")
            .text("b.inc", "        nop\n");
        let mut map = SourceMap::new("main.s", "        include \"a.inc\"\n");
        let a = map.load(&loader, "a.inc", FileId(0), 3).expect("a loads");
        let b = map.load(&loader, "b.inc", a, 5).expect("b loads");

        assert_eq!(
            render_include_notes(&map, b),
            "\nincluded from a.inc:5\nincluded from main.s:3"
        );
        assert_eq!(render_include_notes(&map, FileId(0)), "");
    }
}
