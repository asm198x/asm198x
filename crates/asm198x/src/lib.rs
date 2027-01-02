//! Asm198x — a family of modern assemblers for retro CPUs.
//!
//! The crate is built around one **dialect-agnostic engine** and a set of
//! **dialect front-ends**. The engine (`engine`) owns the two-pass driver,
//! symbol table, expression evaluation, directive semantics, and byte
//! emission — none of it CPU- or syntax-specific. A `Dialect`
//! (`dialects`) tokenises one source syntax and resolves each instruction's
//! addressing mode against an [`isa`] spec, producing the engine's statement
//! stream. Instruction *encoding* comes entirely from the shared [`isa`] spec.
//!
//! This three-way seam — **engine ↔ dialect ↔ spec** — is what lets one binary
//! span many CPUs and many source dialects: a new dialect is a new module in
//! `dialects`, a new CPU is a new spec in [`isa`], and the engine is reused
//! unchanged. See `decisions/syntax-stance.md` and the umbrella decision
//! *Asm198x is a third sibling, built on a shared declarative ISA-spec layer*
//! (private).
//!
//! ## Two output shapes: flat vs linked
//!
//! Most dialects ([`assemble_acme`], [`assemble_pasmo`], …) implement the
//! `Dialect` trait and run through that engine, producing a flat [`Assembly`]
//! at one origin. **ca65** ([`assemble_ca65`]) is the exception: it is an
//! assembler whose output is normally linked by ld65, so it does *not* implement
//! `Dialect` or use the flat engine. Instead it reuses only the genuinely shared
//! parts — the 6502 operand/expression core (`dialects::mos6502`) and the
//! [`isa`] spec — and runs its own assemble + (bounded) link pass, returning the
//! finished `.nes` ROM bytes. The asymmetry is deliberate: linking places code
//! into segments at config-defined addresses, which the single-origin engine has
//! no notion of. See the linker scope note in `decisions/syntax-stance.md`.
//!
//! Disassembly ([`disassemble_z80`]/[`disassemble_6502`]) is the inverse, driven
//! by the same [`isa`] spec the assemblers emit from.

// The source-preserving semantic AST (plan U2). A layer above the encoder;
// dialects lower into it and it lowers to Statement/Operation (U3 wires that).
// The boundary types live in `asm198x-ir`; these keep `crate::ast`,
// `crate::span` and `crate::source` resolving for the dialects and engine.
pub(crate) use asm198x_ir::ast;
#[cfg(test)]
mod ast_seam_tests;
mod breakpoints;
mod cdt;
mod cdt_loader;
mod contract;
mod convert;
mod cycles;
mod dialect;
/// The dialect table: every spelling `--dialect` accepts, and what each is
/// for. Public so the CLI and the reference generator read one list.
pub mod dialect_table;
mod dialects;
pub mod directives;
mod engine;
/// Where each dialect resolves a relative include. Public so a documentation
/// generator reads the same facts the multi-file walks use.
pub mod includes;
mod intel_hex;
// Debug-record renderings: the `.debug198x` sidecar builder + `--sym` /
// `--listing` text views of the same captured record (Debug198x U3, KTD2).
mod listing;
mod machine_tape;
mod nex;
mod output_files;
mod prg;
mod recover;
#[cfg(test)]
mod roundtrip_tests;
mod scopes;
mod share_symbols;
mod sjasm_symbols;
mod sna;
mod symbol_export;
mod tape;
mod tape_loaders;
mod trdos;
// The multi-file source model (language-surface U1): the loader seam
// (filesystem + in-memory), the FileId-allocating source map, and the include
// graph. Public as a module (not flattened into the crate root): consumers
// reach `source::SourceMap` etc.; the include-capable assemble entry points
// arrive in U2.
pub use asm198x_ir::source;
// The shared source-provenance model (one Span across ast/engine/contract).
pub(crate) use asm198x_ir::span;

// Disassembly lives in the dependency-free `isa-disasm` crate (only `isa` +
// std) so Emu198x can consume it without the assembler; re-exported here so the
// `asm198x` library API and CLI are unchanged.
// `AssemblyResult` (the one structured result, R1/U1) is the return type of
// every `assemble_*` entry point. `Assembly` stays exported as the engine's
// internal flat builder that `AssemblyResult` wraps.
pub use contract::{
    AssemblyResult, CONTRACT_VERSION, Code, Diagnostic, DiagnosticEnvelope, Fix, SectionDebug,
    Severity, resolve_span_path,
};
pub use engine::{
    AreaUsage, Artifact, ArtifactFormat, AsmError, Assembly, CycleBounds, CycleCoverage, CycleRec,
    DebugData, LineRec, OutputFormat, PagedLocation, RequestedOutput, SegmentUsage, Warning,
};
pub use listing::{
    ListingFile, debug_info, render_listing, render_listing_files, render_listing_json, render_map,
    render_sym,
};
pub use share_symbols::{SharedSymbols, share_symbols};
pub use span::{ExpansionFrame, FileId, Span};
pub use symbol_export::{SymbolExportError, SymbolFormat, render_symbol_export};
// Re-exported so consumers of `Assembly.debug` need not depend on debug198x
// directly for the symbol types the engine captures.
pub use convert::{Conversion, convert};
pub use debug198x;
/// Machine facts the `*_on` entry points take: [`machine198x::ti99_4a`] and
/// the rest.
pub use machine198x;
pub use recover::{RecoveryOptions, recover_6502, recover_z80};

pub use isa_disasm::{
    Line, disassemble_1802, disassemble_2650, disassemble_6502, disassemble_6809, disassemble_8048,
    disassemble_65816, disassemble_68000, disassemble_ca65, disassemble_cp1610, disassemble_f8,
    disassemble_huc6280, disassemble_i8080, disassemble_m6800, disassemble_pdp11, disassemble_scmp,
    disassemble_sm83, disassemble_tms7000, disassemble_tms9900, disassemble_z80, disassemble_z8000,
    disassemble_z8001, listing_1802, listing_2650, listing_6502, listing_6809, listing_8048,
    listing_65816, listing_68000, listing_cp1610, listing_f8, listing_huc6280, listing_i8080,
    listing_m6800, listing_pdp11, listing_scmp, listing_sm83, listing_tms7000, listing_tms9900,
    listing_z80, listing_z8000, listing_z8001,
};
pub use prg::prg;
pub use sna::sna_48k;
pub use tape::{TapeFormat, tape};

/// Assemble ACME-syntax 6502 source into a flat binary — the C64 curriculum's
/// dialect (`*=` to set the PC, `!byte`/`!word`/`!fill`, `name = value`).
/// Single-source: a `!src`/`!bin` directive is an error here — use
/// [`assemble_acme_files`] for a multi-file program.
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure.
pub fn assemble_acme(source: &str) -> Result<AssemblyResult, AsmError> {
    engine::assemble(source, &dialects::acme_walk::AcmeWalk).map(AssemblyResult::from)
}

/// Assemble a **multi-file** ACME program (language-surface U4): `source` is
/// the root file's text, `input_path` its name (entry 0 of the file table),
/// and `!src`/`!source` and `!bin`/`!binary` directives resolve through
/// `loader` — the CLI wires an [`FsLoader`](source::FsLoader) carrying the
/// input's directory and the `-I` search dirs; tests wire a
/// [`MemoryLoader`](source::MemoryLoader) (KTD8). Resolution happens inside
/// the live evaluation walk, so a `!src` in an untaken conditional branch
/// never loads (KTD1), and acme's probe-pinned `!bin "file"[, size[, skip]]`
/// window semantics (zero-padding past EOF) apply byte-identically. On
/// success, [`AssemblyResult::files`] holds the `FileId`→path table. The
/// single-source [`assemble_acme`] rejects both directives.
///
/// # Errors
/// A [`MultiFileError`] carrying the failure *and* the source map (file
/// table + include graph) built up to it, so a failure inside an included
/// file can still name its file and chain (KTD2).
pub fn assemble_acme_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_acme_bytes(source.as_bytes(), input_path, loader)
}

/// [`assemble_acme_files`] for a program read from `bytes`, as ACME reads
/// source: as bytes, which need not be UTF-8. A string holds the bytes it was
/// written with, and included files are read as bytes too. Messages and
/// listings show a file as UTF-8 when it is.
///
/// # Errors
/// As [`assemble_acme_files`].
pub fn assemble_acme_bytes(
    bytes: &[u8],
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    let dialect = dialects::acme_walk::AcmeWalk;
    let map = source_map_from_bytes(&dialect, input_path, bytes.to_vec()).map_err(|error| {
        MultiFileError {
            error,
            source_map: Box::new(source::SourceMap::from_bytes(input_path, bytes.to_vec())),
        }
    })?;
    assemble_mapped_files(&dialect, map, loader)
}

/// Assemble ca65-syntax 6502 source for the NES and link it into a `.nes` ROM
/// image — the NES curriculum's toolchain (ca65 + ld65) in one step. Unlike the
/// flat assemblers, this returns the finished ROM bytes (iNES header + 32K PRG +
/// 8K CHR) because the output is the linker's, not a single origin's.
/// Single-source: a `.include`/`.incbin` directive is an error here — use
/// [`assemble_ca65_files`] for a multi-file program.
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure.
pub fn assemble_ca65(source: &str) -> Result<AssemblyResult, AsmError> {
    assemble_ca65_nes_lang198x(source)
}

/// The source map every multi-file entry point starts from: the root at
/// `FileId(0)` under the caller's spelling, with the root's **canonical**
/// path aliased into the dedup index so an include that re-requests the root
/// resolves to `FileId(0)` (the cycle check then fires at the first
/// re-entry) rather than minting a duplicate id. A path that does not
/// canonicalize — a hermetic test's fake name under a
/// [`MemoryLoader`](source::MemoryLoader) — simply gains no alias.
fn new_source_map(input_path: &str, source: &str) -> source::SourceMap {
    let mut map = source::SourceMap::new(input_path, source);
    if let Ok(c) = std::fs::canonicalize(input_path) {
        map.alias_root(c.to_string_lossy().into_owned());
    }
    map
}

/// Assemble + link a **multi-file** NES ca65 program (language-surface U5):
/// `source` is the root file's text, `input_path` its name (entry 0 of the
/// file table), and `.include`/`.incbin` directives resolve through `loader` —
/// the CLI wires an [`FsLoader`](source::FsLoader) carrying the input's
/// directory and the `-I` search dirs; tests wire a
/// [`MemoryLoader`](source::MemoryLoader) (KTD8). Resolution follows ca65's
/// probe-pinned ancestor-chain order and `.incbin`'s offset/size window
/// matches ca65 exactly (both re-confirmed under the ca65+ld65 NES link —
/// they are assembler-side semantics). Segment state, `=` constants, cheap
/// locals, and the anonymous-label stream all cross include boundaries as
/// ca65's textual splice does (probe-pinned). On success,
/// [`AssemblyResult::files`] holds the `FileId`→path table. The single-source
/// [`assemble_ca65`] is unchanged and rejects both directives.
///
/// # Errors
/// A [`MultiFileError`] carrying the failure *and* the source map (file
/// table + include graph) built up to it, so a failure inside an included
/// file can still name its file and chain (KTD2).
pub fn assemble_ca65_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_ca65_nes_lang198x_files(source, input_path, loader)
}

/// [`assemble_ca65_files`] under a project-supplied ld65 configuration — the
/// CLI's `-C` (#483, `decisions/layouts-are-data.md`): the bounded `.cfg`
/// reader turns `cfg` into the placement layout the link runs on, instead of
/// the curriculum default.
///
/// # Errors
/// As [`assemble_ca65_files`], plus a config outside the bounded reader or a
/// layout that does not resolve (a pinned `start` behind its area's fill).
pub fn assemble_ca65_files_with_config(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
    cfg: &str,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_ca65_lang198x_files_with_config(source, input_path, loader, cfg)
}

/// As [`assemble_ca65_files`], also returning the full
/// [`debug198x::DebugInfo`] read out of layout — the multi-file counterpart of
/// [`assemble_ca65_debug`]. `Header.sources` is the file table in `FileId`
/// order (KTD2: `sources[i] ⇔ FileId(i)`, the same convention as
/// [`AssemblyResult::files`]) and every line span names the file its statement
/// was written in, so bytes pulled in by an included file attribute to that
/// file. Bytes are identical to [`assemble_ca65_files`] by construction (one
/// code path; AE2).
///
/// # Errors
/// As [`assemble_ca65_files`].
pub fn assemble_ca65_files_debug(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<(AssemblyResult, debug198x::DebugInfo), MultiFileError> {
    assemble_ca65_nes_lang198x_files_debug(source, input_path, loader)
}

/// [`assemble_ca65_files_debug`] under a project-supplied ld65 configuration
/// (#483) — `-C` composed with the debug artifacts.
///
/// # Errors
/// As [`assemble_ca65_files_with_config`].
pub fn assemble_ca65_files_debug_with_config(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
    cfg: &str,
) -> Result<(AssemblyResult, debug198x::DebugInfo), MultiFileError> {
    assemble_ca65_lang198x_files_debug_with_config(source, input_path, loader, cfg)
}

/// [`assemble_ca65_files_debug`] for a program that starts on `cpu`, as
/// `ca65 --cpu` starts it: any CPU ca65 V2.19 names, such as `65c02`, `m740`
/// or `sweet16`, in any case. `cfg` is a project's ld65 configuration, as
/// [`assemble_ca65_files_debug_with_config`] takes it; without one, the NES
/// curriculum's layout applies. The source can still change CPU with
/// `.setcpu` and the `.P*` commands.
///
/// # Errors
/// As [`assemble_ca65_files_debug_with_config`], plus `CPU not supported`,
/// ca65's own error, for a name ca65 does not know.
pub fn assemble_ca65_files_on(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
    cpu: &str,
    cfg: Option<&str>,
) -> Result<(AssemblyResult, debug198x::DebugInfo), MultiFileError> {
    let walk = ca65_walk_on(cpu, cfg).map_err(|error| MultiFileError {
        error,
        source_map: Box::new(new_source_map(input_path, source)),
    })?;
    assemble_ca65_walk_files(&walk, source, input_path, loader)
}

/// The ca65 walk starting on `cpu`, linked under `cfg`, or the NES
/// curriculum's layout without one.
fn ca65_walk_on(cpu: &str, cfg: Option<&str>) -> Result<dialects::ca65_walk::Ca65Walk, AsmError> {
    let cpu = ca65_cpu(cpu)?;
    let walk = match cfg {
        Some(cfg) => {
            dialects::ca65_walk::Ca65Walk::with_layout(dialects::ca65_layout::from_cfg(cfg)?)
        }
        None => dialects::ca65_walk::Ca65Walk::nes(),
    };
    Ok(walk.starting_on(cpu))
}

/// [`assemble_ca65_files_on`] for a program read from `bytes`, as ca65 reads
/// source: as bytes, which need not be UTF-8. A string holds the bytes it
/// was written with, so `"é"` is $E9 in a Latin-1 file and $C3 $A9 in a
/// UTF-8 one, and included files are read as bytes too. Messages and
/// listings show a file as UTF-8 when it is.
///
/// # Errors
/// As [`assemble_ca65_files_on`].
pub fn assemble_ca65_bytes_on(
    bytes: &[u8],
    input_path: &str,
    loader: &dyn source::SourceLoader,
    cpu: &str,
    cfg: Option<&str>,
) -> Result<(AssemblyResult, debug198x::DebugInfo), MultiFileError> {
    let fail = |error| MultiFileError {
        error,
        source_map: Box::new(source::SourceMap::from_bytes(input_path, bytes.to_vec())),
    };
    let walk = ca65_walk_on(cpu, cfg).map_err(fail)?;
    let map = source_map_from_bytes(&walk, input_path, bytes.to_vec()).map_err(fail)?;
    assemble_ca65_walk_map(&walk, map, loader)
}

/// The source map for a root file at `input_path` read as `bytes`, as
/// `dialect` reads source: as bytes, if it [reads bytes](dialect::Dialect::reads_bytes),
/// and otherwise as UTF-8 text, which bytes that are not UTF-8 cannot be.
fn source_map_from_bytes(
    dialect: &dyn dialect::Dialect,
    input_path: &str,
    bytes: Vec<u8>,
) -> Result<source::SourceMap, AsmError> {
    let mut map = if dialect.reads_bytes() {
        source::SourceMap::from_bytes(input_path, bytes)
    } else {
        let text = String::from_utf8(bytes)
            .map_err(|_| AsmError::new(0, "stream did not contain valid UTF-8"))?;
        source::SourceMap::new(input_path, text)
    };
    if let Ok(c) = std::fs::canonicalize(input_path) {
        map.alias_root(c.to_string_lossy().into_owned());
    }
    Ok(map)
}

/// Disassemble a flat binary loaded at `origin` for a program on `cpu`, as
/// [`assemble_ca65_files_on`] names it, into ca65 source that assembles back
/// to the same bytes: `.setcpu`, `.org`, then one instruction per line. The
/// 65816 and HuC6280 use their own disassemblers; every other CPU uses
/// [`disassemble_ca65`] over the instruction sets lowering uses. An
/// instruction ca65 V2.19 does not know on that CPU, such as the DTV's `DCP`
/// or the M740's `MUL`, is written as `.byte` with the instruction in a
/// comment, so the listing still assembles.
///
/// # Errors
/// `CPU not supported` for a name ca65 does not know.
pub fn listing_ca65_on(code: &[u8], origin: u16, cpu: &str) -> Result<String, AsmError> {
    let cpu = ca65_cpu(cpu)?;
    let name = cpu.name().to_ascii_lowercase();
    let mut listing = format!("        .setcpu \"{name}\"\n");
    let lines = match cpu {
        lang198x_ca65::Cpu::Wdc65816 => isa_disasm::disassemble_65816(code, origin),
        lang198x_ca65::Cpu::HuC6280 => isa_disasm::disassemble_huc6280(code, origin),
        _ => {
            let (base, extension) = lang198x_ca65::lower::sets(cpu);
            disassemble_ca65(code, origin, base, extension)
        }
    };
    listing.push_str(&format!("        .org ${origin:04X}\n"));
    for line in lines {
        let mnemonic = line.text.split_whitespace().next().unwrap_or_default();
        let text = if mnemonic.starts_with('.') || cpu.is_mnemonic(mnemonic) {
            line.text
        } else {
            let bytes: Vec<String> = line.bytes.iter().map(|b| format!("${b:02X}")).collect();
            format!(".byte {} ; {}", bytes.join(", "), line.text)
        };
        listing.push_str("        ");
        listing.push_str(&text);
        listing.push('\n');
    }
    Ok(listing)
}

/// The CPU ca65 calls `name`, or ca65's error for a name it does not know.
fn ca65_cpu(name: &str) -> Result<lang198x_ca65::Cpu, AsmError> {
    lang198x_ca65::Cpu::named(name)
        .ok_or_else(|| AsmError::new(0, format!("CPU not supported: `{name}`")))
}

/// Assemble + link ca65 source, also returning the full [`debug198x::DebugInfo`]
/// read out of layout (Debug198x U4, KTD4) — per-segment sections, symbols, and
/// line spans at post-link CPU addresses. `source_path` names the source in the
/// header and every line span. Bytes are identical to [`assemble_ca65`] by
/// construction (one code path; AE2).
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure.
pub fn assemble_ca65_debug(
    source: &str,
    source_path: &str,
) -> Result<(AssemblyResult, debug198x::DebugInfo), AsmError> {
    assemble_ca65_nes_lang198x_debug(source, source_path)
}

/// Format ca65 source with Lang198x's formatter (the `fmt` command). It
/// never adds, removes or reorders lines: a label starts in column 1,
/// spelled as written, a statement in column 9 and a trailing comment in
/// column 33, each kept as written. Comment-only lines, unreadable lines,
/// macro bodies and everything after `.end` are kept as written. ca65 V2.19
/// assembles the result to the same bytes, or refuses it with the same
/// errors, and formatting it again changes nothing.
///
/// # Errors
/// Returns an [`AsmError`] only for source too long to parse.
pub fn format_ca65(source: &str) -> Result<String, AsmError> {
    lang198x_ca65::format(source, lang198x_ca65::Profile::CA65_2_19_6502)
        .map_err(|_| AsmError::new(0, "the source is too long to format"))
}

/// [`format_ca65`] for source that starts on `cpu`, as
/// [`assemble_ca65_files_on`] reads it. The CPU decides which words are
/// mnemonics and registers, and on SWEET 16 what `@` means.
///
/// # Errors
/// `CPU not supported` for a name ca65 does not know, or an [`AsmError`]
/// for source too long to parse.
pub fn format_ca65_on(source: &str, cpu: &str) -> Result<String, AsmError> {
    let profile = lang198x_ca65::Profile::CA65_2_19_6502.with_cpu(ca65_cpu(cpu)?);
    lang198x_ca65::format(source, profile)
        .map_err(|_| AsmError::new(0, "the source is too long to format"))
}

/// Assemble Motorola-syntax 68000 source into a flat big-endian code image
/// (the Amiga curriculum's `vasm` dialect) with the optimizer on — matching
/// `vasmm68k_mot -Fbin`. Rejects multi-section sources (a flat binary holds one
/// section); use [`assemble_vasm_exe`] for those.
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure.
pub fn assemble_vasm(source: &str) -> Result<AssemblyResult, AsmError> {
    dialects::vasm::assemble(source).map(AssemblyResult::image)
}

/// As [`assemble_vasm`], with vasm's optimiser off — matching
/// `vasmm68k_mot -Fbin -no-opt`.
///
/// Hidden: it is the counterpart of the verdicts recorded with `-no-opt`.
/// The form audit, the opcode sweep, the byte-wise fuzz and the probes ask
/// vasm for literal encodings, so replay must ask the same question of us
/// (#110). Nothing on the command line turns vasm's optimiser off: the
/// dialect refuses `opt`, and has no `-no-opt`.
///
/// # Errors
/// As [`assemble_vasm`].
#[doc(hidden)]
pub fn assemble_vasm_no_opt(source: &str) -> Result<AssemblyResult, AsmError> {
    dialects::vasm::assemble_with(source, false).map(AssemblyResult::image)
}

/// As [`assemble_vasm`], but also returns any non-fatal [`Warning`]s raised
/// while assembling, such as an unsigned spelling of a signed MOVEQ operand.
/// The returned bytes are identical to [`assemble_vasm`];
/// the warnings are advisory, so callers that only need bytes can use the
/// simpler function.
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure.
pub fn assemble_vasm_warned(source: &str) -> Result<AssemblyResult, AsmError> {
    dialects::vasm::assemble_warned(source)
        .map(|(bytes, warnings)| AssemblyResult::image_warned(bytes, warnings))
}

/// Assemble Motorola-syntax 68000 source into an Amiga hunk executable —
/// matching `vasmm68k_mot -Fhunkexe -kick1hunks` for everything the AmigaDOS
/// loader consumes (header, code/data/bss hunks, reloc32 tables). The optional
/// debug symbol table is omitted (see the Stage 3 decision in
/// `decisions/syntax-stance.md`).
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure.
pub fn assemble_vasm_exe(source: &str) -> Result<AssemblyResult, AsmError> {
    dialects::vasm::assemble_exe(source).map(AssemblyResult::image)
}

/// As [`assemble_vasm_warned`], also returning the full
/// [`debug198x::DebugInfo`] read out of assembly (Debug198x U5): the section
/// table, `(section, offset)` symbols, and line spans — **section-relative**,
/// with `base: None` throughout (hunks are relocatable; a consumer supplies
/// load addresses via a `BaseMap`, KTD7). Bytes are identical to
/// [`assemble_vasm_warned`] by construction (one `assemble_core` path; AE2).
///
/// # Errors
/// As [`assemble_vasm_warned`].
pub fn assemble_vasm_warned_debug(
    source: &str,
    source_path: &str,
) -> Result<(AssemblyResult, debug198x::DebugInfo), AsmError> {
    let (bytes, warnings, capture) = dialects::vasm::assemble_warned_with_debug(source)?;
    Ok((
        AssemblyResult::image_warned(bytes, warnings),
        listing::capture_debug_info(capture, "68000", "vasm", source_path),
    ))
}

/// As [`assemble_vasm_exe`], also returning the full [`debug198x::DebugInfo`]
/// read out of assembly (Debug198x U5) — the same section-relative record as
/// [`assemble_vasm_warned_debug`], describing the hunks the executable loads.
///
/// # Errors
/// As [`assemble_vasm_exe`].
pub fn assemble_vasm_exe_debug(
    source: &str,
    source_path: &str,
) -> Result<(AssemblyResult, debug198x::DebugInfo), AsmError> {
    let (bytes, capture) = dialects::vasm::assemble_exe_with_debug(source)?;
    Ok((
        AssemblyResult::image(bytes),
        listing::capture_debug_info(capture, "68000", "vasm", source_path),
    ))
}

/// Assemble a **multi-file** 68000 program to a flat binary (language-surface
/// U6): `source` is the root file's text, `input_path` its name (entry 0 of
/// the file table), and `include`/`incbin` directives resolve through
/// `loader` — the CLI wires an [`FsLoader`](source::FsLoader) carrying the
/// input's directory and the `-I` search dirs; tests wire a
/// [`MemoryLoader`](source::MemoryLoader) (KTD8). Resolution follows vasm's
/// probe-pinned anchor — every relative request, however deeply nested,
/// resolves against the **root input's directory** (vasm searches its process
/// cwd and the main source's directory, never the *including* file's; the
/// input's directory stands in for the cwd) then the `-I` dirs. State — the
/// local-label scope, `equ` constants feeding the optimizer's
/// `addq`/`lea`/`moveq` selections, the active `section` — threads through an
/// include and back out (textual-splice semantics, probe-pinned), and
/// `incbin`'s offset/length window matches vasm exactly (zero or negative
/// length means the rest of the file; an over-long length silently
/// truncates). Warnings ride the result; on success,
/// [`AssemblyResult::files`] holds the `FileId`→path table, and
/// [`AssemblyResult::section_debug`] each section's symbols, lines and the
/// clock periods of every instruction, from Motorola's tables. Every
/// `cycles(<label>) <=` budget is checked against them. The single-source
/// [`assemble_vasm_warned`] is unchanged and rejects both directives.
///
/// # Errors
/// A [`MultiFileError`] carrying the failure *and* the source map (file
/// table + include graph) built up to it, so a failure inside an included
/// file can still name its file and chain (KTD2).
pub fn assemble_vasm_warned_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    let mut map = new_source_map(input_path, source);
    match dialects::vasm::assemble_warned_multi(&mut map, loader, false) {
        Ok((bytes, warnings, capture, named)) => {
            let mut result = AssemblyResult::image_warned(bytes, warnings);
            result.files = map.file_table();
            result.section_debug = capture.section_debug();
            result.requested_output = named.map(|path| crate::engine::RequestedOutput {
                path,
                format: crate::engine::OutputFormat::Plain,
            });
            Ok(result)
        }
        Err(error) => Err(MultiFileError {
            error,
            source_map: Box::new(map),
        }),
    }
}

/// Assemble a **multi-file** 68000 program to an Amiga hunk executable
/// (language-surface U6): as [`assemble_vasm_warned_files`] — the same
/// `include`/`incbin` surface, resolution order, window semantics, and
/// cross-boundary state — serialized like [`assemble_vasm_exe`]
/// (`-Fhunkexe -kick1hunks`, debug symbol table omitted). The single-source
/// [`assemble_vasm_exe`] is unchanged and rejects both directives.
///
/// # Errors
/// A [`MultiFileError`] carrying the failure *and* the source map (KTD2).
pub fn assemble_vasm_exe_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    let mut map = new_source_map(input_path, source);
    match dialects::vasm::assemble_exe_multi(&mut map, loader, false) {
        Ok((bytes, warnings, capture)) => {
            let mut result = AssemblyResult::image_warned(bytes, warnings);
            result.files = map.file_table();
            result.section_debug = capture.section_debug();
            Ok(result)
        }
        Err(error) => Err(MultiFileError {
            error,
            source_map: Box::new(map),
        }),
    }
}

/// As [`assemble_vasm_warned_files`], also returning the full
/// [`debug198x::DebugInfo`] read out of assembly — the multi-file counterpart
/// of [`assemble_vasm_warned_debug`]. `Header.sources` is the file table in
/// `FileId` order (KTD2: `sources[i] ⇔ FileId(i)`, the same convention as
/// [`AssemblyResult::files`]) and every line span names the file its
/// statement was written in. Bytes are identical to
/// [`assemble_vasm_warned_files`] by construction (one `assemble_core` path;
/// AE2).
///
/// # Errors
/// As [`assemble_vasm_warned_files`].
pub fn assemble_vasm_warned_files_debug(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<(AssemblyResult, debug198x::DebugInfo), MultiFileError> {
    assemble_vasm_files_with(source, input_path, loader, VasmOutput::Flat, false)
}

/// Assemble a **multi-file** 68000 program to an Atari ST program file
/// (`.PRG`, `.TOS`, `.TTP`), matching `vasmm68k_mot -Ftos -nosym`. TOS loads
/// it wherever there is room and fixes up the addresses it lists. Sections
/// of a kind become one segment, so a program has a text, a data and a BSS.
///
/// ```
/// use asm198x::source::MemoryLoader;
/// let source = " text\nstart: move.l #message,-(sp)\n rts\n data\nmessage: dc.b 'HI',0\n";
/// let program = asm198x::assemble_vasm_tos_files(source, "main.s", &MemoryLoader::new())
///     .expect("assembles");
/// assert_eq!(program.bytes[..2], [0x60, 0x1a]);
/// // The one address to fix up, 2 bytes into the text.
/// assert_eq!(program.bytes[program.bytes.len() - 5..], [0, 0, 0, 2, 0]);
/// ```
///
/// # Errors
/// A [`MultiFileError`] carrying the failure *and* the source map (KTD2).
pub fn assemble_vasm_tos_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    let mut map = new_source_map(input_path, source);
    match dialects::vasm::assemble_tos_multi(&mut map, loader, false) {
        Ok((bytes, warnings, capture)) => {
            let mut result = AssemblyResult::image_warned(bytes, warnings);
            result.files = map.file_table();
            result.section_debug = capture.section_debug();
            Ok(result)
        }
        Err(error) => Err(MultiFileError {
            error,
            source_map: Box::new(map),
        }),
    }
}

/// As [`assemble_vasm_tos_files`], also returning the full
/// [`debug198x::DebugInfo`] read out of assembly — the multi-file counterpart
/// of [`assemble_vasm_exe_debug`], describing the text, data and BSS the program loads
/// with per-file line records (KTD2).
///
/// # Errors
/// As [`assemble_vasm_tos_files`].
pub fn assemble_vasm_tos_files_debug(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<(AssemblyResult, debug198x::DebugInfo), MultiFileError> {
    assemble_vasm_files_with(source, input_path, loader, VasmOutput::Tos, false)
}

/// As [`assemble_vasm_exe_files`], also returning the full
/// [`debug198x::DebugInfo`] read out of assembly — the multi-file counterpart
/// of [`assemble_vasm_exe_debug`], describing the hunks the executable loads
/// with per-file line records (KTD2).
///
/// # Errors
/// As [`assemble_vasm_exe_files`].
pub fn assemble_vasm_exe_files_debug(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<(AssemblyResult, debug198x::DebugInfo), MultiFileError> {
    assemble_vasm_files_with(source, input_path, loader, VasmOutput::Hunk(None), false)
}

/// As [`assemble_vasm_exe_files_debug`], with every instruction's cycle
/// figures including `machine`'s wait states, from [`machine198x::amiga500`].
/// A hunk executable is priced because it says which memory each section
/// loads into: `section name,code_c` is chip RAM, `_f` fast RAM, and an
/// untyped section either.
///
/// A data access is priced at the memory its address names when the
/// assembler can see it: a label's section, or an absolute address's region.
/// Through an address register, or on the stack, it could be anywhere, unless
/// the routine says otherwise with `; asm198x: data(<label>) = chip|fast|slow`.
///
/// ```
/// use asm198x::machine198x::amiga500;
/// use asm198x::source::MemoryLoader;
/// // MOVE.W (A0),D0 in fast RAM, reading fast RAM: 8 clocks and two bus
/// // cycles, each waiting 0 or 1 on an A590.
/// let source = " section code,code_f\nread: move.w (a0),d0\n; asm198x: data(read) = fast\n";
/// let (result, _) = asm198x::assemble_vasm_exe_files_on(
///     source,
///     "main.s",
///     &MemoryLoader::new(),
///     &amiga500::MEMORY_TIMING,
/// )
/// .expect("assembles");
/// assert_eq!(result.section_debug[0].debug.cycles[0].range(), (8, Some(10)));
/// ```
///
/// # Errors
/// As [`assemble_vasm_exe_files`], and a `data(<label>)` assertion that is
/// malformed, contradicted or names no routine.
pub fn assemble_vasm_exe_files_on(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
    machine: &'static machine198x::MemoryTiming,
) -> Result<(AssemblyResult, debug198x::DebugInfo), MultiFileError> {
    assemble_vasm_files_with(
        source,
        input_path,
        loader,
        VasmOutput::Hunk(Some(machine)),
        false,
    )
}

/// Output selection at the vasm CLI boundary.
#[doc(hidden)]
pub enum VasmOutput {
    Flat,
    Hunk(Option<&'static machine198x::MemoryTiming>),
    Tos,
}

/// Assemble with the vasm reader's optional spaced-operand mode.
///
/// # Errors
/// As [`assemble_vasm_warned_files_debug`].
#[doc(hidden)]
pub fn assemble_vasm_files_with(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
    output: VasmOutput,
    spaces: bool,
) -> Result<(AssemblyResult, debug198x::DebugInfo), MultiFileError> {
    use dialects::vasm;
    let mut map = new_source_map(input_path, source);
    let machine = match output {
        VasmOutput::Hunk(machine) => machine.map(|machine| machine.configuration),
        _ => None,
    };
    let assembled = match output {
        VasmOutput::Flat => vasm::assemble_warned_multi(&mut map, loader, spaces),
        VasmOutput::Hunk(machine) => match machine {
            Some(machine) => vasm::assemble_exe_multi_on(&mut map, loader, machine, spaces),
            None => vasm::assemble_exe_multi(&mut map, loader, spaces),
        }
        .map(|(bytes, warnings, capture)| (bytes, warnings, capture, None)),
        VasmOutput::Tos => vasm::assemble_tos_multi(&mut map, loader, spaces)
            .map(|(bytes, warnings, capture)| (bytes, warnings, capture, None)),
    };
    match assembled {
        Ok((bytes, warnings, capture, named)) => {
            let files = map.file_table();
            let mut section_debug = capture.section_debug();
            for section in &mut section_debug {
                section.debug.cycle_machine = machine.map(str::to_owned);
            }
            let info = listing::capture_debug_info_multi(capture, "68000", "vasm", files.clone());
            let mut result = AssemblyResult::image_warned(bytes, warnings);
            result.files = files;
            result.section_debug = section_debug;
            result.requested_output = named.map(|path| crate::engine::RequestedOutput {
                path,
                format: crate::engine::OutputFormat::Plain,
            });
            Ok((result, info))
        }
        Err(error) => Err(MultiFileError {
            error,
            source_map: Box::new(map),
        }),
    }
}

/// Reformat Motorola-syntax 68000 (`vasm`) source to canonical layout (the
/// `--fmt` formatter). Parses into the source-preserving semantic AST and emits
/// canonical same-dialect source — labels at column 0, operations indented,
/// comments preserved — reassembling byte-identical to the input. An
/// `include`/`incbin` directive renders verbatim; the target is never opened
/// (KTD1), so formatting succeeds when it is missing.
///
/// # Errors
/// Returns an [`AsmError`] on any parse failure.
pub fn format_vasm(source: &str) -> Result<String, AsmError> {
    format_vasm_with_spaces(source, false)
}

/// Format with the vasm reader's optional spaced-operand mode.
///
/// # Errors
/// As [`format_vasm`].
#[doc(hidden)]
pub fn format_vasm_with_spaces(source: &str, spaces: bool) -> Result<String, AsmError> {
    // The formatter must not expand macros — see the dialect's parse.
    Ok(ast::emit(
        &dialects::vasm::parse_format(source, spaces)?,
        false,
    ))
}

/// Assembles single-source ca65 for the 6502 through Lang198x's ca65 front
/// end and the walk in `dialects/ca65_walk.rs`, linked flat from 0.
///
/// Hidden: this is the path under test against ca65's recorded verdicts
/// (`docs/plans/2026-10-27-ca65-walk/plan.md`), and [`assemble_ca65`] stays
/// the default until it passes them.
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any failure.
#[doc(hidden)]
pub fn assemble_ca65_lang198x(source: &str) -> Result<AssemblyResult, AsmError> {
    engine::assemble(source, &dialects::ca65_walk::Ca65Walk::flat()).map(AssemblyResult::from)
}

/// The ca65 walk over Lang198x's front end (step 6c of
/// `docs/plans/2026-10-27-ca65-walk/plan.md`), linked as the NES curriculum
/// is: the ROM image [`assemble_ca65`] makes, with its debug record by
/// segment and its memory map. Hidden until step 7 switches the main reader
/// over.
///
/// # Errors
/// An [`AsmError`] for anything ca65 or ld65 refuses.
#[doc(hidden)]
pub fn assemble_ca65_nes_lang198x(source: &str) -> Result<AssemblyResult, AsmError> {
    assemble_ca65_nes_lang198x_debug(source, "input.s").map(|(result, _)| result)
}

/// [`assemble_ca65_nes_lang198x`], also giving the full
/// [`debug198x::DebugInfo`], as [`assemble_ca65_debug`] does. `source_path`
/// names the source in the record.
///
/// # Errors
/// As [`assemble_ca65_nes_lang198x`].
#[doc(hidden)]
pub fn assemble_ca65_nes_lang198x_debug(
    source: &str,
    source_path: &str,
) -> Result<(AssemblyResult, debug198x::DebugInfo), AsmError> {
    let walk = dialects::ca65_walk::Ca65Walk::nes();
    let assembly = engine::assemble(source, &walk)?;
    let (result, capture) = walk.linked_result(assembly);
    check_linked_budgets(&[("input", source)], capture.as_ref(), &result.areas, false)?;
    let info = ca65_debug_info(capture, walk.cpu(), vec![source_path.to_owned()]);
    Ok((result, info))
}

/// Checks the `asm198x:` budgets in each of `sources` against a linked
/// program's routines and memory areas. Each file is checked on its own so
/// a failure names the file it is in. `machine_priced` is whether the 68000's
/// figures include an Amiga's wait states, which `data(<label>)` needs.
fn check_linked_budgets(
    sources: &[(&str, &str)],
    capture: Option<&listing::DebugCaptureMulti>,
    areas: &[engine::AreaUsage],
    machine_priced: bool,
) -> Result<(), AsmError> {
    let Some(capture) = capture else {
        return Ok(());
    };
    let costs = capture.cycle_costs();
    for (i, source) in sources.iter().enumerate() {
        cycles::check_budgets(
            &[*source],
            &costs,
            capture.cycle_coverage,
            areas,
            machine_priced,
            machine_priced,
        )
        .map_err(|e| dialects::flat_walk::stamp_file(e, span::FileId(i as u32)))?;
    }
    Ok(())
}

/// The debug record a linked ca65 assembly gives, for the files in
/// `sources`. Its header names the CPU the program starts on, in lower case,
/// as ca65 spells it: `6502`, `65c02`, `m740`.
fn ca65_debug_info(
    capture: Option<listing::DebugCaptureMulti>,
    cpu: lang198x_ca65::Cpu,
    sources: Vec<String>,
) -> debug198x::DebugInfo {
    let capture = capture.unwrap_or(listing::DebugCaptureMulti {
        cycle_coverage: engine::CycleCoverage::Full,
        file_offsets: std::collections::BTreeMap::new(),
        windows: std::collections::BTreeMap::new(),
        sections: Vec::new(),
        symbols: Vec::new(),
        lines: Vec::new(),
        cycles: Vec::new(),
    });
    listing::capture_debug_info_multi(capture, &cpu.name().to_ascii_lowercase(), "ca65", sources)
}

/// A multi-file program through the ca65 walk, linked by `walk`, with its
/// debug record when it is linked.
fn assemble_ca65_walk_files(
    walk: &dialects::ca65_walk::Ca65Walk,
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<(AssemblyResult, debug198x::DebugInfo), MultiFileError> {
    assemble_ca65_walk_map(walk, new_source_map(input_path, source), loader)
}

/// The ca65 walk over the program whose root is `FileId(0)` in `map`.
fn assemble_ca65_walk_map(
    walk: &dialects::ca65_walk::Ca65Walk,
    mut map: source::SourceMap,
    loader: &dyn source::SourceLoader,
) -> Result<(AssemblyResult, debug198x::DebugInfo), MultiFileError> {
    match engine::assemble_multi(&mut map, loader, walk) {
        Ok(assembly) => {
            let (mut result, capture) = walk.linked_result(assembly);
            let sources: Vec<(&str, &str)> = (0..)
                .map_while(|i| {
                    let id = span::FileId(i);
                    Some((map.path(id)?, map.contents(id)?))
                })
                .collect();
            if let Err(error) =
                check_linked_budgets(&sources, capture.as_ref(), &result.areas, false)
            {
                return Err(MultiFileError {
                    error,
                    source_map: Box::new(map),
                });
            }
            result.files = map.file_table();
            let info = ca65_debug_info(capture, walk.cpu(), result.files.clone());
            Ok((result, info))
        }
        Err(error) => Err(MultiFileError {
            error,
            source_map: Box::new(map),
        }),
    }
}

/// The ca65 walk linked under a project's ld65 configuration, as
/// [`assemble_ca65_files_with_config`] links the old reader's. Hidden until
/// step 7 switches the main reader over.
///
/// # Errors
/// As [`assemble_ca65_files_with_config`].
#[doc(hidden)]
pub fn assemble_ca65_lang198x_files_with_config(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
    cfg: &str,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_ca65_lang198x_files_debug_with_config(source, input_path, loader, cfg)
        .map(|(result, _)| result)
}

/// [`assemble_ca65_lang198x_files_with_config`], also giving the full
/// [`debug198x::DebugInfo`].
///
/// # Errors
/// As [`assemble_ca65_files_with_config`].
#[doc(hidden)]
pub fn assemble_ca65_lang198x_files_debug_with_config(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
    cfg: &str,
) -> Result<(AssemblyResult, debug198x::DebugInfo), MultiFileError> {
    let layout = dialects::ca65_layout::from_cfg(cfg).map_err(|error| MultiFileError {
        error,
        source_map: Box::new(new_source_map(input_path, source)),
    })?;
    assemble_ca65_walk_files(
        &dialects::ca65_walk::Ca65Walk::with_layout(layout),
        source,
        input_path,
        loader,
    )
}

/// [`assemble_ca65_lang198x`] for a multi-file program: `.include` and
/// `.incbin` read through `loader`, from the requesting file's folder and
/// then from each folder of the files that included it, as ca65 does.
/// Hidden until step 7 switches the main reader over.
///
/// # Errors
/// A [`MultiFileError`] carrying the failure and the source map built up
/// to it.
#[doc(hidden)]
pub fn assemble_ca65_lang198x_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_files(
        &dialects::ca65_walk::Ca65Walk::flat(),
        source,
        input_path,
        loader,
    )
}

/// [`assemble_ca65_nes_lang198x`] for a multi-file program, as
/// [`assemble_ca65_files`] links it. Hidden until step 7 switches the main
/// reader over.
///
/// # Errors
/// As [`assemble_ca65_lang198x_files`].
#[doc(hidden)]
pub fn assemble_ca65_nes_lang198x_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_ca65_nes_lang198x_files_debug(source, input_path, loader).map(|(result, _)| result)
}

/// [`assemble_ca65_nes_lang198x_files`], also giving the full
/// [`debug198x::DebugInfo`], as [`assemble_ca65_files_debug`] does.
///
/// # Errors
/// As [`assemble_ca65_lang198x_files`].
#[doc(hidden)]
pub fn assemble_ca65_nes_lang198x_files_debug(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<(AssemblyResult, debug198x::DebugInfo), MultiFileError> {
    assemble_ca65_walk_files(
        &dialects::ca65_walk::Ca65Walk::nes(),
        source,
        input_path,
        loader,
    )
}

/// Assemble ca65-syntax 65816 source (native mode) into a flat binary — the
/// 65816 as a target extension of the 6502 (`isa::mos6502` + `isa::mos65816`).
/// Accumulator/index immediate width follows the `.a8`/`.a16`/`.i8`/`.i16`
/// directives. Matches `ca65 --cpu 65816` linked flat. Single-source: a
/// `.include`/`.incbin` directive is an error here — use
/// [`assemble_ca65_816_files`] for a multi-file program.
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure.
pub fn assemble_ca65_816(source: &str) -> Result<AssemblyResult, AsmError> {
    engine::assemble(
        source,
        &dialects::ca65_walk::Ca65Walk::flat_on(lang198x_ca65::Cpu::Wdc65816),
    )
    .map(AssemblyResult::from)
}

/// Assemble a **multi-file** ca65-65816 program (language-surface U4):
/// `source` is the root file's text, `input_path` its name (entry 0 of the
/// file table), and `.include`/`.incbin` directives resolve through `loader`
/// — the CLI wires an [`FsLoader`](source::FsLoader) carrying the input's
/// directory and the `-I` search dirs; tests wire a
/// [`MemoryLoader`](source::MemoryLoader) (KTD8). Resolution follows ca65's
/// probe-pinned order (the requesting file's directory, then each enclosing
/// includer's, innermost → outermost), state — constants *and* the
/// `.a8`/`.a16`/`.i8`/`.i16` width — threads through an include and back out,
/// and `.incbin`'s offset/size window matches ca65 exactly (a negative size
/// reads to EOF). On success, [`AssemblyResult::files`] holds the
/// `FileId`→path table. The single-source [`assemble_ca65_816`] is unchanged
/// and rejects both directives.
///
/// # Errors
/// A [`MultiFileError`] carrying the failure *and* the source map (file
/// table + include graph) built up to it, so a failure inside an included
/// file can still name its file and chain (KTD2).
pub fn assemble_ca65_816_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_files(
        &dialects::ca65_walk::Ca65Walk::flat_on(lang198x_ca65::Cpu::Wdc65816),
        source,
        input_path,
        loader,
    )
}

/// Assemble ca65-syntax HuC6280 source into a flat little-endian binary, as
/// `ca65 --cpu huc6280` assembles it and links it flat. The program reads
/// through Lang198x's ca65 front end and the walk in `dialects/ca65_walk.rs`,
/// starting on the HuC6280, so it has all of the 6502 dialect's language. It
/// covers the 65C02 additions, the Rockwell bit instructions and the HuC6280's
/// own (`st0`–`st2`, `tam`/`tma` and `tamn`/`tman`, `tst`, `bsr` and the block
/// transfers). Single-source: a `.include`/`.incbin` directive is an error
/// here; use [`assemble_ca65_huc6280_files`] for a multi-file program.
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure.
pub fn assemble_ca65_huc6280(source: &str) -> Result<AssemblyResult, AsmError> {
    engine::assemble(
        source,
        &dialects::ca65_walk::Ca65Walk::flat_on(lang198x_ca65::Cpu::HuC6280),
    )
    .map(AssemblyResult::from)
}

/// Assemble a **multi-file** ca65-HuC6280 program (language-surface U4): as
/// [`assemble_ca65_816_files`] — the same ca65 `.include`/`.incbin` surface,
/// resolution order, and window semantics, over the HuC6280 target. The
/// single-source [`assemble_ca65_huc6280`] is unchanged and rejects both
/// directives.
///
/// # Errors
/// A [`MultiFileError`] carrying the failure *and* the source map (KTD2).
pub fn assemble_ca65_huc6280_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_files(
        &dialects::ca65_walk::Ca65Walk::flat_on(lang198x_ca65::Cpu::HuC6280),
        source,
        input_path,
        loader,
    )
}

/// Assemble rgbasm-syntax SM83 (Game Boy) source into a flat binary at the
/// section's origin — the RGBDS dialect over [`isa::sm83`]. Covers the full
/// documented instruction set, `SECTION`/`db`/`dw`/`ds`/`EQU`, and `.local`
/// labels. Matches `rgbasm` and plain `rgblink` for the emitted bytes;
/// [`assemble_rgbasm_files_with`] links as `rgblink -t`. Single-source:
/// an `INCLUDE`/`INCBIN` directive is an error here — use
/// [`assemble_rgbasm_files`] for a multi-file program.
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure.
pub fn assemble_rgbasm(source: &str) -> Result<AssemblyResult, AsmError> {
    engine::assemble(source, &dialects::Rgbasm::default()).map(AssemblyResult::from)
}

/// Assemble a **multi-file** rgbasm program (language-surface U4): `source`
/// is the root file's text, `input_path` its name (entry 0 of the file
/// table), and `INCLUDE`/`INCBIN` directives resolve through `loader` — the
/// CLI wires an [`FsLoader`](source::FsLoader) carrying the input's directory
/// and the `-I` search dirs; tests wire a
/// [`MemoryLoader`](source::MemoryLoader) (KTD8). Resolution follows rgbasm's
/// probe-pinned anchor — every relative request, however deeply nested,
/// resolves against the **root input's directory** (rgbasm searches the
/// process cwd, never the including file's directory; the input's directory
/// stands in for the cwd) then the `-I` dirs. State — `DEF` constants
/// feeding `bit`/`rst`/`ds`, the `.local` scope's current global — threads
/// through an include and back out, and `INCBIN`'s offset/length window
/// matches rgbasm exactly (negative values rejected). On success,
/// [`AssemblyResult::files`] holds the `FileId`→path table. The
/// single-source [`assemble_rgbasm`] is unchanged and rejects both
/// directives.
///
/// # Errors
/// A [`MultiFileError`] carrying the failure *and* the source map (file
/// table + include graph) built up to it, so a failure inside an included
/// file can still name its file and chain (KTD2).
pub fn assemble_rgbasm_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_files(&dialects::Rgbasm::default(), source, input_path, loader)
}

/// RGBLINK's options that change where a section may go, for
/// [`assemble_rgbasm_files_with`]: `-t` (`--tiny`).
pub use dialects::rgbasm::Options as RgblinkOptions;

/// Assemble a multi-file rgbasm program, as [`assemble_rgbasm_files`], linked
/// as `rgblink` links it under `options`. With
/// [`tiny`](RgblinkOptions::tiny), ROM0 runs to `$7FFF` and ROMX sections in
/// bank 1 join it, as `rgblink -t` links them; `bytes` stays the linked
/// program without RGBLINK's trailing zero fill, which always runs to 32 KiB.
///
/// # Errors
/// As [`assemble_rgbasm_files`], including a section `rgblink -t` refuses.
pub fn assemble_rgbasm_files_with(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
    options: &RgblinkOptions,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_files(
        &dialects::Rgbasm {
            options: options.clone(),
        },
        source,
        input_path,
        loader,
    )
}

/// Assemble Intel-syntax 8080 source into a flat binary at the `org` — the
/// classic `MOV`/`MVI`/`LXI` mnemonics with radix-suffixed numbers (`42H`),
/// over [`isa::i8080`]. Matches `asl` (`cpu 8080`).
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure.
pub fn assemble_i8080(source: &str) -> Result<AssemblyResult, AsmError> {
    engine::assemble(source, &dialects::I8080).map(AssemblyResult::from)
}

/// Assemble a **multi-file** Intel-8080 program (language-surface U4): `source`
/// is the root file's text, `input_path` its name (entry 0 of the file
/// table), and asl's `include`/`binclude` directives (quoted or bare names)
/// resolve through `loader` — the CLI wires an [`FsLoader`](source::FsLoader)
/// carrying the input's directory and the `-I` search dirs; tests wire a
/// [`MemoryLoader`](source::MemoryLoader) (KTD8). Resolution follows asl's
/// probe-pinned order: the requesting file's **own directory** (no cwd, no
/// root fallback), then the search dirs — and an extensionless `include`
/// request tries `name.inc` before the exact spelling. An `equ` defined
/// inside an include feeds the includer's later lines, and `binclude`'s
/// offset/length window matches asl exactly (strict: negatives and any
/// window past EOF are errors). On success, [`AssemblyResult::files`] holds
/// the `FileId`->path table. The single-source [`assemble_i8080`] is unchanged and
/// rejects both directives.
///
/// # Errors
/// A [`MultiFileError`] carrying the failure *and* the source map (file
/// table + include graph) built up to it, so a failure inside an included
/// file can still name its file and chain (KTD2).
pub fn assemble_i8080_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_files(&dialects::I8080, source, input_path, loader)
}

/// Assemble Motorola-syntax 6800 source into a flat big-endian binary at the
/// `org`, over [`isa::m6800`]. Motorola `$`-hex, `#` immediate, `$nn,X` indexed,
/// direct-vs-extended by size (or a `>`/`<` force). Matches `asl` (`cpu 6800`).
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure.
pub fn assemble_m6800(source: &str) -> Result<AssemblyResult, AsmError> {
    engine::assemble(source, &dialects::M6800).map(AssemblyResult::from)
}

/// Assemble a **multi-file** Motorola-6800 program (language-surface U4): as
/// [`assemble_i8080_files`] — same asl-family `include`/`binclude`
/// resolution semantics (quoted-or-bare names, requester-directory
/// resolution, the `.inc` extension default, state threading through the
/// boundary). The single-source [`assemble_m6800`] is unchanged and rejects
/// both directives.
///
/// # Errors
/// A [`MultiFileError`] carrying the failure *and* the source map (file
/// table + include graph) built up to it, so a failure inside an included
/// file can still name its file and chain (KTD2).
pub fn assemble_m6800_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_files(&dialects::M6800, source, input_path, loader)
}

/// Assemble asl-syntax RCA CDP1802 (COSMAC) source into a flat big-endian binary
/// at the `org`, over [`isa::cdp1802`]. Intel `H`-hex, bare register numbers, and
/// the page-relative short branch. Matches `asl` (`cpu 1802`).
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure.
pub fn assemble_1802(source: &str) -> Result<AssemblyResult, AsmError> {
    engine::assemble(source, &dialects::Cdp1802).map(AssemblyResult::from)
}

/// Assemble a **multi-file** CDP1802 program (language-surface U4): as
/// [`assemble_i8080_files`] — same asl-family `include`/`binclude`
/// resolution semantics (quoted-or-bare names, requester-directory
/// resolution, the `.inc` extension default, state threading through the
/// boundary). The single-source [`assemble_1802`] is unchanged and rejects
/// both directives.
///
/// # Errors
/// A [`MultiFileError`] carrying the failure *and* the source map (file
/// table + include graph) built up to it, so a failure inside an included
/// file can still name its file and chain (KTD2).
pub fn assemble_1802_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_files(&dialects::Cdp1802, source, input_path, loader)
}

/// Assemble asl-syntax Intel 8048 (MCS-48) source into a flat binary at the
/// `org`, over [`isa::i8048`]. Intel `H`-hex; the mode label is the operand
/// template; `JMP`/`CALL` pack the address page into the opcode via the
/// computed-operand seam. Matches `asl` (`cpu 8048`).
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure.
pub fn assemble_8048(source: &str) -> Result<AssemblyResult, AsmError> {
    engine::assemble(source, &dialects::I8048 { romless: false }).map(AssemblyResult::from)
}

/// Assemble a **multi-file** 8048 program (language-surface U4): as
/// [`assemble_i8080_files`] — same asl-family `include`/`binclude`
/// resolution semantics (quoted-or-bare names, requester-directory
/// resolution, the `.inc` extension default, state threading through the
/// boundary). The single-source [`assemble_8048`] is unchanged and rejects
/// both directives.
///
/// # Errors
/// A [`MultiFileError`] carrying the failure *and* the source map (file
/// table + include graph) built up to it, so a failure inside an included
/// file can still name its file and chain (KTD2).
pub fn assemble_8048_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_files(
        &dialects::I8048 { romless: false },
        source,
        input_path,
        loader,
    )
}

/// Assemble asl-syntax ROM-less MCS-48 source (8035/8039/8040 and CMOS kin) into
/// a flat binary at the `org`, over [`isa::i8048`]. Identical to
/// [`assemble_8048`] except the four BUS-port instructions (`ORL`/`ANL BUS,#`,
/// `OUTL BUS,A`, `INS A,BUS`) are rejected — on a ROM-less part the bus fetches
/// external program memory. Matches `asl` (`cpu 8039`).
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure, or a BUS-port instruction.
pub fn assemble_8039(source: &str) -> Result<AssemblyResult, AsmError> {
    engine::assemble(source, &dialects::I8048 { romless: true }).map(AssemblyResult::from)
}

/// Assemble a **multi-file** ROM-less MCS-48 program (language-surface U4): as
/// [`assemble_i8080_files`] — same asl-family `include`/`binclude`
/// resolution semantics (quoted-or-bare names, requester-directory
/// resolution, the `.inc` extension default, state threading through the
/// boundary). The single-source [`assemble_8039`] is unchanged and rejects
/// both directives.
///
/// # Errors
/// A [`MultiFileError`] carrying the failure *and* the source map (file
/// table + include graph) built up to it, so a failure inside an included
/// file can still name its file and chain (KTD2).
pub fn assemble_8039_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_files(
        &dialects::I8048 { romless: true },
        source,
        input_path,
        loader,
    )
}

/// Assemble asl-syntax National SC/MP (INS8060) source into a flat binary at the
/// `org`, over [`isa::scmp`]. C-style numbers (`0x..` hex); `disp(ptr)` /
/// `@disp(ptr)` memory references (the literal `e` selects the E-register
/// index), pointer-exchange, and immediate forms. Matches `asl` (`cpu SC/MP`).
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure.
pub fn assemble_scmp(source: &str) -> Result<AssemblyResult, AsmError> {
    engine::assemble(source, &dialects::Scmp).map(AssemblyResult::from)
}

/// Assemble a **multi-file** SC/MP program (language-surface U4): as
/// [`assemble_i8080_files`] — same asl-family `include`/`binclude`
/// resolution semantics (quoted-or-bare names, requester-directory
/// resolution, the `.inc` extension default, state threading through the
/// boundary). The single-source [`assemble_scmp`] is unchanged and rejects
/// both directives.
///
/// # Errors
/// A [`MultiFileError`] carrying the failure *and* the source map (file
/// table + include graph) built up to it, so a failure inside an included
/// file can still name its file and chain (KTD2).
pub fn assemble_scmp_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_files(&dialects::Scmp, source, input_path, loader)
}

/// Assemble asl-syntax Fairchild F8 (3850) source into a flat binary at the
/// `org`, over [`isa::f8`]. Intel `H`-suffix numbers; scratchpad register forms
/// (`S`/`I`/`D` = 12/13/14), 4-bit immediate loads/ports, big-endian 16-bit
/// addresses, and relative branches (measured from the offset byte, emitted via
/// the computed-operand seam). Matches `asl` (`cpu F3850`).
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure.
pub fn assemble_f8(source: &str) -> Result<AssemblyResult, AsmError> {
    engine::assemble(source, &dialects::F8).map(AssemblyResult::from)
}

/// Assemble a **multi-file** F8 program (language-surface U4): as
/// [`assemble_i8080_files`] — same asl-family `include`/`binclude`
/// resolution semantics (quoted-or-bare names, requester-directory
/// resolution, the `.inc` extension default, state threading through the
/// boundary). The single-source [`assemble_f8`] is unchanged and rejects
/// both directives.
///
/// # Errors
/// A [`MultiFileError`] carrying the failure *and* the source map (file
/// table + include graph) built up to it, so a failure inside an included
/// file can still name its file and chain (KTD2).
pub fn assemble_f8_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_files(&dialects::F8, source, input_path, loader)
}

/// Assemble asl-syntax Signetics 2650 source into a flat binary at the `org`,
/// over [`isa::s2650`]. `$`-hex; the `mnemonic,reg`/`mnemonic,cc` comma syntax;
/// register / immediate / 7-bit relative (indirect `*`) / 15-bit absolute
/// (indirect + `,r3` indexing) addressing, the relative and absolute forms via
/// the computed-operand seam. Matches `asl` (`cpu 2650`).
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure.
pub fn assemble_2650(source: &str) -> Result<AssemblyResult, AsmError> {
    engine::assemble(source, &dialects::S2650).map(AssemblyResult::from)
}

/// Assemble a **multi-file** 2650 program (language-surface U4): as
/// [`assemble_i8080_files`] — same asl-family `include`/`binclude`
/// resolution semantics (quoted-or-bare names, requester-directory
/// resolution, the `.inc` extension default, state threading through the
/// boundary). The single-source [`assemble_2650`] is unchanged and rejects
/// both directives.
///
/// # Errors
/// A [`MultiFileError`] carrying the failure *and* the source map (file
/// table + include graph) built up to it, so a failure inside an included
/// file can still name its file and chain (KTD2).
pub fn assemble_2650_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_files(&dialects::S2650, source, input_path, loader)
}

/// Assemble asl-syntax TI TMS7000 source into a flat binary at the `org`, over
/// [`isa::tms7000`]. Intel `H`-hex; operands classified by prefix (`A`/`B`,
/// `%n` immediate, `Rn` register file, `Pn` peripheral, `@nnnn` direct, `*Rn`
/// indirect, `@nnnn(B)` indexed). Standard 8-bit relative jumps; `TRAP n`
/// encodes as `0xFF - n`. Matches `asl` (`cpu TMS70C00`).
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure.
pub fn assemble_tms7000(source: &str) -> Result<AssemblyResult, AsmError> {
    engine::assemble(source, &dialects::Tms7000).map(AssemblyResult::from)
}

/// Assemble a **multi-file** TMS7000 program (language-surface U4): as
/// [`assemble_i8080_files`] — same asl-family `include`/`binclude`
/// resolution semantics (quoted-or-bare names, requester-directory
/// resolution, the `.inc` extension default, state threading through the
/// boundary). The single-source [`assemble_tms7000`] is unchanged and
/// rejects both directives.
///
/// # Errors
/// A [`MultiFileError`] carrying the failure *and* the source map (file
/// table + include graph) built up to it, so a failure inside an included
/// file can still name its file and chain (KTD2).
pub fn assemble_tms7000_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_files(&dialects::Tms7000, source, input_path, loader)
}

/// Assemble asl-syntax DEC PDP-11 source into a flat **little-endian** binary at
/// the `org`, over [`isa::pdp11`]. Decimal-default numbers (`0x` hex), registers
/// `r0`–`r7` (`sp`/`pc`), and the eight addressing modes (`Rn`, `(Rn)`, `(Rn)+`,
/// `@(Rn)+`, `-(Rn)`, `@-(Rn)`, `X(Rn)`, `@X(Rn)`, plus `#n`, `@#n`, and
/// PC-relative `addr`/`@addr`). Covers the integer instruction set including EIS
/// and the J-11 additions; the FP11 floating-point set is out of scope. Matches
/// `asl` (`cpu MICROPDP-11/93`).
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure.
pub fn assemble_pdp11(source: &str) -> Result<AssemblyResult, AsmError> {
    engine::assemble(source, &dialects::Pdp11).map(AssemblyResult::from)
}

/// Assemble a **multi-file** PDP-11 program (language-surface U4): as
/// [`assemble_i8080_files`] — same asl-family `include`/`binclude`
/// resolution semantics (quoted-or-bare names, requester-directory
/// resolution, the `.inc` extension default, state threading through the
/// boundary). The single-source [`assemble_pdp11`] is unchanged and rejects
/// both directives.
///
/// # Errors
/// A [`MultiFileError`] carrying the failure *and* the source map (file
/// table + include graph) built up to it, so a failure inside an included
/// file can still name its file and chain (KTD2).
pub fn assemble_pdp11_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_files(&dialects::Pdp11, source, input_path, loader)
}

/// Assemble asl-syntax GI CP1610 source (the Mattel Intellivision CPU) into a
/// flat **big-endian** binary at the `org`, over [`isa::cp1610`] — one 16-bit
/// word per 10-bit decle. Intel `h`-hex, registers `r0`–`r7`, jzIntv / as1600
/// mnemonics. Built as sweep-verified increments; **increment 1** covers the
/// single-decle register / implied groups. Matches `asl` (`cpu CP-1600`).
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure.
pub fn assemble_cp1610(source: &str) -> Result<AssemblyResult, AsmError> {
    engine::assemble(source, &dialects::Cp1610::plain()).map(AssemblyResult::from)
}

/// [`assemble_cp1610`] for a program that runs on `machine`: its cycle
/// figures, and any `cycles(label) <=` budget, include the machine's memory
/// wait cycles. The bytes are the same.
///
/// ```
/// use asm198x::machine198x::intellivision;
/// // The Intellivision never makes the CP1610 wait, so MVI is GI's 10.
/// let on = asm198x::assemble_cp1610_on(" org 5000h\n mvi 0100h,r1\n", &intellivision::MEMORY_TIMING).unwrap();
/// assert_eq!(on.debug.cycles[0].range(), (10, Some(10)));
/// assert_eq!(on.debug.cycle_machine.as_deref(), Some("intellivision"));
/// ```
///
/// # Errors
/// As [`assemble_cp1610`].
pub fn assemble_cp1610_on(
    source: &str,
    machine: &'static machine198x::MemoryTiming,
) -> Result<AssemblyResult, AsmError> {
    engine::assemble(source, &dialects::Cp1610::on(machine)).map(AssemblyResult::from)
}

/// Assemble a **multi-file** CP1610 program (language-surface U4): as
/// [`assemble_i8080_files`] (the other asl-chip `*_files` entries — asl's
/// quoted-or-bare `include`/`binclude`, requester-directory resolution, the
/// `.inc` extension default, state threading through the boundary), with
/// the CP1610's probe-pinned
/// `binclude` accounting: offset/length count **bytes**, and an N-byte
/// window occupies N **decles** — the image carries the N raw file bytes
/// followed by N zero bytes, exactly as `asl` (`cpu CP-1600`) + p2bin lay it
/// down (an odd byte count is legal, not padded to a decle boundary and not
/// packed two-per-decle). The single-source [`assemble_cp1610`] is unchanged
/// and rejects both directives.
///
/// # Errors
/// A [`MultiFileError`] carrying the failure *and* the source map (file
/// table + include graph) built up to it, so a failure inside an included
/// file can still name its file and chain (KTD2).
pub fn assemble_cp1610_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_files(&dialects::Cp1610::plain(), source, input_path, loader)
}

/// [`assemble_cp1610_files`] for a program that runs on `machine`, as
/// [`assemble_cp1610_on`].
///
/// # Errors
/// As [`assemble_cp1610_files`].
pub fn assemble_cp1610_files_on(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
    machine: &'static machine198x::MemoryTiming,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_files(&dialects::Cp1610::on(machine), source, input_path, loader)
}

/// Assemble asl-syntax TI TMS9900 source into a flat **big-endian** binary at
/// the `org`, over [`isa::tms9900`]. Intel `h`-hex, registers `r0`–`r15`, and
/// the general-addressing modes (`Rn`, `*Rn`, `@addr`, `@addr(Rn)`, `*Rn+`).
/// Covers the base TMS9900 integer set (the TI-99/4A CPU); the TMS9995 /
/// TMS99105 supersets are out of scope. Matches `asl` (`cpu TMS9900`).
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure.
pub fn assemble_tms9900(source: &str) -> Result<AssemblyResult, AsmError> {
    engine::assemble(source, &dialects::Tms9900::plain()).map(AssemblyResult::from)
}

/// [`assemble_tms9900`] for a program that runs on `machine`: its cycle
/// figures, and any `cycles(label) <=` budget, include the machine's memory
/// wait states. The bytes are the same.
///
/// ```
/// use asm198x::machine198x::ti99_4a;
/// // MOV R1,R2 is 14 clock cycles. From cartridge ROM its fetch takes at
/// // least 4 wait states, and its three workspace accesses up to the
/// // machine's most, which a slow device leaves open.
/// let plain = asm198x::assemble_tms9900(" org 6000h\n mov r1,r2\n").unwrap();
/// let on = asm198x::assemble_tms9900_on(" org 6000h\n mov r1,r2\n", &ti99_4a::MEMORY_TIMING).unwrap();
/// assert_eq!(plain.bytes, on.bytes);
/// assert_eq!(plain.debug.cycles[0].range(), (14, Some(14)));
/// assert_eq!(on.debug.cycles[0].range(), (18, None));
/// assert_eq!(on.debug.cycle_machine.as_deref(), Some("ti-99-4a"));
/// ```
///
/// # Errors
/// As [`assemble_tms9900`].
pub fn assemble_tms9900_on(
    source: &str,
    machine: &'static machine198x::MemoryTiming,
) -> Result<AssemblyResult, AsmError> {
    engine::assemble(source, &dialects::Tms9900::on(machine)).map(AssemblyResult::from)
}

/// Assemble a **multi-file** TMS9900 program (language-surface U4): as
/// [`assemble_i8080_files`] — same asl-family `include`/`binclude`
/// resolution semantics (quoted-or-bare names, requester-directory
/// resolution, the `.inc` extension default, state threading through the
/// boundary). The single-source [`assemble_tms9900`] is unchanged and
/// rejects both directives.
///
/// # Errors
/// A [`MultiFileError`] carrying the failure *and* the source map (file
/// table + include graph) built up to it, so a failure inside an included
/// file can still name its file and chain (KTD2).
pub fn assemble_tms9900_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_files(&dialects::Tms9900::plain(), source, input_path, loader)
}

/// [`assemble_tms9900_files`] for a program that runs on `machine`, as
/// [`assemble_tms9900_on`].
///
/// # Errors
/// As [`assemble_tms9900_files`].
pub fn assemble_tms9900_files_on(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
    machine: &'static machine198x::MemoryTiming,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_files(&dialects::Tms9900::on(machine), source, input_path, loader)
}

/// Assemble asl-syntax Zilog Z8000 (non-segmented Z8002) source into a flat
/// **big-endian** binary at the `org`, over [`isa::z8000`]. Intel `h`-hex, word
/// registers `r0`–`r15`, byte `rh`/`rl`. Built as sweep-verified increments;
/// **increment 1** covers the dyadic arithmetic / logic / load family across the
/// register, immediate, indirect, direct, and indexed modes. Matches `asl`
/// (`cpu Z8002`).
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure.
pub fn assemble_z8000(source: &str) -> Result<AssemblyResult, AsmError> {
    engine::assemble(source, &dialects::Z8000 { seg: false }).map(AssemblyResult::from)
}

/// Assemble a **multi-file** Z8000 (Z8002) program (language-surface U4): as
/// [`assemble_i8080_files`] — same asl-family `include`/`binclude`
/// resolution semantics (quoted-or-bare names, requester-directory
/// resolution, the `.inc` extension default, state threading through the
/// boundary). The single-source [`assemble_z8000`] is unchanged and rejects
/// both directives.
///
/// # Errors
/// A [`MultiFileError`] carrying the failure *and* the source map (file
/// table + include graph) built up to it, so a failure inside an included
/// file can still name its file and chain (KTD2).
pub fn assemble_z8000_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_files(&dialects::Z8000 { seg: false }, source, input_path, loader)
}

/// Assemble `asl`-syntax **segmented Z8001** source into a flat big-endian
/// binary. Like [`assemble_z8000`] but with segmented memory operands
/// (`<<seg>>offset` direct/indexed addresses, `@RRn` long-pair pointers).
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure.
pub fn assemble_z8001(source: &str) -> Result<AssemblyResult, AsmError> {
    engine::assemble(source, &dialects::Z8000 { seg: true }).map(AssemblyResult::from)
}

/// Assemble a **multi-file** segmented Z8001 program (language-surface U4):
/// as [`assemble_i8080_files`] — same asl-family `include`/`binclude`
/// resolution semantics (quoted-or-bare names, requester-directory
/// resolution, the `.inc` extension default, state threading through the
/// boundary). The single-source [`assemble_z8001`] is unchanged and rejects
/// both directives.
///
/// # Errors
/// A [`MultiFileError`] carrying the failure *and* the source map (file
/// table + include graph) built up to it, so a failure inside an included
/// file can still name its file and chain (KTD2).
pub fn assemble_z8001_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_files(&dialects::Z8000 { seg: true }, source, input_path, loader)
}

pub use dialects::lwasm::timestamp::Timestamp as LwasmTimestamp;

/// The UTC build timestamp SjASMPlus's `__DATE__` and `__TIME__` give, for
/// [`assemble_sjasmplus_bytes_with_timestamp`]. It is the one lwasm takes.
pub use dialects::lwasm::timestamp::Timestamp as SjasmplusTimestamp;

/// Assemble lwasm-syntax 6809 source into a flat big-endian binary — matching
/// `lwasm --6809 --raw`. Covers every addressing mode the 6809 has — inherent,
/// immediate, direct, extended, relative (short and long), and indexed in all
/// its forms with the indirect ones — and the register-list operations.
/// Single-source: an `include`/`use`/`includebin` directive is an error here —
/// use [`assemble_lwasm_files`] for a multi-file program.
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure.
pub fn assemble_lwasm(source: &str) -> Result<AssemblyResult, AsmError> {
    assemble_lwasm_with_timestamp(source, None)
}

/// Assemble lwasm source with a caller-supplied UTC timestamp for `dtb` and
/// `dts`. Reaching either directive without a timestamp is an error.
///
/// # Errors
/// Returns an [`AsmError`] on assembly failure.
pub fn assemble_lwasm_with_timestamp(
    source: &str,
    timestamp: Option<LwasmTimestamp>,
) -> Result<AssemblyResult, AsmError> {
    engine::assemble(source, &dialects::Lwasm(timestamp)).map(AssemblyResult::from)
}

/// Assemble a **multi-file** lwasm program (language-surface U4): `source` is
/// the root file's text, `input_path` its name (entry 0 of the file table),
/// and `include`/`use` (both spellings, quoted or bare names) and
/// `includebin "file"[,offset[,length]]` directives resolve through `loader`
/// — the CLI wires an [`FsLoader`](source::FsLoader) carrying the input's
/// directory and the `-I` search dirs; tests wire a
/// [`MemoryLoader`](source::MemoryLoader) (KTD8). Resolution follows lwasm's
/// probe-pinned order — the **requesting file's own directory**, then the
/// `-I` dirs (no cwd, no root fallback, no ancestor hops). An `equ` defined
/// inside an include feeds the includer's later direct-vs-extended selection,
/// and `includebin`'s window matches lwasm exactly (a negative offset counts
/// back from EOF). On success, [`AssemblyResult::files`] holds the
/// `FileId`→path table. The single-source [`assemble_lwasm`] is unchanged
/// and rejects the directives.
///
/// # Errors
/// A [`MultiFileError`] carrying the failure *and* the source map (file
/// table + include graph) built up to it, so a failure inside an included
/// file can still name its file and chain (KTD2).
pub fn assemble_lwasm_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_lwasm_files_with_timestamp(source, input_path, loader, None)
}

/// Assemble lwasm with includes and a caller-supplied UTC timestamp for
/// `dtb` and `dts`. The same timestamp applies to every source file.
///
/// # Errors
/// Returns a [`MultiFileError`] on assembly failure, including a live date
/// directive without a timestamp.
pub fn assemble_lwasm_files_with_timestamp(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
    timestamp: Option<LwasmTimestamp>,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_files(&dialects::Lwasm(timestamp), source, input_path, loader)
}

/// Assemble PasmoNext 0.1.3 source into a flat binary for a **plain Z80**:
/// as PasmoNext does, except that the Z80N's instructions are refused, as
/// Asm198x's own target check. PasmoNext itself always takes them. Despite
/// its name, this is not Julian Albo's Pasmo, which Asm198x does not
/// assemble yet.
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure.
pub fn assemble_pasmo(source: &str) -> Result<AssemblyResult, AsmError> {
    engine::assemble(
        source,
        &dialects::Pasmo {
            z80n: false,
            options: dialects::pasmo_walk::Options::default(),
        },
    )
    .map(AssemblyResult::from)
}

/// Assemble PasmoNext 0.1.3 source for the **ZX Spectrum Next (Z80N)**, as
/// PasmoNext does: it always takes the Z80N's instructions.
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure.
pub fn assemble_pasmonext(source: &str) -> Result<AssemblyResult, AsmError> {
    engine::assemble(
        source,
        &dialects::Pasmo {
            z80n: true,
            options: dialects::pasmo_walk::Options::default(),
        },
    )
    .map(AssemblyResult::from)
}

/// PasmoNext 0.1.3's options that change what its source means, for
/// [`assemble_pasmo_files_with`]: `--equ`, `--nocase`, `--alocal`,
/// `--bracket`, `--w8080` and `--pass3`.
pub use dialects::pasmo_walk::Options as PasmoNextOptions;

/// Assemble a multi-file PasmoNext 0.1.3 program, as
/// [`assemble_pasmo_files`] or, with `z80n`, [`assemble_pasmonext_files`],
/// under PasmoNext's command-line `options`. Each `--equ` text is recorded
/// in the source map as a line of `<command-line --equ>`, so an error in one
/// is reported there rather than in the program.
///
/// # Errors
/// As [`assemble_pasmo_files`], including an `--equ` text PasmoNext refuses.
pub fn assemble_pasmo_files_with(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
    z80n: bool,
    options: &PasmoNextOptions,
) -> Result<AssemblyResult, MultiFileError> {
    let mut map = new_source_map(input_path, source);
    map.set_prelude(&options.predefined.join("\n"));
    assemble_mapped_files(
        &dialects::Pasmo {
            z80n,
            options: options.clone(),
        },
        map,
        loader,
    )
}

/// Assemble sjasmplus-syntax Z80 source targeting a plain Z80. Single-source:
/// an `include` directive is an error here — use
/// [`assemble_sjasmplus_files`] for a multi-file program.
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure.
pub fn assemble_sjasmplus(source: &str) -> Result<AssemblyResult, AsmError> {
    engine::assemble(
        source,
        &dialects::Sjasmplus {
            z80n: false,
            lang198x: true,
            raw: true,
            settled: Default::default(),
            timestamp: None,
        },
    )
    .map(AssemblyResult::from)
    .map_err(sjasmplus_error)
}

/// Gives a temporary label that is not there the words SjASMPlus uses. The
/// walk names each definition of label `1` `1:n`, counting from 1, so a
/// reference to `1:0` looked back and any other looked forward.
fn sjasmplus_error(mut error: AsmError) -> AsmError {
    let missing = error
        .message
        .strip_prefix("undefined symbol `")
        .and_then(|rest| rest.strip_suffix('`'));
    if let Some((number, n)) = missing.and_then(|name| name.split_once(':')) {
        let way = if n == "0" { 'B' } else { 'F' };
        error.message = format!("Temporary label not found: {number}{way}");
    }
    error
}

/// The failure shape of the include-capable entry points (language-surface
/// U2, KTD2): the assembly error **plus the source map built up to the
/// failure** — its [`file_table`](source::SourceMap::file_table) resolves the
/// error span's `FileId` and its
/// [`include_chain`](source::SourceMap::include_chain) yields the
/// `included from` notes. An error inside an included file is a failure-path
/// scenario, so the table must survive an `Err`; this type is where it rides.
#[derive(Debug)]
pub struct MultiFileError {
    /// The underlying assembly failure; its span's `FileId` indexes
    /// [`source_map`](Self::source_map)'s file table.
    pub error: AsmError,
    /// Every file loaded before the failure: the `FileId` table and the
    /// include graph. Boxed to keep the `Err` variant lean on the happy path
    /// (clippy `result_large_err`); methods read through the box unchanged.
    pub source_map: Box<source::SourceMap>,
}

impl std::fmt::Display for MultiFileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.error.fmt(f)
    }
}

impl std::error::Error for MultiFileError {}

/// The shared body of the include-capable entry points: root at `FileId(0)`,
/// includes resolved through `loader`, and the file table populated on
/// success — or carried on the error (KTD2).
fn assemble_files(
    dialect: &dyn dialect::Dialect,
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_mapped_files(dialect, new_source_map(input_path, source), loader)
}

fn assemble_mapped_files(
    dialect: &dyn dialect::Dialect,
    mut map: source::SourceMap,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    match engine::assemble_multi(&mut map, loader, dialect) {
        Ok(assembly) => {
            let mut result = AssemblyResult::from(assembly);
            result.files = map.file_table();
            Ok(result)
        }
        Err(error) => Err(MultiFileError {
            error,
            source_map: Box::new(map),
        }),
    }
}

/// Assemble a **multi-file** sjasmplus program (language-surface U2):
/// `source` is the root file's text, `input_path` its name (entry 0 of the
/// file table), and `INCLUDE` directives resolve through `loader` — the CLI
/// wires an [`FsLoader`](source::FsLoader) carrying the input's directory and
/// the `-I` search dirs; tests wire a [`MemoryLoader`](source::MemoryLoader)
/// (KTD8). On success, [`AssemblyResult::files`] holds the `FileId`→path
/// table. The single-source [`assemble_sjasmplus`] is unchanged and rejects
/// includes.
///
/// # Errors
/// A [`MultiFileError`] carrying the failure *and* the source map (file
/// table + include graph) built up to it, so a failure inside an included
/// file can still name its file and chain (KTD2).
pub fn assemble_sjasmplus_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_sjasmplus_bytes(source.as_bytes(), input_path, loader)
}

/// As [`assemble_sjasmplus_files`], targeting the ZX Spectrum Next (Z80N).
///
/// # Errors
/// As [`assemble_sjasmplus_files`].
pub fn assemble_sjasmplus_next_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_sjasmplus_next_bytes(source.as_bytes(), input_path, loader)
}

/// [`assemble_sjasmplus_files`] for a program read from `bytes`, as SjASMPlus
/// reads source: as bytes, which need not be UTF-8. A string holds the bytes
/// it was written with, so `"é"` is $E9 in a Latin-1 file and $C3 $A9 in a
/// UTF-8 one, and included files are read as bytes too. Messages and listings
/// show a file as UTF-8 when it is.
///
/// # Errors
/// As [`assemble_sjasmplus_files`], and a file that starts with a UTF-16 or
/// UTF-32 byte order mark is refused, as SjASMPlus refuses it.
pub fn assemble_sjasmplus_bytes(
    bytes: &[u8],
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    sjasmplus_from_bytes(bytes, input_path, loader, (false, true), None)
}

/// As [`assemble_sjasmplus_bytes`], targeting the ZX Spectrum Next (Z80N).
///
/// # Errors
/// As [`assemble_sjasmplus_bytes`].
pub fn assemble_sjasmplus_next_bytes(
    bytes: &[u8],
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    sjasmplus_from_bytes(bytes, input_path, loader, (true, true), None)
}

/// As [`assemble_sjasmplus_bytes`], or [`assemble_sjasmplus_next_bytes`] when
/// `z80n` is set, with the date and time `__DATE__` and `__TIME__` give. The
/// other entry points leave both undefined: the library reads no clock.
///
/// # Errors
/// As [`assemble_sjasmplus_bytes`].
pub fn assemble_sjasmplus_bytes_with_timestamp(
    bytes: &[u8],
    input_path: &str,
    loader: &dyn source::SourceLoader,
    z80n: bool,
    timestamp: Option<SjasmplusTimestamp>,
) -> Result<AssemblyResult, MultiFileError> {
    sjasmplus_from_bytes(bytes, input_path, loader, (z80n, true), timestamp)
}

fn sjasmplus_from_bytes(
    bytes: &[u8],
    input_path: &str,
    loader: &dyn source::SourceLoader,
    (z80n, raw): (bool, bool),
    timestamp: Option<SjasmplusTimestamp>,
) -> Result<AssemblyResult, MultiFileError> {
    let dialect = dialects::Sjasmplus {
        z80n,
        lang198x: true,
        raw,
        settled: Default::default(),
        timestamp,
    };
    source_map_from_bytes(&dialect, input_path, bytes.to_vec())
        .map_err(|error| MultiFileError {
            error,
            source_map: Box::new(source::SourceMap::from_bytes(input_path, bytes.to_vec())),
        })
        .and_then(|map| assemble_mapped_files(&dialect, map, loader))
        .map_err(|mut failed| {
            failed.error = sjasmplus_error(failed.error);
            failed
        })
}

/// Assemble a **multi-file** pasmo program (language-surface U3): as
/// [`assemble_sjasmplus_files`], but pasmo's multi-file surface today is only
/// the plain `incbin "file"` (probe-pinned — the reference has no
/// offset/length tail; its `include` lands in U4), resolved through `loader`'s
/// binary path. The single-source [`assemble_pasmo`] is unchanged and rejects
/// an `incbin` with a pointer here.
///
/// # Errors
/// A [`MultiFileError`] carrying the failure *and* the source map (KTD2).
pub fn assemble_pasmo_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_files(
        &dialects::Pasmo {
            z80n: false,
            options: dialects::pasmo_walk::Options::default(),
        },
        source,
        input_path,
        loader,
    )
}

/// As [`assemble_pasmo_files`], targeting the ZX Spectrum Next (Z80N) — what
/// `pasmonext` does.
///
/// # Errors
/// As [`assemble_pasmo_files`].
pub fn assemble_pasmonext_files(
    source: &str,
    input_path: &str,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    assemble_files(
        &dialects::Pasmo {
            z80n: true,
            options: dialects::pasmo_walk::Options::default(),
        },
        source,
        input_path,
        loader,
    )
}

/// Assemble sjasmplus-syntax Z80 source targeting the ZX Spectrum Next (Z80N).
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse, range, or
/// symbol-resolution failure.
pub fn assemble_sjasmplus_next(source: &str) -> Result<AssemblyResult, AsmError> {
    engine::assemble(
        source,
        &dialects::Sjasmplus {
            z80n: true,
            lang198x: true,
            raw: true,
            settled: Default::default(),
            timestamp: None,
        },
    )
    .map(AssemblyResult::from)
    .map_err(sjasmplus_error)
}

/// Assemble SjASMPlus source through Lang198x's front end
/// (`lang198x-z80-asm`) and the SjASMPlus walk, as the gate that compares
/// them with every verdict does.
/// `z80n` selects the Spectrum Next's instructions, as
/// [`assemble_sjasmplus_next`] does. `raw` assembles as SjASMPlus does when
/// given `--raw`: only then does an `ORG` that jumps after bytes are
/// written warn that the file skips them.
///
/// Not a stable interface. Both this and [`assemble_sjasmplus`] take this
/// path now; the gate still needs this one to assemble without `raw`.
///
/// # Errors
/// Returns an [`AsmError`] on anything SjASMPlus 1.24.0 rejects, or that the
/// new front end does not assemble yet.
#[doc(hidden)]
pub fn assemble_sjasmplus_lang198x(
    source: &str,
    z80n: bool,
    raw: bool,
) -> Result<AssemblyResult, AsmError> {
    engine::assemble(
        source,
        &dialects::Sjasmplus {
            z80n,
            lang198x: true,
            raw,
            settled: Default::default(),
            timestamp: None,
        },
    )
    .map(AssemblyResult::from)
    .map_err(sjasmplus_error)
}

/// As [`assemble_sjasmplus_lang198x`], for a program that reads other files:
/// `INCLUDE` and `INCBIN` resolve through `loader`, from `input_path`, the
/// root's name.
///
/// Not a stable interface. Both this and [`assemble_sjasmplus`] take this
/// path now; the gate still needs this one to assemble without `raw`.
///
/// # Errors
/// Returns a [`MultiFileError`] on anything SjASMPlus 1.24.0 rejects, or
/// that the new front end does not assemble yet.
#[doc(hidden)]
pub fn assemble_sjasmplus_lang198x_files(
    source: &str,
    input_path: &str,
    z80n: bool,
    raw: bool,
    loader: &dyn source::SourceLoader,
) -> Result<AssemblyResult, MultiFileError> {
    sjasmplus_from_bytes(source.as_bytes(), input_path, loader, (z80n, raw), None)
}

/// Format PasmoNext 0.1.3 source (`asm198x fmt`), with Lang198x's
/// formatter, `lang198x_z80_asm::format`. It never adds, removes or reorders
/// lines: a label moves to column 1, a statement to column 9 and a trailing
/// comment to column 33, each kept as written, and comment-only lines,
/// unreadable lines and macro bodies are kept as written. PasmoNext
/// assembles the result to the same bytes and symbols, and formatting it
/// again changes nothing.
///
/// # Errors
/// Returns an [`AsmError`] only for source too long to parse.
pub fn format_pasmo(source: &str) -> Result<String, AsmError> {
    lang198x_z80_asm::format(source, lang198x_z80_asm::Profile::PASMONEXT_0_1_3)
        .map_err(|_| AsmError::new(0, "the source is too long to format"))
}

/// Format source for the `pasmonext` dialect, as [`format_pasmo`]: the
/// Z80N's instructions do not change how a line is laid out.
///
/// # Errors
/// As [`format_pasmo`].
pub fn format_pasmonext(source: &str) -> Result<String, AsmError> {
    format_pasmo(source)
}

/// Format sjasmplus-syntax Z80 source — see [`format_pasmo`].
///
/// # Errors
/// Returns an [`AsmError`] on any parse failure.
pub fn format_sjasmplus(source: &str) -> Result<String, AsmError> {
    format_ast(
        &dialects::Sjasmplus {
            z80n: false,
            lang198x: false,
            raw: false,
            settled: Default::default(),
            timestamp: None,
        },
        source,
    )
}

/// Format sjasmplus-syntax (Z80N) source — see [`format_pasmo`].
///
/// # Errors
/// Returns an [`AsmError`] on any parse failure.
pub fn format_sjasmplus_next(source: &str) -> Result<String, AsmError> {
    format_ast(
        &dialects::Sjasmplus {
            z80n: true,
            lang198x: false,
            raw: false,
            settled: Default::default(),
            timestamp: None,
        },
        source,
    )
}

/// Format Intel-syntax 8080 source (`asm198x fmt --cpu 8080`): parse into the
/// semantic AST and emit canonical same-dialect source — labels at column 0,
/// operations indented, comments preserved in position, radix-suffixed operand
/// spelling untouched. The result assembles byte-identical to the input and is
/// idempotent (U6 extends the U5 formatter to the first fixed-slot CPU).
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse failure.
pub fn format_i8080(source: &str) -> Result<String, AsmError> {
    format_ast(&dialects::I8080, source)
}

/// Reformat Intel 8048 (MCS-48) source to canonical layout (the `--fmt`
/// formatter). Reassembles byte-identical to the input.
///
/// # Errors
/// Returns an [`AsmError`] on any parse failure.
pub fn format_8048(source: &str) -> Result<String, AsmError> {
    format_ast(&dialects::I8048 { romless: false }, source)
}

/// As [`format_8048`], for the ROM-less MCS-48 parts (8035/8039/8040): the four
/// BUS-port instructions are rejected, matching assembly.
///
/// # Errors
/// Returns an [`AsmError`] on any parse failure.
pub fn format_8039(source: &str) -> Result<String, AsmError> {
    format_ast(&dialects::I8048 { romless: true }, source)
}

/// Reformat Fairchild F8 (3850) source to canonical layout (the `--fmt`
/// formatter). Reassembles byte-identical to the input.
///
/// # Errors
/// Returns an [`AsmError`] on any parse failure.
pub fn format_f8(source: &str) -> Result<String, AsmError> {
    format_ast(&dialects::F8, source)
}

/// Reformat Signetics 2650 source to canonical layout (the `--fmt` formatter).
/// Reassembles byte-identical to the input.
///
/// # Errors
/// Returns an [`AsmError`] on any parse failure.
pub fn format_2650(source: &str) -> Result<String, AsmError> {
    format_ast(&dialects::S2650, source)
}

/// Reformat TI TMS7000 source to canonical layout (the `--fmt` formatter).
/// Reassembles byte-identical to the input.
///
/// # Errors
/// Returns an [`AsmError`] on any parse failure.
pub fn format_tms7000(source: &str) -> Result<String, AsmError> {
    format_ast(&dialects::Tms7000, source)
}

/// Reformat ca65-syntax 65816 source to canonical layout (the `--fmt`
/// formatter). Reassembles byte-identical to the input — the `.a8`/`.a16` width
/// directives are preserved, so width-dependent immediates round-trip.
///
/// # Errors
/// Returns an [`AsmError`] on any parse failure.
pub fn format_ca65_816(source: &str) -> Result<String, AsmError> {
    let profile = lang198x_ca65::Profile::CA65_2_19_6502.with_cpu(lang198x_ca65::Cpu::Wdc65816);
    lang198x_ca65::format(source, profile)
        .map_err(|_| AsmError::new(0, "the source is too long to format"))
}

/// Reformat ca65-syntax HuC6280 source with Lang198x's ca65 formatter, as
/// [`format_ca65`] does, reading the HuC6280's mnemonics and registers.
///
/// # Errors
/// Returns an [`AsmError`] if the source is too long to format.
pub fn format_ca65_huc6280(source: &str) -> Result<String, AsmError> {
    let profile = lang198x_ca65::Profile::CA65_2_19_6502.with_cpu(lang198x_ca65::Cpu::HuC6280);
    lang198x_ca65::format(source, profile)
        .map_err(|_| AsmError::new(0, "the source is too long to format"))
}

/// Reformat asl-syntax PDP-11 source to canonical layout (the `--fmt`
/// formatter). Reassembles byte-identical to the input — the first field-packed
/// CPU to route through the AST formatter.
///
/// # Errors
/// Returns an [`AsmError`] on any parse failure.
pub fn format_pdp11(source: &str) -> Result<String, AsmError> {
    format_ast(&dialects::Pdp11, source)
}

/// Reformat asl-syntax TMS9900 source to canonical layout (the `--fmt`
/// formatter). Reassembles byte-identical to the input.
///
/// # Errors
/// Returns an [`AsmError`] on any parse failure.
pub fn format_tms9900(source: &str) -> Result<String, AsmError> {
    format_ast(&dialects::Tms9900::plain(), source)
}

/// Reformat asl-syntax CP1610 source to canonical layout (the `--fmt`
/// formatter). Reassembles byte-identical to the input — the word-addressed
/// decles and the `SDBD` two-decle immediates round-trip.
///
/// # Errors
/// Returns an [`AsmError`] on any parse failure.
pub fn format_cp1610(source: &str) -> Result<String, AsmError> {
    format_ast(&dialects::Cp1610::plain(), source)
}

/// Reformat asl-syntax Zilog Z8000 (non-segmented Z8002) source to canonical
/// layout (the `--fmt` formatter). Reassembles byte-identical to the input.
///
/// # Errors
/// Returns an [`AsmError`] on any parse failure.
pub fn format_z8000(source: &str) -> Result<String, AsmError> {
    format_ast(&dialects::Z8000 { seg: false }, source)
}

/// Reformat asl-syntax Zilog Z8001 (segmented) source to canonical layout (the
/// `--fmt` formatter). Reassembles byte-identical to the input.
///
/// # Errors
/// Returns an [`AsmError`] on any parse failure.
pub fn format_z8001(source: &str) -> Result<String, AsmError> {
    format_ast(&dialects::Z8000 { seg: true }, source)
}

/// Format Motorola-syntax 6800 source (`asm198x fmt --cpu 6800`): parse into the
/// semantic AST and emit canonical same-dialect source — labels at column 0,
/// operations indented, comments preserved, `$`-hex operand spelling untouched.
/// The result assembles byte-identical to the input and is idempotent (U6).
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse failure.
pub fn format_m6800(source: &str) -> Result<String, AsmError> {
    format_ast(&dialects::M6800, source)
}

/// Format asl-syntax CDP1802 (COSMAC) source (`asm198x fmt --cpu 1802`): parse
/// into the semantic AST and emit canonical same-dialect source — labels at
/// column 0, operations indented, comments preserved, `H`-hex operand spelling
/// untouched. Assembles byte-identical to the input and is idempotent (U6).
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse failure.
pub fn format_1802(source: &str) -> Result<String, AsmError> {
    format_ast(&dialects::Cdp1802, source)
}

/// Format asl-syntax National SC/MP (INS8060) source (`asm198x fmt --cpu scmp`):
/// parse into the semantic AST and emit canonical same-dialect source — labels at
/// column 0, operations indented, comments preserved, C-style operand spelling
/// (`0x..`) untouched. Assembles byte-identical to the input and is idempotent (U6).
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse failure.
pub fn format_scmp(source: &str) -> Result<String, AsmError> {
    format_ast(&dialects::Scmp, source)
}

/// Format rgbasm (RGBDS / Game Boy SM83) source (`asm198x fmt --cpu rgbasm`):
/// parse into the semantic AST and emit canonical same-dialect source — `name:`
/// labels at column 0, operations indented, `SECTION` directives and comments
/// preserved, and scoped `.local` labels re-emitted in source form. Assembles
/// byte-identical to the input and is idempotent (U6).
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse failure.
pub fn format_rgbasm(source: &str) -> Result<String, AsmError> {
    format_ast(&dialects::Rgbasm::default(), source)
}

/// Format lwasm (Motorola 6809) source (`asm198x fmt --cpu 6809`): parse into the
/// semantic AST and emit canonical same-dialect source — labels at column 0,
/// operations indented, comments preserved, operand spelling untouched. The 6809
/// is the first **computed-operand** CPU with a formatter: an instruction's
/// precomputed bytes are held verbatim (`Item::Encoded`) and re-emitted from the
/// node's source, so the result assembles byte-identical and is idempotent (U6).
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse failure.
pub fn format_lwasm(source: &str) -> Result<String, AsmError> {
    format_ast(&dialects::Lwasm(None), source)
}

/// Format ACME (C64 6502) source (`asm198x fmt --cpu acme`): parse into the
/// source-preserving semantic AST and emit the canonical layout — labels at
/// column 0, operations indented, comments repositioned, conditional (`!if`/
/// `!ifdef`/`!ifndef`) blocks canonicalised, and runs of `name = value`
/// constants re-aligned. Operand spelling is preserved; the result assembles
/// byte-identical and is idempotent. See `decisions/formatter-canonical-style.md`.
///
/// # Errors
/// Returns an [`AsmError`] (with source line) on any parse failure.
pub fn format_acme(source: &str) -> Result<String, AsmError> {
    format_ast(&dialects::Acme, source)
}

/// Parse with a dialect's AST front-end and emit canonical source. Errors if the
/// dialect has no formatter yet (no AST front-end).
fn format_ast(dialect: &dyn dialect::Dialect, source: &str) -> Result<String, AsmError> {
    match dialect.parse_ast(source)? {
        Some(program) => Ok(ast::emit(&program, dialect.equ_label_colon())),
        None => Err(AsmError::new(0, "no formatter for this dialect yet")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // End-to-end smoke tests over the public API. The per-dialect behaviour is
    // covered in each dialect module; these just confirm the entry points wire
    // through the engine correctly.

    #[test]
    fn assembles_countdown_loop_via_acme() {
        let source = "\
            ; count down X, storing A across a page\n\
                    *= $0200\n\
            start:  lda #$00\n\
                    ldx #$08\n\
            loop:   sta $0400,x\n\
                    dex\n\
                    bne loop\n\
                    rts\n";
        let a = assemble_acme(source).expect("assembles");
        assert_eq!(a.origin, Some(0x0200));
        assert_eq!(
            a.bytes,
            vec![
                0xA9, 0x00, 0xA2, 0x08, 0x9D, 0x00, 0x04, 0xCA, 0xD0, 0xFA, 0x60
            ]
        );
        assert_eq!(a.symbols.get("start"), Some(&0x0200));
        assert_eq!(a.symbols.get("loop"), Some(&0x0204));
    }

    #[test]
    fn reports_unknown_instruction_with_line() {
        let err = assemble_acme("\n    frob $10\n").expect_err("unknown mnemonic");
        assert_eq!(err.line, 2);
    }

    #[test]
    fn z80_entry_points_wire_through() {
        assert_eq!(
            assemble_pasmo("ld a, 0").expect("pasmo").bytes,
            vec![0x3E, 0x00]
        );
        assert_eq!(
            assemble_sjasmplus(" ld a, 0").expect("sjasm").bytes,
            vec![0x3E, 0x00]
        );
    }

    #[test]
    fn vasm_immediate_ops_are_distinct_and_aliased() {
        // addi/subi/cmpi are their own mnemonics (the $06/$04/$0C encodings).
        assert_eq!(
            assemble_vasm("\tsubi.b #16,d0\n").expect("subi").bytes,
            vec![0x04, 0x00, 0x00, 0x10]
        );
        assert_eq!(
            assemble_vasm("\taddi.w #100,d2\n").expect("addi").bytes,
            vec![0x06, 0x42, 0x00, 0x64]
        );
        // `cmp #imm,<memory>` aliases to cmpi (vasm uses the <ea>,Dn form only
        // for a data-register destination), so the two assemble identically.
        assert_eq!(
            assemble_vasm("\tcmp.w #1,(a0)\n").expect("cmp alias").bytes,
            assemble_vasm("\tcmpi.w #1,(a0)\n").expect("cmpi").bytes,
        );
    }

    #[test]
    fn vasm_refuses_out_of_range_ccr_and_sr_immediates() {
        // vasm 2.0f reports error 2037 for both operands.
        for src in ["\tandi #$1234,ccr\n", "\tandi #$12345,sr\n"] {
            let error = assemble_vasm_warned(src).expect_err(src);
            assert_eq!(error.line, 1);
            assert!(error.message.contains("immediate operand out of range"));
        }

        let r = assemble_vasm_warned("\tandi #$ff,ccr\n\tandi #$ffff,sr\n").expect("ok");
        assert_eq!(r.bytes, [0x02, 0x3c, 0x00, 0xff, 0x02, 0x7c, 0xff, 0xff]);
        assert!(r.warnings.is_empty());
    }

    #[test]
    fn vasm_refuses_out_of_range_immediates() {
        for src in [
            "\tmove.b #$1234,d0\n",
            "\tmoveq #$1FF,d0\n",
            "\taddq.w #9,d0\n",
            "\ttrap #16\n",
        ] {
            let error = assemble_vasm_warned(src).expect_err(src);
            assert!(error.message.contains("out of range"), "{src}");
        }
        let r = assemble_vasm_warned("\tmoveq #5,d0\n\taddq.w #3,d0\n\ttrap #7\n").expect("ok");
        assert!(r.warnings.is_empty());
    }

    // ----- vasm macros (#93) --------------------------------------------
    //
    // Every expectation is a byte string vasm 2.0b produced for the same
    // source, with `-Fbin -no-opt`.

    /// A definition may be written either way round — `name macro` or
    /// ` macro name` — where lwasm takes only the first.
    #[test]
    fn vasm_macros_expand_in_both_header_spellings() {
        assert_eq!(
            assemble_vasm("nop2\tmacro\n nop\n nop\n endm\n nop2\n")
                .expect("name first")
                .bytes,
            vec![0x4E, 0x71, 0x4E, 0x71]
        );
        assert_eq!(
            assemble_vasm(" macro nop2\n nop\n endm\n nop2\n")
                .expect("keyword first")
                .bytes,
            vec![0x4E, 0x71]
        );
    }

    /// Parameters are positional, and unchecked in both directions. (vasm's
    /// optimiser makes each `move.l` a `moveq`.)
    #[test]
    fn vasm_parameters_are_positional_and_unchecked() {
        assert_eq!(
            assemble_vasm("ldav\tmacro\n move.l #\\1,d0\n endm\n ldav 5\n")
                .expect("one")
                .bytes,
            vec![0x70, 0x05]
        );
        assert_eq!(
            assemble_vasm("ldav\tmacro\n move.l #\\1,d0\n move.l #\\2,d1\n endm\n ldav 5,7\n")
                .expect("two")
                .bytes,
            vec![0x70, 0x05, 0x72, 0x07]
        );
        assert_eq!(
            assemble_vasm("ldav\tmacro\n move.l #\\1,d0\n endm\n ldav 5,9\n")
                .expect("extras dropped")
                .bytes,
            vec![0x70, 0x05]
        );
        assert!(
            assemble_vasm("ldav\tmacro\n move.l #\\1,d0\n move.l #\\2,d1\n endm\n ldav 5\n")
                .is_err(),
            "an emptied operand must complain"
        );
    }

    /// `\@` numbers each expansion, so `spin\@` is a fresh label every time.
    ///
    /// It is a substitution rather than a scoping rule, which is why it may
    /// appear mid-name and in more than one name per body — and why vasm scopes
    /// nothing by spelling: a plain label in a body is global and the second
    /// expansion gets `label <spin> redefined`.
    ///
    /// The bodies take each label's *address*. With no `section`, a flat
    /// binary's labels are absolute, so vasm's optimiser makes each `move.l` a
    /// `moveq` of it.
    ///
    /// The counterpart is asserted too: a *plain* label in a body collides on
    /// the second expansion, which is the whole reason `\@` exists. It could
    /// not be asserted until #126, because the dialect detected no duplicate
    /// at all, inside a macro or out.
    #[test]
    fn vasm_expansion_counter_makes_a_label_unique() {
        assert_eq!(
            assemble_vasm("mk\tmacro\nspin\\@ nop\n move.l #spin\\@,d0\n endm\n mk\n mk\n")
                .expect("two expansions")
                .bytes,
            vec![0x4E, 0x71, 0x70, 0x00, 0x4E, 0x71, 0x70, 0x04]
        );
        // Two expansions, two distinct labels: the second `move.l` takes the
        // address of its own `spin`, four bytes on, not the first one's.
        let one = assemble_vasm("mk\tmacro\nspin\\@ nop\n move.l #spin\\@,d0\n endm\n mk\n")
            .expect("one expansion");
        assert_eq!(one.bytes.len(), 4, "one expansion is half of two");
        // And without the counter the two expansions collide, which is what
        // makes it necessary — vasm answers `label <spin> redefined` (#126).
        assert!(
            assemble_vasm("mk\tmacro\nspin nop\n endm\n mk\n mk\n").is_err(),
            "a plain label in a body collides on the second expansion"
        );
    }

    /// The formatter lays source out; it does not rewrite programs.
    ///
    /// This used to assert the walk **refused** a macro. That was true and
    /// pinned a limitation rather than a property. The definition is copied
    /// through verbatim now, and what is worth pinning is that the copy is
    /// faithful — including the column, which vasm's `name macro` spelling
    /// depends on.
    #[test]
    fn vasm_formatting_does_not_expand() {
        let src = "ldav\tmacro\n move.l #\\1,d0\n endm\n ldav 5\n";
        let out = format_vasm(src).expect("the walk copies a definition");

        // The macro survives as a macro rather than as its expansion.
        assert!(out.contains("macro"), "{out}");
        assert!(out.contains("endm"), "{out}");
        assert!(out.contains("ldav 5"), "{out}");
        assert!(!out.contains("#5"), "expanded into the output:\n{out}");

        // And the name stays in column 0. Indented, real vasm answers
        // `unknown mnemonic <ldav>` — the whole reason this line is copied
        // verbatim rather than laid out.
        assert!(
            out.lines().any(|l| l.starts_with("ldav")),
            "the macro name left column 0:\n{out}"
        );
    }

    /// Formatting a vasm macro changes the layout and not the program.
    #[test]
    fn vasm_formatted_macro_assembles_to_the_same_bytes() {
        let src = "ldav\tmacro\n move.l #\\1,d0\n endm\n ldav 5\n";
        let before = assemble_vasm(src).expect("assembles").bytes;
        let formatted = format_vasm(src).expect("formats");
        let after = assemble_vasm(&formatted).expect("the formatted source assembles");
        assert_eq!(
            before, after.bytes,
            "formatting changed the program:\n{formatted}"
        );
        assert_eq!(formatted, format_vasm(&formatted).expect("formats"));
    }

    /// A label stays on the line of an instruction or alignment directive
    /// (#1238). From an odd address vasm pads first, and a label on the same
    /// line takes the padded address; on a line of its own it would take the
    /// one before, and `e-s` here would change from 8 to 7. vasmm68k_mot 2.0f
    /// gives the bytes asserted for this source.
    #[test]
    fn vasm_formatting_keeps_a_label_on_an_aligned_line() {
        let src = "\tsection c,code\ns:\tmove.w #e-s,d0\n\tdc.w e-s\n\tdc.b e-s\ne:\trts\n\
                   \tdc.b 1\nx:\teven\n\tdc.b x-s\n";
        let before = assemble_vasm(src).expect("assembles").bytes;
        assert_eq!(
            before,
            [0x30, 0x3C, 0, 8, 0, 8, 8, 0, 0x4E, 0x75, 1, 0, 0x0C],
            "vasmm68k_mot's bytes"
        );
        let formatted = format_vasm(src).expect("formats");
        assert!(formatted.contains("e:      rts"), "{formatted}");
        assert!(formatted.contains("x:      even"), "{formatted}");
        let after = assemble_vasm(&formatted).expect("the formatted source assembles");
        assert_eq!(
            before, after.bytes,
            "formatting changed the program:\n{formatted}"
        );
        assert_eq!(formatted, format_vasm(&formatted).expect("formats"));
    }

    #[test]
    fn vasm_pc_relative_round_trips() {
        // `move.w $10(pc),d0` at origin 0: disassembly renders the resolved
        // target, which re-assembles to the same bytes (displacement = target −
        // PC). The disassembler<->assembler PC-relative contract.
        let bytes = vec![0x30, 0x3A, 0x00, 0x0E];
        let text = listing_68000(&bytes, 0);
        assert_eq!(assemble_vasm(&text).expect("reassemble").bytes, bytes);
    }
}
