//! The vasm (Motorola syntax) 68000 dialect — the field-based encoder.
//!
//! The 68000 is word-oriented and big-endian: an instruction is a 16-bit opcode
//! word (size, register, and effective-address fields packed in) followed by
//! 0–4 extension words. This front-end parses Motorola syntax, resolves each
//! operand to an effective address, and fills the [`isa::m68k`] form's fields.
//!
//! Three output paths, each byte-identical to the matching `vasmm68k_mot`
//! invocation across the Amiga curriculum:
//! - [`assemble_with`]`(.., false)` — `-no-opt` flat binary.
//! - [`assemble`] — `-Fbin`, optimizer on: vasm's default 68000
//!   optimisations, exactly that set, settled over vasm's passes (#969;
//!   [`optimize`] and [`resolve`]).
//! - [`assemble_exe`] — `-Fhunkexe -kick1hunks`: the multi-section hunk
//!   executable (header, code/data/bss hunks, reloc32 tables), matching the
//!   loadable image and omitting vasm's debug symbol table.
//! - [`assemble_tos_multi`] — `-Ftos -nosym`: the Atari ST's relocatable
//!   program file ([`tos`]).
//!
//! See `decisions/syntax-stance.md`.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use isa::m68k::{self, Size, SizeEnc, Slot, ea};

use super::flat_walk::{self, DirectiveLine, FlatWalk, Resolution, WalkDirective, WalkSemantics};
use super::macros;
use super::mos6502::{self, is_ident, split_first_word};
use crate::directives::{Category, Directive, Pattern, lookup};
use crate::engine::{AsmError, BinOp, Expr, Warning, eval_binop};
use crate::listing::{DebugCapture, DebugCaptureMulti};
use crate::source::{SourceLoader, SourceMap};
use crate::span::FileId;

mod float;
use float::{FloatExpr, FloatSize};
mod project;
use project::{NARG, REPTN, lines_from_program};
mod hunk;
mod live;
use hunk::{HunkKind, MemFlag, Reloc, SecOut, serialize_hunkexe};
mod optimize;
mod tos;
use optimize::Concrete;
mod resolve;
use resolve::{Base, Syms};

/// vasm's probe-pinned multi-file semantics (language-surface U6, KTD5;
/// `vasmm68k_mot` 2.0b): relative `include`/`incbin` requests anchor at the
/// **root input's directory** for every request, however deep the requester —
/// vasm searches its process cwd first and then the main source's directory,
/// never the *including* file's directory (a copy next to a nested include is
/// not found). Our input's directory stands in for the cwd, the documented
/// [`FsLoader`](crate::source::FsLoader) stance, then the `-I` dirs — the same
/// mapping rgbasm's probe pinned. The incbin window is [`vasm_incbin_window`];
/// there is no include extension defaulting.
pub(crate) const VASM_SEMANTICS: WalkSemantics = WalkSemantics {
    resolution: Resolution::Root,
    window: vasm_incbin_window,
    include_default_ext: None,
};

/// Apply vasm's `incbin "file"[,offset[,length]]` window — probe-pinned
/// (`vasmm68k_mot` 2.0b): a negative offset or an offset past EOF is an error
/// ("bad file-offset argument"); offset at EOF is legal and empty; a length
/// that is omitted, **zero, or negative** means the rest of the file (zero is
/// vasm's unspecified sentinel, unlike ca65's negative-only one); a length
/// past the remaining bytes **silently truncates** to what remains (vasm
/// exits 0 with no warning — mirrored, so the bytes stay identical).
fn vasm_incbin_window(
    data: &[u8],
    offset: Option<i64>,
    size: Option<i64>,
) -> Result<Vec<u8>, String> {
    let len = data.len() as i64;
    let off = offset.unwrap_or(0);
    if off < 0 {
        return Err(format!("offset {off} must not be negative"));
    }
    if off > len {
        return Err(format!(
            "offset {off} is past the end of the {len}-byte file"
        ));
    }
    let remaining = len - off;
    let take = match size {
        None => remaining,
        Some(s) if s <= 0 => remaining,
        Some(s) => s.min(remaining),
    };
    Ok(data[off as usize..(off + take) as usize].to_vec())
}

/// Evaluate an expression against bound symbols, with `*` (the location
/// counter) resolving to `here`. A thin PC-aware wrapper over the shared
/// [`Expr::eval_with`].
fn eval(e: &Expr, syms: &impl Lookup, here: i64, line: usize) -> Result<i64, AsmError> {
    evaluate(e, &|s| syms.lookup(s), Some(here), line)
}

/// [`Expr::eval_with`], in the signed 32-bit arithmetic vasm does for a 68000:
/// `$ffffffff/2` is 0, because `$ffffffff` is -1, and nothing overflows. A
/// number or symbol on its own keeps its full value, for the range checks.
fn evaluate(
    e: &Expr,
    resolve: &impl Fn(&str) -> Option<i64>,
    pc: Option<i64>,
    line: usize,
) -> Result<i64, AsmError> {
    let low = |e: &Expr| evaluate(e, resolve, pc, line).map(|v| v as i32);
    Ok(match e {
        Expr::Neg(e) => i64::from(low(e)?.wrapping_neg()),
        Expr::BitNot(e) => i64::from(!low(e)?),
        Expr::LogNot(e) => i64::from(low(e)? == 0),
        Expr::Bin(op, l, r) => {
            let (a, b) = (low(l)?, low(r)?);
            i64::from(match op {
                // Every bit is shifted out, or the sign fills the word. A
                // negative count is undefined in vasm's C; this is what its
                // arm64 and x86 builds do.
                BinOp::Shl if b >= 32 => 0,
                BinOp::Shl => a.wrapping_shl(b as u32),
                BinOp::Shr if b >= 32 => a >> 31,
                BinOp::Shr => a.wrapping_shr(b as u32),
                _ => eval_binop(*op, i64::from(a), i64::from(b), line)? as i32,
            })
        }
        _ => e.eval_with(resolve, pc, line)?,
    })
}

/// A table an expression's symbols are read from: a finished map, or vasm's
/// symbols as they stand at a point of a pass.
trait Lookup {
    fn lookup(&self, name: &str) -> Option<i64>;
}

impl Lookup for BTreeMap<String, i64> {
    fn lookup(&self, name: &str) -> Option<i64> {
        self.get(name).copied()
    }
}

impl Lookup for Syms {
    fn lookup(&self, name: &str) -> Option<i64> {
        self.value(name)
    }
}

/// The address-register spellings of `add`/`sub`/`cmp`. The spec encodes their
/// forms under the base mnemonic, so these names never reach it — which is why
/// they need naming here: without them, `adda d0,d1` is refused as an *unknown
/// instruction*, when the mnemonic is fine and the operands are not.
///
/// vasm draws the same line: `zzqq` is "unknown mnemonic", while `adda d0,d1`
/// is "instruction not supported on selected architecture". Telling a reader
/// their mnemonic does not exist, when the reference knows it, is the mistake
/// `Category::KnownUnsupported` exists to avoid one level up.
const ADDRESS_ALIASES: &[&str] = &["ADDA", "SUBA", "CMPA"];

/// Motorola's unsigned condition-code aliases. Vasm accepts the `HS`/`LO`
/// pair everywhere the underlying `CC`/`CS` condition appears: branches,
/// decrement-and-branches, and condition setters. Keep this at the dialect
/// seam so the ISA and disassembler retain one canonical spelling per opcode.
fn canonical_condition_alias(mnemonic: &str) -> &str {
    match mnemonic {
        "BHS" => "BCC",
        "BLO" => "BCS",
        "DBHS" => "DBCC",
        "DBLO" => "DBCS",
        "SHS" => "SCC",
        "SLO" => "SCS",
        _ => mnemonic,
    }
}

/// The right refusal for a mnemonic the spec has no entry for: an alias that
/// survived lowering is a *known* mnemonic used with operands it has no form
/// for, and saying otherwise tells the reader their source is invalid when it
/// is the operands that are wrong.
fn unknown_or_unmatched(mnemonic: &str, line: usize) -> AsmError {
    if ADDRESS_ALIASES.contains(&mnemonic) {
        AsmError::new(line, format!("`{mnemonic}` has no form for those operands"))
    } else {
        AsmError::new(line, format!("unknown instruction `{mnemonic}`"))
    }
}

/// `add`/`sub`/`cmp`/`and`/`or` of an immediate into memory are the
/// immediate instructions (`addi`, `subi`, `cmpi`, `andi`, `ori`).
///
/// This is vasm's choice of form, not an optimisation, so it holds under
/// `-no-opt` too: `add.w #64,(a2)` is `$0652` either way. A data-register
/// destination keeps the `<ea>,Dn` form with an immediate source, and an
/// address register the `adda` form, so only a genuine memory destination is
/// renamed. Structural, so a forward immediate is covered too.
fn immediate_form<'a>(mnemonic: &'a str, operands: &[Opnd]) -> &'a str {
    if let [Opnd::Imm(_) | Opnd::Single(_), dest] = operands
        && !matches!(dest, Opnd::DReg(_) | Opnd::AReg(_) | Opnd::Imm(_))
    {
        return match mnemonic {
            "ADD" => "ADDI",
            "SUB" => "SUBI",
            "CMP" => "CMPI",
            "AND" => "ANDI",
            "OR" => "ORI",
            other => other,
        };
    }
    mnemonic
}

/// Assemble Motorola-syntax 68000 source into a flat big-endian code image with
/// the optimizer on — matching `vasm -Fbin`'s default.
///
/// # Errors
/// Returns an [`AsmError`] on any parse, range, or symbol-resolution failure, or
/// if the source uses more than one non-empty section (which `-Fbin` rejects).
pub(crate) fn assemble(source: &str) -> Result<Vec<u8>, AsmError> {
    assemble_with(source, true)
}

/// As [`assemble`], with diagnostics such as an unsigned spelling of a
/// signed MOVEQ operand. The bytes are identical to [`assemble`].
///
/// # Errors
/// Returns an [`AsmError`] on any parse, range, or symbol-resolution failure, or
/// if the source uses more than one non-empty section.
pub(crate) fn assemble_warned(source: &str) -> Result<(Vec<u8>, Vec<Warning>), AsmError> {
    let mut warnings = Vec::new();
    let (sections, capture) = assemble_core(
        &live::read_source(source, &mut warnings)?,
        true,
        Output::Flat,
        &mut warnings,
        None,
    )?;
    check_budgets(source, &capture)?;
    let bytes = flatten_sections(&sections)?;
    Ok((bytes, warnings))
}

/// Assemble a **multi-file** 68000 program to a flat binary (language-surface
/// U6): the root is `map`'s `FileId(0)`, `include`/`incbin` resolve lazily
/// through `loader` under vasm's probe-pinned semantics ([`VASM_SEMANTICS`]),
/// and the capture's line records carry each statement's real file. Optimizer
/// on, matching `vasmm68k_mot -Fbin` exactly as [`assemble_warned`] does.
///
/// # Errors
/// Any per-line parse failure (stamped with its file), a missing target, an
/// include cycle, a bad `incbin` window, or any layout/encode failure.
pub(crate) fn assemble_warned_multi(
    map: &mut SourceMap,
    loader: &dyn SourceLoader,
    spaces: bool,
) -> Result<FlatMulti, AsmError> {
    let mut warnings = Vec::new();
    let program = live::read_files(map, loader, spaces, &mut warnings)?;
    // Read before assembling: it is a request about where the bytes go, not a
    // fact about what they are.
    let named = requested_output(&program);
    let (sections, mut capture) = assemble_core(&program, true, Output::Flat, &mut warnings, None)?;
    check_budgets_multi(map, &capture, false)?;
    let bytes = flatten_sections(&sections)?;
    rebase_flat_capture(&sections, &mut capture);
    Ok((bytes, warnings, capture, named))
}

/// Assemble a **multi-file** 68000 program to an Amiga hunk executable
/// (language-surface U6): as [`assemble_warned_multi`], serialized like
/// [`assemble_exe`] (`-Fhunkexe -kick1hunks`, debug symbol table omitted).
///
/// # Errors
/// As [`assemble_warned_multi`].
pub(crate) fn assemble_exe_multi(
    map: &mut SourceMap,
    loader: &dyn SourceLoader,
    spaces: bool,
) -> Result<(Vec<u8>, Vec<Warning>, DebugCaptureMulti), AsmError> {
    let mut warnings = Vec::new();
    let (sections, mut capture) = assemble_core(
        &live::read_files(map, loader, spaces, &mut warnings)?,
        true,
        Output::Hunks,
        &mut warnings,
        None,
    )?;
    check_budgets_multi(map, &capture, false)?;
    let (bytes, file_offsets) = serialize_hunkexe(&sections);
    capture.file_offsets = file_offsets;
    Ok((bytes, warnings, capture))
}

/// As [`assemble_exe_multi`], with every instruction's figures including
/// `machine`'s wait states. A hunk executable says which memory each section
/// loads into, which a flat binary does not, so only it is priced.
///
/// # Errors
/// As [`assemble_exe_multi`], and a `data(<label>)` assertion that is
/// malformed, contradicted or names no routine.
pub(crate) fn assemble_exe_multi_on(
    map: &mut SourceMap,
    loader: &dyn SourceLoader,
    machine: &'static machine198x::MemoryTiming,
    spaces: bool,
) -> Result<(Vec<u8>, Vec<Warning>, DebugCaptureMulti), AsmError> {
    let mut warnings = Vec::new();
    let program = live::read_files(map, loader, spaces, &mut warnings)?;
    let pricing = Pricing {
        machine,
        data: crate::cycles::data_assertions(&map_sources(map)),
    };
    let (sections, mut capture) =
        assemble_core(&program, true, Output::Hunks, &mut warnings, Some(&pricing))?;
    check_budgets_multi(map, &capture, true)?;
    let (bytes, file_offsets) = serialize_hunkexe(&sections);
    capture.file_offsets = file_offsets;
    Ok((bytes, warnings, capture))
}

/// Assemble a **multi-file** 68000 program to an Atari ST program file: as
/// [`assemble_warned_multi`], written as `vasmm68k_mot -Ftos -nosym` does.
///
/// # Errors
/// As [`assemble_warned_multi`].
pub(crate) fn assemble_tos_multi(
    map: &mut SourceMap,
    loader: &dyn SourceLoader,
    spaces: bool,
) -> Result<(Vec<u8>, Vec<Warning>, DebugCaptureMulti), AsmError> {
    let mut warnings = Vec::new();
    let (segments, mut capture) = assemble_core(
        &live::read_files(map, loader, spaces, &mut warnings)?,
        true,
        Output::Tos,
        &mut warnings,
        None,
    )?;
    check_budgets_multi(map, &capture, false)?;
    let bytes = tos::serialize(&segments, &capture, &mut warnings);
    capture.file_offsets = tos::file_offsets(&segments);
    Ok((bytes, warnings, capture))
}

/// How a machine prices the 68000's bus cycles, and where each routine's
/// unseen data accesses go (`data(<label>)`).
struct Pricing {
    machine: &'static machine198x::MemoryTiming,
    data: BTreeMap<String, crate::cycles::DataMemory>,
}

/// The fewest wait states per bus cycle, and the most (`None` for no limit).
type Waits = (u32, Option<u32>);

/// Addresses on the A500 that stand for each kind of memory (*Amiga Hardware
/// Reference Manual*, 1989, Appendix D): chip RAM, the A590's fast RAM in
/// auto-config space, and the `$C00000` memory.
const CHIP_RAM: u32 = 0x00_0000;
const FAST_RAM: u32 = 0x20_0000;
const SLOW_RAM: u32 = 0xC0_0000;

/// Wait states for an access to `address`.
fn waits_at(machine: &machine198x::MemoryTiming, address: u32) -> Waits {
    machine.wait_states(address).map_or_else(
        || anywhere(machine),
        |w| (u32::from(w.min()), w.max().map(u32::from)),
    )
}

/// Wait states for an access whose address could be anywhere.
fn anywhere(machine: &machine198x::MemoryTiming) -> Waits {
    (u32::from(machine.fewest()), machine.most().map(u32::from))
}

/// Wait states covering both `a` and `b`.
fn either(a: Waits, b: Waits) -> Waits {
    (a.0.min(b.0), a.1.zip(b.1).map(|(x, y)| x.max(y)))
}

/// Wait states for a section, by the memory its hunk asks to load into:
/// chip, fast, or whichever the system has free.
fn section_waits(machine: &machine198x::MemoryTiming, flag: MemFlag) -> Waits {
    match flag {
        MemFlag::Chip => waits_at(machine, CHIP_RAM),
        MemFlag::Fast => waits_at(machine, FAST_RAM),
        MemFlag::Any => either(waits_at(machine, CHIP_RAM), waits_at(machine, FAST_RAM)),
    }
}

/// Instructions that read or write the stack whatever their operands, or may
/// trap, which stacks the status register and return address.
const STACK: [&str; 14] = [
    "BSR", "JSR", "RTS", "RTE", "RTR", "LINK", "UNLK", "PEA", "TRAP", "TRAPV", "CHK", "DIVU",
    "DIVS", "ILLEGAL",
];

/// Wait states for every bus cycle of `c`, in section `sec` of a program whose
/// sections load as `flags`. Fetches come from the section's memory. A data
/// access reaches the memory of the section its address names, the region
/// of an absolute address, or, where the assembler cannot see the address
/// (through an address register, or the stack), the routine's `data`
/// memory, or anywhere. With no split of an instruction's bus cycles between
/// fetches and data, each cycle is priced across all of them.
#[allow(clippy::too_many_arguments)]
fn instruction_waits(
    c: &Concrete,
    (sec, flag): (usize, MemFlag),
    flags: &[MemFlag],
    syms: &Syms,
    here: i64,
    line: usize,
    machine: &machine198x::MemoryTiming,
    data: Option<crate::cycles::DataMemory>,
) -> Result<Waits, AsmError> {
    use crate::cycles::DataMemory;
    let unseen = match data {
        Some(DataMemory::Chip) => waits_at(machine, CHIP_RAM),
        Some(DataMemory::Fast) => waits_at(machine, FAST_RAM),
        Some(DataMemory::Slow) => waits_at(machine, SLOW_RAM),
        None => anywhere(machine),
    };
    let mnemonic = c.mnemonic.to_ascii_uppercase();
    let mut waits = section_waits(machine, flag);
    if STACK.contains(&mnemonic.as_str()) {
        waits = either(waits, unseen);
    }
    // LEA and PEA compute an address without reading it.
    let reads_operands = !matches!(mnemonic.as_str(), "LEA" | "PEA");
    for operand in &c.operands {
        let place = match operand {
            Opnd::Mem { bit, .. } | Opnd::Idx { bit, .. } if *bit == ea::PCD || *bit == ea::PCX => {
                continue;
            }
            Opnd::Mem { .. } | Opnd::Idx { .. } => unseen,
            Opnd::Abs(e) | Opnd::AbsW(e) | Opnd::AbsL(e) => match syms.base(e, sec) {
                Base::Rel(target) => section_waits(machine, flags[target]),
                Base::Abs => waits_at(machine, (eval(e, syms, here, line)? & 0xFF_FFFF) as u32),
                _ => unseen,
            },
            _ => continue,
        };
        if reads_operands {
            waits = either(waits, place);
        }
    }
    Ok(waits)
}

/// Record the emitted section's load address for debug lookups. Offsets are
/// relative to that base. A consumer can override the address with a `BaseMap`.
fn rebase_flat_capture(sections: &[SecOut], capture: &mut DebugCaptureMulti) {
    let first = sections.iter().map(|s| s.base).min().unwrap_or(0);
    for (id, s) in sections.iter().enumerate() {
        if s.base == 0 && s.bytes.is_empty() {
            continue;
        }
        let id = id as debug198x::SectionId;
        if let Some(section) = capture.sections.iter_mut().find(|section| section.id == id) {
            section.base = Some(s.base as u64);
        }
        capture.file_offsets.insert(id, (s.base - first) as u64);
    }
}

/// Motorola's clock periods for one emitted instruction, from
/// `isa198x::m68k::timing`, at its section-relative `offset`. `None` when the
/// manual does not price it, which leaves the program's coverage partial.
///
/// `waits` adds a machine's wait states to every bus cycle; without it the
/// figures assume none.
fn cycle_record(
    bytes: &[u8],
    file: FileId,
    line: usize,
    offset: i64,
    waits: Option<Waits>,
) -> Option<crate::engine::CycleRec> {
    let timing = isa_disasm::m68k_timing(bytes)?;
    let at = |w: u32| u8::try_from(w).unwrap_or(u8::MAX);
    let (min, max) = match waits {
        None => {
            let (min, max) = timing.bounds(0);
            (min, Some(max))
        }
        Some((fewest, most)) => (
            timing.bounds(at(fewest)).0,
            most.map(|w| timing.bounds(at(w)).1),
        ),
    };
    Some(crate::engine::CycleRec {
        line: line as u32,
        offset: offset as u64,
        base: min,
        page_cross: 0,
        branch_taken: 0,
        bounds: Some(crate::engine::CycleBounds { min, max }),
        file,
    })
}

/// Checks the `asm198x:` budgets in one source against its routines.
fn check_budgets(source: &str, capture: &DebugCaptureMulti) -> Result<(), AsmError> {
    crate::check_linked_budgets(&[("input", source)], Some(capture), &[], false)
}

/// Every file of `map`, as `(path, text)`.
fn map_sources(map: &SourceMap) -> Vec<(&str, &str)> {
    (0..)
        .map_while(|i| {
            let id = FileId(i);
            Some((map.path(id)?, map.contents(id)?))
        })
        .collect()
}

/// Checks the `asm198x:` budgets in every file of `map` against the routines
/// they assembled, naming the file a failure is in. `machine_priced` is
/// whether the figures include a machine's wait states.
fn check_budgets_multi(
    map: &SourceMap,
    capture: &DebugCaptureMulti,
    machine_priced: bool,
) -> Result<(), AsmError> {
    crate::check_linked_budgets(&map_sources(map), Some(capture), &[], machine_priced)
}

/// Assemble with the optimizer either on (matches `vasm -Fbin`) or off
/// (matches `vasm -Fbin -no-opt`), to a flat binary.
///
/// # Errors
/// Returns an [`AsmError`] on any parse/range/symbol failure, or if more than one
/// section carries bytes (a flat binary can hold only one).
pub(crate) fn assemble_with(source: &str, optimize: bool) -> Result<Vec<u8>, AsmError> {
    let mut warnings = Vec::new();
    let (sections, capture) = assemble_core(
        &live::read_source(source, &mut warnings)?,
        optimize,
        Output::Flat,
        &mut warnings,
        None,
    )?;
    check_budgets(source, &capture)?;
    flatten_sections(&sections)
}

/// Lay the sections into the flat image `-Fbin` writes.
///
/// A flat binary is not limited to one section: `vasmm68k_mot -Fbin` takes
/// several and writes one image over them, refusing only where two *overlap*
/// (`sections <one>:0-1 and <two>:0-1 must not overlap`). Placement is the
/// engine's, so a flat vasm image, a NES ROM and a Game Boy bank are laid by
/// one implementation.
fn flatten_sections(sections: &[SecOut]) -> Result<Vec<u8>, AsmError> {
    let runs = sections
        .iter()
        .map(|s| crate::engine::Run {
            name: match s.kind {
                HunkKind::Code => "code",
                HunkKind::Data => "data",
                HunkKind::Bss => "bss",
            }
            .to_string(),
            base: s.base,
            at: crate::engine::Place::ByAddress,
            bytes: s.bytes.clone(),
        })
        .collect();
    let (_, image) = crate::engine::lay_out(runs, |_| 0, 1, None, false, |_| None)?;
    // A section with nothing in it still has a place in the image.
    let written = || sections.iter().filter(|s| !s.bytes.is_empty());
    let Some(first) = written().map(|s| s.base).min() else {
        return Ok(image);
    };
    let start = sections.iter().map(|s| s.base).min().unwrap_or(first);
    let end = sections
        .iter()
        .map(|s| s.base + s.bytes.len() as i64)
        .max()
        .unwrap_or(first);
    let mut out = vec![0; (first - start) as usize];
    out.extend(image);
    out.resize((end - start) as usize, 0);
    Ok(out)
}

/// Assemble to an Amiga hunk executable (`-Fhunkexe -kick1hunks`), optimizer on.
///
/// # Errors
/// Returns an [`AsmError`] on any parse, range, or symbol-resolution failure.
pub(crate) fn assemble_exe(source: &str) -> Result<Vec<u8>, AsmError> {
    // The hunk-exe path discards warnings for now (the CLI surfaces them on the
    // flat path via `assemble_warned`); the bytes are unaffected either way.
    let mut warnings = Vec::new();
    let (sections, capture) = assemble_core(
        &live::read_source(source, &mut warnings)?,
        true,
        Output::Hunks,
        &mut warnings,
        None,
    )?;
    check_budgets(source, &capture)?;
    Ok(serialize_hunkexe(&sections).0)
}

/// As [`assemble_warned`], also returning the debug read-out (Debug198x U5).
/// Same `assemble_core` call, so the bytes are identical by construction (AE2).
///
/// # Errors
/// As [`assemble_warned`].
pub(crate) fn assemble_warned_with_debug(
    source: &str,
) -> Result<(Vec<u8>, Vec<Warning>, DebugCapture), AsmError> {
    let mut warnings = Vec::new();
    let (sections, mut capture) = assemble_core(
        &live::read_source(source, &mut warnings)?,
        true,
        Output::Flat,
        &mut warnings,
        None,
    )?;
    check_budgets(source, &capture)?;
    let bytes = flatten_sections(&sections)?;
    rebase_flat_capture(&sections, &mut capture);
    // The single-source API keeps its exact pre-multi-file record shape:
    // every line lives in the root input (U6 adopts `DebugCaptureMulti`
    // internally; this entry collapses it).
    Ok((bytes, warnings, capture.into_single()))
}

/// As [`assemble_exe`], also returning the debug read-out (Debug198x U5).
/// Same `assemble_core` call, so the bytes are identical by construction (AE2).
///
/// # Errors
/// As [`assemble_exe`].
pub(crate) fn assemble_exe_with_debug(source: &str) -> Result<(Vec<u8>, DebugCapture), AsmError> {
    let mut warnings = Vec::new();
    let (sections, capture) = assemble_core(
        &live::read_source(source, &mut warnings)?,
        true,
        Output::Hunks,
        &mut warnings,
        None,
    )?;
    check_budgets(source, &capture)?;
    Ok((serialize_hunkexe(&sections).0, capture.into_single()))
}

/// What a multi-file flat assemble yields: the bytes, any advisories, the
/// debug capture, and the file the source named for itself with `output`.
type FlatMulti = (Vec<u8>, Vec<Warning>, DebugCaptureMulti, Option<String>);

/// The file the source named with `output`, if it named one.
///
/// Read off the parsed program rather than threaded out of the assembler,
/// because it is not a fact about the bytes: it is a request the *caller*
/// resolves, and `decisions/source-named-output-files.md` gives the rule —
/// the first name stands and the command line beats it. vasm 2.0b keeps the
/// first in silence, where ACME warns about the second.
pub(crate) fn requested_output(program: &crate::ast::Program) -> Option<String> {
    program.nodes.iter().find_map(|node| match &node.item {
        Some(crate::ast::Item::Native(n)) => match n.as_any().downcast_ref::<Stmt>() {
            Some(Stmt::Output(name)) => Some(name.clone()),
            _ => None,
        },
        _ => None,
    })
}

/// Which file a program is assembled to. It decides what code before any
/// `section` is: in a flat binary, vasm's implicit `org 0` section, whose
/// labels are absolute; in a hunk executable, a relocatable code hunk; in an
/// Atari ST program, the text segment.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Output {
    Flat,
    Hunks,
    Tos,
}

/// The passes vasm makes before it resizes only one instruction a pass
/// (`FASTOPTPHASE`), and the size changes after which an instruction's
/// branch is held at its larger size (`MAXSIZECHANGES`).
const FAST_PASSES: u32 = 200;
const MAX_SIZE_CHANGES: u32 = 5;
/// vasm's `MAXPASSES`: a section still moving after this many walks never
/// settles.
const MAX_PASSES: u32 = 1500;
/// How many sections `pushsection` can put aside.
const MAX_PUSHED_SECTIONS: usize = 64;
/// How many `inline` blocks can be open at once.
const MAX_INLINES: usize = 100;

/// A section's location counter as a walk of it goes on.
///
/// `org` in a section that can load anywhere gives the addresses after it, and
/// not where the bytes go: a block of code to be copied there before it runs.
struct Counter {
    /// Where the next byte goes in the section, counted from its start or its
    /// `org`.
    at: i64,
    /// The section, or the block of it, that labels now belong to.
    place: usize,
    /// How far the addresses in this block are from where its bytes go.
    shift: i64,
}

impl Counter {
    fn new(sec: usize) -> Self {
        Self {
            at: 0,
            place: sec,
            shift: 0,
        }
    }

    /// What `*` reads.
    fn pc(&self) -> i64 {
        self.at + self.shift
    }

    /// Go on to a statement in `place`. `origins` holds where each block's
    /// addresses start; a section's own statements are not moved.
    fn enter(&mut self, place: usize, origins: &[i64], sections: usize) {
        if place != self.place {
            self.place = place;
            self.shift = if place < sections {
                0
            } else {
                origins[place] - self.at
            };
        }
    }
}

/// What the passes remember about each statement between them.
struct Sizes {
    /// Its size last pass (vasm's `atom->lastsize`).
    atom: Vec<i64>,
    /// An instruction's own last size, which its branch and `jmp` sizing
    /// read (vasm's `last_size`); -1 before it is first sized.
    last: Vec<i32>,
    /// How often it has changed size since the fast passes ended.
    changes: Vec<u32>,
}

/// Assemble a parsed [`Program`](crate::ast::Program) into per-section byte
/// buffers with their relocations — the shared core behind both the flat and
/// the hunk-executable serializers, and behind both the single-source and
/// multi-file entries (one body, so their bytes can never drift). Also returns
/// the debug read-out (Debug198x U5, multi-file since language-surface U6):
/// section table, `(section, offset)` symbols, and per-statement line spans
/// carrying each statement's file, all **section-relative** with no fabricated
/// absolutes (KTD7 — the reader's `BaseMap` owns rebasing to loaded hunk
/// addresses). The capture is strictly passive: it observes emission and never
/// branches on it. Errors and warnings are stamped with the owning statement's
/// file, so a failure inside an included file names that file.
///
/// Sizes are settled as vasm settles them (#969): each statement is sized as
/// the source is read, with forward references undefined, and then each
/// section is walked again until no label moves and no size changes.
/// `optimize` is vasm's optimiser: off is `-no-opt`.
fn assemble_core(
    program: &crate::ast::Program,
    optimize: bool,
    output: Output,
    warnings: &mut Vec<Warning>,
    pricing: Option<&Pricing>,
) -> Result<(Vec<SecOut>, DebugCaptureMulti), AsmError> {
    // The AST is the single front-end IR: the parse built the source-preserving
    // `Program` (which carries each line's native 68000 statement, qualified);
    // project it to the assembler's statement stream. Same bytes as the old
    // direct parse — see `decisions/ast-native-payload-for-multipass-cisc.md`.
    let mut stmts = lines_from_program(program, warnings)?;

    // Assign every statement to a section. A `section` directive opens one;
    // a label or bytes before any directive open an implicit code section,
    // which in a flat binary is vasm's absolute `org 0`.
    let mut sec_meta: Vec<(String, HunkKind, MemFlag)> = Vec::new();
    let mut absolute: Vec<bool> = Vec::new();
    let mut named_sections: BTreeMap<String, usize> = BTreeMap::new();
    let mut sec_idx: Vec<usize> = Vec::with_capacity(stmts.len());
    let mut cur: Option<usize> = None;
    // The sections `popsection` goes back to, innermost last.
    let mut pushed: Vec<usize> = Vec::new();
    // `org` blocks: where each statement stands in one, which each section has
    // open, and the block each `org` starts.
    let mut block_of: Vec<Option<usize>> = Vec::with_capacity(stmts.len());
    let mut open_blocks: BTreeMap<usize, usize> = BTreeMap::new();
    let mut homes: Vec<usize> = Vec::new();
    let mut starts: BTreeMap<usize, usize> = BTreeMap::new();
    // `offset` sections are numbered after the ones that are written, so those
    // keep their places when the rest are dropped.
    let mut offsets = 0;
    const OFFSET: usize = usize::MAX / 2;
    if output == Output::Tos {
        // Every section of a kind is one segment, whatever its name.
        for (name, kind) in tos::SEGMENTS {
            sec_meta.push((name.to_string(), kind, MemFlag::Any));
            absolute.push(false);
        }
    }
    for (i, s) in stmts.iter().enumerate() {
        if matches!(s.kind, Stmt::Org(_)) {
            // A label or an alignment above it has opened the default section.
            // In a flat binary that section is at 0, and a label on the `org`
            // itself goes in the section it starts.
            if cur.is_none()
                && (output != Output::Flat && s.label.is_some()
                    || stmts[..i].iter().any(|s| {
                        opens_default_section(s)
                            || matches!(s.kind, Stmt::Align(_) | Stmt::Cnop(..))
                    }))
            {
                if output != Output::Tos {
                    sec_meta.push(("code".to_string(), HunkKind::Code, MemFlag::Any));
                    absolute.push(output == Output::Flat);
                }
                cur = Some(0);
            }
            let block = cur
                .and_then(|sec| open_blocks.remove(&sec))
                .filter(|_| s.label.is_some());
            match cur {
                // In a section that can load anywhere, it only says what
                // address the code after it is to run at.
                Some(sec) if absolute.get(sec).is_none_or(|absolute| !absolute) => {
                    open_blocks.insert(sec, homes.len());
                    starts.insert(i, homes.len());
                    homes.push(sec);
                }
                _ if output == Output::Tos => {
                    return Err(stamp(
                        AsmError::new(
                            s.line,
                            "`org` needs a section above it in a TOS program, which loads anywhere",
                        ),
                        s,
                    ));
                }
                _ => {
                    if s.label.is_some() {
                        warnings.push(
                            Warning::new(
                                s.line,
                                "label defined on the same line as a new section: it is in the \
                                 section being started",
                            )
                            .in_file(s.file),
                        );
                    }
                    cur = Some(sec_meta.len());
                    sec_meta.push(("code".to_string(), HunkKind::Code, MemFlag::Any));
                    absolute.push(true);
                }
            }
            sec_idx.push(cur.unwrap_or(0));
            block_of.push(block);
            continue;
        }
        if matches!(s.kind, Stmt::Section(..) | Stmt::OffsetSection(_))
            && let Some(sec) = cur
        {
            open_blocks.remove(&sec);
        }
        if let (Stmt::Section(name, kind, _, typed), Output::Tos) = (&s.kind, output) {
            let kind = if *typed {
                *kind
            } else {
                tos::named_type(name).ok_or_else(|| {
                    stamp(
                        AsmError::new(
                            s.line,
                            format!("illegal section type: `{name}` is not text, data or bss"),
                        ),
                        s,
                    )
                })?
            };
            cur = Some(tos::segment(kind) as usize);
        } else if let Stmt::Section(name, kind, flag, _) = &s.kind {
            let key = name.to_ascii_lowercase();
            cur = named_sections.get(&key).copied().or_else(|| {
                let index = sec_meta.len();
                sec_meta.push((name.clone(), *kind, *flag));
                absolute.push(false);
                named_sections.insert(key, index);
                Some(index)
            });
        } else if matches!(s.kind, Stmt::OffsetSection(_)) {
            cur = Some(OFFSET + offsets);
            offsets += 1;
        } else if matches!(s.kind, Stmt::PushSection) {
            if cur.is_none() && (s.label.is_some() || stmts[..i].iter().any(opens_default_section))
            {
                if output != Output::Tos {
                    sec_meta.push(("code".to_string(), HunkKind::Code, MemFlag::Any));
                    absolute.push(output == Output::Flat);
                }
                cur = Some(0);
            }
            let message = match cur {
                None => "no current section specified",
                Some(_) if pushed.len() == MAX_PUSHED_SECTIONS => "section stack overflow",
                Some(section) => {
                    pushed.push(section);
                    sec_idx.push(section);
                    block_of.push(open_blocks.get(&section).copied());
                    continue;
                }
            };
            return Err(stamp(AsmError::new(s.line, message), s));
        } else if matches!(s.kind, Stmt::PopSection) {
            cur = Some(
                pushed
                    .pop()
                    .ok_or_else(|| stamp(AsmError::new(s.line, "section stack is empty"), s))?,
            );
            if s.label.is_some() {
                warnings.push(
                    Warning::new(
                        s.line,
                        "label defined on the same line as a new section: it is in the \
                         section being returned to",
                    )
                    .in_file(s.file),
                );
            }
        } else if output != Output::Tos && cur.is_none() && opens_default_section(s) {
            sec_meta.push(("code".to_string(), HunkKind::Code, MemFlag::Any));
            absolute.push(output == Output::Flat);
            cur = Some(0);
        }
        sec_idx.push(cur.unwrap_or(0));
        block_of.push(cur.and_then(|sec| open_blocks.get(&sec)).copied());
    }
    if sec_meta.is_empty() {
        sec_meta.push(("code".to_string(), HunkKind::Code, MemFlag::Any));
        absolute.push(output == Output::Flat);
    }
    let written = sec_meta.len();
    let nsec = written + offsets;
    sec_meta.resize(nsec, ("offset".to_string(), HunkKind::Code, MemFlag::Any));
    absolute.resize(nsec, true);
    for sec in sec_idx.iter_mut().chain(&mut homes) {
        if *sec >= OFFSET {
            *sec = *sec - OFFSET + written;
        }
    }
    // Blocks are numbered after every section. Their addresses are fixed.
    absolute.resize(nsec + homes.len(), true);
    let place: Vec<usize> = block_of
        .iter()
        .zip(&sec_idx)
        .map(|(block, &sec)| block.map_or(sec, |block| nsec + block))
        .collect();
    for &i in starts.keys() {
        if let Stmt::Org(e) = &stmts[i].kind {
            stmts[i].kind = Stmt::Block(e.clone());
        }
    }

    check_redefinitions(&stmts)?;
    lower_arguments(&mut stmts);
    rename_sets(&mut stmts);
    let fixed: Vec<bool> = place.iter().map(|&place| absolute[place]).collect();
    count_from_bases(&mut stmts, &fixed, warnings)?;

    let mut syms = Syms::new(absolute);
    syms.blocks_in(nsec, homes);
    let mut sizes = Sizes {
        atom: vec![0; stmts.len()],
        last: vec![-1; stmts.len()],
        changes: vec![0; stmts.len()],
    };

    // As the source is read: labels and `equ`s are defined where they stand,
    // so a forward reference is undefined.
    let mut counters: Vec<Counter> = (0..nsec).map(Counter::new).collect();
    let mut origins = vec![0i64; nsec + starts.len()];
    for (i, s) in stmts.iter().enumerate() {
        let sec = sec_idx[i];
        let ended = sec.checked_sub(1).map_or(0, |sec| counters[sec].at);
        let counter = &mut counters[sec];
        counter.enter(place[i], &origins, nsec);
        match &s.kind {
            Stmt::Section(..) => continue,
            Stmt::OffsetSection(start) => {
                origins[sec] = match start {
                    Some(start) => eval(start, &syms, 0, s.line)
                        .ok()
                        .filter(|_| !reads_label(start, &stmts))
                        .ok_or_else(|| {
                            stamp(
                                AsmError::new(s.line, "`offset` expression must be constant"),
                                s,
                            )
                        })?,
                    None if sec > written => ended,
                    None => 0,
                };
                counter.at = origins[sec];
            }
            Stmt::Org(expr) | Stmt::Block(expr) => {
                let mut origin = eval(expr, &syms, counter.pc(), s.line)
                    .ok()
                    .filter(|_| !reads_label(expr, &stmts) && !reads_location(expr))
                    .ok_or_else(|| {
                        stamp(
                            AsmError::new(s.line, "`org` expression must be constant"),
                            s,
                        )
                    })?;
                // The top of memory may be written as a negative address.
                if i32::try_from(origin).is_ok() {
                    origin = i64::from(origin as u32);
                }
                if u32::try_from(origin).is_err() {
                    return Err(stamp(
                        AsmError::new(s.line, "`org` address is outside the 32-bit address space"),
                        s,
                    ));
                }
                match starts.get(&i) {
                    Some(block) => origins[nsec + block] = origin,
                    None => {
                        origins[sec] = origin;
                        counter.at = origin;
                    }
                }
            }
            Stmt::Equ(name, e) => {
                syms.place_equ(name, e, place[i], counter.pc());
                continue;
            }
            Stmt::Set(name, e) => {
                syms.place_set(name, e, place[i], counter.pc());
                continue;
            }
            _ => {}
        }
        align_and_place_label(s, counter, &mut syms)?;
        let size = size_of(
            s,
            (place[i], origins[sec]),
            counter.pc(),
            &syms,
            optimize && s.optimize,
            &mut sizes.last[i],
            false,
        )?;
        sizes.atom[i] = size;
        counter.at += size;
    }

    // Then each section until it settles. A section only changes another
    // through label differences, so the rounds stop once every section
    // settled at its first pass.
    let by_section: Vec<Vec<usize>> = (0..nsec)
        .map(|sec| {
            (0..stmts.len())
                .filter(|&i| sec_idx[i] == sec && !matches!(stmts[i].kind, Stmt::Section(..)))
                .collect()
        })
        .collect();
    let mut rounds = 0;
    let mut offsets_placed = output != Output::Tos;
    loop {
        let mut settled = true;
        for (sec, members) in by_section.iter().enumerate() {
            let name = &sec_meta[sec].0;
            if resolve_section(
                &stmts,
                members,
                (sec, name, &place, &origins),
                &mut syms,
                &mut sizes,
                optimize,
            )? > 1
            {
                settled = false;
            }
        }
        if settled {
            if offsets_placed {
                break;
            }
            // vasm puts an ST program's `offset` blocks one after another, from
            // where the last one to give a number starts. The first is then at
            // that number. What reads their labels is sized with the new values.
            offsets_placed = true;
            let explicit = |sec: usize| {
                by_section[sec]
                    .iter()
                    .any(|&i| matches!(stmts[i].kind, Stmt::OffsetSection(Some(_))))
            };
            let blocks = written..nsec;
            let Some(last) = blocks.clone().rev().find(|&sec| explicit(sec)) else {
                break;
            };
            let mut next = origins[last];
            let mut moved = 0;
            let mut any_moved = false;
            for sec in blocks {
                if sec == written || explicit(sec) {
                    moved = next - origins[sec];
                }
                let members = &by_section[sec];
                let end = end_of(&stmts, members, (sec, &place, &origins), &syms, &sizes)?;
                next += end - origins[sec];
                if moved != 0
                    && let Some(s) = members.first().map(|&i| &stmts[i])
                {
                    origins[sec] += moved;
                    any_moved = true;
                    warnings.push(
                        Warning::new(
                            s.line,
                            format!(
                                "vasm moves the labels of this `offset` by {moved} in a TOS \
                                 program, because there is more than one: give them values with \
                                 `rs` instead"
                            ),
                        )
                        .in_file(s.file),
                    );
                }
            }
            if !any_moved {
                break;
            }
        }
        rounds += 1;
        if rounds > MAX_PASSES {
            return Err(AsmError::new(
                0,
                "cannot resolve the sections, maximum number of passes reached",
            ));
        }
    }

    // An ST program's segments load one after another, so from here on every
    // address in it counts from the start of the text.
    let mut bases = vec![0i64; origins.len()];
    if output == Output::Tos {
        for sec in 1..written {
            let above = sec - 1;
            let at = (above, place.as_slice(), origins.as_slice());
            let end = end_of(&stmts, &by_section[above], at, &syms, &sizes)?;
            bases[sec] = tos::padded(bases[above] + end);
        }
        syms.load_at(&bases);
        syms.small_data_at(bases[tos::segment(HunkKind::Data) as usize]);
    }
    if output != Output::Flat {
        syms.star_section(last_to_read_star(&stmts, &sec_idx));
    }

    // Emit each section's bytes and relocations.
    let mut out: Vec<SecOut> = sec_meta
        .iter()
        .zip(&bases)
        .map(|((_, kind, flag), base)| SecOut {
            kind: *kind,
            flag: *flag,
            base: *base,
            bytes: Vec::new(),
            relocs: Vec::new(),
            loaded: None,
        })
        .collect();
    let mut dbg_lines: Vec<(FileId, u32, debug198x::SectionId, u64, u64)> = Vec::new();
    let mut branch_errors = Vec::new();
    let mut cycles = Vec::new();
    let mut cycle_coverage = crate::engine::CycleCoverage::Full;
    let flags: Vec<MemFlag> = sec_meta.iter().map(|(_, _, flag)| *flag).collect();
    // The routine being emitted, for `data(<label>)`: a global label starts
    // one, and its local labels (`.loop`, qualified `routine.loop`) stay in it.
    let mut routine = String::new();
    let mut routine_data = None;
    let mut counters: Vec<Counter> = (0..nsec).map(Counter::new).collect();
    for (i, s) in stmts.iter().enumerate() {
        if let (Some(pricing), Some(label)) = (pricing, &s.label)
            && !label.starts_with(&format!("{routine}."))
        {
            routine.clone_from(label);
            routine_data = pricing.data.get(label).copied();
        }
        // Pass-2 errors and warnings are stamped with the statement's file
        // (U6), so a failure inside an included file names that file.
        let stamp = |e: AsmError| stamp(e, s);
        let sec = sec_idx[i];
        let buf = &mut out[sec];
        if matches!(s.kind, Stmt::Org(_) | Stmt::OffsetSection(_)) {
            buf.base = origins[sec];
        }
        let counter = &mut counters[sec];
        counter.at = buf.base + buf.bytes.len() as i64;
        counter.enter(place[i], &origins, nsec);
        // How far the addresses here are from where the bytes load, and how
        // far those are from where the file's relocations count from.
        let shift = counter.shift;
        let base = buf.base + shift;
        let load = bases[sec] - base;
        // What the labels and `*` here belong to.
        let (written_in, sec) = (sec, place[i]);
        let mut extra_from = usize::MAX;
        // A segment's own start is its alignment boundary.
        let aligns_from = if output == Output::Tos && sec < nsec {
            buf.bytes.len() as i64
        } else {
            counter.pc()
        };
        if let Some((pad, fill)) = s.kind.pad_at(aligns_from, &syms, s.line).map_err(stamp)? {
            // What a `cnop` or an `odd` adds past the boundary is data.
            if let PadFill::Cnop { to_boundary } = fill
                && pad > to_boundary
            {
                extra_from = buf.bytes.len() + to_boundary.max(0) as usize;
            }
            fill.append(buf, pad, s.label.is_some(), aligns_from, sec >= nsec);
        }
        // Span start is measured *after* the align pad: the hidden pad bytes
        // are fill, not this statement's emission (the padding rule — no span).
        let span_start = buf.bytes.len();
        let relocs_before = buf.relocs.len();
        match &s.kind {
            Stmt::Empty
            | Stmt::End
            | Stmt::Equ(..)
            | Stmt::Set(..)
            | Stmt::Even
            | Stmt::Odd
            | Stmt::FloatName(..)
            | Stmt::PushSection
            | Stmt::PopSection
            | Stmt::Section(..)
            | Stmt::Org(_)
            | Stmt::Block(_)
            | Stmt::OffsetSection(_)
            | Stmt::Align(_)
            | Stmt::Cnop(..) => {}
            Stmt::FillTo(to, fill) => {
                // vasm lines the pattern up with the section's own addresses,
                // which count from its start.
                let at = base + buf.bytes.len() as i64 - bases[written_in];
                let n = fill_to_size(
                    to,
                    &syms,
                    sec,
                    origins[written_in],
                    at - origins[written_in],
                    s.line,
                )
                .map_err(stamp)?
                .ok_or_else(|| {
                    stamp(AsmError::new(s.line, "`rorg` expression must be constant"))
                })?;
                let fill = match fill {
                    Some(e) if syms.base(e, sec) == Base::Abs => {
                        eval(e, &syms, at, s.line).map_err(stamp)?
                    }
                    Some(_) => {
                        return Err(stamp(AsmError::new(s.line, "`rorg` fill must be constant")));
                    }
                    None => 0,
                };
                if i32::try_from(fill).is_err() && u32::try_from(fill).is_err() {
                    warnings.push(
                        Warning::new(s.line, "target data type overflow (32 bits)").in_file(s.file),
                    );
                }
                fill_space(&mut buf.bytes, at, n as usize, fill as u32);
            }
            Stmt::Nothing
            | Stmt::Opt(_)
            | Stmt::Register
            | Stmt::RegisterList(..)
            | Stmt::BaseReg(..) => {}
            Stmt::Offset(..) => unreachable!("projection lowers offset directives"),
            Stmt::Arguments(..) | Stmt::Argument(..) | Stmt::Floats(..) | Stmt::Near(_) => {
                unreachable!("lowered before layout")
            }
            Stmt::Echo(text) => warnings.push(
                crate::engine::Warning::new(s.line, text.clone())
                    .in_file(s.file)
                    .with_kind(crate::engine::WarningKind::Note),
            ),
            Stmt::Fail(message) => return Err(stamp(AsmError::new(s.line, message.clone()))),
            // Emits nothing. The name is read off the parsed program by
            // `requested_output`, before any of this runs.
            Stmt::Output(_) => {}
            Stmt::Visible(names) => {
                for name in names {
                    // vasm answers `error 3007: undefined symbol <nope>`, after
                    // a warning naming which kind of visibility went unmet
                    // (87 for `xdef`, 62 for `global`). The warning is its
                    // classification of the same failure, so only the refusal
                    // is reproduced.
                    if syms.value(name).is_none() {
                        return Err(stamp(AsmError::new(
                            s.line,
                            format!("undefined symbol `{name}`"),
                        )));
                    }
                }
            }
            Stmt::Assert(cond, message) => {
                if eval(cond, &syms, base + buf.bytes.len() as i64, s.line).map_err(stamp)? == 0 {
                    return Err(stamp(AsmError::new(
                        s.line,
                        format!("assertion failed: {message}"),
                    )));
                }
            }
            Stmt::Raw(payload) => buf.bytes.extend_from_slice(payload),
            Stmt::LineTrap(line, e) => {
                let here = base + buf.bytes.len() as i64;
                output
                    .check_field(e, &syms, sec, (12, Field::Constant), here, s.line)
                    .map_err(stamp)?;
                let v = eval(e, &syms, here, s.line).map_err(stamp)?;
                check_operand(v, 0, 0xfff, s.line).map_err(stamp)?;
                buf.bytes
                    .extend_from_slice(&(line | v as u16).to_be_bytes());
            }
            Stmt::Dc(size, items) | Stmt::Relative(size, items) => {
                for e in items {
                    if output == Output::Flat
                        && matches!(s.kind, Stmt::Relative(..))
                        && syms.base(e, sec) == Base::Complex
                    {
                        return Err(stamp(AsmError::new(
                            s.line,
                            "illegal relocation: `dr` needs a label in this section",
                        )));
                    }
                    // A longword `dc.l <label>` stores the label's
                    // section-relative offset and needs a RELOC32 so the loader
                    // fixes it up — the same as an absolute address in an
                    // instruction. Data tables of pointers into another hunk
                    // (e.g. flock's `vehtab: dc.l tractx …`) rely on this.
                    let mut moved = 0;
                    if size.bytes() == 4
                        && let Some(target) = syms.relocated_by(e, sec)
                    {
                        moved = syms.moved_star(e, sec).unwrap_or(0);
                        buf.relocs
                            .push(((bases[written_in] + buf.bytes.len() as i64) as u32, target));
                    } else {
                        let here = base + buf.bytes.len() as i64;
                        output
                            .check_field(
                                e,
                                &syms,
                                sec,
                                (size.bytes() as u32 * 8, Field::Value),
                                here,
                                s.line,
                            )
                            .map_err(stamp)?;
                    }
                    // `*` is each item's own address: `dc.w *,*` is two
                    // different words.
                    let here = base + buf.bytes.len() as i64;
                    let value =
                        signed_operand(eval(e, &syms, here, s.line).map_err(stamp)?) + moved;
                    let bits = size.bytes() * 8;
                    if bits < 32 && !(-(1 << (bits - 1))..1 << bits).contains(&value) {
                        return Err(stamp(AsmError::new(
                            s.line,
                            format!("{value} is out of range for {bits}-bit data"),
                        )));
                    }
                    push_sized(&mut buf.bytes, value, *size);
                }
            }
            Stmt::Ds(size, count) | Stmt::Dx(size, count) => {
                if output != Output::Flat
                    && matches!(
                        syms.base(count, sec),
                        Base::Rel(_) | Base::Distance(_) | Base::Complex
                    )
                {
                    return Err(stamp(AsmError::new(
                        s.line,
                        "expression must be constant: a `ds` count cannot depend on where a section loads",
                    )));
                }
                let n = count_of(count, &syms, s.line).map_err(stamp)?;
                buf.bytes.resize(buf.bytes.len() + n * size.bytes(), 0);
            }
            Stmt::Dcb(size, count, value) => {
                let n = count_of(count, &syms, s.line).map_err(stamp)?;
                // One value for every copy, so `*` is where the first lands.
                let here = base + buf.bytes.len() as i64;
                let mut v = eval(value, &syms, here, s.line).map_err(stamp)?;
                // Each copy of a relocatable longword is relocated, as one
                // `dc.l` is. vasm lists them last copy first.
                let base = syms.base(value, sec);
                if size.bytes() == 4 && output != Output::Flat && matches!(base, Base::Distance(_))
                {
                    v += here;
                    warnings.push(distance_read_as_place(s));
                }
                if size.bytes() == 4
                    && let Base::Rel(target) | Base::Distance(target) = base
                {
                    let start = (bases[written_in] + buf.bytes.len() as i64) as u32;
                    for k in (0..n as u32).rev() {
                        buf.relocs.push((start + 4 * k, target));
                    }
                } else {
                    output
                        .check_field(
                            value,
                            &syms,
                            sec,
                            // vasm takes no byte or word distance here.
                            (size.bytes() as u32 * 8, Field::Constant),
                            here,
                            s.line,
                        )
                        .map_err(stamp)?;
                }
                for _ in 0..n {
                    push_sized(&mut buf.bytes, v, *size);
                }
            }
            Stmt::Insn {
                mnemonic,
                size,
                operands,
                trailing_immediate_suffix,
            } => {
                let here = base + buf.bytes.len() as i64;
                // The optimiser works in 32-bit addresses. Check wider
                // immediates before a rewrite can lose the overflowing bits.
                for operand in operands {
                    if let Opnd::Imm(expr) = operand {
                        let value = signed_operand(eval(expr, &syms, here, s.line).map_err(stamp)?);
                        if i32::try_from(value).is_err() {
                            return Err(stamp(AsmError::new(
                                s.line,
                                "immediate operand out of range",
                            )));
                        }
                    }
                }
                let before = warnings.len();
                if *trailing_immediate_suffix {
                    warnings.push(Warning::new(s.line, "trailing garbage in operand"));
                }
                let env = optimize::Env {
                    syms: &syms,
                    sec,
                    optimize: optimize && s.optimize,
                    line: s.line,
                };
                let settled = optimize::optimize(
                    mnemonic,
                    *size,
                    operands,
                    &env,
                    here,
                    sizes.last[i],
                    sizes.changes[i] > MAX_SIZE_CHANGES,
                    Some(warnings),
                )
                .map_err(stamp)?;
                for c in &settled.insns {
                    let at = base + buf.bytes.len() as i64;
                    let (bytes, relocs) = match encode(c, &syms, sec, output, at, s.line, warnings)
                    {
                        Ok(encoded) => encoded,
                        Err(error) if error.code == crate::contract::Code::BranchOutOfRange => {
                            branch_errors.push(stamp(error));
                            // Preserve the settled address of every later statement.
                            let size = concrete_size(c, s.line).map_err(stamp)? as usize;
                            buf.bytes.resize(buf.bytes.len() + size, 0);
                            continue;
                        }
                        Err(error) => return Err(stamp(error)),
                    };
                    let waits = pricing
                        .map(|p| {
                            instruction_waits(
                                c,
                                (sec, flags[written_in]),
                                &flags,
                                &syms,
                                at,
                                s.line,
                                p.machine,
                                routine_data,
                            )
                        })
                        .transpose()
                        .map_err(stamp)?;
                    match cycle_record(&bytes, s.file, s.line, at - base, waits) {
                        Some(record) => cycles.push((written_in as debug198x::SectionId, record)),
                        None => cycle_coverage = crate::engine::CycleCoverage::Partial,
                    }
                    buf.bytes.extend_from_slice(&bytes);
                    buf.relocs.extend(
                        relocs
                            .into_iter()
                            .map(|(offset, target)| (offset.wrapping_add(load as u32), target)),
                    );
                }
                for w in &mut warnings[before..] {
                    w.file = s.file;
                }
                if base + buf.bytes.len() as i64 - here != sizes.atom[i] {
                    return Err(stamp(AsmError::new(
                        s.line,
                        "internal: an instruction's size moved after layout",
                    )));
                }
            }
        }
        if output != Output::Flat
            && out[written_in].relocs[relocs_before..]
                .iter()
                .any(|(_, target)| *target != written_in)
            && s.kind.fields().any(|e| syms.moved_star(e, sec).is_some())
        {
            warnings.push(
                Warning::new(
                    s.line,
                    "vasm takes a relocated `*` from the last section to use one, so this \
                     address is in another section: use a label instead",
                )
                .in_file(s.file),
            );
        }
        let emitted = out[written_in].bytes.len() - span_start;
        let buf = &mut out[written_in];
        if matches!(s.kind, Stmt::Dx(..)) {
            buf.loaded.get_or_insert(span_start);
        } else if (emitted > 0 || buf.bytes.len() > extra_from)
            && let Some(loaded) = buf.loaded.take()
            && loaded > 0
            && output == Output::Hunks
            && buf.kind != HunkKind::Bss
        {
            warnings.push(
                Warning::new(
                    s.line,
                    "data after `dx`, so the space `dx` reserved is written to the file",
                )
                .in_file(s.file),
            );
        }
        if output == Output::Tos
            && out[written_in].kind == HunkKind::Bss
            && emitted > 0
            && !matches!(s.kind, Stmt::Ds(..) | Stmt::Dx(..))
        {
            warnings.push(Warning::new(s.line, "initialized data in bss").in_file(s.file));
        }
        if emitted > 0 && written_in < written {
            dbg_lines.push((
                s.file,
                s.line as u32,
                written_in as debug198x::SectionId,
                span_start as u64,
                emitted as u64,
            ));
        }
    }

    if let Some(error) = AsmError::gather(branch_errors) {
        return Err(error);
    }

    // The debug read-out's symbols: every label at its `(section, offset)`
    // placement (the final layout's value is the section-relative offset,
    // aligns included), and every `equ` as a constant.
    let consts = syms.values();
    let mut dbg_symbols: Vec<debug198x::Symbol> = Vec::new();
    for (i, s) in stmts.iter().enumerate() {
        if matches!(s.kind, Stmt::Set(..)) {
            continue;
        }
        let Some(label) = &s.label else { continue };
        let Some(value) = consts.get(label) else {
            continue;
        };
        let kind = if matches!(s.kind, Stmt::Equ(..)) || place[i] >= written {
            debug198x::SymbolKind::Const {
                value: *value as u64,
            }
        } else {
            debug198x::SymbolKind::Label {
                section: sec_idx[i] as debug198x::SectionId,
                offset: (*value - out[sec_idx[i]].base) as u64,
                space: None,
            }
        };
        dbg_symbols.push(debug198x::Symbol {
            name: label.clone(),
            kind,
        });
    }
    // The section table: source section name, `base: None` throughout —
    // hunks are relocatable, so offsets stay section-relative and a consumer
    // (the Emu198x importer) supplies actual load addresses via a `BaseMap`.
    let dbg_sections: Vec<debug198x::Section> = sec_meta
        .iter()
        .take(written)
        .enumerate()
        .map(|(id, (name, _, _))| debug198x::Section {
            id: id as debug198x::SectionId,
            name: name.clone(),
            base: None,
            space: None,
        })
        .collect();

    out.truncate(written);
    Ok((
        out,
        DebugCaptureMulti {
            windows: BTreeMap::new(),
            cycle_coverage,
            file_offsets: BTreeMap::new(),
            cycles,
            sections: dbg_sections,
            symbols: dbg_symbols,
            lines: dbg_lines,
        },
    ))
}

/// The section vasm leaves its one `*` symbol in. It assembles section by
/// section, in the order the source opened them, and moves the symbol for each
/// `*` in a `dc`, an instruction or an `assert`. One in a `ds`, a `dcb` or an
/// `equ` is a label of its own.
fn last_to_read_star(stmts: &[Line], sec_idx: &[usize]) -> Option<usize> {
    let mut opened: Vec<usize> = Vec::new();
    let mut read: BTreeSet<usize> = BTreeSet::new();
    for (s, &sec) in stmts.iter().zip(sec_idx) {
        if !opened.contains(&sec) && !matches!(s.kind, Stmt::Empty | Stmt::Equ(..) | Stmt::Set(..))
        {
            opened.push(sec);
        }
        if s.kind.fields().any(reads_location) {
            read.insert(sec);
        }
    }
    opened.into_iter().rev().find(|sec| read.contains(sec))
}

/// What to say when vasm reads `far - near` as a place rather than a distance.
fn distance_read_as_place(s: &Line) -> Warning {
    Warning::new(
        s.line,
        "vasm reads this distance between sections as an address, so the program will not \
         hold the distance: name the label on its own",
    )
    .in_file(s.file)
}

/// Walk one section again and again until it settles, as vasm's
/// `resolve_section` does, and answer how many walks that took.
///
/// A label takes its new place as the walk reaches it. For the first
/// [`FAST_PASSES`] walks every statement is sized afresh (more, while nothing
/// grows); after that, once anything moves in a walk, the rest of that walk
/// keeps its sizes, and a statement that keeps changing size is sized with
/// vasm's `RESOLVE_WARN` set.
fn resolve_section(
    stmts: &[Line],
    members: &[usize],
    (sec, name, place, origins): (usize, &str, &[usize], &[i64]),
    syms: &mut Syms,
    sizes: &mut Sizes,
    optimize: bool,
) -> Result<u32, AsmError> {
    let mut fast = FAST_PASSES;
    let mut pass = 0;
    loop {
        pass += 1;
        if pass >= MAX_PASSES {
            return Err(AsmError::new(
                0,
                format!("cannot resolve section `{name}`, maximum number of passes reached"),
            ));
        }
        let mut done = true;
        let mut extend_fast = pass <= fast;
        let mut counter = Counter::new(sec);
        for &i in members {
            let s = &stmts[i];
            counter.enter(place[i], origins, syms.sections());
            if matches!(s.kind, Stmt::Org(_) | Stmt::OffsetSection(_)) {
                counter.at = origins[sec];
            }
            if let Stmt::Equ(name, e) = &s.kind {
                // `*` in an `equ` is a label where the `equ` stands.
                if syms.place_equ(name, e, place[i], counter.pc()) && reads_location(e) {
                    done = false;
                }
                continue;
            }
            if let Stmt::Set(name, e) = &s.kind {
                if syms.place_set(name, e, place[i], counter.pc()) && reads_location(e) {
                    done = false;
                }
                continue;
            }
            if align_and_place_label(s, &mut counter, syms)? {
                done = false;
            }
            if pass > fast && !done && matches!(s.kind, Stmt::Insn { .. }) {
                counter.at += sizes.atom[i];
                continue;
            }
            let warn = sizes.changes[i] > MAX_SIZE_CHANGES;
            let size = size_of(
                s,
                (place[i], origins[sec]),
                counter.pc(),
                syms,
                optimize && s.optimize,
                &mut sizes.last[i],
                warn,
            )?;
            if size != sizes.atom[i] {
                done = false;
                if pass > fast {
                    sizes.changes[i] += 1;
                } else if size > sizes.atom[i] {
                    extend_fast = false;
                }
                sizes.atom[i] = size;
            }
            counter.at += size;
        }
        if extend_fast {
            fast += 1;
        }
        if done {
            return Ok(pass);
        }
    }
}

/// Whether an expression names a label, whose address vasm does not take for a
/// constant even where it is one.
fn reads_label(e: &Expr, stmts: &[Line]) -> bool {
    match e {
        Expr::Num(_) | Expr::Pc => false,
        Expr::Sym(name) => stmts.iter().any(|s| {
            s.label.as_ref() == Some(name) && !matches!(s.kind, Stmt::Equ(..) | Stmt::Set(..))
        }),
        Expr::Lo(x)
        | Expr::Hi(x)
        | Expr::Bank(x)
        | Expr::Neg(x)
        | Expr::BitNot(x)
        | Expr::FixRound(x)
        | Expr::TrailingZeros(x)
        | Expr::LogNot(x) => reads_label(x, stmts),
        Expr::Bin(_, l, r) => reads_label(l, stmts) || reads_label(r, stmts),
    }
}

/// Whether an expression reads the location counter.
fn reads_location(e: &Expr) -> bool {
    match e {
        Expr::Pc => true,
        Expr::Num(_) | Expr::Sym(_) => false,
        Expr::Lo(x)
        | Expr::Hi(x)
        | Expr::Bank(x)
        | Expr::Neg(x)
        | Expr::BitNot(x)
        | Expr::FixRound(x)
        | Expr::TrailingZeros(x)
        | Expr::LogNot(x) => reads_location(x),
        Expr::Bin(_, l, r) => reads_location(l) || reads_location(r),
    }
}

/// Where a settled section's location counter ends.
fn end_of(
    stmts: &[Line],
    members: &[usize],
    (sec, place, origins): (usize, &[usize], &[i64]),
    syms: &Syms,
    sizes: &Sizes,
) -> Result<i64, AsmError> {
    let mut end = Counter::new(sec);
    for &i in members {
        let s = &stmts[i];
        end.enter(place[i], origins, syms.sections());
        if matches!(s.kind, Stmt::OffsetSection(_)) {
            end.at = origins[sec];
        }
        if let Some((pad, _)) = s
            .kind
            .pad_at(end.pc(), syms, s.line)
            .map_err(|e| stamp(e, s))?
        {
            end.at += pad;
        }
        end.at += sizes.atom[i];
    }
    Ok(end.at)
}

/// A label on a cnop line sits at the boundary, before the extra offset.
/// Both layout passes must use that address even when the padding changes.
fn align_and_place_label(
    s: &Line,
    counter: &mut Counter,
    syms: &mut Syms,
) -> Result<bool, AsmError> {
    let mut label_pc = counter.pc();
    if let Some((pad, fill)) = s
        .kind
        .pad_at(counter.pc(), syms, s.line)
        .map_err(|e| stamp(e, s))?
    {
        label_pc += match fill {
            PadFill::Zero => pad,
            PadFill::Cnop { to_boundary } => to_boundary,
        };
        counter.at += pad;
    }
    Ok(s.label
        .as_ref()
        .is_some_and(|label| syms.place_label(label, counter.place, label_pc)))
}

/// A statement's size at `pc`, with the symbols as they stand. An instruction
/// goes through vasm's optimiser, which reads and updates its `last` size.
fn size_of(
    s: &Line,
    (sec, origin): (usize, i64),
    pc: i64,
    syms: &Syms,
    optimize: bool,
    last: &mut i32,
    resolve_warn: bool,
) -> Result<i64, AsmError> {
    Ok(match &s.kind {
        Stmt::Insn {
            mnemonic,
            size,
            operands,
            ..
        } => {
            let env = optimize::Env {
                syms,
                sec,
                optimize,
                line: s.line,
            };
            let settled = optimize::optimize(
                mnemonic,
                *size,
                operands,
                &env,
                pc,
                *last,
                resolve_warn,
                None,
            )
            .map_err(|e| stamp(e, s))?;
            let mut n = 0;
            for c in &settled.insns {
                n += concrete_size(c, s.line).map_err(|e| stamp(e, s))?;
            }
            if !settled.retain_last_size {
                *last = n as i32;
            }
            n
        }
        // A count not known yet sizes as nothing, as vasm's first pass does.
        Stmt::Ds(size, count) | Stmt::Dx(size, count) | Stmt::Dcb(size, count, _) => {
            match eval(count, syms, 0, s.line) {
                Ok(v) if v >= 0 => v * size.bytes() as i64,
                Ok(v) => {
                    return Err(stamp(
                        AsmError::new(s.line, format!("negative repeat count {v}")),
                        s,
                    ));
                }
                Err(_) => 0,
            }
        }
        Stmt::FillTo(to, _) => fill_to_size(to, syms, sec, origin, pc - origin, s.line)
            .map_err(|e| stamp(e, s))?
            .unwrap_or(0),
        Stmt::Dc(size, items) | Stmt::Relative(size, items) => (items.len() * size.bytes()) as i64,
        Stmt::LineTrap(..) => 2,
        Stmt::Raw(payload) => payload.len() as i64,
        _ => 0,
    })
}

/// How many bytes `rorg to` writes, `at` bytes into a section that starts at
/// `origin`, or `None` if `to` has no value yet.
///
/// # Errors
/// An address that moves when the section loads, or a negative distance, which
/// vasm tries to fill the whole address space for.
fn fill_to_size(
    to: &Expr,
    syms: &Syms,
    sec: usize,
    origin: i64,
    at: i64,
    line: usize,
) -> Result<Option<i64>, AsmError> {
    match syms.base(to, sec) {
        Base::Undefined => return Ok(None),
        Base::Abs => {}
        _ => return Err(AsmError::new(line, "`rorg` expression must be constant")),
    }
    let to = eval(to, syms, origin + at, line)? as i32;
    if to < 0 {
        return Err(AsmError::new(
            line,
            format!("`rorg {to}` is before the start of the section"),
        ));
    }
    Ok(Some((i64::from(to) - at).max(0)))
}

/// Write `n` bytes of `fill` at the address `at`, as vasm does: a value one to
/// four bytes wide, repeated from the next multiple of its width, with zeros
/// where a whole one does not fit.
fn fill_space(out: &mut Vec<u8>, at: i64, n: usize, fill: u32) {
    let bytes = fill.to_be_bytes();
    let used = (fill.leading_zeros() as usize / 8).min(3);
    let pattern = &bytes[used..];
    let lead = (align_pad(at, pattern.len() as i64) as usize).min(n);
    let end = out.len() + n;
    out.resize(out.len() + lead, 0);
    while out.len() + pattern.len() <= end {
        out.extend_from_slice(pattern);
    }
    out.resize(end, 0);
}

/// Whether a statement contributes bytes to its section (so it forces an
/// implicit code section when none has been opened yet).
fn stmt_emits(kind: &Stmt) -> bool {
    matches!(
        kind,
        Stmt::Insn { .. }
            | Stmt::Dc(..)
            | Stmt::Ds(..)
            | Stmt::Dx(..)
            | Stmt::Relative(..)
            | Stmt::LineTrap(..)
            | Stmt::Dcb(..)
            | Stmt::Even
            | Stmt::Odd
            | Stmt::FillTo(..)
            | Stmt::Raw(_)
    )
}

/// Whether a statement before any `section` opens vasm's default one: one
/// that emits, or a label, which vasm places in a section of its own even
/// with nothing after it (an empty code hunk, or a label at 0 in `org 0`).
fn opens_default_section(s: &Line) -> bool {
    stmt_emits(&s.kind) || (s.label.is_some() && !matches!(s.kind, Stmt::Equ(..) | Stmt::Set(..)))
}

/// Refuse a name defined twice (#126), while letting `set` redefine a symbol
/// that `set` defined (#1259).
///
/// Label then label (or `set` then label) is *"label <x> redefined"*, and
/// anything else involving a collision (`equ` with anything, or label then
/// `set`) is *"repeatedly defined symbol <x>"*.
///
/// This is its own pass rather than a check inside the layout passes, which
/// walk each section many times and would report the same collision each walk.
fn check_redefinitions(stmts: &[Line]) -> Result<(), AsmError> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum DefKind {
        Label,
        Equ,
        Set,
    }
    let mut seen: BTreeMap<&str, DefKind> = BTreeMap::new();
    for s in stmts {
        let (name, kind) = match &s.kind {
            Stmt::Equ(name, _) | Stmt::Argument(name, _) | Stmt::FloatName(name, _) => {
                (name.as_str(), DefKind::Equ)
            }
            Stmt::Set(name, _) => (name.as_str(), DefKind::Set),
            _ => match &s.label {
                Some(label) => (label.as_str(), DefKind::Label),
                None => continue,
            },
        };
        match (seen.insert(name, kind), kind) {
            // `set` may redefine a symbol previously defined by `set`.
            (Some(DefKind::Set), DefKind::Set) => {}
            // A plain label colliding with an earlier label or `set`.
            (Some(DefKind::Label | DefKind::Set), DefKind::Label) => {
                return Err(stamp(
                    AsmError::new(s.line, format!("label `{name}` redefined")),
                    s,
                ));
            }
            // Any collision involving an `equ`, or label then `set`.
            (Some(_), _) => {
                return Err(stamp(
                    AsmError::new(s.line, format!("repeatedly defined symbol `{name}`")),
                    s,
                ));
            }
            (None, _) => {}
        }
        // `cargs` can't redefine a name, but `set` may redefine one of its.
        if matches!(s.kind, Stmt::Argument(..)) {
            seen.insert(name, DefKind::Set);
        }
    }
    Ok(())
}

/// Read each `cargs` name as the `set` or `equ` it behaves as. It is an `equ`,
/// readable above its definition, unless a `set` changes it.
fn lower_arguments(stmts: &mut [Line]) {
    let set: BTreeSet<String> = stmts
        .iter()
        .filter_map(|s| match &s.kind {
            Stmt::Set(name, _) => Some(name.clone()),
            _ => None,
        })
        .collect();
    for s in stmts {
        if let Stmt::Argument(name, value) = &s.kind {
            let (name, value) = (name.clone(), value.clone());
            s.kind = if set.contains(&name) {
                Stmt::Set(name, value)
            } else {
                Stmt::Equ(name, value)
            };
        }
    }
}

/// Give every `set` definition its own unique internal name and rewrite later
/// reads to point at the binding in force at that point in source order.
///
/// This preserves vasm's point-in-source semantics (including `A set A-1`,
/// `B set A+1; A set 10`, and `set` inside `rept`) while letting expressions
/// that mention labels, `*`, or forward `equ`s resolve through [`Syms`].
fn rename_sets(stmts: &mut [Line]) {
    let mut current: BTreeMap<String, String> = BTreeMap::new();
    let mut counter: BTreeMap<String, u32> = BTreeMap::new();
    let swap = |e: Expr, current: &BTreeMap<String, String>| {
        if current.is_empty() {
            return e;
        }
        crate::ast::map_sym_expr(e, &mut |name| {
            Expr::Sym(current.get(&name).cloned().unwrap_or(name))
        })
    };
    let swap_opnd = |op: Opnd, current: &BTreeMap<String, String>| match op {
        Opnd::Abs(e) => Opnd::Abs(swap(e, current)),
        Opnd::AbsW(e) => Opnd::AbsW(swap(e, current)),
        Opnd::AbsL(e) => Opnd::AbsL(swap(e, current)),
        Opnd::Imm(e) => Opnd::Imm(swap(e, current)),
        Opnd::Idx {
            reg,
            disp,
            index,
            long,
            bit,
        } => Opnd::Idx {
            reg,
            disp: swap(disp, current),
            index,
            long,
            bit,
        },
        Opnd::Mem {
            mode,
            reg,
            bit,
            disp: Some(e),
        } => Opnd::Mem {
            mode,
            reg,
            bit,
            disp: Some(swap(e, current)),
        },
        other => other,
    };
    for s in stmts {
        let old = std::mem::replace(&mut s.kind, Stmt::Empty);
        s.kind = match old {
            Stmt::Set(name, e) => {
                // Evaluate the right-hand side against the *previous* binding
                // so `A set A-1` reads the old value of `A`.
                let rhs = swap(e, &current);
                let id = counter.entry(name.clone()).or_default();
                let fresh = format!("\0set:{name}:{id}");
                *id += 1;
                current.insert(name, fresh.clone());
                Stmt::Set(fresh, rhs)
            }
            Stmt::Equ(name, e) => Stmt::Equ(name, swap(e, &current)),
            Stmt::Dc(size, items) => {
                Stmt::Dc(size, items.into_iter().map(|e| swap(e, &current)).collect())
            }
            Stmt::Ds(size, count) => Stmt::Ds(size, swap(count, &current)),
            Stmt::Dx(size, count) => Stmt::Dx(size, swap(count, &current)),
            Stmt::Relative(size, items) => {
                Stmt::Relative(size, items.into_iter().map(|e| swap(e, &current)).collect())
            }
            Stmt::LineTrap(line, e) => Stmt::LineTrap(line, swap(e, &current)),
            Stmt::BaseReg(reg, Some(e)) => Stmt::BaseReg(reg, Some(swap(e, &current))),
            Stmt::Dcb(size, count, v) => Stmt::Dcb(size, swap(count, &current), swap(v, &current)),
            Stmt::Align(e) => Stmt::Align(swap(e, &current)),
            Stmt::Org(e) => Stmt::Org(swap(e, &current)),
            Stmt::Block(e) => Stmt::Block(swap(e, &current)),
            Stmt::OffsetSection(Some(e)) => Stmt::OffsetSection(Some(swap(e, &current))),
            Stmt::Cnop(a, b) => Stmt::Cnop(swap(a, &current), swap(b, &current)),
            Stmt::FillTo(to, fill) => {
                Stmt::FillTo(swap(to, &current), fill.map(|e| swap(e, &current)))
            }
            Stmt::Assert(e, msg) => Stmt::Assert(swap(e, &current), msg),
            Stmt::Insn {
                mnemonic,
                size,
                operands,
                trailing_immediate_suffix,
            } => Stmt::Insn {
                mnemonic,
                size,
                operands: operands
                    .into_iter()
                    .map(|o| swap_opnd(o, &current))
                    .collect(),
                trailing_immediate_suffix,
            },
            other => other,
        };
    }
}

/// Make each displacement from a register `basereg` has set count from the
/// label it points at. vasm does this to one that is an address, by whatever
/// name, and leaves a number or the distance between two labels alone. Where
/// the labels' addresses are `fixed`, it does it to a distance too.
fn count_from_bases(
    stmts: &mut [Line],
    fixed: &[bool],
    warnings: &mut Vec<Warning>,
) -> Result<(), AsmError> {
    if !stmts.iter().any(|s| matches!(s.kind, Stmt::BaseReg(..))) {
        return Ok(());
    }
    let mut names = Names::default();
    for (s, &fixed) in stmts.iter().zip(fixed) {
        match &s.kind {
            Stmt::Equ(name, e) | Stmt::Set(name, e) => {
                names.values.insert(name.clone(), (e.clone(), fixed));
            }
            _ => names
                .labels
                .extend(s.label.clone().map(|label| (label, fixed))),
        }
    }
    let mut bases: [Option<Expr>; 7] = Default::default();
    for (s, &fixed) in stmts.iter_mut().zip(fixed) {
        match &mut s.kind {
            Stmt::BaseReg(reg, Some(label)) => {
                let base = &mut bases[usize::from(*reg)];
                if base.is_some() {
                    let message = format!("`basereg` is already using a{reg}");
                    return Err(stamp(AsmError::new(s.line, message), s));
                }
                *base = Some(label.clone());
            }
            Stmt::BaseReg(reg, None) => {
                if bases[usize::from(*reg)].take().is_none() {
                    let message = format!("no `basereg` is using a{reg}");
                    warnings.push(Warning::new(s.line, message).in_file(s.file));
                }
            }
            Stmt::Insn { operands, .. } => {
                for operand in operands {
                    let (reg, disp) = match operand {
                        Opnd::Mem {
                            mode: 5,
                            reg,
                            disp: Some(disp),
                            ..
                        } => (*reg, disp),
                        Opnd::Idx { reg, disp, bit, .. } if *bit == ea::IX => (*reg, disp),
                        _ => continue,
                    };
                    if let Some(Some(base)) = bases.get(usize::from(reg))
                        && names.make_address(disp, fixed)
                    {
                        let from = std::mem::replace(disp, Expr::Pc);
                        *disp = Expr::Bin(BinOp::Sub, Box::new(from), Box::new(base.clone()));
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// What [`count_from_bases`] knows of each name: the labels, and the values
/// `equ` and `set` give, with whether the addresses where each stands are fixed.
#[derive(Default)]
struct Names {
    labels: BTreeMap<String, bool>,
    values: BTreeMap<String, (Expr, bool)>,
}

impl Names {
    /// Whether vasm takes `e` for an address, read where addresses are `fixed`
    /// or not.
    fn make_address(&self, e: &Expr, fixed: bool) -> bool {
        let mut any_fixed = false;
        self.count(e, fixed, &mut any_fixed, 0) == Some(1) || any_fixed
    }

    /// How many addresses `e` adds up, less those it takes away: 1 is an
    /// address, and 0 a number. `None` is neither, such as an address doubled.
    fn count(&self, e: &Expr, fixed: bool, any_fixed: &mut bool, depth: u32) -> Option<i32> {
        match e {
            Expr::Num(_) => Some(0),
            Expr::Pc => {
                *any_fixed |= fixed;
                Some(1)
            }
            Expr::Sym(name) => match (self.labels.get(name), self.values.get(name)) {
                (Some(fixed), _) => {
                    *any_fixed |= fixed;
                    Some(1)
                }
                (None, Some((value, fixed))) if depth < resolve::EQU_DEPTH => {
                    self.count(value, *fixed, any_fixed, depth + 1)
                }
                _ => None,
            },
            Expr::Bin(op, l, r) => {
                let l = self.count(l, fixed, any_fixed, depth);
                let r = self.count(r, fixed, any_fixed, depth);
                match (op, l?, r?) {
                    (BinOp::Add, l, r) => Some(l + r),
                    (BinOp::Sub, l, r) => Some(l - r),
                    (_, 0, 0) => Some(0),
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Encoding
// ---------------------------------------------------------------------------

/// Encode one settled instruction at `here`: its bytes, and the 32-bit
/// relocations among them. Every addressing mode is already chosen
/// ([`optimize::optimize`]), so this only lays out what it is given; an
/// unsized absolute is `(xxx).L`.
fn encode(
    c: &Concrete,
    syms: &Syms,
    cur_sec: usize,
    output: Output,
    here: i64,
    line: usize,
    warnings: &mut Vec<Warning>,
) -> Result<(Vec<u8>, Vec<Reloc>), AsmError> {
    let mnemonic = c.mnemonic.as_str();
    let operands = c.operands.as_slice();
    let size = c.size;
    let insn = m68k::SET
        .instruction(mnemonic)
        .ok_or_else(|| unknown_or_unmatched(mnemonic, line))?;
    let sz = size.unwrap_or(Size::W);
    let form = match_form(insn, operands).ok_or_else(|| {
        AsmError::new(line, format!("`{mnemonic}` has no form for those operands"))
    })?;

    let mut word = form.base | size_bits(form.size, sz);
    let mut ext: Vec<u8> = Vec::new();
    // Each relocation with the index of the operand it came from. The index
    // is used only to order them; see the reordering below.
    let mut relocs: Vec<(usize, Reloc)> = Vec::new();
    let mut branch: Option<i64> = None;
    // Whether the branch leaves its segment, for which vasm checks less.
    let mut far = false;
    let check_reloc = |e: &Expr, bits: u32, field: Field| {
        output.check_field(e, syms, cur_sec, (bits, field), here, line)
    };
    // MOVEM reverses its register mask when the effective address predecrements.
    let predec = operands
        .iter()
        .any(|o| matches!(o, Opnd::Mem { mode: 4, .. }));

    // The register-list mask always follows the opcode word directly, even in
    // `movem <ea>,reglist` where the list is written second. Emitting it in
    // operand order puts it after the effective address's extension words —
    // which is a different instruction, and which also shifts the address the
    // PC-relative displacement below is measured from.
    if let Some((slot, op)) = form
        .operands
        .iter()
        .zip(operands)
        .find(|(slot, _)| matches!(slot, Slot::RegList))
    {
        let _ = slot;
        let mask = reglist_mask(op);
        let mask = if predec { mask.reverse_bits() } else { mask };
        ext.extend_from_slice(&mask.to_be_bytes());
    }

    for (index, (slot, op)) in form.operands.iter().zip(operands).enumerate() {
        match (slot, op) {
            (Slot::Dn { shift }, Opnd::DReg(n)) => word |= u16::from(*n) << shift,
            (Slot::An { shift }, Opnd::AReg(n)) => word |= u16::from(*n) << shift,
            (Slot::AddrIndirect { shift, .. }, Opnd::Mem { reg, .. }) => {
                word |= u16::from(*reg) << shift;
            }
            (Slot::Quick8, Opnd::Imm(e)) => {
                check_reloc(e, 8, Field::Constant)?;
                let v = signed_operand(eval(e, syms, here, line)?);
                check_operand(v, -128, 255, line)?;
                if v > 127 {
                    warnings.push(Warning::new(line, "using signed MOVEQ operand as unsigned"));
                }
                word |= u16::from(v as u8);
            }
            // Fixed control-register tokens carry no opcode bits or extension.
            (Slot::Ccr, Opnd::Ccr) | (Slot::Sr, Opnd::Sr) | (Slot::Usp, Opnd::Usp) => {}
            (
                Slot::MovepDisp,
                Opnd::Mem {
                    reg, disp: Some(e), ..
                },
            ) => {
                check_reloc(e, 16, Field::Value)?;
                word |= u16::from(*reg);
                let v = eval(e, syms, here, line)?;
                ext.extend_from_slice(&(v as i16).to_be_bytes());
            }
            (Slot::Vec4, Opnd::Imm(e)) => {
                check_reloc(e, 4, Field::Constant)?;
                let v = signed_operand(eval(e, syms, here, line)?);
                check_operand(v, 0, 15, line)?;
                word |= v as u16;
            }
            (Slot::Quick3 { shift }, Opnd::Imm(e)) => {
                check_reloc(e, 3, Field::Constant)?;
                let v = signed_operand(eval(e, syms, here, line)?);
                check_operand(v, 1, 8, line)?;
                word |= ((v as u16) & 7) << shift;
            }
            (Slot::ImmWord, Opnd::Imm(e)) => {
                let v = eval(e, syms, here, line)?;
                match mnemonic {
                    "BTST" | "BCHG" | "BCLR" | "BSET" | "STOP" => {
                        let v = signed_operand(v);
                        let hi = if mnemonic == "STOP" { 65535 } else { 255 };
                        check_reloc(e, if mnemonic == "STOP" { 16 } else { 8 }, Field::Constant)?;
                        check_operand(v, 0, hi, line)?;
                        ext.extend_from_slice(&(v as u16).to_be_bytes());
                    }
                    _ => {
                        let size = if form.operands.iter().any(|slot| matches!(slot, Slot::Ccr)) {
                            Size::B
                        } else {
                            Size::W
                        };
                        check_reloc(e, size_bits_wide(size), Field::Value)?;
                        emit_immediate(&mut ext, v, size, line)?;
                    }
                }
            }
            (Slot::ImmSized, Opnd::Imm(e)) => {
                let v = eval(e, syms, here, line)?;
                // The immediate of `addi`/`subi`/`cmpi`/`andi`/`ori`/`eori`
                // holding a relocatable address is relocated like the `#label`
                // of an effective address (`resolve_ea`).
                check_reloc(e, size_bits_wide(sz), Field::Value)?;
                if matches!(sz, Size::L)
                    && let Some(target_sec) = relocation(e, syms, cur_sec)
                {
                    relocs.push((index, ((here + 2 + ext.len() as i64) as u32, target_sec)));
                }
                emit_immediate(&mut ext, relocated_value(e, syms, cur_sec, v), sz, line)?;
            }
            (Slot::ImmSized, Opnd::Single(e)) => {
                ext.extend_from_slice(&e.single_bits(line)?.to_be_bytes());
            }
            // Already emitted, ahead of the loop, so that it lands
            // immediately after the opcode word.
            (Slot::RegList, _) => {}
            (Slot::Ea { shift, dest, .. }, _) => {
                match op {
                    Opnd::Imm(e) => check_reloc(e, size_bits_wide(sz), Field::Value)?,
                    Opnd::Abs(e) | Opnd::AbsL(e) => check_reloc(e, 32, Field::Value)?,
                    Opnd::AbsW(e) => check_reloc(e, 16, Field::Value)?,
                    Opnd::Mem {
                        mode,
                        disp: Some(e),
                        ..
                    } => check_reloc(
                        e,
                        16,
                        if *mode == 7 {
                            Field::PcRelative
                        } else {
                            Field::Displacement
                        },
                    )?,
                    Opnd::Idx { disp, bit, .. } => {
                        check_reloc(disp, 8, Field::pc_relative(*bit == ea::PCX))?
                    }
                    _ => {}
                }
                // PC-relative displacement, when chosen, is measured from this
                // operand's own extension word (after the opcode and any prior
                // operand's extension words).
                let pc_ext = here + 2 + ext.len() as i64;
                if let Opnd::Mem {
                    mode: 7,
                    disp: Some(e),
                    ..
                }
                | Opnd::Idx {
                    disp: e,
                    bit: ea::PCX,
                    ..
                } = op
                    && is_displacement(e, syms, cur_sec)
                {
                    warnings.push(Warning::new(
                        line,
                        "this number is the displacement itself, not an address to reach",
                    ));
                }
                let (field6, words, reloc) =
                    resolve_ea(op, sz, *dest, syms, cur_sec, pc_ext, here, line)?;
                word |= field6 << shift;
                if let Some(target_sec) = reloc {
                    relocs.push((index, (pc_ext as u32, target_sec)));
                }
                ext.extend_from_slice(&words);
            }
            (Slot::BranchW | Slot::DispW, Opnd::Abs(e)) => {
                let short = matches!(slot, Slot::BranchW) && matches!(size, Some(Size::B));
                check_reloc(e, if short { 8 } else { 16 }, Field::PcRelative)?;
                let v = eval(e, syms, here, line)?;
                branch = Some(reached(e, syms, cur_sec, v, here));
                far = output == Output::Tos
                    && matches!(syms.base(e, cur_sec), Base::Rel(sec) if sec != cur_sec);
            }
            // `match_form` guarantees shapes fit, so other pairings can't occur.
            _ => return Err(AsmError::new(line, "internal: operand/slot mismatch")),
        }
    }

    // vasm records an instruction's relocations last operand first, not in the
    // order its extension words are laid out. `move.w abs,abs` puts the source
    // address at the lower offset and the destination at the higher one, and
    // vasm still lists the destination first — so the RELOC32 table is not
    // ascending, and sorting it or emitting in slot order both diverge. The
    // immediate forms do the same: `cmpi.l #label,abs` lists the absolute
    // address ahead of the immediate.
    //
    // Invisible at runtime, since a loader applies every entry whatever the
    // order, and fatal to byte-identity, which is the claim. Found by flock
    // units 15-18, the first curriculum source to use the two-absolute form.
    relocs.sort_by_key(|(index, _)| std::cmp::Reverse(*index));
    let relocs: Vec<Reloc> = relocs.into_iter().map(|(_, reloc)| reloc).collect();

    if let Some(target) = branch {
        // 68000 branch displacement is relative to PC after the opcode word.
        let disp = wrap32(target - (here + 2));
        // `.s`/`.b` selects the short form: an 8-bit displacement packed into
        // the opcode word's low byte, no extension word. Anything else (`.w` or
        // a bare branch under `-no-opt`) is the 16-bit word form.
        if matches!(size, Some(Size::B)) {
            let d = i8::try_from(disp).map_err(|_| {
                AsmError::new(line, format!("short branch out of range ({disp} bytes)"))
                    .with_code(crate::contract::Code::BranchOutOfRange)
            })?;
            if d == 0 && far {
                warnings.push(Warning::new(
                    line,
                    "vasm writes this short branch to the next instruction as half of a word \
                     branch, which takes the next word as its distance: use `.w`",
                ));
            } else if d == 0 {
                // A zero low byte is the word-form marker; vasm rejects `.s` here.
                return Err(AsmError::new(
                    line,
                    "short branch to the next instruction is not encodable",
                ));
            }
            word |= u16::from(d as u8);
            return Ok((word.to_be_bytes().to_vec(), relocs));
        }
        let d = i16::try_from(disp).map_err(|_| {
            AsmError::new(line, format!("branch out of range ({disp} bytes)"))
                .with_code(crate::contract::Code::BranchOutOfRange)
        })?;
        let mut out = word.to_be_bytes().to_vec();
        out.extend_from_slice(&d.to_be_bytes());
        return Ok((out, relocs));
    }

    let mut out = word.to_be_bytes().to_vec();
    out.extend_from_slice(&ext);
    Ok((out, relocs))
}

/// The first form whose slots accept these operand shapes (shape + EA-mode
/// match only — no value evaluation), shared by sizing and encoding so the two
/// passes never disagree.
fn match_form<'a>(insn: &'a m68k::Insn, operands: &[Opnd]) -> Option<&'a m68k::Form> {
    insn.forms.iter().find(|f| {
        f.operands.len() == operands.len()
            && f.operands
                .iter()
                .zip(operands)
                .all(|(slot, op)| slot_accepts(slot, op))
    })
}

fn slot_accepts(slot: &Slot, op: &Opnd) -> bool {
    match (slot, op) {
        (Slot::Dn { .. }, Opnd::DReg(_)) => true,
        (Slot::An { .. }, Opnd::AReg(_)) => true,
        // A fixed indirect mode (`-(An)` or `(An)+`) named without displacement.
        (
            Slot::AddrIndirect { mode, .. },
            Opnd::Mem {
                mode: m,
                disp: None,
                ..
            },
        ) => *mode == *m,
        (
            Slot::Quick8 | Slot::Quick3 { .. } | Slot::ImmWord | Slot::ImmSized | Slot::Vec4,
            Opnd::Imm(_),
        ) => true,
        (Slot::ImmSized, Opnd::Single(_)) => true,
        (Slot::BranchW | Slot::DispW, Opnd::Abs(_)) => true,
        (Slot::Ccr, Opnd::Ccr) | (Slot::Sr, Opnd::Sr) | (Slot::Usp, Opnd::Usp) => true,
        // MOVEP's `d16(Ay)`: displacement-indirect (mode 5) with the displacement
        // present (it is mandatory and never dropped to `(An)`).
        (
            Slot::MovepDisp,
            Opnd::Mem {
                mode: 5,
                disp: Some(_),
                ..
            },
        ) => true,
        // A register list, or a single register treated as a one-entry list.
        (Slot::RegList, Opnd::RegList(_) | Opnd::DReg(_) | Opnd::AReg(_)) => true,
        (Slot::Ea { modes, .. }, _) => modes.allows(ea_mode_bit(op)),
        _ => false,
    }
}

/// The `ea::` mask bit an operand presents (for the allowed-mode check).
fn ea_mode_bit(op: &Opnd) -> u16 {
    match op {
        Opnd::DReg(_) => ea::DN,
        Opnd::AReg(_) => ea::AN,
        Opnd::Mem { bit, .. } => *bit,
        Opnd::Idx { bit, .. } => *bit,
        Opnd::Abs(_) => ea::AL | ea::AW,
        Opnd::AbsW(_) => ea::AW,
        Opnd::AbsL(_) => ea::AL,
        Opnd::Imm(_) | Opnd::Single(_) => ea::IMM,
        // Not effective addresses: never accepted by an EA slot.
        Opnd::RegList(_) | Opnd::Ccr | Opnd::Sr | Opnd::Usp => 0,
    }
}

/// Resolve an operand used as an effective address: its 6-bit field (in normal
/// or MOVE-destination layout), its extension-word bytes, and — if those bytes
/// are a 32-bit relocatable absolute address — the target section to relocate
/// into.
#[allow(clippy::too_many_arguments)]
fn resolve_ea(
    op: &Opnd,
    sz: Size,
    dest: bool,
    syms: &Syms,
    cur_sec: usize,
    pc_ext: i64,
    here: i64,
    line: usize,
) -> Result<(u16, Vec<u8>, Option<usize>), AsmError> {
    let field = |mode: u16, reg: u16| {
        if dest {
            (reg << 3) | mode
        } else {
            (mode << 3) | reg
        }
    };
    Ok(match op {
        Opnd::DReg(n) => (field(0, u16::from(*n)), vec![], None),
        Opnd::AReg(n) => (field(1, u16::from(*n)), vec![], None),
        Opnd::Mem {
            mode, reg, disp, ..
        } => {
            let mut ext = Vec::new();
            if let Some(e) = disp {
                let raw = eval(e, syms, here, line)?;
                // `n(pc)`/`label(pc)` (mode 7) name the *target*, not the stored
                // displacement: the displacement is `target - pc`. vasm treats a
                // constant the same way where the addresses are fixed. An
                // `d16(An)` displacement is always literal.
                let d = if *mode == 7 {
                    if is_displacement(e, syms, cur_sec) {
                        raw
                    } else {
                        wrap32(reached(e, syms, cur_sec, raw, here) - pc_ext)
                    }
                } else if matches!(syms.base(e, cur_sec), Base::Rel(_)) {
                    // vasm takes the register for the small-data one.
                    syms.small_data(raw).unwrap_or(raw)
                } else {
                    raw
                };
                let d16 = i16::try_from(d)
                    .map_err(|_| AsmError::new(line, format!("displacement {d} out of range")))?;
                ext.extend_from_slice(&d16.to_be_bytes());
            }
            (field(u16::from(*mode), u16::from(*reg)), ext, None)
        }
        Opnd::Idx {
            reg,
            disp,
            index,
            long,
            bit,
        } => {
            let raw = eval(disp, syms, here, line)?;
            // `d8(PC,Xn)` names the *target*, exactly as `d16(PC)` does above:
            // what is stored is `target - pc`. Only the base-register form
            // takes its displacement literally.
            let d = if *bit == ea::PCX && !is_displacement(disp, syms, cur_sec) {
                wrap32(reached(disp, syms, cur_sec, raw, here) - pc_ext)
            } else {
                raw
            };
            let d8 = i8::try_from(d)
                .map_err(|_| AsmError::new(line, format!("index displacement {d} out of range")))?;
            // Brief extension word: D/A bit, index register, size, then the
            // 8-bit displacement. Scale (68020+) is always 0 on the 68000.
            let da = u16::from(*index >= 8) << 15;
            let ireg = u16::from(*index & 7) << 12;
            let sz_bit = u16::from(*long) << 11;
            let word = da | ireg | sz_bit | u16::from(d8 as u8);
            // Mode 6 (d8,An,Xn); PC-relative index is mode 7, register 3.
            let (mode, eareg) = if *bit == ea::PCX {
                (7, 3)
            } else {
                (6, u16::from(*reg))
            };
            (field(mode, eareg), word.to_be_bytes().to_vec(), None)
        }
        // An unsized absolute is `(xxx).L`: the optimiser has already made it
        // `(xxx).W` or `(d16,PC)` where vasm would.
        Opnd::Abs(e) | Opnd::AbsL(e) => {
            let v = eval(e, syms, here, line)?;
            (
                field(7, 1),
                (relocated_value(e, syms, cur_sec, v) as u32)
                    .to_be_bytes()
                    .to_vec(),
                relocation(e, syms, cur_sec),
            )
        }
        Opnd::AbsW(e) => {
            let v = signed_operand(eval(e, syms, here, line)?);
            let address = i16::try_from(v)
                .map_err(|_| AsmError::new(line, "absolute short address out of range"))?;
            (field(7, 0), address.to_be_bytes().to_vec(), None)
        }
        Opnd::Imm(e) => {
            let v = eval(e, syms, here, line)?;
            let mut words = Vec::new();
            let v = if matches!(sz, Size::L) {
                relocated_value(e, syms, cur_sec, v)
            } else {
                v
            };
            emit_immediate(&mut words, v, sz, line)?;
            // A long immediate holding a relocatable address (`move.l #label,…`)
            // stores the in-hunk offset and gets relocated at load time.
            let reloc = if matches!(sz, Size::L) {
                relocation(e, syms, cur_sec)
            } else {
                None
            };
            (field(7, 4), words, reloc)
        }
        Opnd::Single(e) => (
            field(7, 4),
            e.single_bits(line)?.to_be_bytes().to_vec(),
            None,
        ),
        Opnd::RegList(_) | Opnd::Ccr | Opnd::Sr | Opnd::Usp => {
            return Err(AsmError::new(line, "internal: non-EA operand used as EA"));
        }
    })
}

/// A value as a 32-bit signed number, the width vasm's M68k backend computes
/// in: `$ffffffff` is -1 and `$ffff8000` is -32768.
fn wrap32(v: i64) -> i64 {
    i64::from(v as i32)
}

/// Interpret a 32-bit literal as vasm's signed address type. Wider integers
/// retain their original value so range checks can reject them.
fn signed_operand(value: i64) -> i64 {
    u32::try_from(value).map_or(value, |bits| i64::from(bits as i32))
}

fn check_operand(v: i64, lo: i64, hi: i64, line: usize) -> Result<(), AsmError> {
    if (lo..=hi).contains(&v) {
        Ok(())
    } else {
        Err(AsmError::new(
            line,
            format!("operand value out of range: {v} (valid: {lo}..{hi})"),
        ))
    }
}

fn emit_immediate(bytes: &mut Vec<u8>, v: i64, size: Size, line: usize) -> Result<(), AsmError> {
    let v = signed_operand(v);
    let (lo, hi) = match size {
        Size::B => (-128, 255),
        Size::W => (-32768, 65535),
        Size::L => (i64::from(i32::MIN), i64::from(i32::MAX)),
    };
    if !(lo..=hi).contains(&v) {
        return Err(AsmError::new(line, "immediate operand out of range"));
    }
    // A byte immediate occupies the low byte of a zero-extended word.
    match size {
        Size::B => bytes.extend_from_slice(&[0, v as u8]),
        Size::W => bytes.extend_from_slice(&(v as u16).to_be_bytes()),
        Size::L => bytes.extend_from_slice(&(v as u32).to_be_bytes()),
    }
    Ok(())
}

/// How many bits an immediate of this size occupies.
fn size_bits_wide(size: Size) -> u32 {
    match size {
        Size::B => 8,
        Size::W => 16,
        Size::L => 32,
    }
}

/// What an instruction or a `dc` does with an expression.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    /// Holds its value.
    Value,
    /// Holds how far it is from the field itself.
    PcRelative,
    /// Holds how far it is from an address register.
    Displacement,
    /// Needs a number the assembler already knows, such as a `moveq` operand.
    Constant,
}

impl Field {
    fn pc_relative(yes: bool) -> Self {
        if yes { Field::PcRelative } else { Field::Value }
    }
}

impl Output {
    /// Check that this kind of file can carry `e` in a field `bits` wide at
    /// `here`. A flat binary has fixed addresses, so it always can.
    fn check_field(
        self,
        e: &Expr,
        syms: &Syms,
        cur_sec: usize,
        (bits, field): (u32, Field),
        here: i64,
        line: usize,
    ) -> Result<(), AsmError> {
        match self {
            Output::Flat => Ok(()),
            Output::Hunks => {
                let pc_relative = field == Field::PcRelative;
                check_hunk_relocation(e, syms, cur_sec, bits, pc_relative, line)
            }
            Output::Tos => check_tos_field(e, syms, cur_sec, (bits, field), here, line),
        }
    }
}

/// Check a field of an Atari ST program. TOS adds the program's address to
/// longwords, and nothing else. The segments keep their distances, though, so
/// a PC-relative field may reach any of them, and `label - here` may be stored
/// when `here` is in the segment that stores it.
fn check_tos_field(
    e: &Expr,
    syms: &Syms,
    cur_sec: usize,
    (bits, field): (u32, Field),
    here: i64,
    line: usize,
) -> Result<(), AsmError> {
    let a = if bits == 8 { "an" } else { "a" };
    match syms.base(e, cur_sec) {
        Base::Rel(_) if field == Field::Displacement => Ok(()),
        Base::Rel(_) if field != Field::PcRelative && bits < 32 => Err(AsmError::new(
            line,
            format!(
                "{a} {bits}-bit field cannot hold a relocatable address: TOS relocates only 32-bit values"
            ),
        )),
        Base::Distance(_) if field == Field::PcRelative => Ok(()),
        Base::Distance(_) if matches!(field, Field::Value | Field::Displacement) => {
            let distance = eval(e, syms, here, line)?;
            let limit = 1i64 << (bits - 1);
            if (-limit..limit).contains(&distance) {
                Ok(())
            } else {
                Err(AsmError::new(
                    line,
                    format!("a distance of {distance} bytes does not fit into {bits} bits"),
                ))
            }
        }
        Base::Distance(_) => Err(AsmError::new(
            line,
            "absolute value expected: a distance between segments cannot be used here",
        )),
        Base::Complex => Err(AsmError::new(
            line,
            "illegal relocation: a TOS program needs an absolute value, a label plus an offset, or a label minus one in this segment",
        )),
        _ => Ok(()),
    }
}

/// Check whether the hunk loader can represent a field's relocation.
/// HUNK_RELOC32 adds a single section base to a longword, so expressions
/// such as a shifted or masked label cannot be represented at any width.
/// PC-relative fields may refer to their own section because its base
/// cancels in the displacement.
fn check_hunk_relocation(
    e: &Expr,
    syms: &Syms,
    cur_sec: usize,
    bits: u32,
    pc_relative: bool,
    line: usize,
) -> Result<(), AsmError> {
    let a = if bits == 8 { "an" } else { "a" };
    match syms.base(e, cur_sec) {
        Base::Complex | Base::Distance(_) => Err(AsmError::new(
            line,
            "illegal relocation: a hunk executable needs an absolute value or a single section plus an offset",
        )),
        // vasm writes the distance from an `org` address as it stands.
        Base::Rel(target) if pc_relative && target != cur_sec && !syms.is_absolute(cur_sec) => {
            Err(AsmError::new(
                line,
                format!(
                    "{a} {bits}-bit PC-relative displacement cannot reach another section of a hunk executable"
                ),
            ))
        }
        Base::Rel(_) if !pc_relative && bits < 32 => Err(AsmError::new(
            line,
            format!(
                "{a} {bits}-bit field cannot hold a relocatable address: a hunk executable relocates only 32-bit values"
            ),
        )),
        _ => Ok(()),
    }
}

/// The section a 32-bit value is relocated into: the one its label is in,
/// unless it is absolute.
fn relocation(e: &Expr, syms: &Syms, cur_sec: usize) -> Option<usize> {
    syms.relocated_by(e, cur_sec)
}

/// A relocated `e`'s value, as vasm writes it (see [`Syms::moved_star`]).
fn relocated_value(e: &Expr, syms: &Syms, cur_sec: usize, v: i64) -> i64 {
    v + syms.moved_star(e, cur_sec).unwrap_or(0)
}

/// Whether a PC-relative operand's value is the displacement itself: `2(pc)`
/// in a section that can load anywhere, where no fixed address is a known
/// distance away.
fn is_displacement(e: &Expr, syms: &Syms, cur_sec: usize) -> bool {
    !syms.is_absolute(cur_sec) && syms.base(e, cur_sec) == Base::Abs
}

/// The place a PC-relative field reaches: `e`'s value, or for a distance
/// between segments, the place that far from the field's statement. Between
/// an address that is fixed and one that is not, vasm counts from the start of
/// the segment and not of the program.
fn reached(e: &Expr, syms: &Syms, cur_sec: usize, v: i64, here: i64) -> i64 {
    match (syms.base(e, cur_sec), syms.is_absolute(cur_sec)) {
        (Base::Distance(_), _) => v + here,
        (Base::Abs, false) => v + syms.segment_start(cur_sec),
        (Base::Rel(target), true) => v - syms.segment_start(target),
        _ => v,
    }
}

fn size_bits(enc: SizeEnc, size: Size) -> u16 {
    match enc {
        SizeEnc::Fixed(_) => 0,
        SizeEnc::Std6 => {
            (match size {
                Size::B => 0,
                Size::W => 1,
                Size::L => 2,
            }) << 6
        }
        SizeEnc::Move => {
            (match size {
                Size::B => 1,
                Size::W => 3,
                Size::L => 2,
            }) << 12
        }
        SizeEnc::WL { shift } => u16::from(matches!(size, Size::L)) << shift,
    }
}

fn push_sized(out: &mut Vec<u8>, v: i64, size: DataSize) {
    match size {
        DataSize::B => out.push(v as u8),
        DataSize::W => out.extend_from_slice(&(v as u16).to_be_bytes()),
        DataSize::L => out.extend_from_slice(&(v as u32).to_be_bytes()),
    }
}

// ---------------------------------------------------------------------------
// Sizing (pass 1) — extension-word counts are fixed by operand shape and size
// ---------------------------------------------------------------------------

/// The byte length of a settled instruction — what [`encode`] lays out for
/// it, counted from its form and operands alone.
fn concrete_size(c: &Concrete, line: usize) -> Result<i64, AsmError> {
    let insn = m68k::SET
        .instruction(&c.mnemonic)
        .ok_or_else(|| unknown_or_unmatched(&c.mnemonic, line))?;
    let form = match_form(insn, &c.operands).ok_or_else(|| {
        AsmError::new(
            line,
            format!("`{}` has no form for those operands", c.mnemonic),
        )
    })?;
    let sz = c.size.unwrap_or(Size::W);
    // Opcode word, plus each slot's extension words (a Quick8 immediate rides
    // in the opcode, so it adds nothing).
    let mut bytes = 2;
    for (slot, op) in form.operands.iter().zip(&c.operands) {
        bytes += match slot {
            Slot::Dn { .. }
            | Slot::An { .. }
            | Slot::AddrIndirect { .. }
            | Slot::Quick8
            | Slot::Vec4
            | Slot::Ccr
            | Slot::Sr
            | Slot::Usp
            | Slot::Quick3 { .. } => 0,
            // A `.s`/`.b` branch packs its displacement in the opcode word;
            // the word form adds a 16-bit extension word.
            Slot::BranchW if c.size == Some(Size::B) => 0,
            // A long immediate needs two extension words; byte/word, one.
            Slot::ImmSized if matches!(sz, Size::L) => 4,
            Slot::BranchW
            | Slot::DispW
            | Slot::ImmWord
            | Slot::RegList
            | Slot::ImmSized
            | Slot::MovepDisp => 2,
            Slot::Ea { .. } => ea_ext_len(op, sz),
        };
    }
    Ok(bytes)
}

/// Extension-word byte count an operand contributes as an effective address —
/// must match [`resolve_ea`] exactly so the layout and emit passes agree.
fn ea_ext_len(op: &Opnd, sz: Size) -> i64 {
    match op {
        Opnd::DReg(_) | Opnd::AReg(_) => 0,
        Opnd::Mem { disp, .. } => {
            if disp.is_some() {
                2
            } else {
                0
            }
        }
        // The brief index extension word.
        Opnd::Idx { .. } => 2,
        Opnd::Abs(_) | Opnd::AbsL(_) | Opnd::Single(_) => 4,
        Opnd::AbsW(_) => 2,
        Opnd::Imm(_) => {
            if matches!(sz, Size::L) {
                4
            } else {
                2
            }
        }
        Opnd::RegList(_) | Opnd::Ccr | Opnd::Sr | Opnd::Usp => 0,
    }
}

// ---------------------------------------------------------------------------
// Operands / statements
// ---------------------------------------------------------------------------

#[derive(Clone)]
enum Opnd {
    DReg(u8),
    AReg(u8),
    /// `(An)`, `(An)+`, `-(An)`, `d16(An)`, `d16(PC)`. `bit` is its `ea::` mask.
    Mem {
        mode: u8,
        reg: u8,
        bit: u16,
        disp: Option<Expr>,
    },
    /// Indexed: `d8(An,Xn.size)` (mode 6) or `d8(PC,Xn.size)` (mode 7/reg 3).
    /// `index` is the index register 0–15 (Dn 0–7, An 8–15); `long` is its size.
    Idx {
        reg: u8,
        disp: Expr,
        index: u8,
        long: bool,
        bit: u16,
    },
    /// A bare absolute address (`.W`/`.L` chosen by value), or — when consumed
    /// by a `BranchW`/`DispW` slot — a branch target expression.
    Abs(Expr),
    /// An absolute address with an explicit `.w` size force — always `(xxx).W`.
    AbsW(Expr),
    /// An absolute address with an explicit `.l` size force — always `(xxx).L`,
    /// never PC-relative-optimised (unlike the auto [`Abs`](Self::Abs)).
    AbsL(Expr),
    /// `#expr`.
    Imm(Expr),
    /// `#1.5`, a decimal number in single precision. vasm optimises none of
    /// these, so it is an operand of its own.
    Single(FloatExpr),
    /// A `MOVEM` register list as a normal-order mask (d0=bit0 … a7=bit15).
    RegList(u16),
    /// The condition-code register (`ccr`).
    Ccr,
    /// The status register (`sr`).
    Sr,
    /// The user stack pointer (`usp`).
    Usp,
}

/// What a line says about vasm's small-data mode.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Near {
    /// `near An`.
    On(u8),
    /// `near` alone, which goes back to the last register.
    Again,
    Off,
    /// `initnear` — load the register with the address of `_LinkerDB`.
    Init,
}

#[derive(Clone, Copy)]
enum DataSize {
    B,
    W,
    L,
}

impl DataSize {
    fn bytes(self) -> usize {
        match self {
            DataSize::B => 1,
            DataSize::W => 2,
            DataSize::L => 4,
        }
    }
}

// `Clone` so the assembler can project a statement out of the AST node that owns
// it (the multi-pass driver runs on an owned `Vec<Line>`; see `lines_from_program`).
#[derive(Clone)]
enum Stmt {
    Empty,
    /// `end [ignored]` — terminate the active source stream. Kept in the AST
    /// so conditional projection decides whether the directive is reached.
    End,
    /// Emits nothing and keeps its line. `Empty` drops the node, source and
    /// all, which is right for a blank line and wrong for a directive that
    /// *did* something the formatter must still reproduce — an offset counter
    /// being set, for instance.
    Nothing,
    Offset(OffsetOp, String, Expr),
    Equ(String, Expr),
    /// `offset [n]` — lay out a structure: labels count from `n`, or from where
    /// the last `offset` stopped, and nothing is written until a section opens.
    OffsetSection(Option<Expr>),
    /// `opt` with something to say about the optimiser. Projection reads these
    /// in order and gives each line its answer.
    Opt(Opt),
    /// `name equr d3` — a name for a register. The reader has already put the
    /// register wherever the name is used below.
    Register,
    /// `name reg d0-d2/a1` — a name for a `movem` register list, which reads
    /// as its mask anywhere else.
    RegisterList(String, u16),
    /// Redefinable assembly-time symbol (`set`), distinct from `equ` so
    /// redefinitions are allowed and evaluated at each point in source order.
    Set(String, Expr),
    Even,
    /// `odd` — one zero byte, where the address is even.
    Odd,
    /// `rorg n[,fill]` — fill up to `n` bytes from the start of the section.
    /// One that is already behind does nothing.
    FillTo(Expr, Option<Expr>),
    /// `cargs [#start,]name[.size],…` — names for a routine's arguments on the
    /// stack, each a fixed distance past the first. Projection makes each name
    /// a [`Stmt::Argument`].
    Arguments(Expr, Vec<(String, i64)>),
    /// One of the names a `cargs` gives: an `equ` that a later `set` may change.
    Argument(String, Expr),
    /// `dc.s 1.5` — decimal numbers. Projection turns them into bytes once it
    /// has read every `fequ`. Each says whether there was more to its operand
    /// than could be read.
    Floats(FloatSize, Vec<(FloatExpr, bool)>),
    /// `name fequ 1.5` — a name for a decimal number, for the line above.
    FloatName(String, FloatExpr),
    /// `pushsection` and `popsection` — come back to this section later.
    PushSection,
    PopSection,
    /// `section name,attr` — selects the named hunk, creating it on first use.
    /// The last field is whether the source gave a type.
    Section(String, HunkKind, MemFlag, bool),
    Org(Expr),
    /// An `org` in a section that can load anywhere, which starts a block of
    /// code to be copied to that address. Layout tells the two apart.
    Block(Expr),
    /// `echo "text"[,value]` — print, emit nothing, carry on. Values render in
    /// decimal here; each reference has its own radix.
    Echo(String),
    /// `assert <expr>[,message]` — stop the assembly when the expression is
    /// zero. Held as a statement so the condition folds against the finished
    /// symbol table: an assertion over a label defined later is the point of
    /// having one.
    Assert(Expr, String),
    /// `xdef`/`public`/`global`/`export`/`entry`/`weak`/`extrn`/`comm` — a
    /// name this program makes visible to a linker. There is no linker here
    /// and no object file, so the only part that survives is the part vasm
    /// itself enforces in binary output: the name must be defined somewhere in
    /// the program. Held as a statement so the check runs against the finished
    /// symbol table, the way `assert` does — vasm takes a name defined below.
    Visible(Vec<String>),
    /// `output "file"` — the name vasm writes to when the command line gave
    /// none. A request rather than an instruction, resolved by
    /// `decisions/source-named-output-files.md`: the **first** one stands, and
    /// `-o` beats them all. vasm says nothing about a second, where ACME warns
    /// (measured against vasm 2.0b).
    Output(String),
    /// `fail "message"` — stop the assembly where the source says to. Held as
    /// a statement rather than raised at parse time because vasm has
    /// conditional assembly, and a `fail` in an untaken branch must stay
    /// silent.
    Fail(String),
    /// `cnop offset,alignment` — align **up** to `alignment`, then add
    /// `offset`. A same-line label takes the aligned address.
    Cnop(Expr, Expr),
    /// `align n` — pad to the next multiple of `2^n`, zero-filled. vasm's
    /// operand is an **exponent**, not the boundary: `align 2` is a four-byte
    /// boundary. Kept as an expression so it can name an `equ` constant, the
    /// way `ds`/`dcb` counts do; it folds where the constants are in hand.
    Align(Expr),
    Dc(DataSize, Vec<Expr>),
    /// `ds.x count` — reserve `count` zeroed items. The count is an expression so
    /// it can reference `equ` constants resolved in pass 1.
    Ds(DataSize, Expr),
    /// `dx.x count` — `ds`, but a hunk that ends with it leaves it out of the
    /// file, and the loader clears it.
    Dx(DataSize, Expr),
    /// `dr.x label,…` — how far each label is from the item that names it,
    /// held as `label - *`.
    Relative(DataSize, Vec<Expr>),
    /// `line_a n` and `line_f n` — an instruction the 68000 traps, from its
    /// top four bits and the other twelve.
    LineTrap(u16, Expr),
    /// `near`, `far` and `initnear`. Projection works out which register each
    /// `initnear` loads.
    Near(Near),
    /// `basereg label,An` — `An` points at `label` from here on, so a
    /// displacement from it that names a label counts from there. `endb An`
    /// has no label.
    BaseReg(u8, Option<Expr>),
    /// `dcb.x count,value` — `count` copies of `value` (defaults to 0). Both are
    /// expressions, resolved in pass 1.
    Dcb(DataSize, Expr, Expr),
    /// A resolved `incbin` payload (language-surface U6): raw asset bytes at
    /// the directive's location in the current section. Never parsed into a
    /// native node — the multi-file walk resolves the directive into a shared
    /// [`Item::Binary`](crate::ast::Item) and the projection carries it here.
    Raw(Vec<u8>),
    Insn {
        mnemonic: String,
        size: Option<Size>,
        operands: Vec<Opnd>,
        trailing_immediate_suffix: bool,
    },
}

impl Stmt {
    /// The boundary this statement must begin on, if it insists on one.
    /// Instructions and `even` begin on an even address; `dc`/`ds` — and an
    /// `incbin` payload, probe-pinned — do not pad on their own. `align n`
    /// carries whatever boundary it named.
    fn pad_at(
        &self,
        at: i64,
        consts: &impl Lookup,
        line: usize,
    ) -> Result<Option<(i64, PadFill)>, AsmError> {
        Ok(match self {
            Stmt::Insn { .. } | Stmt::LineTrap(..) | Stmt::Even => {
                Some((align_pad(at, 2), PadFill::Zero))
            }
            // A label on the line comes before the byte.
            Stmt::Odd => Some((align_pad(at + 1, 2), PadFill::Cnop { to_boundary: 0 })),
            Stmt::Align(e) => Some((
                align_pad(at, align_boundary(e, consts, line)?),
                PadFill::Zero,
            )),
            Stmt::Cnop(offset, alignment) => {
                let alignment = eval(alignment, consts, 0, line)?;
                let offset = eval(offset, consts, 0, line)?;
                if alignment < 1 {
                    return Err(AsmError::new(line, "`cnop` alignment must be positive"));
                }
                let to_boundary = align_pad(at, alignment);
                Some((to_boundary + offset, PadFill::Cnop { to_boundary }))
            }
            _ => None,
        })
    }
}

/// What a statement's alignment padding is made of.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PadFill {
    /// Zero bytes — `even`, `align`, and the implicit word alignment an
    /// instruction takes.
    Zero,
    /// A same-line label owns the zero-filled part up to the boundary.
    Cnop { to_boundary: i64 },
}

impl Stmt {
    /// The expressions a statement stores or checks as it is assembled.
    fn fields(&self) -> impl Iterator<Item = &Expr> {
        let (items, operands, check): (&[Expr], &[Opnd], _) = match self {
            Stmt::Dc(_, items) => (items, &[], None),
            Stmt::Insn { operands, .. } => (&[], operands, None),
            Stmt::Assert(condition, _) => (&[], &[], Some(condition)),
            _ => (&[], &[], None),
        };
        let operands = operands.iter().filter_map(|operand| match operand {
            Opnd::Imm(e) | Opnd::Abs(e) | Opnd::AbsW(e) | Opnd::AbsL(e) => Some(e),
            Opnd::Mem { disp, .. } => disp.as_ref(),
            Opnd::Idx { disp, .. } => Some(disp),
            _ => None,
        });
        items.iter().chain(operands).chain(check)
    }
}

impl PadFill {
    /// Write `pad` bytes at the address `at`. In an `org` block, vasm fills up
    /// to the boundary with zeros after an odd address.
    fn append(self, buf: &mut SecOut, pad: i64, labelled: bool, at: i64, in_block: bool) {
        let start = buf.bytes.len();
        buf.bytes.resize(start + pad.max(0) as usize, 0);
        if let PadFill::Cnop { to_boundary } = self
            && buf.kind == HunkKind::Code
        {
            // vasm 2.0f writes NOPs only at even addresses where both
            // bytes fit. Leave any leading and trailing half words zero.
            let skipped = if labelled || (in_block && at & 1 == 1) {
                to_boundary
            } else {
                0
            };
            let odd = (at + skipped) & 1;
            if odd == 1 && in_block {
                return;
            }
            let first = (start + (skipped + odd) as usize).min(buf.bytes.len());
            for word in buf.bytes[first..].as_chunks_mut::<2>().0 {
                word.copy_from_slice(&[0x4e, 0x71]);
            }
        }
    }
}

/// Fold `align`'s exponent and turn it into the boundary it names.
fn align_boundary(e: &Expr, consts: &impl Lookup, line: usize) -> Result<i64, AsmError> {
    let exp = eval(e, consts, 0, line)?;
    if !(0..=30).contains(&exp) {
        return Err(AsmError::new(
            line,
            format!("`align` exponent {exp} is out of range"),
        ));
    }
    Ok(1 << exp)
}

/// How far short of the next multiple of `boundary` an offset stands.
fn align_pad(at: i64, boundary: i64) -> i64 {
    if boundary <= 1 {
        return 0;
    }
    (boundary - at.rem_euclid(boundary)) % boundary
}

// The 68000 statement is the family-owned native payload carried in the AST
// (`decisions/ast-native-payload-for-multipass-cisc.md`): parse builds and
// qualifies it into the tree, and the multi-pass assembler reads it back.
impl crate::ast::NativeItem for Stmt {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    /// `equ`/`=`/`set` binds its label on the same line, so the formatter keeps
    /// the label there (no colon — the keyword disambiguates it).
    fn inline_label(&self) -> bool {
        matches!(
            self,
            Stmt::Equ(..)
                | Stmt::Set(..)
                | Stmt::FloatName(..)
                | Stmt::Register
                | Stmt::RegisterList(..)
                | Stmt::Offset(OffsetOp::Reserve(_), ..)
        )
    }

    /// An instruction and the alignment directives keep their label on their
    /// line too, written as a label. vasm aligns an instruction to an even
    /// address, and `even`, `cnop` and `align` pad; a label on the **same**
    /// line takes the aligned address (before any cnop offset), and one on its
    /// own the address before it. Splitting the label off would change its
    /// value whenever the location counter is odd, which the formatter cannot
    /// see without assembling (#1238). Data is not aligned, so its label may
    /// still go on a line of its own.
    ///
    /// A label beside `popsection`, or beside an `org` that starts a section,
    /// is in the section that follows. On its own line it would be in the one
    /// before.
    fn label_on_line(&self) -> bool {
        matches!(
            self,
            Stmt::Insn { .. }
                | Stmt::Even
                | Stmt::Cnop(..)
                | Stmt::Align(_)
                | Stmt::Org(_)
                | Stmt::PopSection
        )
    }
}

#[derive(Clone)]
struct Line {
    line: usize,
    /// The macro expansions this statement's text came through, innermost
    /// first — empty for a line the author wrote.
    ///
    /// vasm's errors come from the multi-pass layout and encode, long after the
    /// expansion's origins are out of scope, so the frames have to travel with
    /// the statement. Every other dialect attaches them from the node as it
    /// lowers; this one has no lowering step to attach them in.
    frames: Vec<crate::span::ExpansionFrame>,
    /// The file `line` counts within (language-surface U6): the root for a
    /// single-file assemble, an include's `FileId` otherwise. Layout/encode
    /// errors, warnings, and debug line records are stamped with it.
    file: FileId,
    label: Option<String>,
    kind: Stmt,
    /// Whether the source has vasm's optimiser on here; `opt o-` turns it off.
    optimize: bool,
}

/// Parse vasm (Motorola-syntax) 68000 source into the source-preserving semantic
/// [`Program`](crate::ast::Program) — the single front-end IR the multi-pass
/// assembler and the `--fmt` formatter both consume. Each line becomes a node
/// carrying its label (with `.local` scope resolved as vasm's), the verbatim
/// operation source, and comment trivia (`;` inline and `*`-column-0 whole-line
/// comments). Because the formatter re-emits each operation's source verbatim,
/// an `equ` node only needs its native marker so emit keeps the binding on its
/// label's line.
///
/// Single-source: an `include`/`incbin` stays an **unresolved** item (KTD1) —
/// `--fmt` renders the directive verbatim without opening the target, and the
/// assembly projection rejects it with a pointer to the multi-file entry.
pub(crate) fn parse_format(source: &str, spaces: bool) -> Result<crate::ast::Program, AsmError> {
    // The shared cursor groups if/rept blocks and keeps every branch, macro
    // and include as written (KTD1).
    let mut w = Walker {
        spaces,
        ..Walker::default()
    };
    flat_walk::walk_source_expanded(&mut w, source, FileId(0))?;
    Ok(w.finish(source.lines().count() as u32))
}

/// The per-line parse walk shared by formatting and assembly. The environment — the
/// enclosing global label a leading-`.` local qualifies against, the
/// parse-time constant folds `incbin` offset/length arguments consult, and
/// pending comment trivia — lives here, so in the multi-file walk it threads
/// *through* include boundaries in both directions (KTD1, probe-pinned).
#[derive(Default)]
struct Walker {
    spaces: bool,
    warnings: Vec<Warning>,
    /// The enclosing global label — a leading-`.` local qualifies against it,
    /// the same scoping vasm's `qualify_local_labels` applies (R4).
    scope: String,
    /// `equ`/`=` constants folded in source order — only for `incbin`
    /// offset/length folding (vasm: "expression must be constant" on a
    /// forward reference, probe-pinned). Assembly itself re-resolves every
    /// constant in its own layout passes.
    consts: BTreeMap<String, i64>,
    /// Own-line comments seen since the last node, attached as leading trivia
    /// to the next one. Comments never reach the encoder, so bytes are
    /// unchanged.
    pending_leading: Vec<crate::ast::Comment>,
    /// Whether the walk is inside a macro definition it is copying rather than
    /// reading. Only the formatter's parse ever sets it: the assembling path
    /// expands definitions away before the walk sees a line.
    in_macro: bool,
    /// Whether the walk is inside a `rem` comment. Only the formatter's parse
    /// sets it, for the same reason.
    in_comment: bool,
    /// The macros defined so far, so an **invocation** is recognised too. A
    /// call is not an instruction, and nothing else tells `two` from a typo.
    macro_names: BTreeSet<String>,
    /// Counter folds for `incbin` windows, which the include walk must resolve
    /// before projection. The assembler tracks its own state in selected code.
    counters: Counters,
    /// `equr` names defined so far, and the register each stands for.
    registers: BTreeMap<String, String>,
    /// The directories `incdir` has named.
    include_dirs: Vec<String>,
    /// The scopes around the open `inline` blocks, outermost first, and how
    /// many blocks there have been: each has a scope of its own.
    inlines: Vec<String>,
    inline_count: usize,
    /// Whether this reads the source to assemble it. The formatter reads both
    /// branches of a conditional, so it can't say that a block is unbalanced.
    assembling: bool,
    nodes: Vec<crate::ast::Node>,
}

/// The offset counters, and which way each one runs.
///
/// There are **two**, not three. `rs` and `so` are one counter under two
/// spellings — `setso 9` leaves `__RS` reading 9, `clrso` clears `rs`, and
/// `rseven` rounds the same value either name reads. Only `fo` is its own, and
/// it runs the other way. All probed against 2.0b, because the names suggest
/// three and nothing else says otherwise.
#[derive(Default)]
struct Counters {
    /// The `rs`/`so` counter, which counts up.
    rs: i64,
    /// `fo` **subtracts** before it binds: `setfo 8` then `a fo.b 1` leaves `a`
    /// at 7, not 8.
    fo: i64,
}

#[derive(Clone, Copy)]
enum OffsetOp {
    /// Positive byte strides advance rs/so, negative ones descend through fo.
    Reserve(i64),
    SetRs,
    ClearRs,
    EvenRs,
    SetFo,
    ClearFo,
}

impl Counters {
    fn lookup(&self, name: &str) -> Option<i64> {
        match name.to_ascii_uppercase().as_str() {
            "__RS" | "__SO" => Some(self.rs),
            "__FO" => Some(self.fo),
            _ => None,
        }
    }

    fn lower(
        &mut self,
        op: OffsetOp,
        directive: &str,
        expr: &Expr,
        label: Option<&str>,
        lookup_const: impl Fn(&str) -> Option<i64>,
        line: usize,
    ) -> Result<Stmt, AsmError> {
        let value = evaluate(
            expr,
            &|s| self.lookup(s).or_else(|| lookup_const(s)),
            None,
            line,
        )
        .map_err(|e| {
            let operand = if matches!(op, OffsetOp::Reserve(_)) {
                "count"
            } else {
                "value"
            };
            AsmError::new(
                line,
                format!(
                    "`{directive}` needs a {operand} it can work out where it stands: {}",
                    e.message
                ),
            )
        })?;
        let overflow = || AsmError::new(line, format!("`{directive}` offset overflows"));
        match op {
            OffsetOp::Reserve(stride) => {
                let delta = stride.checked_mul(value).ok_or_else(overflow)?;
                let offset = if stride > 0 {
                    let start = self.rs;
                    self.rs = self.rs.checked_add(delta).ok_or_else(overflow)?;
                    start
                } else {
                    self.fo = self.fo.checked_add(delta).ok_or_else(overflow)?;
                    self.fo
                };
                return Ok(label.map_or(Stmt::Nothing, |name| {
                    Stmt::Equ(name.to_string(), Expr::Num(offset))
                }));
            }
            OffsetOp::SetRs => self.rs = value,
            OffsetOp::ClearRs => self.rs = 0,
            OffsetOp::EvenRs => self.rs = self.rs.checked_add(self.rs & 1).ok_or_else(overflow)?,
            OffsetOp::SetFo => self.fo = value,
            OffsetOp::ClearFo => self.fo = 0,
        }
        Ok(Stmt::Nothing)
    }
}

impl Walker {
    fn read_operand_field<'a>(&mut self, operation: &'a str, line: usize, file: FileId) -> &'a str {
        let (code, ignored) = operand_field(operation, self.spaces);
        // Words following an operand are often deliberate comments. Warn when
        // the discarded text starts like an expression or another operand.
        if ignored.starts_with([
            ',', '+', '-', '*', '/', '%', '=', '<', '>', '&', '|', '^', '(', '!',
        ]) {
            self.warnings.push(
                Warning::new(
                    line,
                    "operand text ignored after whitespace; use -spaces to keep it",
                )
                .in_file(file),
            );
        }
        code
    }

    /// `name equr register`, where the register may itself be such a name.
    fn define_register(
        &mut self,
        label: Option<&crate::ast::Symbol>,
        register: &str,
        line: usize,
    ) -> Result<(), AsmError> {
        let name = label
            .map(|label| label.qualified.clone())
            .ok_or_else(|| AsmError::new(line, "`equr` needs a name in front of it"))?;
        let register = register.trim();
        let register = self
            .register(register)
            .unwrap_or(register)
            .to_ascii_lowercase();
        if reg_index(&register).is_none() {
            return Err(AsmError::new(
                line,
                format!("expected a data or address register, got `{register}`"),
            ));
        }
        // Whether it is a second definition is the assembler's to say: the
        // formatter reads both branches of a conditional.
        self.registers.insert(name, register);
        Ok(())
    }

    /// `inline` and `einline`. Local labels between the two belong to the block
    /// and not to the label above it, whatever labels the block defines.
    fn inline(&mut self, opens: bool, line: usize) -> Result<(), AsmError> {
        if opens {
            if self.inlines.len() == MAX_INLINES {
                return Err(AsmError::new(
                    line,
                    format!("maximum inline nesting depth exceeded ({MAX_INLINES})"),
                ));
            }
            // Spelled as vasm spells it. No label can be written this way.
            let scope = format!("={:06}", self.inline_count);
            self.inline_count += 1;
            self.inlines.push(std::mem::replace(&mut self.scope, scope));
        } else if let Some(scope) = self.inlines.pop() {
            self.scope = scope;
        } else if self.assembling {
            return Err(AsmError::new(line, "`einline` without `inline`"));
        }
        Ok(())
    }

    /// The register an `equr` name stands for. Case matters, as in vasm.
    fn register(&self, name: &str) -> Option<&str> {
        let register = if name.starts_with('.') {
            self.registers.get(&format!("{}{name}", self.scope))
        } else {
            self.registers.get(name)
        };
        register.map(String::as_str)
    }

    /// An instruction with each `equr` name read as its register, wherever
    /// vasm looks for one: a whole operand, part of a `movem` list, or a field
    /// inside an address's parentheses. In any other place the same name is
    /// an ordinary symbol.
    fn with_registers<'a>(
        &mut self,
        operation: &'a str,
        line: usize,
        file: FileId,
    ) -> std::borrow::Cow<'a, str> {
        let (word, args) = split_word_keep_end(operation);
        let reads_registers = ["reg", "equrl", "near", "sdreg", "basereg", "endb"]
            .iter()
            .any(|directive| word.eq_ignore_ascii_case(directive));
        if self.registers.is_empty() || (lookup(DIRECTIVES, word).is_some() && !reads_registers) {
            return operation.into();
        }
        let name_char = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$';
        let mut out = operation[..operation.len() - args.len()].to_string();
        let mut quote = None;
        let mut depth = 0usize;
        let mut dropped = false;
        let mut before = ',';
        let mut rest = args;
        while let Some(c) = rest.chars().next() {
            let starts_name = c == '.' || c.is_ascii_alphabetic() || c == '_';
            let len = if quote.is_none() && (starts_name || c.is_ascii_digit()) {
                rest.char_indices()
                    .find(|&(i, c)| i > 0 && !name_char(c))
                    .map_or(rest.len(), |(i, _)| i)
            } else {
                c.len_utf8()
            };
            let (token, tail) = rest.split_at(len);
            let after = tail.trim_start();
            let ends = if depth > 0 {
                let size = after
                    .get(..2)
                    .filter(|s| s.eq_ignore_ascii_case(".w") || s.eq_ignore_ascii_case(".l"));
                before != '-'
                    && before != '/'
                    && after[size.map_or(0, str::len)..]
                        .trim_start()
                        .starts_with([',', ')'])
            } else {
                after.is_empty() || after.starts_with([',', '-', '/'])
            };
            let stands_alone = matches!(before, ',' | '(' | '-' | '/') && ends;
            match self
                .register(token)
                .filter(|_| quote.is_none() && stands_alone)
            {
                Some(register) => out.push_str(register),
                // vasm reads the register and drops the rest of the operand.
                None if quote.is_none() && depth == 0 && before == ',' => {
                    if let Some(register) = self.register(token) {
                        out.push_str(register);
                        dropped = true;
                        rest = split_top_level_comma(tail)
                            .map_or("", |(_, after)| &tail[tail.len() - after.len() - 1..]);
                        continue;
                    }
                    out.push_str(token);
                }
                None => out.push_str(token),
            }
            match c {
                _ if quote == Some(c) => quote = None,
                _ if quote.is_some() => {}
                '\'' | '"' => quote = Some(c),
                '(' => depth += 1,
                ')' => depth = depth.saturating_sub(1),
                _ => {}
            }
            if !c.is_whitespace() {
                before = c;
            }
            rest = tail;
        }
        if dropped {
            self.warnings
                .push(Warning::new(line, "trailing garbage in operand").in_file(file));
        }
        out.into()
    }

    /// Flush comments after the last node (a trailing block or comment-only
    /// file) as a label-less, op-less node so the formatter keeps them.
    fn finish(mut self, last_line: u32) -> crate::ast::Program {
        use crate::ast::{Node, Program, Span, Trivia};
        if !self.pending_leading.is_empty() {
            self.nodes.push(Node {
                operand_span: None,
                label: None,
                item: None,
                source: String::new(),
                span: Span::at(last_line, 1),
                trivia: Trivia {
                    leading: std::mem::take(&mut self.pending_leading),
                    trailing: None,
                },
            });
        }
        Program { nodes: self.nodes }
    }

    /// Recognise a walk-handled `include`/`incbin` operation, parsing the
    /// `incbin` offset/length against the live constant folds (a forward
    /// reference is vasm's "expression must be constant" posture,
    /// probe-pinned).
    fn walk_directive(&self, rest: &str, line: usize) -> Result<Option<WalkDirective>, AsmError> {
        let (word, args) = split_first_word(rest);
        match word.to_ascii_lowercase().as_str() {
            "include" => Ok(Some(WalkDirective::Include {
                request: file_request(args, line, "include")?.0,
            })),
            "incbin" | "image" => {
                let (request, offset, size) = incbin_args(args, line, &self.consts)?;
                Ok(Some(WalkDirective::Incbin {
                    request,
                    offset,
                    size,
                }))
            }
            _ => Ok(None),
        }
    }
}

impl FlatWalk for Walker {
    /// vasm's block vocabulary, measured against vasm 1.9 (m68k mot) and
    /// case-insensitive.
    ///
    /// The numeric forms compare against **zero**, `ifd`/`ifnd` test whether a
    /// symbol is defined — **not** `ifdef`, which vasm answers with `unknown
    /// mnemonic` — and both `endif` and `endc` close.
    fn block_keyword(&self, code: &str) -> Option<flat_walk::BlockKw> {
        use flat_walk::BlockKw;
        if self.in_comment {
            return None;
        }
        let word = code.split_whitespace().next()?.to_ascii_lowercase();
        Some(match word.as_str() {
            "if" | "ifne" | "ifeq" | "ifgt" | "ifge" | "iflt" | "ifle" | "ifd" | "ifnd" | "ifb"
            | "ifnb" | "ifc" | "ifnc" | "ifmi" | "ifpl" | "if1" | "ifp1" | "if2" | "ifmacrod"
            | "ifmacrond" => BlockKw::CondOpen,
            // `elseif` is `else`: vasm takes whatever follows it and pays no
            // attention — `elseif 0` and `elseif 1` both take the branch. The
            // real else-if is `elif`, which tests its argument for truth the
            // way `if` does and not for zero the way `ifeq` does.
            "else" | "elseif" => BlockKw::Else,
            "elif" => BlockKw::ElseIf,
            "endif" | "endc" => BlockKw::CondClose,
            "rept" => BlockKw::RepeatOpen,
            "endr" => BlockKw::RepeatClose,
            _ => return None,
        })
    }

    fn block_code<'a>(&self, raw: &'a str) -> &'a str {
        split_comment(raw).0
    }

    /// vasm binds a label in front of any of them: `skip: endc`.
    fn labelled_block<'a>(&self, raw: &'a str) -> Option<(&'a str, &'a str)> {
        let (label, rest) = label_field(raw);
        // `else if` in the first column is no label called `else`.
        let labelled = !label.is_empty()
            && !label.starts_with(['*', ';'])
            && self.block_keyword(label).is_none()
            && self.block_keyword(split_comment(rest).0).is_some();
        labelled.then_some((label, rest))
    }

    fn nodes_mut(&mut self) -> &mut Vec<crate::ast::Node> {
        &mut self.nodes
    }

    fn walk_line(
        &mut self,
        raw: &str,
        line: usize,
        file: FileId,
    ) -> Result<Option<DirectiveLine>, AsmError> {
        // Every line of a `rem` comment is kept as it is.
        if self.in_comment || label_before(raw, "rem").is_some() {
            self.in_comment = !closes_comment(raw);
            self.nodes.push(crate::ast::Node {
                operand_span: None,
                label: None,
                item: Some(crate::ast::Item::Verbatim),
                source: raw.trim_end().to_string(),
                span: crate::ast::Span::in_file(file, line as u32, 1),
                trivia: crate::ast::Trivia {
                    leading: std::mem::take(&mut self.pending_leading),
                    trailing: None,
                },
            });
            return Ok(None);
        }
        use crate::ast::{Comment, Node, Scope, Span, Symbol, Trivia};
        let (code, comment, unclosed_quote) = split_comment(raw);
        if code.trim().is_empty() {
            if let Some(text) = comment {
                self.pending_leading.push(Comment {
                    text: text.to_string(),
                    span: Span::in_file(file, line as u32, 1),
                });
            }
            return Ok(None);
        }
        let trailing = comment.map(|text| Comment {
            text: text.to_string(),
            span: Span::in_file(file, line as u32, (code.len() + 1) as u32),
        });

        // A macro definition is copied, not read — and copied **verbatim**,
        // because vasm spells one `name macro` with the name in the label
        // column. Laying it out would move the name, and real vasm answers
        // `unknown mnemonic <two>` to an indented one (probed 2026-08-22). Hence
        // `Item::Verbatim` rather than the source-only node the ca65 walk uses:
        // there the keyword carries a `.` and the column is free.
        //
        // A body is a template rather than code — `\1` and `\@` are not
        // expressions — so no line between the header and the close is parsed.
        {
            use crate::dialects::macros::MacroSyntax as _;
            let text = code.trim();
            let syntax = VasmMacros {
                spaces: self.spaces,
            };
            let opened = syntax.header(text);
            if self.in_macro
                || opened.is_some()
                || self
                    .macro_names
                    .contains(text.split_whitespace().next().unwrap_or(""))
            {
                if let Some((name, _)) = opened {
                    self.macro_names.insert(name);
                    self.in_macro = true;
                } else if syntax.is_end(text) {
                    self.in_macro = false;
                }
                self.nodes.push(Node {
                    operand_span: None,
                    label: None,
                    item: Some(crate::ast::Item::Verbatim),
                    source: code.trim_end().to_string(),
                    span: Span::in_file(file, line as u32, 1),
                    trivia: Trivia {
                        leading: std::mem::take(&mut self.pending_leading),
                        trailing,
                    },
                });
                return Ok(None);
            }
        }

        let (label, rest) = split_label(code, line)?;
        let names_register = split_first_word(rest).0.eq_ignore_ascii_case("equr");
        // A non-local label (including an `equ` name) opens a new scope; a
        // leading-`.` name qualifies against the current one — the same forward
        // pass vasm's old `qualify_local_labels` ran, done inline so the tree
        // carries fully-resolved symbols. Include boundaries do not reset it
        // (textual-splice semantics, probe-pinned).
        let symbol = label.as_ref().map(|name| {
            if name.starts_with('.') {
                Symbol {
                    qualified: format!("{}{name}", self.scope),
                    scope: Scope::Local {
                        in_global: self.scope.clone(),
                    },
                    name: name.clone(),
                }
            } else {
                if !names_register {
                    self.scope = name.clone();
                }
                Symbol {
                    qualified: name.clone(),
                    scope: Scope::Global,
                    name: name.clone(),
                }
            }
        });
        let span = Span::in_file(file, line as u32, 1);

        // `include`/`incbin` are walk-handled, not parsed here: the target
        // must not be opened by the parse (KTD1 — `--fmt` succeeds with a
        // missing target), so hand them back for the driver to resolve (or
        // keep unresolved, in the single-source parse).
        let operation = self.read_operand_field(rest, line, file);
        if let Some(kind) = self.walk_directive(operation, line)? {
            return Ok(Some(DirectiveLine {
                kind,
                label: symbol,
                source: rest.trim().to_string(),
                span,
                operand_span: flat_walk::directive_operand_span(raw, rest, line, file),
                trivia: Trivia {
                    leading: std::mem::take(&mut self.pending_leading),
                    trailing,
                },
            }));
        }

        if names_register {
            self.define_register(symbol.as_ref(), split_first_word(operation).1, line)?;
        } else if split_first_word(operation).0.eq_ignore_ascii_case("incdir") {
            self.include_dirs
                .extend(directories(split_first_word(operation).1, line)?);
        }
        let named = self.with_registers(operation, line, file);
        let operation = named.as_ref();
        // Parse the 68000 statement and qualify its local references against the
        // now-current scope, then store it in the node as the family-owned native
        // payload (the assembler reads it back). An `equ`/`=` reports
        // `inline_label`, so emit keeps its label on the operation's line.
        let mut stmt = parse_op(&label, operation, line, |message| {
            self.warnings
                .push(Warning::new(line, message).in_file(file));
        })?;
        let source = if unclosed_quote && matches!(stmt, Stmt::Dc(..)) {
            rest
        } else {
            rest.trim_end()
        };
        qualify_stmt(&mut stmt, &self.scope);
        // After the line's own label, which belongs to what is around it.
        let word = split_first_word(operation).0;
        if word.eq_ignore_ascii_case("inline") || word.eq_ignore_ascii_case("einline") {
            self.inline(word.eq_ignore_ascii_case("inline"), line)?;
        }
        if let Stmt::Arguments(start, names) = &stmt {
            let start = resolve_counters(start.clone(), &self.counters);
            let start = evaluate(&start, &|s| self.consts.get(s).copied(), None, line).ok();
            for (name, offset) in names {
                match start {
                    Some(start) => self.consts.insert(name.clone(), start + offset),
                    None => self.consts.remove(name),
                };
            }
        }
        // Keep the folds needed for an incbin window during the include walk.
        // Projection recomputes the bindings in the selected statement stream.
        let binding = match &stmt {
            Stmt::Equ(..) | Stmt::Set(..) => {
                Some(resolve_counter_symbols(stmt.clone(), &self.counters))
            }
            Stmt::Offset(op, directive, expr) => self
                .counters
                .lower(
                    *op,
                    directive,
                    expr,
                    symbol.as_ref().map(|s| s.qualified.as_str()),
                    |name| self.consts.get(name).copied(),
                    line,
                )
                .ok(),
            _ => None,
        };
        if let Some(Stmt::Equ(name, e) | Stmt::Set(name, e)) = binding {
            match evaluate(&e, &|s| self.consts.get(s).copied(), None, line) {
                Ok(v) => {
                    self.consts.insert(name, v);
                }
                Err(_) => {
                    self.consts.remove(&name);
                }
            }
        }
        let trivia = Trivia {
            leading: std::mem::take(&mut self.pending_leading),
            trailing,
        };
        match stmt {
            // A label-only line: keep the label, no operation (emit renders the
            // label alone; the projection reads it back as `Stmt::Empty`).
            Stmt::Empty if symbol.is_some() => self.nodes.push(Node {
                operand_span: None,
                label: symbol,
                item: None,
                source: String::new(),
                span,
                trivia,
            }),
            // A bare line with neither label nor operation — nothing to keep.
            // (Unreachable in practice: an empty operation implies empty code,
            // already skipped above.)
            Stmt::Empty => {
                self.pending_leading = trivia.leading;
            }
            stmt => self.nodes.push(Node {
                operand_span: None,
                label: symbol,
                item: Some(crate::ast::Item::Native(Box::new(stmt))),
                source: source.to_string(),
                span,
                trivia,
            }),
        }
        Ok(None)
    }

    fn push_node(&mut self, node: crate::ast::Node) {
        self.nodes.push(node);
    }
}

/// The file name of a vasm `include`/`incbin` directive, and whatever follows
/// it. Probe-pinned spellings: `"file"`, `'file'`, or a bare token (stopping
/// at whitespace or a comma, so `incbin data.bin,2` parses). Anything after a
/// quoted name that is not an argument tail is silently ignored, as vasm
/// ignores it (source-compatible: real Amiga source with trailing text still
/// assembles).
fn file_request<'a>(
    args: &'a str,
    line: usize,
    directive: &str,
) -> Result<(String, &'a str), AsmError> {
    let t = args.trim();
    let (name, rest) = if let Some(quote) = t.chars().next().filter(|c| *c == '"' || *c == '\'') {
        let inner = &t[1..];
        let end = inner
            .find(quote)
            .ok_or_else(|| AsmError::new(line, format!("unterminated `{directive}` file name")))?;
        (&inner[..end], &inner[end + 1..])
    } else {
        let end = t
            .find(|c: char| c.is_whitespace() || c == ',')
            .unwrap_or(t.len());
        (&t[..end], &t[end..])
    };
    if name.is_empty() {
        return Err(AsmError::new(
            line,
            format!("`{directive}` needs a file name"),
        ));
    }
    Ok((name.to_string(), rest))
}

/// Parse an `incbin`'s arguments: the file name, then an optional
/// `,offset[,length]` tail of parse-time constant expressions (probe-pinned:
/// vasm folds them when the directive is read — an `equ` defined before works,
/// a forward reference or `*` is "expression must be constant").
fn incbin_args(
    args: &str,
    line: usize,
    consts: &BTreeMap<String, i64>,
) -> Result<(String, Option<i64>, Option<i64>), AsmError> {
    let (name, rest) = file_request(args, line, "incbin")?;
    let rest = rest.trim();
    let Some(tail) = rest.strip_prefix(',') else {
        // No `,offset` tail: trailing junk after the name is ignored
        // (probe-pinned — vasm assembles `incbin "f" junk` silently).
        return Ok((name, None, None));
    };
    let pieces = split_operands(tail);
    if pieces.len() > 2 {
        return Err(AsmError::new(
            line,
            "`incbin` takes at most a file name, an offset, and a length",
        ));
    }
    let fold = |what: &str, piece: &str| -> Result<i64, AsmError> {
        evaluate(
            &parse_value(piece, line)?,
            &|s| consts.get(s).copied(),
            None,
            line,
        )
        .map_err(|e| {
            AsmError::new(
                line,
                format!(
                    "`incbin` {what} must be a constant expression: {}",
                    e.message
                ),
            )
        })
    };
    let offset = fold("offset", pieces[0])?;
    let size = pieces.get(1).map(|p| fold("length", p)).transpose()?;
    Ok((name, Some(offset), size))
}

/// Stamp a statement's file **and** its expansion frames onto an error.
///
/// `stamp_file` alone leaves a diagnostic from inside a macro saying only what
/// was wrong, never that the text was generated — which for generated code is
/// most of the answer, because the failing line is nowhere in the file.
fn stamp(e: AsmError, s: &Line) -> AsmError {
    let mut e = flat_walk::stamp_file(e, s.file);
    if !s.frames.is_empty()
        && let Some(span) = e.span.as_mut()
        && span.expansion_frames.is_empty()
    {
        span.expansion_frames.clone_from(&s.frames);
    }
    e
}

/// Split a line into its code and its comment for carrying comments as AST
/// trivia — a `*`-column-0 line is a whole-line comment, otherwise the text from
/// the first `;` outside a single- or double-quoted literal. In particular,
/// `#';'` is an immediate character value, not the start of a comment (#404).
/// The last field tells the formatter to keep whitespace inside an open quote.
fn split_comment(line: &str) -> (&str, Option<&str>, bool) {
    if line.starts_with('*') {
        return ("", Some(line.trim_end()), false);
    }
    let mut quote = None;
    for (i, ch) in line.char_indices() {
        if matches!(ch, '\'' | '"') {
            if quote == Some(ch) {
                quote = None;
            } else if quote.is_none() {
                quote = Some(ch);
            }
            continue;
        }
        if ch == ';' && quote.is_none() {
            return (&line[..i], Some(line[i..].trim_end()), false);
        }
    }
    (line, None, quote.is_some())
}

/// vasm 2.0f stops the operand list at unquoted whitespace, except after a
/// comma separating operands. A comma inside an address does not qualify.
/// Retain the uncut operation on the AST node for the formatter.
fn operand_field(operation: &str, spaces: bool) -> (&str, &str) {
    let (word, args) = split_word_keep_end(operation);
    if spaces || args.is_empty() {
        return (operation, "");
    }
    // `org * + 4` may have space on either side of the sign.
    let advance = args
        .strip_prefix('*')
        .filter(|_| word.eq_ignore_ascii_case("org"))
        .and_then(|rest| rest.trim_start().strip_prefix('+'))
        .map_or(0, |count| args.len() - count.trim_start().len());
    let mut quote = None;
    let mut depth = 0usize;
    let mut after_comma = false;
    let byte_data = word.eq_ignore_ascii_case("dc.b") || word.eq_ignore_ascii_case("db");
    let mut chars = args.char_indices().peekable();
    while let Some((i, ch)) = chars.next() {
        if let Some(delimiter) = quote {
            if ch == delimiter {
                quote = None;
            }
            continue;
        }
        if ch.is_ascii_whitespace() {
            if after_comma || i < advance {
                continue;
            }
            let offset = operation.len() - args.len() + i;
            return (&operation[..offset], args[i..].trim_start());
        }
        // A byte string is read before the normal expression parser. Its
        // delimiter may be followed by whitespace before the next comma.
        if byte_data
            && (i == 0 || after_comma)
            && matches!(ch, '\'' | '"')
            && let (text, Some(used)) = scan_quoted(&args[i..])
            && text.len() != 1
        {
            let tail = args[i + used..].trim_start();
            if !tail.starts_with(',') {
                return (operation, "");
            }
            while chars.next_if(|(at, _)| *at < i + used).is_some() {}
            after_comma = true;
            continue;
        }
        match ch {
            '\'' | '"' => quote = Some(ch),
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        after_comma = ch == ',' && depth == 0;
    }
    (operation, "")
}

#[cfg(test)]
mod comment_scanning {
    use super::*;

    #[test]
    fn semicolons_inside_literals_are_not_comments() {
        assert_eq!(
            split_comment(" move.b #';',(a0)+"),
            (" move.b #';',(a0)+", None, false)
        );
        assert_eq!(
            split_comment(" dc.b \"a;b\" ; real comment"),
            (" dc.b \"a;b\" ", Some("; real comment"), false)
        );
        assert_eq!(
            split_comment(" move.b #';',(a0)+ ; copy delimiter"),
            (" move.b #';',(a0)+ ", Some("; copy delimiter"), false)
        );
    }

    #[test]
    fn a_semicolon_character_literal_encodes_like_vasm() {
        assert_eq!(
            crate::assemble_vasm(" section code,code\n move.b #';',(a0)+\n")
                .expect("semicolon literal")
                .bytes,
            vec![0x10, 0xFC, 0x00, 0x3B]
        );
    }
}

#[cfg(test)]
mod operand_parsing {
    use crate::assemble_vasm;

    #[test]
    fn quoted_delimiters_do_not_split_operands() {
        let src = " move.b #',',(a3)+\n move.b #'(',0(a1,d0.w)\n rts\n";
        assert_eq!(
            assemble_vasm(src).expect("quoted operand values").bytes,
            [
                0x16, 0xFC, 0x00, 0x2C, 0x13, 0xBC, 0x00, 0x28, 0x00, 0x00, 0x4E, 0x75
            ],
        );
    }

    #[test]
    fn octal_literals_and_immediate_suffixes_match_vasm_2_0f() {
        for (source, expected, warns) in [
            (" move.w #(@16+1),d0\n", &[0x30, 0x3c, 0, 0x0f][..], false),
            (" st.b @16(a2)\n", &[0x50, 0xea, 0, 0x0e], false),
            (" and.w #1+(2),d1\n", &[0xc2, 0x7c, 0, 3], false),
            (" and.w #1+(2)(pc),d1\n", &[0xc2, 0x7c, 0, 3], true),
        ] {
            let result = crate::assemble_vasm_warned(source).expect(source);
            assert_eq!(result.bytes, expected);
            assert_eq!(result.warnings.len(), usize::from(warns), "{source}");
            if let [warning] = result.warnings.as_slice() {
                assert_eq!(warning.line, 1);
                assert_eq!(warning.message, "trailing garbage in operand");
            }
        }
        assert!(assemble_vasm(" move.w @8(a2),d0\n").is_err());
        assert!(assemble_vasm(" and.w #1+(pc),d1\n").is_err());
    }

    #[test]
    fn quoted_data_recovers_like_vasm_2_0f() {
        // Measured with vasmm68k_mot 2.0f -Fbin.
        for (source, expected, message) in [
            (" dc.b 'it's',0\n", &b"it"[..], "garbage at end of line"),
            (" dc.b 'ABC'+1,7\n", &b"ABC"[..], "garbage at end of line"),
            (" dc.b 'A'x\n", &b"A"[..], "trailing garbage in operand"),
            (
                " dc.l 'ABCDE'\n",
                &b"ABCD"[..],
                "trailing garbage in operand",
            ),
            (" dc.l 'AB\n", &b"\0\0AB"[..], "' expected"),
            (
                " dc.b 'A'x,7\n",
                &b"A\x07"[..],
                "trailing garbage in operand",
            ),
            (
                " dc.l 'ABCDE'+1,7\n",
                &b"ABCD\0\0\0\x07"[..],
                "trailing garbage in operand",
            ),
            (
                " dc.b 1,'AB' text,7\n",
                &b"\x01AB"[..],
                "garbage at end of line",
            ),
            (" dc.l 'AB \n", &b"\0AB "[..], "' expected"),
        ] {
            let result = crate::assemble_vasm_warned(source).expect(source);
            assert_eq!(result.bytes, expected, "{source}");
            let [warning] = result.warnings.as_slice() else {
                panic!("expected one warning for {source}: {:?}", result.warnings);
            };
            assert_eq!(warning.line, 1);
            assert_eq!(warning.message, message, "{source}");
        }

        let formatted = crate::format_vasm("label: dc.l 'AB \n").expect("format data");
        let result = crate::assemble_vasm_warned(&formatted).expect("assemble formatted data");
        assert_eq!(result.bytes, b"\0AB ");
        assert_eq!(result.warnings[0].message, "' expected");

        let result = crate::assemble_vasm_warned(" dc.b 'AB' ,7,'A'+1\n")
            .expect("assemble valid quoted data");
        assert_eq!(result.bytes, b"AB\x07B");
        assert!(result.warnings.is_empty());
        assert!(assemble_vasm(" dc.b 'A'+\n").is_err());
        assert!(assemble_vasm(" dc.w 'ABCDE'\n").is_err());
    }

    #[test]
    fn tilde_and_logical_operators_match_vasm_2_0f() {
        let source = " dc.w ~0,~1+2,~(1+2),8~3,8&3~1,8~3~1\n\
                      \x20dc.b 'A'||'B',0||2&4,1||0&&0,2&&3,2&&0,2!1\n";
        assert_eq!(
            assemble_vasm(source).expect("vasm expressions").bytes,
            [
                0xff, 0xff, 0, 0, 0xff, 0xfc, 0, 11, 0, 1, 0, 10, 0xff, 0, 0xff, 0xff, 0, 3
            ]
        );
        for source in [" dc.w 1||1/0\n", " dc.w 0&&1/0\n"] {
            let error = assemble_vasm(source).expect_err("both operands are evaluated");
            assert!(error.message.contains("division by zero"), "{error}");
        }
        assert!(assemble_vasm(" dc.w ~~1\n").is_err());
    }

    #[test]
    fn arithmetic_is_signed_32_bit_as_vasm_has_it() {
        let source = " dc.l $ffffffff>>4,$80000000/32,$7fffffff+1,1<<32,-1>>64,13%6,-7//3\n\
                      \x20dc.b $ffffffff=-1,$80000000<4,9=6<3,9!=6>3\n";
        let mut bytes = Vec::new();
        for value in [-1i32, -0x400_0000, i32::MIN, 0, -1, 1, -1] {
            bytes.extend(value.to_be_bytes());
        }
        bytes.extend([0xff, 0xff, 0, 0xff]);
        assert_eq!(assemble_vasm(source).expect("vasm arithmetic").bytes, bytes);
        for source in [" dc.b 2<>3\n", " dc.b 7%0\n", "a equ 9\n dc.b a%4\n"] {
            assert!(assemble_vasm(source).is_err(), "{source}");
        }
    }

    #[test]
    fn narg_is_the_innermost_macros_argument_count() {
        let source = "n macro\n dc.b NARG\n endm\n\
                      m macro\n n 1,2,3\n ifne NARG-2\n dc.b NARG\n endc\n endm\n\
                      \x20m 7\n m 7,8\n dc.b NARG\n ifd NARG\n dc.b 5\n endc\n";
        assert_eq!(
            assemble_vasm(source).expect("NARG").bytes,
            [3, 1, 3, 0xff, 5]
        );
        for name in ["NARG", "REPTN"] {
            let error = assemble_vasm(&format!("{name} equ 5\n")).expect_err("reserved");
            assert!(error.message.contains("a symbol vasm defines"), "{error}");
        }
    }

    #[test]
    fn an_instruction_with_no_operands_takes_a_comment() {
        for source in [" rts back\n", " rts #5,d0\n", " rts don't care\n"] {
            assert_eq!(assemble_vasm(source).expect(source).bytes, [0x4e, 0x75]);
        }
        assert!(assemble_vasm(" stop comment\n").is_err());
    }

    #[test]
    fn section_rejects_an_unknown_type() {
        for kind in ["foo", "chip", "code_cjunk"] {
            let source = format!(" section name,{kind}\n dc.b 1\n");
            let error = assemble_vasm(&source).expect_err("illegal section type");
            assert!(error.message.contains("illegal section type"), "{error}");
        }
        for header in [
            "section name",
            "section name,TeXt",
            "section name,text_c",
            "section name,data_p",
            "section name,code_c+4",
        ] {
            let source = format!(" {header}\n dc.b 1\n");
            assert_eq!(assemble_vasm(&source).expect(header).bytes, [1]);
        }
    }

    #[test]
    fn cnop_requires_constants_at_the_point_of_use() {
        for source in [
            " cnop *-*,2\n",
            " cnop 0,*-*+2\n",
            " cnop N,4\nN equ 1\n",
            "here: nop\n cnop here-here,4\n",
            "N equ *-*\n cnop N,4\n",
            "A equ B\nB equ A\n cnop A,4\n",
        ] {
            let error = assemble_vasm(source).expect_err(source);
            assert!(
                error.message.contains("expression must be constant"),
                "{error}"
            );
        }
        for (source, expected) in [
            ("N equ 1\n cnop N,4\n dc.b 9\n", &b"\0\x09"[..]),
            (
                "A equ B\nB equ 2\n cnop A,4\n dc.b 9\n",
                &b"\x4e\x71\x09"[..],
            ),
            (
                "X set 1\nA equ X\nX set 2\n cnop A,4\n dc.b 9\n",
                &b"\0\x09"[..],
            ),
        ] {
            assert_eq!(assemble_vasm(source).expect(source).bytes, expected);
        }
    }

    #[test]
    fn cnop_aligns_the_label_before_adding_the_offset() {
        // vasmm68k_mot 2.0f -Fbin. The final byte is the label value.
        for (source, expected) in [
            (" dc.b 1\ne: cnop 1,4\n dc.b e\n", &[1, 0, 0, 0, 0, 4][..]),
            (
                " dc.b 1\ne:\n cnop 1,4\n dc.b e\n",
                &[1, 0, 0x4e, 0x71, 0, 1],
            ),
            (
                " section text,code\n dc.b 1,2\ne: cnop 3,4\n dc.b e\n",
                &[1, 2, 0, 0, 0x4e, 0x71, 0, 4],
            ),
            (
                " section x,data\n dc.b 1\n cnop 2,4\n dc.b 9\n",
                &[1, 0, 0, 0, 0, 0, 9],
            ),
        ] {
            assert_eq!(
                assemble_vasm(source).expect(source).bytes,
                expected,
                "{source}"
            );
        }
    }

    #[test]
    fn branches_resolve_dot_labels_named_like_size_suffixes() {
        for suffix in ["w", "l", "b", "s", "W", "L"] {
            let src = format!("x:\n.{suffix}: nop\n dbf d2,.{suffix}\n rts\n");
            assert_eq!(
                assemble_vasm(&src).expect(suffix).bytes,
                [0x4E, 0x71, 0x51, 0xCA, 0xFF, 0xFC, 0x4E, 0x75],
            );
        }
    }

    #[test]
    fn absolute_address_suffixes_still_force_the_size() {
        let src = " move.w $1234.w,d0\n move.w $1234.l,d0\n";
        assert_eq!(
            assemble_vasm(src).expect("absolute size suffixes").bytes,
            [0x30, 0x38, 0x12, 0x34, 0x30, 0x39, 0x00, 0x00, 0x12, 0x34],
        );
    }

    #[test]
    fn absolute_operands_with_parenthesised_subexpressions_assemble() {
        for (src, expected) in [
            (
                "\tlea\tlab+3*(4+5),a1\nlab:\tdc.w\t0\n",
                vec![0x43, 0xF8, 0x00, 0x1F, 0x00, 0x00],
            ),
            (
                "\tlea\tlab+(3*(4+5)),a1\nlab:\tdc.w\t0\n",
                vec![0x43, 0xF8, 0x00, 0x1F, 0x00, 0x00],
            ),
            (
                "\tlea\t(3*(4+5))+lab,a1\nlab:\tdc.w\t0\n",
                vec![0x43, 0xF8, 0x00, 0x1F, 0x00, 0x00],
            ),
            ("\tlea\t(3*(4+5)),a1\n", vec![0x43, 0xF8, 0x00, 0x1B]),
            (
                "foo\tequ\t4\n\tlea\t(foo),a1\n",
                vec![0x43, 0xF8, 0x00, 0x04],
            ),
            ("\tmove.w\t-(1+2),d0\n", vec![0x30, 0x38, 0xFF, 0xFD]),
            ("\tlea\t(1+2)+(3+4),a1\n", vec![0x43, 0xF8, 0x00, 0x0A]),
            (
                "\tlea\tlab-(4+5),a1\nlab:\tdc.w\t0\n",
                vec![0x43, 0xF8, 0xFF, 0xFB, 0x00, 0x00],
            ),
            (
                "A\tequ\t6\nB\tequ\t3\n\tlea\t((A-B)*4).w,a1\n",
                vec![0x43, 0xF8, 0x00, 0x0C],
            ),
            (
                "A\tequ\t6\nB\tequ\t3\n\tlea\t((A-B)*4).l,a1\n",
                vec![0x43, 0xF9, 0x00, 0x00, 0x00, 0x0C],
            ),
        ] {
            assert_eq!(
                assemble_vasm(src).expect(src).bytes,
                expected,
                "operand: {src:?}"
            );
        }
    }

    #[test]
    fn displacements_starting_with_parenthesised_expressions_assemble() {
        for (src, expected) in [
            (
                "A\tequ\t6\nB\tequ\t3\n\tlea\t(A-B)*4(a1),a1\n",
                vec![0x43, 0xE9, 0x00, 0x0C],
            ),
            (
                "A\tequ\t6\nB\tequ\t3\n\tlea\t(A-B)*4(a1,d0.w),a1\n",
                vec![0x43, 0xF1, 0x00, 0x0C],
            ),
            (
                "A\tequ\t6\nB\tequ\t3\n\tlea\t(A-B)*4(pc),a1\n",
                vec![0x43, 0xFA, 0x00, 0x0A],
            ),
            (
                "A\tequ\t6\nB\tequ\t3\n\tlea\t((A-B)*4,a1),a1\n",
                vec![0x43, 0xE9, 0x00, 0x0C],
            ),
            (
                "A\tequ\t6\nB\tequ\t3\n\tlea\t((A-B)*4,a1,d0.w),a1\n",
                vec![0x43, 0xF1, 0x00, 0x0C],
            ),
            (
                "A\tequ\t6\nB\tequ\t3\n\tlea\t-(A-B)*4(a1),a1\n",
                vec![0x43, 0xE9, 0xFF, 0xF4],
            ),
            (
                "A\tequ\t6\nB\tequ\t3\n\tlea\tlab+(A-B)(a1),a1\nlab:\tdc.w\t0\n",
                vec![0x5A, 0x89, 0x00, 0x00],
            ),
            (
                "A\tequ\t6\nB\tequ\t3\n\tlea\t(A-B)(a1),a1\n",
                vec![0x56, 0x89],
            ),
            ("\tlea\t(1+(2*3),a1),a2\n", vec![0x45, 0xE9, 0x00, 0x07]),
            (
                "\tnop\n\tlea\t*(pc),a0\n",
                vec![0x4E, 0x71, 0x41, 0xFA, 0xFF, 0xFE],
            ),
            (
                "\tnop\n\tlea\t*(a1),a0\n",
                vec![0x4E, 0x71, 0x41, 0xE9, 0x00, 0x02],
            ),
            ("\tmove.w\t(a0)+,d0\n", vec![0x30, 0x18]),
            ("\tmove.w\t-(a0),d0\n", vec![0x30, 0x20]),
            ("\tlea\t(a0),a1\n", vec![0x43, 0xD0]),
        ] {
            assert_eq!(
                assemble_vasm(src).expect(src).bytes,
                expected,
                "operand: {src:?}"
            );
        }
        assert!(
            assemble_vasm("\tmove.w\t-(d0),d1\n")
                .expect_err("data register pre-dec refused")
                .to_string()
                .contains("expected an address register")
        );
        assert!(
            assemble_vasm("\tlea\t(d0),a1\n")
                .expect_err("data register indirect refused")
                .to_string()
                .contains("expected an address register")
        );
    }
}

#[cfg(test)]
mod named_registers_and_macro_exits {
    use super::parse_format;
    use crate::assemble_vasm;

    fn bytes(source: &str) -> Vec<u8> {
        assemble_vasm(source).expect(source).bytes
    }

    #[test]
    fn a_register_name_is_read_only_where_a_register_can_be() {
        assert_eq!(
            bytes("n equ 4\nn equr a0\n move.w (n),d0\n move.w #n,d0\n"),
            [0x30, 0x10, 0x30, 0x3c, 0, 4]
        );
        let dropped =
            crate::assemble_vasm_warned("n equr d3\n move.w n+4,(a0)\n").expect("assembles");
        assert_eq!(dropped.bytes, [0x30, 0x83]);
        assert_eq!(dropped.warnings.len(), 1);
        for refused in [
            " move.w n,d0\nn equr d1\n",
            "n equr d0\nn equr d1\n",
            "n equr pc\n",
        ] {
            assert!(assemble_vasm(refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn mexit_leaves_the_macro_it_is_in_and_no_other() {
        assert_eq!(
            bytes(
                "inner macro\n if 1\n mexit\n endc\n dc.b 9\n endm\n\
                 outer macro\n inner\n dc.b 1\n endm\n outer\n dc.b 2\n"
            ),
            [1, 2]
        );
        for refused in [" mexit\n", "m macro\n rept 1\n mexit\n endr\n endm\n m\n"] {
            assert!(assemble_vasm(refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn a_register_list_can_be_named_after_the_movem_that_uses_it() {
        assert_eq!(
            bytes(" movem.l l,-(sp)\n dc.w l\nl reg d0-d1/a0\n"),
            [0x48, 0xe7, 0xc0, 0x80, 0x01, 0x03]
        );
    }

    #[test]
    fn the_formatter_reads_a_register_named_in_both_branches() {
        let source = " if 1\nr equr d0\n else\nr equr d1\n endif\n move.w r,d2\n";
        assert!(parse_format(source, false).is_ok());
    }
}

#[cfg(test)]
mod optimiser_options_and_comment_blocks {
    use crate::{assemble_vasm, assemble_vasm_warned};

    #[test]
    fn opt_switches_the_optimiser_from_its_line_on() {
        assert_eq!(
            assemble_vasm(" opt o-\n clr.l d0\n opt o+,w-\n clr.l d0\n")
                .expect("assembles")
                .bytes,
            [0x42, 0x80, 0x70, 0x00]
        );
    }

    #[test]
    fn opt_refuses_what_it_would_get_wrong_and_warns_at_what_vasm_does_not_know() {
        // The last two turn one optimisation on where the rest are off.
        for refused in ["o1-", "og-", "c-", "p=68020", "o-,o1+", "o-\n opt a+"] {
            assert!(
                assemble_vasm(&format!(" opt {refused}\n nop\n")).is_err(),
                "{refused}"
            );
        }
        assert!(assemble_vasm(" opt o1+,a+\n nop\n").is_ok());
        let result = assemble_vasm_warned(" opt q+\n nop\n").expect("assembles");
        assert_eq!(result.warnings[0].message, "unknown option q+ ignored");
    }

    #[test]
    fn a_comment_block_is_not_read_and_the_formatter_keeps_it() {
        let source = "l rem\n if this were code it's wrong\n\n; erem\nerem\n dc.b 1,l\n";
        assert_eq!(assemble_vasm(source).expect("assembles").bytes, [1, 0]);
        let formatted = crate::format_vasm(source).expect("formats");
        assert!(formatted.starts_with(&source[..source.find(" dc").expect("data")]));
        assert!(assemble_vasm(" rem\n nop\n").is_err());
        assert!(assemble_vasm(" erem\n").is_err());
    }

    #[test]
    fn offset_lays_out_a_structure_and_writes_nothing() {
        let source =
            " offset 4\na: ds.b 1\n even\nb: dc.w 9\n offset\nc: ds.l 1\n text\n dc.w a,b,c\n";
        assert_eq!(
            assemble_vasm(source).expect("assembles").bytes,
            [0, 4, 0, 6, 0, 8]
        );
        for refused in [
            " nop\nq: nop\n offset q\n",
            " offset x\nx equ 5\n",
            "l offset 4\n",
        ] {
            assert!(assemble_vasm(refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn an_offset_label_is_a_constant_in_a_program_and_its_debug_file() {
        let shape = " offset 4\na: ds.w 1\nb:\n";
        let code = " section x,code\n move.w a(a0),d0\n move.l #b,d1\n";
        let data = " section y,data\nq: dc.l q\n";
        let plain = format!(
            "{}{data}",
            code.replace("a(a0)", "4(a0)").replace("#b", "#6")
        );
        let expected = crate::assemble_vasm_exe(&plain).expect("plain").bytes;
        for source in [
            format!("{shape}{code}{data}"),
            format!("{code}{shape}{data}"),
        ] {
            let (result, debug) =
                crate::assemble_vasm_exe_debug(&source, "a.s").expect("assembles");
            assert_eq!(result.bytes, expected);
            assert_eq!(debug.sections.len(), 2);
            let b = debug.symbols.iter().find(|s| s.name == "b").expect("b");
            assert_eq!(b.kind, debug198x::SymbolKind::Const { value: 6 });
        }
    }

    #[test]
    fn a_shift_by_one_may_leave_the_one_out() {
        let bytes = |source: &str| assemble_vasm(source).expect(source).bytes;
        assert_eq!(bytes(" lsl.b d3\n"), bytes(" lsl.b #1,d3\n"));
        assert_eq!(bytes(" opt o-\n asl.b d3\n"), [0xe3, 0x03]);
        // vasm turns this one into `add.b d3,d0`, so we do too, and say so.
        let copied = assemble_vasm_warned(" asl.b d3\n").expect("assembles");
        assert_eq!(copied.bytes, [0xd0, 0x03]);
        assert_eq!(copied.warnings.len(), 1);
        assert_eq!(bytes(" asl.b d0\n"), [0xd0, 0x00]);
    }
}

#[cfg(test)]
mod instruction_sizes {
    use crate::assemble_vasm;

    /// An instruction, its operands, and the sizes vasm 2.0f allows.
    const SIZES: &[(&str, &str, &str)] = &[
        ("mulu", "d0,d1", "w"),
        ("divs", "(a0),d1", "w"),
        ("chk", "d0,d1", "w"),
        ("lea", "(a0),a1", "l"),
        ("pea", "(a0)", "l"),
        ("exg", "d0,a1", "l"),
        ("swap", "d0", "w"),
        ("ext", "d0", "wl"),
        ("moveq", "#1,d0", "l"),
        ("abcd", "d0,d1", "b"),
        ("tas", "(a0)", "b"),
        ("st", "d0", "b"),
        ("link", "a0,#4", "w"),
        ("dbra", "d0,x", "w"),
        ("btst", "#1,d0", "l"),
        ("btst", "#1,(a0)", "b"),
        ("bset", "d0,d1", "l"),
        ("bset", "d0,(a0)", "b"),
        ("lsl", "#1,d0", "bwl"),
        ("lsl", "(a0)", "w"),
        ("move", "d0,d1", "bwl"),
        ("move", "d0,a1", "wl"),
        ("move", "a0,(a1)", "wl"),
        ("move", "d0,ccr", "w"),
        ("move", "sr,d0", "w"),
        ("move", "a0,usp", "l"),
        ("movea", "d0,a1", "wl"),
        ("add", "d0,a1", "wl"),
        ("add", "a0,d1", "wl"),
        ("addq", "#1,a0", "wl"),
        ("cmpa", "d0,a1", "wl"),
        ("andi", "#1,ccr", "b"),
        ("or", "#1,sr", "w"),
        ("movem", "d0-d1,(a1)", "wl"),
        ("movep", "d0,4(a1)", "wl"),
        ("bra", "x", "bwls"),
        ("beq", "x", "bwls"),
        ("jmp", "(a0)", "bwls"),
        ("unlk", "a0", "bwls"),
        ("rts", "", "bwls"),
    ];

    #[test]
    fn only_the_sizes_a_68000_has_are_accepted() {
        for (mnemonic, operands, sizes) in SIZES {
            for size in ["", ".b", ".w", ".l", ".s"] {
                let source = format!(" {mnemonic}{size} {operands}\n nop\nx: nop\n");
                assert_eq!(
                    assemble_vasm(&source).is_ok(),
                    size.is_empty() || sizes.contains(&size[1..]),
                    "{mnemonic}{size} {operands}"
                );
            }
        }
    }
}

#[cfg(test)]
mod operand_ranges {
    #[test]
    fn operand_boundaries_match_vasm_2_0f() {
        for (source, expected) in [
            (" addq.w #8,a2\n", &[0x50, 0x4a][..]),
            (" trap #15\n", &[0x4e, 0x4f]),
            (" btst #255,d0\n", &[0x08, 0x00, 0x00, 0xff]),
            (" ori.b #-1,ccr\n", &[0x00, 0x3c, 0x00, 0xff]),
            (" move.w $ffff8000.w,d0\n", &[0x30, 0x38, 0x80, 0x00]),
        ] {
            assert_eq!(super::assemble_with(source, false).expect(source), expected);
        }
        for source in [
            " addq.w #0,a2\n",
            " trap #-1\n",
            " btst #256,d0\n",
            " move.w $8000.w,d0\n",
            " moveq #256,d0\n",
            " move.l #$100000000,d0\n",
        ] {
            assert!(super::assemble_with(source, false).is_err(), "{source}");
            assert!(super::assemble_with(source, true).is_err(), "{source}");
        }
        let moveq = crate::assemble_vasm_warned(" moveq #255,d0\n").expect("unsigned spelling");
        assert_eq!(moveq.bytes, [0x70, 0xff]);
        assert_eq!(moveq.warnings.len(), 1);
    }
}

#[cfg(test)]
mod end_directive {
    #[test]
    fn bare_end_and_its_ignored_operand_stop_output() {
        for end in ["end", "end 123"] {
            let src = format!(" dc.b 1\n {end}\n dc.b 2\n");
            assert_eq!(
                crate::assemble_vasm(&src).expect(end).bytes,
                vec![1],
                "{end}"
            );
        }
    }

    #[test]
    fn end_only_stops_when_its_conditional_branch_is_taken() {
        let src = " if 0\n end\n endif\n dc.b 1\n if 1\n end\n endif\n dc.b 2\n";
        assert_eq!(
            crate::assemble_vasm(src).expect("conditional end").bytes,
            vec![1]
        );
    }
}

/// Resolve vasm local labels (names starting with `.`) to their enclosing global
/// label, so the same `.loop` can recur under different routines: each local
/// definition and reference is rewritten to `<global>.<local>`, a key no ordinary
/// identifier collides with. Definition and reference share the global scope
/// current at their line, so they always agree. The reader applies this to
/// each statement inline (the labels themselves are resolved as symbols are
/// built), so the tree carries fully-qualified statements.
/// Substitute the current value of `REPTN` or `NARG` in every expression a statement
/// holds — the same walk `qualify_stmt` makes, for the same reason acme's and
/// ca65's loop variables are baked: the value differs on every pass or call, and a
/// symbol resolves once, later, against one table.
///
/// Applied to **every** projected statement, not only those inside a `rept` or a
/// macro, because vasm answers either name outside one with **-1** rather than leaving it
/// undefined — `dc.b REPTN` at the top level emits `$FF`.
fn bake_symbol(kind: &mut Stmt, name: &str, value: i64) {
    match kind {
        // A file name is not an expression.
        Stmt::Output(_)
        | Stmt::Nothing
        | Stmt::Opt(_)
        | Stmt::OffsetSection(None)
        | Stmt::Register
        | Stmt::RegisterList(..)
        | Stmt::Odd
        | Stmt::Near(_)
        | Stmt::BaseReg(_, None)
        | Stmt::PushSection
        | Stmt::PopSection
        | Stmt::End => {}
        Stmt::Floats(_, items) => items
            .iter_mut()
            .for_each(|(e, _)| e.bind(&|s| (s == name).then_some(value))),
        Stmt::FloatName(_, e) => e.bind(&|s| (s == name).then_some(value)),
        Stmt::FillTo(to, fill) => {
            bake_expr(to, name, value);
            if let Some(fill) = fill {
                bake_expr(fill, name, value);
            }
        }
        Stmt::Equ(_, e)
        | Stmt::Set(_, e)
        | Stmt::Argument(_, e)
        | Stmt::Arguments(e, _)
        | Stmt::Org(e)
        | Stmt::Block(e)
        | Stmt::OffsetSection(Some(e))
        | Stmt::Offset(_, _, e) => {
            bake_expr(e, name, value);
        }
        Stmt::Dc(_, items) | Stmt::Relative(_, items) => {
            items.iter_mut().for_each(|e| bake_expr(e, name, value));
        }
        Stmt::Align(e) | Stmt::Assert(e, _) => bake_expr(e, name, value),
        Stmt::Cnop(offset, alignment) => {
            bake_expr(offset, name, value);
            bake_expr(alignment, name, value);
        }
        Stmt::Ds(_, e) | Stmt::Dx(_, e) | Stmt::LineTrap(_, e) | Stmt::BaseReg(_, Some(e)) => {
            bake_expr(e, name, value)
        }
        Stmt::Dcb(_, count, v) => {
            bake_expr(count, name, value);
            bake_expr(v, name, value);
        }
        Stmt::Insn { operands, .. } => operands.iter_mut().for_each(|o| bake_opnd(o, name, value)),
        Stmt::Empty
        | Stmt::Even
        | Stmt::Section(..)
        | Stmt::Fail(_)
        | Stmt::Echo(_)
        | Stmt::Visible(_)
        | Stmt::Raw(_) => {}
    }
}

fn bake_opnd(op: &mut Opnd, name: &str, value: i64) {
    match op {
        Opnd::Abs(e) | Opnd::AbsW(e) | Opnd::AbsL(e) | Opnd::Imm(e) | Opnd::Idx { disp: e, .. } => {
            bake_expr(e, name, value)
        }
        Opnd::Mem { disp: Some(e), .. } => bake_expr(e, name, value),
        Opnd::Single(e) => e.bind(&|s| (s == name).then_some(value)),
        _ => {}
    }
}

fn bake_expr(e: &mut Expr, name: &str, value: i64) {
    match e {
        Expr::Sym(sym) if sym == name => *e = Expr::Num(value),
        Expr::Lo(i)
        | Expr::Hi(i)
        | Expr::Bank(i)
        | Expr::Neg(i)
        | Expr::BitNot(i)
        | Expr::LogNot(i) => bake_expr(i, name, value),
        Expr::Bin(_, l, r) => {
            bake_expr(l, name, value);
            bake_expr(r, name, value);
        }
        _ => {}
    }
}

fn qualify_stmt(kind: &mut Stmt, scope: &str) {
    match kind {
        // A file name is not a symbol.
        Stmt::Output(_)
        | Stmt::Nothing
        | Stmt::Opt(_)
        | Stmt::OffsetSection(None)
        | Stmt::Register
        | Stmt::Odd
        | Stmt::Near(_)
        | Stmt::BaseReg(_, None)
        | Stmt::PushSection
        | Stmt::PopSection
        | Stmt::End => {}
        Stmt::RegisterList(name, _) => {
            if name.starts_with('.') {
                *name = format!("{scope}{name}");
            }
        }
        Stmt::Floats(_, items) => items.iter_mut().for_each(|(e, _)| e.qualify(scope)),
        Stmt::FloatName(name, e) => {
            if name.starts_with('.') {
                *name = format!("{scope}{name}");
            }
            e.qualify(scope);
        }
        Stmt::FillTo(to, fill) => {
            qualify_expr(to, scope);
            if let Some(fill) = fill {
                qualify_expr(fill, scope);
            }
        }
        Stmt::Arguments(start, names) => {
            qualify_expr(start, scope);
            for (name, _) in names {
                if name.starts_with('.') {
                    *name = format!("{scope}{name}");
                }
            }
        }
        Stmt::Equ(name, e) | Stmt::Set(name, e) | Stmt::Argument(name, e) => {
            if name.starts_with('.') {
                *name = format!("{scope}{name}");
            }
            qualify_expr(e, scope);
        }
        Stmt::Dc(_, items) | Stmt::Relative(_, items) => {
            items.iter_mut().for_each(|e| qualify_expr(e, scope));
        }
        Stmt::Ds(_, count)
        | Stmt::Dx(_, count)
        | Stmt::LineTrap(_, count)
        | Stmt::BaseReg(_, Some(count))
        | Stmt::Org(count)
        | Stmt::Block(count)
        | Stmt::OffsetSection(Some(count))
        | Stmt::Offset(_, _, count) => qualify_expr(count, scope),
        Stmt::Dcb(_, count, value) | Stmt::Cnop(count, value) => {
            qualify_expr(count, scope);
            qualify_expr(value, scope);
        }
        Stmt::Insn { operands, .. } => operands.iter_mut().for_each(|o| qualify_opnd(o, scope)),
        Stmt::Empty
        | Stmt::Even
        | Stmt::Section(..)
        | Stmt::Align(_)
        | Stmt::Fail(_)
        | Stmt::Assert(..)
        | Stmt::Echo(_)
        | Stmt::Visible(_)
        | Stmt::Raw(_) => {}
    }
}

fn qualify_opnd(op: &mut Opnd, scope: &str) {
    match op {
        Opnd::Abs(e) | Opnd::AbsW(e) | Opnd::AbsL(e) | Opnd::Imm(e) | Opnd::Idx { disp: e, .. } => {
            qualify_expr(e, scope)
        }
        Opnd::Mem { disp: Some(e), .. } => qualify_expr(e, scope),
        Opnd::Single(e) => e.qualify(scope),
        _ => {}
    }
}

fn qualify_expr(e: &mut Expr, scope: &str) {
    match e {
        Expr::Sym(s) if s.starts_with('.') => *s = format!("{scope}{s}"),
        Expr::Lo(b) | Expr::Hi(b) | Expr::Neg(b) | Expr::BitNot(b) | Expr::LogNot(b) => {
            qualify_expr(b, scope)
        }
        Expr::Bin(_, l, r) => {
            qualify_expr(l, scope);
            qualify_expr(r, scope);
        }
        _ => {}
    }
}

fn split_label(code: &str, line: usize) -> Result<(Option<String>, &str), AsmError> {
    let (word, rest) = label_field(code);
    if word.is_empty() {
        return Ok((None, rest));
    }
    let name = word.trim_end_matches(':');
    if !is_ident(name) {
        return Err(AsmError::new(line, format!("invalid label `{name}`")));
    }
    Ok((Some(name.to_string()), rest))
}

/// Split what stands in a line's first column, with its colons, from the rest.
/// It is `""` where the line starts with white space. A colon ends a label
/// whether or not white space follows it, and a second one exports the name.
fn label_field(line: &str) -> (&str, &str) {
    if line.starts_with([' ', '\t']) {
        return ("", line.trim_start());
    }
    let end = line
        .find(|c: char| c.is_whitespace() || c == ':')
        .unwrap_or(line.len());
    let colons = line[end..].bytes().take_while(|c| *c == b':').count();
    let (label, rest) = line.split_at(end + colons.min(2));
    (label, rest.trim_start())
}

/// Split a word from its arguments without removing whitespace in an unclosed
/// quoted value at the end of the line.
fn split_word_keep_end(code: &str) -> (&str, &str) {
    let code = code.trim_start();
    let end = code.find(char::is_whitespace).unwrap_or(code.len());
    (&code[..end], code[end..].trim_start())
}

/// What this dialect accepts beyond the 68000 instruction set.
///
/// `dc`, `dcb` and `ds` are declared as families rather than an enumerated
/// cross-product (R6): one entry each, carrying the size vocabulary. The old
/// dispatch used `strip_prefix`, which made `dcb` before `dc` load-bearing —
/// matching on the stem retires that, so these can be declared in any order.
pub const DIRECTIVES: &[Directive] = &[
    // Walk-handled: the shared cursor reads these into `Item::Conditional` /
    // `Item::Repeat` before `parse_op` sees a line.
    //
    // `ifd`/`ifnd` and **not** `ifdef` — vasm answers that one with `unknown
    // mnemonic`, so declaring it would accept a spelling the reference refuses.
    // Both `endif` and `endc` close.
    Directive {
        id: "conditional",
        pattern: Pattern::Exact(&[
            "if",
            "ifne",
            "ifeq",
            "ifgt",
            "ifge",
            "iflt",
            "ifle",
            "ifd",
            "ifnd",
            "ifb",
            "ifnb",
            "ifc",
            "ifnc",
            "ifmi",
            "ifpl",
            "if1",
            "if2",
            "ifp1",
            "ifmacrod",
            "ifmacrond",
            "elif",
            "elseif",
            "else",
            "endif",
            "endc",
        ]),
        category: Category::Operation,
    },
    // `REPTN` is not declared: it is a *symbol* the repetition binds, not a
    // directive the parser looks up.
    Directive {
        id: "repeat",
        pattern: Pattern::Exact(&["rept", "endr"]),
        category: Category::Operation,
    },
    Directive {
        id: "equ",
        pattern: Pattern::Exact(&["equ", "="]),
        category: Category::Operation,
    },
    Directive {
        id: "set",
        pattern: Pattern::Exact(&["set"]),
        category: Category::Operation,
    },
    // The offset counters: `rs`/`so` count up, `fo` counts down, and each
    // takes an optional size suffix. `__RS`, `__SO` and `__FO` read them.
    Directive {
        id: "offset-counter",
        pattern: Pattern::Exact(&[
            "rs", "rs.b", "rs.w", "rs.l", "rs.q", "rs.s", "rs.d", "rs.x", "so", "so.b", "so.w",
            "so.l", "so.q", "so.s", "so.d", "so.x", "fo", "fo.b", "fo.w", "fo.l", "fo.q", "fo.s",
            "fo.d", "fo.x",
        ]),
        category: Category::Operation,
    },
    Directive {
        id: "offset-control",
        pattern: Pattern::Exact(&[
            "rsset", "rsreset", "rseven", "setso", "clrso", "setfo", "clrfo",
        ]),
        category: Category::Operation,
    },
    Directive {
        id: "even",
        pattern: Pattern::Exact(&["even"]),
        category: Category::Operation,
    },
    Directive {
        id: "odd",
        pattern: Pattern::Exact(&["odd"]),
        category: Category::Operation,
    },
    Directive {
        id: "section",
        pattern: Pattern::Exact(&["section"]),
        category: Category::Operation,
    },
    Directive {
        id: "section-stack",
        pattern: Pattern::Exact(&["pushsection", "popsection"]),
        category: Category::Operation,
    },
    // Not another origin: it fills up to a distance from the section's start.
    Directive {
        id: "fill-to",
        pattern: Pattern::Exact(&["rorg"]),
        category: Category::Operation,
    },
    Directive {
        id: "stack-arguments",
        pattern: Pattern::Exact(&["cargs"]),
        category: Category::Operation,
    },
    // vasm's small-data mode. It rewrites no operand unless the command line
    // asks for that, so in a program it only says what `initnear` loads.
    Directive {
        id: "small-data",
        pattern: Pattern::Exact(&[
            "near", "near.w", "near.l", "far", "far.w", "far.l", "sdreg", "sdreg.w", "sdreg.l",
            "initnear",
        ]),
        category: Category::Operation,
    },
    Directive {
        id: "base-register",
        pattern: Pattern::Exact(&["basereg", "endb"]),
        category: Category::Operation,
    },
    // Devpac's requests to its own linker and debugger. vasm reads them and
    // says they do nothing.
    Directive {
        id: "linker-option",
        pattern: Pattern::Exact(&["load", "jumperr", "jumpptr", "auto"]),
        category: Category::Operation,
    },
    Directive {
        id: "debug-output",
        pattern: Pattern::Exact(&["debug", "mask2"]),
        category: Category::Operation,
    },
    Directive {
        id: "line-trap",
        pattern: Pattern::Exact(&["line_a", "linea", "line_f", "linef"]),
        category: Category::Operation,
    },
    Directive {
        id: "relative-data",
        pattern: Pattern::Sized {
            stem: "dr",
            separator: '.',
            sizes: &["b", "w", "l"],
            bare: true,
        },
        category: Category::Operation,
    },
    Directive {
        id: "trailing-space",
        pattern: Pattern::Sized {
            stem: "dx",
            separator: '.',
            sizes: &["b", "w", "l", "q", "s", "d", "x", "p"],
            bare: true,
        },
        category: Category::Operation,
    },
    Directive {
        id: "module",
        pattern: Pattern::Exact(&["module"]),
        category: Category::Operation,
    },
    Directive {
        id: "inline-block",
        pattern: Pattern::Exact(&["inline", "einline"]),
        category: Category::Operation,
    },
    // The shorthands: each opens a section whose attribute *is* the word, so
    // `code_c` means `section CODE,code_c`. vasm names the new section after
    // the word (or after an argument, if one is given); the name reaches no
    // part of an executable hunk file, so only the kind and flag are kept.
    Directive {
        id: "org",
        pattern: Pattern::Exact(&["org"]),
        category: Category::Operation,
    },
    Directive {
        id: "align",
        pattern: Pattern::Exact(&["align"]),
        category: Category::Operation,
    },
    // `output "file"` names the file vasm writes, exactly as ACME's `!to`
    // does: quoted or bare, the **first** one stands, and a command-line `-o`
    // beats both. Unlike ACME, vasm says nothing about a second — measured
    // against vasm 2.0b, which silently keeps the first.
    Directive {
        id: "output-file",
        pattern: Pattern::Exact(&["output"]),
        category: Category::Operation,
    },
    Directive {
        id: "cnop",
        pattern: Pattern::Exact(&["cnop"]),
        category: Category::Operation,
    },
    Directive {
        id: "fail",
        pattern: Pattern::Exact(&["fail"]),
        category: Category::Operation,
    },
    Directive {
        id: "assert",
        pattern: Pattern::Exact(&["assert"]),
        category: Category::Operation,
    },
    Directive {
        id: "echo",
        pattern: Pattern::Exact(&["echo"]),
        category: Category::Operation,
    },
    // `printt` says a string and `printv` says a value four ways — both at
    // assembly time, like `echo`, and neither emits a byte.
    Directive {
        id: "print_text",
        pattern: Pattern::Exact(&["printt"]),
        category: Category::Operation,
    },
    Directive {
        id: "print_value",
        pattern: Pattern::Exact(&["printv"]),
        category: Category::Operation,
    },
    // The listing and debug knobs. Each was probed against vasm 2.0b: the same
    // source assembles to the same bytes with the directive present or absent,
    // because every one addresses the *listing file* or the debug output
    // rather than the program.
    Directive {
        id: "listing",
        pattern: Pattern::Exact(&[
            "list",
            "nolist",
            "llen",
            "plen",
            "page",
            "nopage",
            "spc",
            "ttl",
            "symdebug",
            "dsource",
            "msource",
            "vdebug",
            "showoffset",
        ]),
        category: Category::Ignored,
    },
    Directive {
        id: "section_shorthand",
        pattern: Pattern::Exact(&[
            "code", "code_c", "code_f", "text", "cseg", "data", "data_c", "data_f", "dseg", "bss",
            "bss_c", "bss_f",
        ]),
        category: Category::Operation,
    },
    // Ahead of `dc`, whose family would take any suffix.
    Directive {
        id: "float-data",
        pattern: Pattern::Exact(&["dc.s", "dc.d", "dc.x", "dc.q", "dc.p"]),
        category: Category::Operation,
    },
    Directive {
        id: "float-name",
        pattern: Pattern::Exact(&["fequ", "fequ.s", "fequ.d", "fequ.x", "fequ.p"]),
        category: Category::Operation,
    },
    Directive {
        id: "float-storage",
        pattern: Pattern::Exact(&["ds.s", "ds.d", "ds.x", "ds.q", "ds.p"]),
        category: Category::Operation,
    },
    Directive {
        id: "dc",
        pattern: Pattern::Sized {
            stem: "dc",
            separator: '.',
            sizes: &["b", "w", "l"],
            bare: true,
        },
        category: Category::Operation,
    },
    Directive {
        id: "dcb",
        pattern: Pattern::Sized {
            stem: "dcb",
            separator: '.',
            sizes: &["b", "w", "l", "q", "s", "d", "x", "p"],
            bare: true,
        },
        category: Category::Operation,
    },
    Directive {
        id: "ds",
        pattern: Pattern::Sized {
            stem: "ds",
            separator: '.',
            sizes: &["b", "w", "l"],
            bare: true,
        },
        category: Category::Operation,
    },
    Directive {
        id: "blk",
        pattern: Pattern::Sized {
            stem: "blk",
            separator: '.',
            sizes: &["b", "w", "l", "q", "s", "d", "x", "p"],
            bare: true,
        },
        category: Category::Operation,
    },
    Directive {
        id: "short-data",
        pattern: Pattern::Exact(&["db", "dw", "dl"]),
        category: Category::Operation,
    },
    Directive {
        id: "register",
        pattern: Pattern::Exact(&["equr"]),
        category: Category::Operation,
    },
    Directive {
        id: "register-list",
        pattern: Pattern::Exact(&["reg", "equrl"]),
        category: Category::Operation,
    },
    Directive {
        id: "processor",
        pattern: Pattern::Exact(&["machine"]),
        category: Category::Operation,
    },
    Directive {
        id: "remark",
        pattern: Pattern::Exact(&["comment", "mc68000"]),
        category: Category::Operation,
    },
    // Walk-handled, like acme's `!src`/`!bin`: `parse_op` never sees these,
    // the multi-file walk does. Declared because the surface describes the
    // dialect rather than whichever parser inside it reads the line.
    Directive {
        id: "include",
        pattern: Pattern::Exact(&["include"]),
        category: Category::Operation,
    },
    Directive {
        id: "incbin",
        pattern: Pattern::Exact(&["incbin", "image"]),
        category: Category::Operation,
    },
    Directive {
        id: "include-directory",
        pattern: Pattern::Exact(&["incdir"]),
        category: Category::Operation,
    },
    Directive {
        id: "offset-section",
        pattern: Pattern::Exact(&["offset"]),
        category: Category::Operation,
    },
    Directive {
        id: "option",
        pattern: Pattern::Exact(&["opt"]),
        category: Category::Operation,
    },
    Directive {
        id: "comment-block",
        pattern: Pattern::Exact(&["rem", "erem"]),
        category: Category::Operation,
    },
    Directive {
        id: "macro-exit",
        pattern: Pattern::Exact(&["mexit"]),
        category: Category::Operation,
    },
    // Expander-handled, before `parse_op` sees a line. It only ever sees an
    // `endm` that closes nothing.
    Directive {
        id: "macro",
        pattern: Pattern::Exact(&["macro"]),
        category: Category::Operation,
    },
    Directive {
        id: "macro-end",
        pattern: Pattern::Exact(&["endm"]),
        category: Category::Operation,
    },
    // What vasm has here and we do not.
    //
    // 114 spellings, each confirmed in statement position against vasm 2.0b —
    // an argument-expected error, a block-context error, or accepted silently
    // as state. Its 68020+, FPU and Apollo mnemonics are deliberately absent:
    // vasm refuses those itself under `-m68000`, and
    // `68000-isa-completeness.md` scopes ours to the 68000.
    // Symbol visibility, probed against vasm 2.0f in binary output — the only
    // output we produce. See
    // `decisions/symbol-visibility-in-a-fused-assembler.md`.
    //
    // These ten take a name that must be **defined** in the program: vasm
    // answers `error 3007: undefined symbol <nope>` otherwise, whether or not
    // anything references it. `local` is absent because it requires nothing.
    //
    // `xref`, `import` and `nref` are here, and were not under 2.0b. That
    // version refused them in binary output from both sides — `error 86:
    // external symbol <foo> must not be defined` when the name was defined and
    // `error 3007` when it was not — so no program satisfied them and they were
    // declared `RefusedByReference`. 2.0f accepts them with the name defined,
    // which is the same rule as the other seven.
    Directive {
        id: "visibility",
        pattern: Pattern::Exact(&[
            "xdef", "public", "global", "export", "entry", "weak", "extrn", "xref", "import",
            "nref",
        ]),
        category: Category::Operation,
    },
    // `comm name,size` reserves linker-allocated common storage. In binary
    // output it emits nothing and vasm still requires the name be defined, so
    // it is the same check over the first operand only — the second is a size,
    // not a name.
    Directive {
        id: "common",
        pattern: Pattern::Exact(&["comm"]),
        category: Category::Operation,
    },
    // `local name` requires nothing of the name and `idnt "mod"` names the
    // object module. Both emit nothing and neither can fail.
    Directive {
        id: "ignored-visibility",
        pattern: Pattern::Exact(&["local", "idnt"]),
        category: Category::Ignored,
    },
    // Source terminator. vasm ignores any operand and stops the whole textual
    // stream, including an includer's remainder when reached from an include.
    Directive {
        id: "end",
        pattern: Pattern::Exact(&["end"]),
        category: Category::Operation,
    },
    Directive {
        id: "unsupported-vasm",
        pattern: Pattern::Exact(&["ac68080", "cpu32", "fpu"]),
        category: Category::KnownUnsupported,
    },
];

fn resolve_counters(e: Expr, counters: &Counters) -> Expr {
    crate::ast::map_sym_expr(e, &mut |name: String| {
        counters.lookup(&name).map_or(Expr::Sym(name), Expr::Num)
    })
}

/// Snapshot counter symbols at the point where the statement is read.
fn resolve_counter_symbols(stmt: Stmt, counters: &Counters) -> Stmt {
    let swap = |e: Expr| resolve_counters(e, counters);
    match stmt {
        Stmt::Equ(name, e) => Stmt::Equ(name, swap(e)),
        Stmt::Set(name, e) => Stmt::Set(name, swap(e)),
        Stmt::Dc(size, items) => Stmt::Dc(size, items.into_iter().map(swap).collect()),
        Stmt::Ds(size, e) => Stmt::Ds(size, swap(e)),
        Stmt::Dx(size, e) => Stmt::Dx(size, swap(e)),
        Stmt::Relative(size, items) => Stmt::Relative(size, items.into_iter().map(swap).collect()),
        Stmt::LineTrap(line, e) => Stmt::LineTrap(line, swap(e)),
        Stmt::BaseReg(reg, Some(e)) => Stmt::BaseReg(reg, Some(swap(e))),
        Stmt::Dcb(size, count, fill) => Stmt::Dcb(size, swap(count), swap(fill)),
        Stmt::Align(e) => Stmt::Align(swap(e)),
        Stmt::Org(e) => Stmt::Org(swap(e)),
        Stmt::Block(e) => Stmt::Block(swap(e)),
        Stmt::OffsetSection(Some(e)) => Stmt::OffsetSection(Some(swap(e))),
        Stmt::Cnop(a, b) => Stmt::Cnop(swap(a), swap(b)),
        Stmt::FillTo(to, fill) => Stmt::FillTo(swap(to), fill.map(swap)),
        Stmt::Arguments(start, names) => Stmt::Arguments(swap(start), names),
        Stmt::Assert(e, message) => Stmt::Assert(swap(e), message),
        other => other,
    }
}

fn parse_op(
    label: &Option<String>,
    rest: &str,
    line: usize,
    mut warn: impl FnMut(&str),
) -> Result<Stmt, AsmError> {
    if let Some(name @ (NARG | REPTN)) = label.as_deref() {
        return Err(AsmError::new(
            line,
            format!("`{name}` is a symbol vasm defines"),
        ));
    }
    if rest.is_empty() {
        return Ok(Stmt::Empty);
    }
    let (word, args) = split_first_word(rest);
    let lower = word.to_ascii_lowercase();

    // Dispatch through the declared surface. The size suffix is left to the
    // arm bodies: matching recognises the stem so `dc.x` still reports a bad
    // data size instead of falling through as an unknown mnemonic.
    if let Some(directive) = lookup(DIRECTIVES, &lower) {
        let suffix = lower
            .split_once('.')
            .map_or("", |(_, tail)| &lower[lower.len() - tail.len()..]);
        if let crate::directives::Category::RefusedByReference(rule) = directive.category {
            return Err(AsmError::new(
                line,
                crate::directives::refused_by_reference("vasm", &lower, rule),
            ));
        }
        // Accepted and discarded: it changes no bytes and cannot fail.
        if directive.category == crate::directives::Category::Ignored {
            return Ok(Stmt::Empty);
        }
        if directive.category == crate::directives::Category::KnownUnsupported {
            return Err(AsmError::unsupported(
                line,
                format!(
                    "`{lower}` is a real directive here and asm198x does not implement \
                     it yet — the source is valid and the gap is ours"
                ),
            ));
        }
        return match directive.id {
            "end" => Ok(Stmt::End),
            "equ" => {
                let name = label
                    .clone()
                    .ok_or_else(|| AsmError::new(line, "`equ` needs a label"))?;
                Ok(match parse_value(args, line) {
                    Ok(value) => Stmt::Equ(name, value),
                    // `equ` of a decimal number is `fequ`.
                    Err(_) if FloatExpr::is_written_in(args) => {
                        Stmt::FloatName(name, FloatExpr::parse(args, line)?.0)
                    }
                    Err(error) => return Err(error),
                })
            }
            "set" => {
                let name = label
                    .clone()
                    .ok_or_else(|| AsmError::new(line, "`set` needs a label"))?;
                Ok(Stmt::Set(name, parse_value(args, line)?))
            }
            "even" => Ok(Stmt::Even),
            "odd" => Ok(Stmt::Odd),
            "float-data" | "float-storage" => {
                let size = FloatSize::named(suffix)
                    .ok_or_else(|| AsmError::new(line, format!("bad data size `.{suffix}`")))?;
                if directive.id == "float-storage" {
                    let (size, count) = parse_space(suffix, args, line)?;
                    return Ok(Stmt::Ds(size, count));
                }
                split_operands(args)
                    .into_iter()
                    .map(|item| match size {
                        FloatSize::Quad => FloatExpr::parse_quad(item, line),
                        _ => FloatExpr::parse(item, line),
                    })
                    .collect::<Result<_, _>>()
                    .map(|items| Stmt::Floats(size, items))
            }
            // The suffix changes nothing: the name keeps all the number has.
            "float-name" => {
                let name = label
                    .clone()
                    .ok_or_else(|| AsmError::new(line, "`fequ` needs a label"))?;
                if split_operands(args).len() > 1 {
                    return Err(AsmError::new(line, "`fequ` takes one number"));
                }
                Ok(Stmt::FloatName(name, FloatExpr::parse(args, line)?.0))
            }
            "module" | "inline-block" => Ok(Stmt::Nothing),
            "section-stack" => Ok(if lower == "pushsection" {
                Stmt::PushSection
            } else {
                Stmt::PopSection
            }),
            "fill-to" => {
                let parts = split_operands(args);
                Ok(Stmt::FillTo(
                    parse_value(parts.first().copied().unwrap_or(""), line)?,
                    parts.get(1).map(|e| parse_value(e, line)).transpose()?,
                ))
            }
            "stack-arguments" => parse_cargs(args, line),
            "small-data" => {
                let register = parse_reg(split_operands(args).first().copied().unwrap_or(""));
                // vasm takes any size to mean the mode it does not have.
                if !suffix.is_empty() {
                    if lower.starts_with("far") {
                        warn("garbage at end of line");
                    }
                    return Ok(Stmt::Near(Near::Off));
                }
                Ok(match (lower.as_str(), register) {
                    ("initnear", _) => Stmt::Near(Near::Init),
                    ("far", _) => Stmt::Near(Near::Off),
                    (_, Some(Opnd::DReg(_) | Opnd::AReg(7))) => {
                        return Err(AsmError::new(line, "not a valid small data register"));
                    }
                    (_, Some(Opnd::AReg(reg))) => Stmt::Near(Near::On(reg)),
                    _ if args.trim().is_empty() => Stmt::Near(Near::Again),
                    _ => Stmt::Nothing,
                })
            }
            "base-register" => {
                let operands = split_operands(args);
                let ends = lower == "endb";
                let expected = if ends { 1 } else { 2 };
                let label = (!ends)
                    .then(|| parse_value(operands.first().copied().unwrap_or(""), line))
                    .transpose()?;
                let register = operands.get(expected - 1).copied().unwrap_or("");
                let Some(Opnd::AReg(reg @ 0..=6)) = parse_reg(register) else {
                    return Err(AsmError::new(line, "address register required: a0 to a6"));
                };
                if operands.len() > expected {
                    warn("garbage at end of line");
                }
                Ok(Stmt::BaseReg(reg, label))
            }
            "linker-option" => {
                if lower != "auto" {
                    parse_value(split_operands(args).first().copied().unwrap_or(""), line)?;
                }
                warn("directive has no effect");
                Ok(Stmt::Nothing)
            }
            "debug-output" => {
                let operands = split_operands(args);
                if lower == "debug" {
                    parse_value(operands.first().copied().unwrap_or(""), line)?;
                }
                if operands.len() > 1 || (lower == "mask2" && !args.trim().is_empty()) {
                    warn("garbage at end of line");
                }
                Ok(Stmt::Nothing)
            }
            "line-trap" => {
                let [operand] = split_operands(args)[..] else {
                    return Err(AsmError::new(line, format!("`{lower}` takes one number")));
                };
                let top = if lower.ends_with('a') { 0xa000 } else { 0xf000 };
                Ok(Stmt::LineTrap(top, parse_value(operand, line)?))
            }
            "relative-data" => {
                let item = |item| {
                    parse_value(item, line)
                        .map(|e| Expr::Bin(BinOp::Sub, Box::new(e), Box::new(Expr::Pc)))
                };
                Ok(Stmt::Relative(
                    data_size(suffix, line)?,
                    split_operands(args)
                        .into_iter()
                        .map(item)
                        .collect::<Result<_, _>>()?,
                ))
            }
            "trailing-space" => {
                let (size, count) = parse_space(suffix, args, line)?;
                Ok(Stmt::Dx(size, count))
            }
            "macro-end" => Err(AsmError::new(line, "`endm` has no `macro` to close here")),
            "register" => Ok(Stmt::Register),
            "register-list" => {
                let name = label
                    .clone()
                    .ok_or_else(|| AsmError::new(line, format!("`{lower}` needs a label")))?;
                parse_reglist(args)
                    .map(|mask| Stmt::RegisterList(name, mask))
                    .ok_or_else(|| {
                        AsmError::new(line, format!("`{args}` is not a list of registers"))
                    })
            }
            "include-directory" | "remark" => Ok(Stmt::Nothing),
            "option" => parse_opt(args, line, warn),
            "comment-block" => Err(AsmError::new(
                line,
                format!("`{lower}` has no comment to open or close here"),
            )),
            "macro-exit" => Err(AsmError::new(line, "there is no macro to leave here")),
            "processor" => match split_first_word(args).0.to_ascii_lowercase().as_str() {
                "68000" | "mc68000" => Ok(Stmt::Nothing),
                other => Err(AsmError::unsupported(
                    line,
                    format!("asm198x assembles vasm source for the 68000, not `{other}`"),
                )),
            },
            // The offset counters. Each allocates a *name*, not a byte: the
            // label takes the counter's value and the counter moves on by the
            // size times the count. Probed against 2.0b, including the default
            // size (a word, not a byte) and `fo`'s direction.
            "offset-counter" => {
                let step = match suffix {
                    "b" => 1,
                    "l" | "s" => 4,
                    "q" | "d" => 8,
                    "x" => 12,
                    // No suffix is a *word*: `a rs 1` then `b rs 1` leaves `b`
                    // at 2.
                    _ => 2,
                };
                let count = if args.trim().is_empty() {
                    Expr::Num(1)
                } else {
                    parse_value(args, line)?
                };
                let stride = if lower.starts_with("fo") { -step } else { step };
                Ok(Stmt::Offset(OffsetOp::Reserve(stride), lower, count))
            }
            "offset-control" => {
                let op = match lower.as_str() {
                    "rsset" | "setso" => OffsetOp::SetRs,
                    "rsreset" | "clrso" => OffsetOp::ClearRs,
                    "rseven" => OffsetOp::EvenRs,
                    "setfo" => OffsetOp::SetFo,
                    _ => OffsetOp::ClearFo,
                };
                let value = if args.trim().is_empty() {
                    Expr::Num(0)
                } else {
                    parse_value(args, line)?
                };
                Ok(Stmt::Offset(op, lower, value))
            }
            "section" => parse_section(args, line),
            "section_shorthand" => {
                // `text` and the Devpac `cseg`/`dseg` are the plain `code` and
                // `data` under other names, down to the section they open.
                let word = match lower.as_str() {
                    "text" | "cseg" => "code",
                    "dseg" => "data",
                    word => word,
                };
                section_from_attr(word, Some(word), line)
            }
            "align" => parse_align(args, line),
            // `org *+n` moves on n bytes; no other address can read `*`.
            "org" => match args.trim_start().strip_prefix('*') {
                Some(rest) => match rest.trim_start().strip_prefix('+') {
                    Some(count) => Ok(Stmt::Ds(DataSize::B, parse_value(count, line)?)),
                    None => Err(AsmError::new(line, "`org *` can only be followed by `+`")),
                },
                None => Ok(Stmt::Org(parse_value(args, line)?)),
            },
            "offset-section" => {
                if label.is_some() {
                    return Err(AsmError::new(line, "`offset` cannot have a label"));
                }
                Ok(Stmt::OffsetSection(if args.trim().is_empty() {
                    None
                } else {
                    Some(parse_value(args, line)?)
                }))
            }
            "cnop" => parse_cnop(args, line),
            "fail" => Ok(Stmt::Fail(args.trim().trim_matches('"').to_string())),
            // Quoted or bare, both measured. A bare `output` names nothing and
            // vasm ignores it rather than refusing, so it lowers to nothing.
            "output-file" => {
                let name = args.trim().trim_matches('"').trim();
                Ok(if name.is_empty() {
                    Stmt::Empty
                } else {
                    Stmt::Output(name.to_string())
                })
            }
            "echo" | "print_text" => Ok(Stmt::Echo(render_message(args, line, 10)?)),
            // `printv 42` prints `$2A 42 "...*" %0000...101010` — the value as
            // hex, as decimal, as its four bytes rendered printable, and as 32
            // bits. Read off vasm 2.0b rather than guessed at.
            "print_value" => {
                // Read on pass one, like `echo`'s own numeric parts: a value
                // that needs the symbol table has nothing to print yet.
                let Ok(Expr::Num(value)) = parse_value(args.trim(), line) else {
                    return Err(AsmError::new(
                        line,
                        "`printv` needs a value it can work out where it stands",
                    ));
                };
                Ok(Stmt::Echo(print_value(value)))
            }
            "visibility" => Ok(Stmt::Visible(
                split_operands(args)
                    .iter()
                    .map(|n| n.trim().to_string())
                    .filter(|n| !n.is_empty())
                    .collect(),
            )),
            // Only the first operand is a name; `comm buf,4` sizes the storage.
            "common" => Ok(Stmt::Visible(
                split_operands(args)
                    .first()
                    .map(|n| n.trim().to_string())
                    .filter(|n| !n.is_empty())
                    .into_iter()
                    .collect(),
            )),
            "assert" => {
                let parts = split_operands(args);
                let cond = parse_value(parts.first().copied().unwrap_or("").trim(), line)?;
                let message = parts
                    .get(1)
                    .map(|m| m.trim().trim_matches('"').to_string())
                    .unwrap_or_default();
                Ok(Stmt::Assert(cond, message))
            }
            // dcb.x count,value — reserve `count` items of `value`. Stage 1:
            // treat as a constant-sized run (value defaults to 0 if omitted).
            "dcb" | "blk" => parse_dcb(suffix, args, line),
            "dc" | "short-data" => {
                let size = match lower.as_str() {
                    "db" => DataSize::B,
                    "dw" => DataSize::W,
                    "dl" => DataSize::L,
                    _ => data_size(suffix, line)?,
                };
                let (_, args) = split_word_keep_end(rest);
                Ok(Stmt::Dc(size, parse_data_list(size, args, line, warn)?))
            }
            "ds" => Ok(Stmt::Ds(data_size(suffix, line)?, parse_value(args, line)?)),
            other => Err(AsmError::new(
                line,
                format!("`{other}` is declared but not dispatched"),
            )),
        };
    }

    let (mnemonic, size) = split_size(word, line)?;
    let alias_size_ok = match mnemonic.as_str() {
        "BHS" | "BLO" => !matches!(size, Some(Size::L)),
        "DBHS" | "DBLO" => matches!(size, None | Some(Size::W)),
        "SHS" | "SLO" => matches!(size, None | Some(Size::B)),
        _ => true,
    };
    if !alias_size_ok {
        return Err(AsmError::new(
            line,
            format!("`{mnemonic}` does not support that size"),
        ));
    }
    // `.s` is a branch's short distance, not another name for a byte.
    if word.to_ascii_lowercase().ends_with(".s") && !ignores_size(&mnemonic) {
        return Err(AsmError::new(
            line,
            format!("`{mnemonic}` has no `.s` form: only a branch can be short"),
        ));
    }
    let mut trailing_immediate_suffix = false;
    // vasm reads nothing after an instruction that takes no operands, so what
    // follows is a comment: `rts back to the caller`.
    let takes_none = m68k::SET
        .instruction(&mnemonic)
        .is_some_and(|insn| insn.forms.iter().all(|form| form.operands.is_empty()));
    let operands = if args.trim().is_empty() || takes_none {
        Vec::new()
    } else {
        split_operands(args)
            .into_iter()
            .map(|operand| parse_operand(operand, line, &mut trailing_immediate_suffix))
            .collect::<Result<Vec<_>, _>>()?
    };
    Ok(Stmt::Insn {
        mnemonic,
        size,
        operands,
        trailing_immediate_suffix,
    })
}

/// `cargs [#start,]name[.size],…`. The first name is 4 past the stack pointer,
/// where a `bsr` leaves the first argument, unless `#start` says otherwise. A
/// byte takes a word of stack, as it does when the 68000 pushes one.
fn parse_cargs(args: &str, line: usize) -> Result<Stmt, AsmError> {
    let mut operands = split_operands(args).into_iter().peekable();
    let start = match operands.peek().and_then(|first| first.strip_prefix('#')) {
        Some(start) => {
            let start = parse_value(start, line)?;
            operands.next();
            start
        }
        None => Expr::Num(4),
    };
    let mut names = Vec::new();
    let mut offset = 0;
    for operand in operands {
        let name =
            leading_name(operand).ok_or_else(|| AsmError::new(line, "identifier expected"))?;
        names.push((name.to_string(), offset));
        let after = &operand[name.len()..];
        let size = after.strip_prefix('.').map(|size| size.as_bytes().first());
        let (bytes, used) = match size {
            None => (2, 0),
            Some(Some(b'b' | b'B' | b'w' | b'W')) => (2, 2),
            Some(Some(b'l' | b'L')) => (4, 2),
            Some(_) => return Err(AsmError::new(line, "invalid extension")),
        };
        offset += bytes;
        // vasm stops reading at anything else, and says nothing.
        if after.len() > used {
            return Ok(Stmt::Arguments(start, names));
        }
    }
    if names.is_empty() {
        return Err(AsmError::new(line, "identifier expected"));
    }
    Ok(Stmt::Arguments(start, names))
}

/// The name `text` starts with, which may be a local label's.
fn leading_name(text: &str) -> Option<&str> {
    let end = text
        .char_indices()
        .find(|&(i, c)| !(c.is_ascii_alphanumeric() || c == '_' || (i == 0 && c == '.')))
        .map_or(text.len(), |(i, _)| i);
    Some(&text[..end]).filter(|name| is_ident(name) && *name != ".")
}

/// Parse `section name,attr`. Omitting the type leaves an existing section's
/// attributes in place when it is reopened.
fn parse_section(args: &str, line: usize) -> Result<Stmt, AsmError> {
    let operands = split_operands(args);
    let name = operands.first().copied().unwrap_or("");
    section_from_attr(name, operands.get(1).copied(), line)
}

/// `align n` — pad to a `2^n` boundary. The operand is an exponent, so
/// `align 2` means four bytes; folding it here keeps the statement's size a
/// function of the program counter alone.
fn parse_align(args: &str, line: usize) -> Result<Stmt, AsmError> {
    Ok(Stmt::Align(parse_value(args.trim(), line)?))
}

/// Render a `"text", value, ...` list into one message, values in base
/// `radix`. Each reference prints numbers its own way — vasm decimal, rgbasm
/// `$5`, sjasmplus `0x0005` — and nothing compares console output, so the
/// radix is the dialect's and the rest is its own business.
/// vasm's `printv` rendering: hex, decimal, the value's four bytes as
/// characters, and its 32 bits. A byte outside the printable range shows as
/// `.`, which is how the reference writes an unprintable one.
fn print_value(value: i64) -> String {
    let text: String = (value as u32)
        .to_be_bytes()
        .iter()
        .map(|&b| {
            if (0x20..0x7F).contains(&b) {
                b as char
            } else {
                '.'
            }
        })
        .collect();
    format!(
        "${:X} {} \"{}\" %{:032b}",
        value as u32, value, text, value as u32
    )
}

fn render_message(args: &str, line: usize, radix: u32) -> Result<String, AsmError> {
    let mut out = String::new();
    for part in split_operands(args) {
        let part = part.trim();
        if let Some(text) = part.strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
            out.push_str(text);
        } else if let Ok(Expr::Num(v)) = parse_value(part, line) {
            match radix {
                16 => out.push_str(&format!("${v:X}")),
                _ => out.push_str(&v.to_string()),
            }
        } else {
            out.push_str(part);
        }
    }
    Ok(out)
}

/// `cnop offset,alignment` — both operands are required, and both may name an
/// `equ` constant, so they fold where the constants are known.
fn parse_cnop(args: &str, line: usize) -> Result<Stmt, AsmError> {
    let parts = split_operands(args);
    if parts.len() != 2 {
        return Err(AsmError::new(line, "`cnop` needs `offset,alignment`"));
    }
    Ok(Stmt::Cnop(
        parse_value(parts[0].trim(), line)?,
        parse_value(parts[1].trim(), line)?,
    ))
}

/// The content kind and memory placement a section attribute names. Shared by
/// `section name,attr` and by the shorthands, where the directive word is the
/// attribute: `bss_c` is `section BSS,bss_c`.
fn section_from_attr(name: &str, attr: Option<&str>, line: usize) -> Result<Stmt, AsmError> {
    let Some(attr) = attr else {
        return Ok(Stmt::Section(
            name.to_string(),
            HunkKind::Code,
            MemFlag::Any,
            false,
        ));
    };
    let end = attr
        .find(|ch: char| !ch.is_ascii_alphanumeric() && !matches!(ch, '_' | '$'))
        .unwrap_or(attr.len());
    let token = &attr[..end];
    if !token.starts_with(|ch: char| ch.is_ascii_alphabetic() || matches!(ch, '_' | '$')) {
        return Err(AsmError::new(line, "identifier expected"));
    }
    let lower = token.to_ascii_lowercase();
    let (kind, flag) = if let Some(kind) = lower.strip_suffix("_c") {
        (kind, MemFlag::Chip)
    } else if let Some(kind) = lower.strip_suffix("_f") {
        (kind, MemFlag::Fast)
    } else {
        (lower.strip_suffix("_p").unwrap_or(&lower), MemFlag::Any)
    };
    let kind = match kind {
        "code" | "text" => HunkKind::Code,
        "data" => HunkKind::Data,
        "bss" => HunkKind::Bss,
        "" if attr.is_empty() => return Err(AsmError::new(line, "identifier expected")),
        _ => {
            return Err(AsmError::new(
                line,
                format!("illegal section type `{attr}`"),
            ));
        }
    };
    Ok(Stmt::Section(name.to_string(), kind, flag, true))
}

/// A reserved space's items and how many there are. An item longer than a
/// longword counts as several.
fn parse_space(suffix: &str, count: &str, line: usize) -> Result<(DataSize, Expr), AsmError> {
    let count = parse_value(count, line)?;
    Ok(match FloatSize::named(suffix) {
        Some(size) => {
            let longs = Box::new(Expr::Num(size.bytes() as i64 / 4));
            (DataSize::L, Expr::Bin(BinOp::Mul, Box::new(count), longs))
        }
        None => (data_size(suffix, line)?, count),
    })
}

fn parse_dcb(sz: &str, args: &str, line: usize) -> Result<Stmt, AsmError> {
    let parts = split_operands(args);
    let sz = if sz == "s" { "l" } else { sz };
    if FloatSize::named(sz).is_some() {
        if parts.len() > 1 {
            return Err(AsmError::new(
                line,
                format!("vasm fills a `.{sz}` only with zeros: leave the value out"),
            ));
        }
        let (size, count) = parse_space(sz, parts.first().copied().unwrap_or(""), line)?;
        return Ok(Stmt::Ds(size, count));
    }
    let count = parse_value(parts.first().copied().unwrap_or(""), line)?;
    let value = match parts.get(1) {
        Some(v) => parse_value(v, line)?,
        None => Expr::Num(0),
    };
    Ok(Stmt::Dcb(data_size(sz, line)?, count, value))
}

/// Evaluate a `ds`/`dcb` repeat count against the pass-1 symbol table.
fn count_of(e: &Expr, consts: &impl Lookup, line: usize) -> Result<usize, AsmError> {
    match eval(e, consts, 0, line)? {
        v if v >= 0 => Ok(v as usize),
        v => Err(AsmError::new(line, format!("negative repeat count {v}"))),
    }
}

/// The item width a `dc`/`dcb`/`ds` suffix names.
///
/// **A bare directive is a word**, not a byte: `dc 1,2` assembles to
/// `0001 0002`, `dcb 3,$aa` to three `$00aa` words, and `ds 2` to four zero
/// bytes. Motorola syntax defaults to `.w` and vasm follows it; reading the
/// empty suffix as a byte silently emitted a third of the data.
fn data_size(suffix: &str, line: usize) -> Result<DataSize, AsmError> {
    match suffix.trim_start_matches('.') {
        "" => Ok(DataSize::W),
        "b" => Ok(DataSize::B),
        "w" => Ok(DataSize::W),
        "l" => Ok(DataSize::L),
        other => Err(AsmError::new(line, format!("bad data size `.{other}`"))),
    }
}

/// Whether vasm lets `mnemonic` carry any size: a branch, whose size is its
/// distance's, and an instruction with nothing to have a size.
fn ignores_size(mnemonic: &str) -> bool {
    matches!(
        mnemonic,
        "BHS" | "BLO" | "JMP" | "JSR" | "STOP" | "TRAP" | "UNLK"
    ) || m68k::SET.instruction(mnemonic).is_some_and(|insn| {
        insn.forms
            .iter()
            .all(|form| matches!(form.operands, [] | [Slot::BranchW]))
    })
}

/// The label in front of `word`, or `""`, if `word` is a line's operation.
fn label_before<'a>(line: &'a str, word: &str) -> Option<&'a str> {
    let code = split_comment(line).0;
    let (label, rest) = label_field(code);
    split_first_word(rest)
        .0
        .eq_ignore_ascii_case(word)
        .then_some(label)
}

/// Whether a line of a `rem` comment is its last. Unlike other operations,
/// `erem` may start in the first column.
fn closes_comment(line: &str) -> bool {
    line.split_whitespace()
        .next()
        .is_some_and(|word| word.eq_ignore_ascii_case("erem"))
        || label_before(line, "erem").is_some()
}

/// What an `opt` line says about the optimiser.
#[derive(Clone, Default)]
struct Opt {
    /// An option that turns on one of vasm's optimisations. It says nothing
    /// new while they are all on, and after `opt o-` it would be the only one.
    needs_on: Option<String>,
    set: Option<bool>,
}

/// `opt o-,w+`. Only turning the whole optimiser on and off changes what we
/// write. An option vasm has and we would get wrong is refused; one vasm does
/// not know is ignored with its warning.
fn parse_opt(args: &str, line: usize, mut warn: impl FnMut(&str)) -> Result<Stmt, AsmError> {
    let mut opt = Opt::default();
    for written in args.split_whitespace().next().unwrap_or("").split(',') {
        let option = written.to_ascii_lowercase();
        match option.as_str() {
            "" => return Err(AsmError::new(line, "`opt` needs an option here")),
            "o+" => opt.set = Some(true),
            "o-" => opt.set = Some(false),
            // Listings, symbols, warnings and vasm's defaults: no bytes change.
            "a-" | "c+" | "d+" | "d-" | "e+" | "e-" | "l+" | "l-" | "m+" | "m-" | "s+" | "s-"
            | "t+" | "t-" | "w+" | "w-" | "x+" | "x-" | "y+" | "y-" | "z+" | "z-" | "ow+"
            | "ow-" | "os+" | "os-" | "noautopc" | "warn" | "nowarn" | "case" | "debug"
            | "symtab" | "type" | "p=68000" => {}
            _ => match (one_optimisation(&option), opt.set) {
                (Some(true), Some(true)) => {}
                (Some(true), None) => {
                    opt.needs_on.get_or_insert(option);
                }
                (Some(_), _) => return Err(unsupported_opt(&option, line)),
                (None, _) if is_unimplemented_opt(&option) => {
                    return Err(unsupported_opt(&option, line));
                }
                (None, _) => warn(&format!("unknown option {written} ignored")),
            },
        }
    }
    Ok(if opt.set.is_none() && opt.needs_on.is_none() {
        Stmt::Nothing
    } else {
        Stmt::Opt(opt)
    })
}

/// Whether `option` turns one of vasm's optimisations on or off, if it names
/// one that is on by default.
fn one_optimisation(option: &str) -> Option<bool> {
    if matches!(option, "a+" | "autopc") {
        return Some(true);
    }
    let (name, on) = match option.strip_suffix('+') {
        Some(name) => (name, true),
        None => (option.strip_suffix('-')?, false),
    };
    let name = name.strip_prefix('o')?;
    let numbered = name.parse::<u8>().is_ok_and(|n| (1..=12).contains(&n));
    let lettered = matches!(
        name,
        "a" | "b" | "d" | "f" | "g" | "j" | "m" | "n" | "p" | "q" | "t" | "x" | "z"
    );
    (numbered || lettered).then_some(on)
}

/// The rest of the options vasm has and we do not.
fn is_unimplemented_opt(option: &str) -> bool {
    matches!(
        option,
        "c-" | "nocase" | "p+" | "p-" | "chkpc" | "oc+" | "oc-" | "ol+" | "ol-"
    ) || option.starts_with("p=")
}

fn unsupported_opt(option: &str, line: usize) -> AsmError {
    AsmError::unsupported(line, format!("asm198x does not implement `opt {option}`"))
}

fn split_size(word: &str, line: usize) -> Result<(String, Option<Size>), AsmError> {
    if let Some((mnem, sz)) = word.split_once('.') {
        let size = match sz.to_ascii_lowercase().as_str() {
            // `.s` (short branch) reuses `B`; the branch encoder reads `Some(B)`
            // as the 8-bit form.
            "b" | "s" => Size::B,
            "w" => Size::W,
            "l" => Size::L,
            other => return Err(AsmError::new(line, format!("bad size suffix `.{other}`"))),
        };
        Ok((mnem.to_ascii_uppercase(), Some(size)))
    } else {
        Ok((word.to_ascii_uppercase(), None))
    }
}

fn parse_operand(
    text: &str,
    line: usize,
    trailing_immediate_suffix: &mut bool,
) -> Result<Opnd, AsmError> {
    let t = text.trim();
    if let Some(rest) = t.strip_prefix('#') {
        let value = parse_value(rest, line).or_else(|error| {
            // vasm warns at a parenthesis that follows a complete immediate
            // expression. Parentheses within the expression still belong to it.
            if rest.ends_with(')') {
                for (suffix, _) in rest.match_indices('(') {
                    if let Ok(value) = parse_value(&rest[..suffix], line) {
                        *trailing_immediate_suffix = true;
                        return Ok(value);
                    }
                }
            }
            Err(error)
        });
        return match value {
            Ok(value) => Ok(Opnd::Imm(value)),
            Err(_) if FloatExpr::is_written_in(rest) => {
                let (number, garbage) = FloatExpr::parse(rest, line)?;
                *trailing_immediate_suffix |= garbage;
                Ok(Opnd::Single(number))
            }
            Err(error) => Err(error),
        };
    }
    if let Some(reg) = parse_reg(t) {
        return Ok(reg);
    }
    // A MOVEM register list: `d0-d7/a0-a6` (multi-register; single registers are
    // already handled above). Detected by `/` or a register-to-register range.
    if (t.contains('/') || t.contains('-'))
        && !t.starts_with('-')
        && let Some(mask) = parse_reglist(t)
    {
        return Ok(Opnd::RegList(mask));
    }
    parse_ea(t, line)
}

/// The 16-bit mask an operand contributes to a `MOVEM` register list
/// (d0=bit0 … d7=bit7, a0=bit8 … a7=bit15).
fn reglist_mask(op: &Opnd) -> u16 {
    match op {
        Opnd::DReg(n) => 1 << n,
        Opnd::AReg(n) => 1 << (8 + n),
        Opnd::RegList(m) => *m,
        _ => 0,
    }
}

/// Parse a register list (`d0-d3/a0-a1`) into a normal-order mask, or `None` if
/// any part is not a register or register range.
/// The directories an `incdir` names, quoted or not.
fn directories(args: &str, line: usize) -> Result<Vec<String>, AsmError> {
    let dirs: Vec<String> = split_operands(args)
        .into_iter()
        .map(|dir| dir.trim().trim_matches(['"', '\'']).to_string())
        .collect();
    if args.trim().is_empty() || dirs.is_empty() {
        return Err(AsmError::new(line, "`incdir` needs a directory"));
    }
    Ok(dirs)
}

fn parse_reglist(t: &str) -> Option<u16> {
    let mut mask = 0u16;
    for part in t.split('/') {
        let part = part.trim();
        if let Some((a, b)) = part.split_once('-') {
            let (lo, hi) = (reg_index(a)?, reg_index(b)?);
            for i in lo.min(hi)..=lo.max(hi) {
                mask |= 1 << i;
            }
        } else {
            mask |= 1 << reg_index(part)?;
        }
    }
    Some(mask)
}

/// A register's mask-bit index: d0–d7 → 0–7, a0–a7 → 8–15.
fn reg_index(t: &str) -> Option<u16> {
    match parse_reg(t.trim()) {
        Some(Opnd::DReg(n)) => Some(u16::from(n)),
        Some(Opnd::AReg(n)) => Some(8 + u16::from(n)),
        _ => None,
    }
}

fn parse_reg(t: &str) -> Option<Opnd> {
    let t = t.to_ascii_lowercase();
    if t == "sp" {
        return Some(Opnd::AReg(7));
    }
    match t.as_str() {
        "ccr" => return Some(Opnd::Ccr),
        "sr" => return Some(Opnd::Sr),
        "usp" => return Some(Opnd::Usp),
        _ => {}
    }
    if t.len() == 2 {
        let n = t.as_bytes()[1].checked_sub(b'0')?;
        if n <= 7 {
            return match t.as_bytes()[0] {
                b'd' => Some(Opnd::DReg(n)),
                b'a' => Some(Opnd::AReg(n)),
                _ => None,
            };
        }
    }
    None
}

fn parse_ea(t: &str, line: usize) -> Result<Opnd, AsmError> {
    if let Some(rest) = t.strip_suffix('+')
        && let Some(("", inner)) = trailing_paren_group(rest)
    {
        return Ok(Opnd::Mem {
            mode: 3,
            reg: areg(inner, line)?,
            bit: ea::PI,
            disp: None,
        });
    }
    if let Some((before, inner)) = trailing_paren_group(t) {
        let before_trimmed = before.trim_end();
        if before_trimmed == "-" {
            let trimmed = inner.trim();
            if matches!(parse_reg(trimmed), Some(Opnd::AReg(_))) {
                return Ok(Opnd::Mem {
                    mode: 4,
                    reg: areg(trimmed, line)?,
                    bit: ea::PD,
                    disp: None,
                });
            }
            if parse_reg(trimmed).is_some() {
                return Err(AsmError::new(
                    line,
                    format!("expected an address register, got `{trimmed}`"),
                ));
            }
            // Otherwise `-(expr)` is a negated absolute address expression.
        } else if before_trimmed.is_empty() {
            // New-style parenthesised EA — `(d,An)`, `(d,An,Xn.size)`,
            // `(An,Xn.size)` — where the whole effective address sits inside
            // the parentheses.
            if let Some((first, rest)) = split_top_level_comma(inner) {
                let (first, rest) = (first.trim(), rest.trim());
                return if matches!(parse_reg(first), Some(Opnd::AReg(_))) {
                    parse_disp_ea(Expr::Num(0), inner.trim(), line)
                } else {
                    parse_disp_ea(parse_value(first, line)?, rest, line)
                };
            }
            let trimmed = inner.trim();
            if matches!(parse_reg(trimmed), Some(Opnd::AReg(_))) {
                return Ok(Opnd::Mem {
                    mode: 2,
                    reg: areg(trimmed, line)?,
                    bit: ea::AI,
                    disp: None,
                });
            }
            if parse_reg(trimmed).is_some() {
                return Err(AsmError::new(
                    line,
                    format!("expected an address register, got `{trimmed}`"),
                ));
            }
            // Otherwise `(expr)` is a parenthesised absolute address expression.
        } else if before_trimmed == "*" {
            // `*` before `(An)`/`(PC)` is the location counter as a
            // displacement; before any other group it is multiplication.
            if is_ea_base(inner) {
                return parse_disp_ea(Expr::Pc, inner.trim(), line);
            }
        } else if let Ok(disp) = parse_value(before_trimmed, line) {
            // disp(An) / disp(PC) / disp(An,Xn.size) / disp(PC,Xn.size)
            return parse_disp_ea(disp, inner.trim(), line);
        }
    }
    // An absolute address with an explicit size force: `expr.w` / `expr.l`.
    // Without a preceding expression, `.w` and `.l` are local labels.
    if let Some(base) = t.strip_suffix(".w").or_else(|| t.strip_suffix(".W"))
        && !base.is_empty()
    {
        return Ok(Opnd::AbsW(parse_value(base, line)?));
    }
    if let Some(base) = t.strip_suffix(".l").or_else(|| t.strip_suffix(".L"))
        && !base.is_empty()
    {
        return Ok(Opnd::AbsL(parse_value(base, line)?));
    }
    Ok(Opnd::Abs(parse_value(t, line)?))
}

/// If `t` ends with `)` whose matching `(` balances the text inside, return
/// `(before, inner)` — the slice preceding that `(` and the slice inside it.
fn trailing_paren_group(t: &str) -> Option<(&str, &str)> {
    let body = t.strip_suffix(')')?;
    let mut depth = 1usize;
    for (idx, ch) in body.char_indices().rev() {
        match ch {
            ')' => depth += 1,
            '(' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&body[..idx], &body[idx + 1..]));
                }
            }
            _ => {}
        }
    }
    None
}

/// Split `s` at the first comma outside nested parentheses.
fn split_top_level_comma(s: &str) -> Option<(&str, &str)> {
    let mut depth = 0usize;
    for (idx, ch) in s.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => return Some((&s[..idx], &s[idx + 1..])),
            _ => {}
        }
    }
    None
}

/// Whether `base` names a valid displacement base (`An`, `PC`, `An,Xn[.w|.l]`,
/// or `PC,Xn[.w|.l]`).
fn is_ea_base(base: &str) -> bool {
    let base = base.trim();
    if let Some((reg_part, index_part)) = base.split_once(',') {
        let reg_part = reg_part.trim();
        let reg_ok = reg_part.eq_ignore_ascii_case("pc")
            || matches!(parse_reg(reg_part), Some(Opnd::AReg(_)));
        let idx = index_part.trim();
        let idx_name = idx.rsplit_once('.').map_or(idx, |(r, _)| r);
        reg_ok && reg_index(idx_name).is_some()
    } else {
        base.eq_ignore_ascii_case("pc") || matches!(parse_reg(base), Some(Opnd::AReg(_)))
    }
}

/// Parse the base/index half of `disp(An)`, `disp(PC)`, `disp(An,Xn.size)` or
/// `disp(PC,Xn.size)`.
fn parse_disp_ea(disp: Expr, base: &str, line: usize) -> Result<Opnd, AsmError> {
    if let Some((reg_part, index_part)) = base.split_once(',') {
        // Indexed addressing: an index register, optionally `.w`/`.l`.
        let (idx_name, long) = match index_part.trim().rsplit_once('.') {
            Some((r, "l" | "L")) => (r, true),
            Some((r, "w" | "W")) => (r, false),
            Some((_, other)) => {
                return Err(AsmError::new(line, format!("bad index size `.{other}`")));
            }
            None => (index_part.trim(), false),
        };
        let index = reg_index(idx_name)
            .ok_or_else(|| AsmError::new(line, format!("bad index register `{idx_name}`")))?
            as u8;
        let reg_part = reg_part.trim();
        if reg_part.eq_ignore_ascii_case("pc") {
            return Ok(Opnd::Idx {
                reg: 3,
                disp,
                index,
                long,
                bit: ea::PCX,
            });
        }
        return Ok(Opnd::Idx {
            reg: areg(reg_part, line)?,
            disp,
            index,
            long,
            bit: ea::IX,
        });
    }
    if base.eq_ignore_ascii_case("pc") {
        return Ok(Opnd::Mem {
            mode: 7,
            reg: 2,
            bit: ea::PCD,
            disp: Some(disp),
        });
    }
    Ok(Opnd::Mem {
        mode: 5,
        reg: areg(base, line)?,
        bit: ea::DI,
        disp: Some(disp),
    })
}

fn areg(t: &str, line: usize) -> Result<u8, AsmError> {
    match parse_reg(t.trim()) {
        Some(Opnd::AReg(n)) => Ok(n),
        _ => Err(AsmError::new(
            line,
            format!("expected an address register, got `{t}`"),
        )),
    }
}

// ---------------------------------------------------------------------------
// Expression + list helpers (reused from the shared core)
// ---------------------------------------------------------------------------

fn parse_value(raw: &str, line: usize) -> Result<Expr, AsmError> {
    let raw = &quoted_numbers(raw, line)?;
    // vasm has no `<`/`>` byte prefixes; it does have `& | ^ << >>`.
    mos6502::parse_vasm_expr(
        raw,
        line,
        parse_number,
        mos6502::ExprOpts {
            logical: false,
            logical_not_tight: false,
            scoped_names: false,
            fixed_point: false,
            compare: mos6502::Compare {
                eq: true,
                eq_eq: true,
                ne_angle: false,
                ne_bang: true,
                relational: true,
                ordered_eq: true,
                minus_one: true,
            },
            function: None,
            bang_is_or: true,
            prec: mos6502::BytePrec::Tight,
            byte_prefix: false,
            caret: mos6502::Caret::Xor,
            pc: crate::dialects::mos6502::Pc::Star,
        },
    )
}

fn parse_number(raw: &str, line: usize) -> Result<i64, AsmError> {
    if let Some(octal) = raw.strip_prefix('@') {
        return i64::from_str_radix(octal, 8)
            .map_err(|_| AsmError::new(line, format!("invalid octal literal `{raw}`")));
    }
    mos6502::parse_number(raw, line)
}

/// Read the quoted text `s` starts with: its bytes, and how much of `s` it
/// takes up. Either quote opens it and the same one closes it; two together
/// inside stand for one. A backslash is only a backslash. An unclosed
/// literal returns the collected bytes without an end offset.
fn scan_quoted(s: &str) -> (Vec<u8>, Option<usize>) {
    let bytes = s.as_bytes();
    let quote = bytes[0];
    let mut text = Vec::new();
    let mut i = 1;
    while let Some(&byte) = bytes.get(i) {
        i += 1;
        if byte == quote {
            if bytes.get(i) != Some(&quote) {
                return (text, Some(i));
            }
            i += 1;
        }
        text.push(byte);
    }
    (text, None)
}

/// Write each quoted constant in an expression as the number it stands for:
/// up to four characters, the last in the low byte.
fn quoted_numbers(raw: &str, line: usize) -> Result<Cow<'_, str>, AsmError> {
    let mut out = String::new();
    let mut rest = raw;
    while let Some(at) = rest.find(['\'', '"']) {
        let (text, used) = scan_quoted(&rest[at..]);
        let used = used.ok_or_else(|| {
            let quote = char::from(rest.as_bytes()[at]);
            AsmError::new(
                line,
                format!("missing `{quote}` at the end of `{}`", &rest[at..]),
            )
        })?;
        if text.len() > 4 {
            return Err(AsmError::new(
                line,
                format!(
                    "{} is too long for a number, which holds four characters",
                    &rest[at..at + used]
                ),
            ));
        }
        let value = text.iter().fold(0u32, |v, b| v << 8 | u32::from(*b));
        out.push_str(&rest[..at]);
        // In brackets, so nothing written against the quote joins the number.
        out.push_str(&format!("(${value:x})"));
        rest = &rest[at + used..];
    }
    if out.is_empty() {
        return Ok(Cow::Borrowed(raw));
    }
    out.push_str(rest);
    Ok(Cow::Owned(out))
}

/// The values a `dc` lists. In a `dc.b`, quoted text is a byte for each
/// character; one character alone may begin an expression instead.
fn parse_data_list(
    size: DataSize,
    rest: &str,
    line: usize,
    mut warn: impl FnMut(&str),
) -> Result<Vec<Expr>, AsmError> {
    if rest.is_empty() {
        return Err(AsmError::new(line, "`dc` needs a value"));
    }
    let mut out = Vec::new();
    for piece in operand_slices(rest).map(str::trim_start) {
        let Some(quote) = piece.chars().next().filter(|c| matches!(c, '\'' | '"')) else {
            out.push(match parse_value(piece, line) {
                // A decimal number in a longword is in single precision.
                Err(_) if size.bytes() == 4 && FloatExpr::is_written_in(piece) => {
                    let (number, garbage) = FloatExpr::parse(piece, line)?;
                    if garbage {
                        warn("trailing garbage in operand");
                    }
                    Expr::Num(number.single_bits(line)?.into())
                }
                value => value?,
            });
            continue;
        };
        let (text, used) = scan_quoted(piece);
        if size.bytes() == 1
            && text.len() != 1
            && let Some(used) = used
        {
            out.extend(text.into_iter().map(|byte| Expr::Num(i64::from(byte))));
            if !piece[used..].trim().is_empty() {
                warn("garbage at end of line");
                break;
            }
            continue;
        }

        let suffix = piece[used.unwrap_or(piece.len())..].trim_start();
        // A quoted number holds four bytes regardless of the directive's
        // size. The normal data range check still applies to the result.
        if text.len() > 4 {
            warn("trailing garbage in operand");
        } else if used.is_none() {
            if text.len() < 4 {
                warn(&format!("{quote} expected"));
            }
        } else if suffix.starts_with([
            '+', '-', '*', '/', '%', '=', '<', '>', '&', '|', '^', '!', '~',
        ]) {
            out.push(parse_value(piece, line)?);
            continue;
        } else if !suffix.is_empty() {
            warn("trailing garbage in operand");
        }
        let value = text
            .iter()
            .take(4)
            .fold(0u32, |v, b| v << 8 | u32::from(*b));
        out.push(Expr::Num(i64::from(value)));
    }
    Ok(out)
}

/// Split on commas outside parentheses and quoted literals.
fn split_operands(args: &str) -> Vec<&str> {
    operand_slices(args).map(str::trim).collect()
}

/// Keep the end of each piece for numeric quotes that run to end of line.
fn operand_slices(args: &str) -> impl Iterator<Item = &str> {
    let mut depth: i32 = 0;
    let mut quote = None;
    args.split(move |ch| {
        if let Some(delimiter) = quote {
            if ch == delimiter {
                quote = None;
            }
            return false;
        }
        match ch {
            '\'' | '"' => quote = Some(ch),
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => return true,
            _ => {}
        }
        false
    })
}

// ---------------------------------------------------------------------------
// Macros (#93)
//
// The mechanics live in [`crate::dialects::macros`]; this is vasm's grammar,
// measured against vasm 1.9. It shares lwasm's positional parameters and
// differs on both of the other axes:
//
//   * a definition may be written either way round, `name macro` or
//     ` macro name`, where lwasm rejects the second (`Missing macro name`).
//   * a per-expansion name is spelled `spin\@`, and `\@` is a *substitution*
//     rather than a scoping rule — it may appear mid-name and in as many names
//     as the body likes. lwasm's `?`/`@` suffixes are not vasm's.
//
// Arity is unchecked in both directions, like lwasm and pasmo: extras are
// dropped, a missing argument substitutes empty and the emptied operand
// complains (`number or identifier expected`).
// ---------------------------------------------------------------------------

/// vasm's macro grammar.
struct VasmMacros {
    spaces: bool,
}

impl macros::MacroSyntax for VasmMacros {
    /// `name macro` or ` macro name` — vasm takes both.
    fn header(&self, line: &str) -> Option<(String, Vec<String>)> {
        let text = macros::without_comment(line);
        let trimmed = text.trim();
        let (first, rest) = trimmed.split_once(char::is_whitespace)?;
        if first.eq_ignore_ascii_case("macro") {
            let name = rest.trim();
            return (!name.is_empty()).then(|| (name.to_string(), Vec::new()));
        }
        // Name first: only in label position, or it is a mnemonic.
        if text.starts_with(char::is_whitespace) {
            return None;
        }
        rest.trim()
            .eq_ignore_ascii_case("macro")
            .then(|| (first.trim_end_matches(':').to_string(), Vec::new()))
    }

    fn is_end(&self, line: &str) -> bool {
        macros::without_comment(line)
            .trim()
            .eq_ignore_ascii_case("endm")
    }

    fn end_keyword(&self) -> &'static str {
        "endm"
    }

    /// None. vasm scopes no name by its spelling — a label in a body is
    /// global, and a second expansion gets `label <spin> redefined`. Per
    /// expansion uniqueness comes from [`expansion_token`](Self::expansion_token)
    /// instead, which the author must ask for.
    fn locals(&self, _body: &[String]) -> Vec<String> {
        Vec::new()
    }

    /// `\1`, `\2`, … for as many arguments as the call site passed.
    /// `\1` through `\9`, whether or not that many arguments were given: vasm
    /// substitutes a missing one with **nothing**, so the names have to cover
    /// the range the body might use rather than the range the caller supplied.
    /// Naming only what was passed left `\1` standing in the expansion, which
    /// is what `ifb \1` — the whole point of `ifb` — asks about.
    fn argument_names(&self, _declared: &[String], count: usize) -> Vec<String> {
        (1..=count.max(9)).map(|n| format!("\\{n}")).collect()
    }

    fn numbered_parameters(&self) -> bool {
        true
    }

    /// `\#` is how many arguments the call passed, counting no further than
    /// the nine a body can name: eleven arguments answer 9, as vasmm68k_mot
    /// 2.0f does.
    ///
    /// Any escape vasm gives no meaning loses its backslash, in a string or
    /// out of one: `"\n"` is `"n"` and `\z1` is `z1`. The escapes that do have
    /// a meaning stay as written, implemented or not, so one this dialect
    /// does not take yet is refused rather than quietly read as its letter:
    /// `\@` (taken, by [`expansion_token`](Self::expansion_token)), `\0`,
    /// `\.`, `\+`, `\-`, `\$`, `\?` and `\<`. So does `\"`, which vasm warns
    /// about as a string cut short.
    fn numbered_escape(&self, c: char, given: usize) -> Option<String> {
        match c {
            '#' => Some(given.min(9).to_string()),
            '@' | '0' | '.' | '+' | '-' | '$' | '?' | '<' | '"' => None,
            c if c.is_ascii_graphic() || c == ' ' => Some(c.to_string()),
            _ => None,
        }
    }

    /// vasm's own argument rules, from vasmm68k_mot 2.0f:
    ///
    /// - a comma inside parentheses does not split, so `(a1,d0.w)` is one
    ///   argument;
    /// - an argument that **starts** with `<` runs to the next `>` and passes
    ///   what is inside, commas and spaces included; a `<` anywhere else is an
    ///   operator, so `1<<2` and `2<3` are expressions;
    /// - a space ends the list unless it follows a comma, or sits in a string
    ///   or angle brackets, so `1 ,2` is one argument and the rest a comment;
    /// - a trailing comma adds nothing.
    fn split_arguments(&self, text: &str) -> Vec<String> {
        let text = text.trim_start();
        let mut args = Vec::new();
        let mut current = String::new();
        let mut chars = text.chars().peekable();
        let mut depth = 0usize;
        // Whether the next character starts an argument.
        let mut at_start = true;
        while let Some(c) = chars.next() {
            match c {
                '<' if at_start => {
                    // Everything up to the next `>`, or the end of the line.
                    for inner in chars.by_ref() {
                        if inner == '>' {
                            break;
                        }
                        current.push(inner);
                    }
                    at_start = false;
                    // Only a comma may follow; anything else ends the list.
                    if chars.peek() != Some(&',') {
                        break;
                    }
                }
                '"' | '\'' => {
                    current.push(c);
                    for inner in chars.by_ref() {
                        current.push(inner);
                        if inner == c {
                            break;
                        }
                    }
                    at_start = false;
                }
                ',' if depth == 0 => {
                    args.push(std::mem::take(&mut current));
                    while chars.next_if(|c| c.is_whitespace()).is_some() {}
                    at_start = true;
                }
                c if c.is_whitespace() && !self.spaces => break,
                _ => {
                    match c {
                        '(' => depth += 1,
                        ')' => depth = depth.saturating_sub(1),
                        _ => {}
                    }
                    current.push(c);
                    at_start = false;
                }
            }
        }
        // An argument was begun, even an empty `<>`; a trailing comma begins
        // none.
        if !at_start {
            args.push(current);
        }
        args
    }

    /// A backslash opens a parameter, so it belongs to the token.
    fn is_symbol_char(&self, c: u8) -> bool {
        c.is_ascii_alphanumeric() || c == b'_' || c == b'.' || c == b'\\'
    }

    /// `\@` numbers each expansion, so `spin\@` is a fresh label every time.
    fn expansion_token(&self) -> Option<&'static str> {
        Some("\\@")
    }

    /// vasm checks nothing: extras are dropped, and a missing argument
    /// substitutes empty so the complaint arrives from the operand it emptied.
    fn fit_arguments(
        &self,
        _name: &str,
        _params: &[String],
        args: Vec<String>,
    ) -> Result<Vec<String>, String> {
        Ok(args)
    }
}

#[cfg(test)]
mod macro_parameters {
    //! vasm replaces `\1` to `\9` wherever they appear in a body, not only
    //! where one stands alone. Every expected byte here is vasmm68k_mot's.

    use crate::assemble_vasm as asm;

    fn expands(body: &str, args: &str, bytes: &[u8]) {
        let src = format!("P macro\n{body}\n endm\n P {args}\n");
        let got = asm(&src).unwrap_or_else(|e| panic!("{src}: {e}")).bytes;
        assert_eq!(got, bytes, "{src}");
    }

    /// How a call's text becomes arguments, and the escapes a body takes
    /// beyond `\\1`–`\\9` (#1256). Every case is vasmm68k_mot 2.0f's bytes.
    #[test]
    fn arguments_split_and_escapes_as_vasm_does() {
        for (src, bytes) in [
            // angle brackets
            (
                "P macro\n move.w \\1,d5\n endm\n P <(a1,d0.w)>\n",
                &[0x3A, 0x31, 0x00, 0x00][..],
            ),
            // comma in parens
            (
                "M macro\n move.w \\1,\\2\n endm\n M (a1,d0.w),d5\n",
                &[0x3A, 0x31, 0x00, 0x00][..],
            ),
            // commas in angle brackets
            (
                "Q macro\n dc.b \\#\n dc.b \\1\n dc.b \\2\n endm\n Q <1,2>,3\n",
                &[0x02, 0x01, 0x02, 0x03][..],
            ),
            // shift is not a bracket
            (
                "Q macro\n dc.b \\#\n dc.b \\1\n dc.b \\2\n endm\n Q 1<<2,3\n",
                &[0x02, 0x04, 0x03][..],
            ),
            // bracket closes at first >
            (
                "Q macro\n dc.b \\#\n dc.b \\1\n dc.b \\2\n endm\n Q <1<<2>,3\n",
                &[0x02, 0x04, 0x03][..],
            ),
            // comparison is not a bracket
            (
                "Q macro\n dc.b \\#\n dc.b \\1\n dc.b \\2\n endm\n Q 2<3,4>1\n",
                &[0x02, 0xFF, 0xFF][..],
            ),
            // comma in a string
            (
                "Q macro\n dc.b \\#\n dc.b \\1\n dc.b \\2\n endm\n Q \"a,b\",3\n",
                &[0x02, 0x61, 0x2C, 0x62, 0x03][..],
            ),
            // extra argument
            (
                "Q macro\n dc.b \\#\n dc.b \\1\n dc.b \\2\n endm\n Q 5,6,7\n",
                &[0x03, 0x05, 0x06][..],
            ),
            // trailing comma
            (
                "Q macro\n dc.b \\#\n dc.b \\1\n dc.b \\2\n endm\n Q 4,5,\n",
                &[0x02, 0x04, 0x05][..],
            ),
            // space after comma
            (
                "Q macro\n dc.b \\#\n dc.b \\1\n dc.b \\2\n endm\n Q 1,\t2\n",
                &[0x02, 0x01, 0x02][..],
            ),
            // space ends the list
            ("C macro\n dc.b \\#\n endm\n C 1 ,2\n", &[0x01][..]),
            // no arguments
            ("C macro\n dc.b \\#\n endm\n C\n", &[0x00][..]),
            // empty angle brackets
            ("C macro\n dc.b \\#\n endm\n C <>\n", &[0x01][..]),
            // count stops at 9
            (
                "C macro\n dc.b \\#\n endm\n C 1,2,3,4,5,6,7,8,9,10,11\n",
                &[0x09][..],
            ),
            // unknown escape in body
            ("E macro\n dc.b \"\\n\",0\n endm\n E 1\n", &[0x6E, 0x00][..]),
            // double backslash in body
            (
                "E macro\n dc.b \"\\\\\\\\n\",0\n endm\n E 1\n",
                &[0x5C, 0x5C, 0x6E, 0x00][..],
            ),
            // escape in an argument is kept
            (
                "E macro\n dc.b \\1,0\n endm\n E \"\\n\"\n",
                &[0x5C, 0x6E, 0x00][..],
            ),
            // escape outside a string
            ("z1 equ 5\nE macro\n dc.b \\z1\n endm\n E 1\n", &[0x05][..]),
        ] {
            let got = asm(src).unwrap_or_else(|e| panic!("{src}: {e}")).bytes;
            assert_eq!(got, bytes, "{src}");
        }
    }

    #[test]
    fn inside_an_operand() {
        expands(" move.w (a1,\\1.w),d5", "d0", &[0x3A, 0x31, 0, 0]);
        expands(" move.l d\\1,a\\2", "3,4", &[0x28, 0x43]);
        expands(" dc.w $\\1f", "1", &[0, 0x1F]);
        expands(" dc.w \\1\\2", "1,2", &[0, 12]);
        // There is no tenth: it is the first, then a nought.
        expands(" dc.w \\10", "1", &[0, 10]);
    }

    #[test]
    fn inside_a_mnemonic_or_its_size() {
        expands(" move.\\1 d0,d1", "w", &[0x32, 0]);
        expands(" b\\1.w .x\n.x: nop", "ra", &[0x60, 0, 0, 2, 0x4E, 0x71]);
    }

    #[test]
    fn inside_a_name() {
        expands("n\\1 equ 5\n dc.b n\\1", "q", &[5]);
        expands(
            "l\\1: dc.b \\1\n dc.b l\\1_end-l\\1\nl\\1_end:",
            "1",
            &[1, 2],
        );
    }

    /// This one used to assemble, to the two characters `\1`.
    #[test]
    fn inside_a_string() {
        expands(" dc.b \"\\1\"", "ab", b"ab");
        expands(" dc.b '\\1'", "a", b"a");
    }

    #[test]
    fn an_escaped_backslash_keeps_its_digit() {
        expands(" dc.b \"\\\\1\"", "a", b"\\1");
    }

    #[test]
    fn a_missing_argument_is_nothing() {
        expands(" dc.b 1\\2", "3", &[1]);
    }
}

#[cfg(test)]
mod offset_counters {
    //! `rs`/`so`/`fo` allocate names rather than bytes.

    use crate::assemble_vasm as asm;

    fn bytes(src: &str) -> Vec<u8> {
        asm(&format!("\tsection code,code\n{src}"))
            .unwrap_or_else(|e| panic!("{src}: {e}"))
            .bytes
    }

    /// The counter allocates a name and moves on by the size times the count.
    /// No suffix is a **word**, which is the part a reader would guess wrong.
    #[test]
    fn rs_allocates_names_not_bytes() {
        assert_eq!(
            bytes("a\trs.b 1\nb\trs.w 1\nc\trs.l 1\n\tdc.b a,b,c,__RS\n"),
            vec![0, 1, 3, 7]
        );
        assert_eq!(bytes("k\trs 1\nl\trs 1\n\tdc.b k,l\n"), vec![0, 2]);
        assert_eq!(bytes("\trsset 8\nd\trs.b 1\n\tdc.b d\n"), vec![8]);
        // `rseven` rounds up to the next even offset.
        assert_eq!(
            bytes("e\trs.b 1\n\trseven\nf\trs.b 1\n\tdc.b e,f\n"),
            vec![0, 2]
        );
    }

    #[test]
    fn reserve_counts_use_constants_and_the_live_counter() {
        // vasmm68k_mot -Fbin: each field is a constant offset.
        assert_eq!(
            bytes("N equ 3\nSIZE equ 4\nfield rs.b N*SIZE\nendfield rs.b 1\n dc.w endfield\n"),
            [0, 12]
        );
        assert_eq!(
            bytes(
                "N equ 3\nSIZE equ 4\n rsset SIZE-1\nx rs.b N*SIZE\ny so.w N\n\
                 \tsetfo N*SIZE\nz fo.l N\n dc.b x,y,z,__RS,__FO\n"
            ),
            [3, 15, 0, 21, 0]
        );
        assert_eq!(
            bytes(
                "root:\n.count equ 3\n.field rs.b .count*2\n.end rs.b __RS\n dc.b .field,.end,__RS\n"
            ),
            [0, 6, 12]
        );
    }

    #[test]
    fn reserve_counts_use_bindings_from_selected_lines() {
        assert_eq!(
            bytes(
                "N set 3\n if 0\nN set 9\n rs.b missing\n endif\nx rs.b N*2\n\
                 N set 4\ny rs.b N*2\n dc.b x,y,__RS\n"
            ),
            [0, 6, 14]
        );
        let error = asm("x rs.b missing\n dc.b __RS\n").expect_err("undefined count");
        assert!(error.to_string().contains("undefined symbol"), "{error}");
    }

    /// `so` is not a second counter. It is `rs` under another name — probed,
    /// because three names imply three counters and only two exist.
    #[test]
    fn so_is_rs_under_another_name() {
        assert_eq!(bytes("\tsetso 9\n\tdc.b __RS,__SO\n"), vec![9, 9]);
        assert_eq!(bytes("\trsset 6\n\tdc.b __SO\n"), vec![6]);
        assert_eq!(bytes("\trsset 6\n\tclrso\na\trs.b 1\n\tdc.b a\n"), vec![0]);
        // Allocating through one name moves what the other reads.
        assert_eq!(
            bytes("a\trs.b 1\nb\tso.b 2\nc\trs.b 1\n\tdc.b a,b,c\n"),
            vec![0, 1, 3]
        );
    }

    /// `fo` *is* its own counter, and it counts **down**: it subtracts first
    /// and binds the value it lands on.
    #[test]
    fn fo_is_separate_and_counts_down() {
        assert_eq!(
            bytes("\tsetfo 8\nh\tfo.b 1\ni\tfo.w 1\n\tdc.b h,i,__FO\n"),
            vec![7, 5, 5]
        );
        // Untouched by `fo`, the other counter stays where it was.
        assert_eq!(bytes("\tsetfo 9\n\tdc.b __RS\n"), vec![0]);
        // From zero it goes negative, which a byte shows as $FF.
        assert_eq!(bytes("\tclrfo\nj\tfo.b 1\n\tdc.b j\n"), vec![0xFF]);
    }
}

#[cfg(test)]
mod listing_words {
    //! The words that address the listing rather than the program, and the two
    //! that say something on the way past.

    /// `printv` renders a value four ways, and the shape is the reference's:
    /// hex, decimal, the four bytes as characters with unprintables shown as
    /// `.`, then 32 bits. Read off vasm 2.0b.
    #[test]
    fn printv_renders_the_way_vasm_renders() {
        assert_eq!(
            super::print_value(42),
            "$2A 42 \"...*\" %00000000000000000000000000101010"
        );
        // Four printable bytes read straight out.
        assert_eq!(
            super::print_value(0x4142_4344),
            "$41424344 1094861636 \"ABCD\" %01000001010000100100001101000100"
        );
    }

    /// The thirteen listing knobs change no byte, and the two printing ones
    /// emit nothing either — they arrive as notes.
    #[test]
    fn the_listing_words_change_no_byte() {
        let plain = crate::assemble_vasm("\tsection code,code\n\tdc.b $11\n").expect("plain");
        let noisy = crate::assemble_vasm_warned(
            "\tsection code,code\n\tlist\n\tnolist\n\tllen 80\n\tplen 60\n\tpage\n\
             \tnopage\n\tspc 2\n\tttl \"t\"\n\tsymdebug\n\tdsource \"x.s\"\n\tmsource\n\
             \tvdebug\n\tshowoffset\n\tprintt \"hello\"\n\tprintv 42\n\tdc.b $11\n",
        )
        .expect("noisy");
        assert_eq!(plain.bytes, noisy.bytes);
        // What `printt`/`printv` say arrives as a note rather than vanishing.
        let notes: Vec<&str> = noisy.warnings.iter().map(|w| w.message.as_str()).collect();
        assert!(notes.contains(&"hello"), "got {notes:?}");
        assert!(
            notes.iter().any(|n| n.starts_with("$2A 42 \"...*\"")),
            "got {notes:?}"
        );
    }
}

#[cfg(test)]
mod output_directive {
    //! `output "file"` — the file a vasm source names for itself.

    /// A request, not an instruction: the **first** one stands, a bare one
    /// names nothing and is ignored, and its position in the source does not
    /// matter — all measured against vasm 2.0b. The command line still beats
    /// it, which the CLI resolves rather than this.
    #[test]
    fn output_names_the_file_and_the_first_one_stands() {
        let named = |src: &str| {
            super::requested_output(
                &super::live::read_source(src, &mut Vec::new()).expect("parses"),
            )
        };
        assert_eq!(
            named(" output \"x.bin\"\n dc.b 1,2\n").as_deref(),
            Some("x.bin")
        );
        assert_eq!(
            named(" output x.bin\n dc.b 1,2\n").as_deref(),
            Some("x.bin")
        );
        assert_eq!(
            named(" dc.b 1,2\n output \"x.bin\"\n").as_deref(),
            Some("x.bin")
        );
        assert_eq!(
            named(" output \"x.bin\"\n dc.b 1\n output \"y.bin\"\n").as_deref(),
            Some("x.bin"),
            "the first name stands"
        );
        assert_eq!(
            named(" output\n dc.b 1,2\n"),
            None,
            "a bare `output` names nothing"
        );
        assert_eq!(named(" dc.b 1,2\n"), None);
        // It emits nothing either way.
        assert_eq!(
            super::assemble(" output \"x.bin\"\n dc.b 1,2\n").expect("bytes"),
            vec![1, 2]
        );
    }
}

#[cfg(test)]
mod directive_surface {
    //! R3/R4/R6: dispatch flows through the declaration, the families are
    //! declared as families, and the two cannot drift apart.

    use super::DIRECTIVES;
    use crate::assemble_vasm as asm;
    use crate::directives::{Category, lookup};

    fn bytes(body: &str) -> Vec<u8> {
        asm(&format!("        section code,code\n        {body}\n"))
            .expect("assembles")
            .bytes
    }

    /// `fail "msg"` stops where the source says to, and stays silent inside an
    /// untaken conditional — the reason it is a statement and not a parse error.
    #[test]
    fn fail_stops_the_assembly_unless_the_branch_is_untaken() {
        let err = asm("        section code,code\n        fail \"stop\"\n").expect_err("aborts");
        assert!(err.to_string().contains("stop"), "got `{err}`");
        assert_eq!(
            // `ifeq <expr>` is "expr == 0", so this takes the first branch and
            // the `fail` in the second is never reached.
            bytes("ifeq 0\n        dc.b 1\n        else\n        fail \"never\"\n        endc"),
            vec![1]
        );
    }

    /// `echo` prints and emits nothing, and reaches the caller as a **note**
    /// rather than a warning: the source asked to say it, the assembler is not
    /// complaining about anything.
    #[test]
    fn echo_is_a_note_and_emits_nothing() {
        // The warned entry point: `assemble_vasm` returns bytes only.
        let out = crate::assemble_vasm_warned(
            "        section code,code\n        echo \"n=\",5\n        dc.b 1,2\n",
        )
        .expect("assembles");
        assert_eq!(out.bytes, vec![1, 2]);
        let note = out.warnings.first().expect("one note");
        assert_eq!(note.message, "n=5");
        assert_eq!(note.kind, crate::engine::WarningKind::Note);
        assert!(note.to_string().contains("note:"), "got `{note}`");
    }

    /// The seven words that make a name visible all reduce to one check in
    /// binary output: the name must be defined. vasm answers `error 3007:
    /// undefined symbol <nope>` otherwise — with no reference to it anywhere,
    /// which is what makes this a check rather than a no-op.
    #[test]
    fn a_visible_name_must_be_defined() {
        for word in [
            "xdef", "public", "global", "export", "entry", "weak", "extrn",
        ] {
            let ok = format!("        section code,code\n        {word} foo\nfoo:    dc.b 1\n");
            assert_eq!(bytes(&ok), vec![1], "{word} accepts a defined name");

            let bad = format!("        section code,code\n        {word} nope\n        dc.b 1\n");
            let err = asm(&bad).expect_err(word);
            assert!(
                err.to_string().contains("undefined symbol `nope`"),
                "{word}: got `{err}`"
            );
        }
    }

    /// A list, and the name may be defined below — the check runs against the
    /// finished symbol table, not in source order.
    #[test]
    fn visibility_takes_a_list_and_reaches_forward() {
        assert_eq!(
            bytes(
                "        section code,code\n        xdef foo,bar\nfoo:    dc.b 1\nbar:    dc.b 2\n"
            ),
            vec![1, 2]
        );
    }

    /// `comm name,size` reserves storage a linker would allocate. It emits
    /// nothing here, and only its first operand is a name — checking the size
    /// as one would refuse every correct `comm`.
    #[test]
    fn comm_checks_its_name_and_not_its_size() {
        assert_eq!(
            bytes(
                "        section code,code\n        comm buf,4\nbuf:    dc.b 1\n        dc.b 2\n"
            ),
            vec![1, 2]
        );
        let err = asm("        section code,code\n        comm buf,4\n        dc.b 1\n")
            .expect_err("buf is not defined");
        assert!(err.to_string().contains("undefined symbol `buf`"), "{err}");
    }

    /// `local` and `idnt` change nothing and cannot fail, so they are accepted
    /// and discarded — the one place in this family where that is the honest
    /// answer.
    #[test]
    fn local_and_idnt_are_accepted_and_discarded() {
        assert_eq!(
            bytes(
                "        section code,code\n        local zz\n        idnt \"mod\"\n        dc.b 1\n"
            ),
            vec![1]
        );
    }

    /// `xref`, `import` and `nref` follow the same rule as the other seven:
    /// the name must be defined.
    ///
    /// Under vasm 2.0b they followed no rule that could be satisfied — `error
    /// 86: external symbol <foo> must not be defined` when the name was
    /// defined, `error 3007: undefined symbol` when it was not — so they were
    /// declared refused. 2.0f accepts them with the name defined, and this
    /// checks both halves so a return to the old behaviour cannot pass.
    #[test]
    fn the_import_side_needs_a_defined_name() {
        for word in ["xref", "import", "nref"] {
            assert_eq!(
                bytes(&format!(
                    "        section code,code\n        {word} foo\nfoo:    dc.b 1\n"
                )),
                vec![1],
                "{word} with the name defined"
            );
            let message = asm(&format!(
                "        section code,code\n        {word} other\n        dc.b 1\n"
            ))
            .expect_err(word)
            .to_string();
            assert!(
                message.contains("undefined symbol"),
                "{word} with the name undefined: got `{message}`"
            );
        }
    }

    /// `assert` fires only when its expression is zero, and takes an optional
    /// message.
    #[test]
    fn assert_fires_only_when_false() {
        assert_eq!(bytes("assert 1\n        dc.b 9"), vec![9]);
        let err = asm("        section code,code\n        assert 0,\"boom\"\n").expect_err("false");
        assert!(err.to_string().contains("boom"), "got `{err}`");
    }

    /// vasm's `align` names an **exponent**: `align 2` is a four-byte
    /// boundary, not a two-byte one. Zero-filled, and the operand may be an
    /// `equ` constant like a `ds` count.
    #[test]
    fn align_takes_an_exponent_not_a_boundary() {
        assert_eq!(
            bytes("dc.b 1\n        align 2\n        dc.b 2"),
            vec![1, 0, 0, 0, 2]
        );
        assert_eq!(
            bytes("dc.b 1\n        align 1\n        dc.b 2"),
            vec![1, 0, 2]
        );
        assert_eq!(bytes("dc.b 1\n        align 0\n        dc.b 2"), vec![1, 2]);
        assert_eq!(
            asm("N equ 2\n        section code,code\n        dc.b 1\n        align N\n        dc.b 2\n")
                .expect("equ operand")
                .bytes,
            vec![1, 0, 0, 0, 2]
        );
        // Already on the boundary: nothing to pad.
        assert_eq!(
            bytes("dc.b 1,2,3,4\n        align 2\n        dc.b 9"),
            vec![1, 2, 3, 4, 9]
        );
    }

    /// The shorthands say the same thing as the long form: `code_c` is
    /// `section CODE,code_c`, down to the chip-memory bit in the hunk header.
    #[test]
    fn each_section_shorthand_matches_its_long_form() {
        for (short, long) in [
            ("code", "section CODE,code"),
            ("code_c", "section CODE,code_c"),
            ("code_f", "section CODE,code_f"),
            ("data", "section DATA,data"),
            ("data_c", "section DATA,data_c"),
            ("data_f", "section DATA,data_f"),
            ("bss", "section BSS,bss"),
            ("bss_c", "section BSS,bss_c"),
            ("bss_f", "section BSS,bss_f"),
        ] {
            let body = |opener: &str| format!("\t{opener}\n\tmoveq #1,d0\n");
            assert_eq!(
                super::assemble_exe(&body(short)).expect("short assembles"),
                super::assemble_exe(&body(long)).expect("long assembles"),
                "`{short}` should be `{long}`"
            );
        }
    }

    /// Reopening a named section resumes the existing hunk. Real programs do
    /// this from each included module; vasm emits one hunk per name, not one
    /// per directive occurrence.
    #[test]
    fn repeated_named_sections_coalesce() {
        let source = "\
\tsection code,code\n\
\tdc.b 1\n\
\tsection data,data\n\
\tdc.b 2\n\
\tsection code,code\n\
\tdc.b 3\n\
\tsection data,data\n\
\tdc.b 4\n";
        let exe = super::assemble_exe(source).expect("hunk executable");

        assert_eq!(
            u32::from_be_bytes(exe[8..12].try_into().expect("header hunk count")),
            2
        );
        assert!(exe.windows(4).any(|bytes| bytes == [1, 3, 0x4e, 0x71]));
        assert!(exe.windows(4).any(|bytes| bytes == [2, 4, 0, 0]));
    }

    /// R6: one entry per family, not an enumerated cross-product.
    #[test]
    fn the_data_families_are_declared_as_families() {
        for (id, expected) in [
            ("dc", vec!["dc", "dc.b", "dc.w", "dc.l"]),
            (
                "dcb",
                vec![
                    "dcb", "dcb.b", "dcb.w", "dcb.l", "dcb.q", "dcb.s", "dcb.d", "dcb.x", "dcb.p",
                ],
            ),
            ("ds", vec!["ds", "ds.b", "ds.w", "ds.l"]),
        ] {
            let entry = DIRECTIVES
                .iter()
                .find(|d| d.id == id)
                .unwrap_or_else(|| panic!("`{id}` is declared"));
            assert_eq!(entry.spellings(), expected, "{id}");
        }
    }

    /// The ordering constraint the old `strip_prefix` dispatch carried is gone:
    /// `dc` is declared before `dcb`, and `dcb.w` still reaches `dcb`.
    #[test]
    fn a_longer_stem_is_not_swallowed_by_a_shorter_one() {
        assert_eq!(lookup(DIRECTIVES, "dcb.w").map(|d| d.id), Some("dcb"));
        assert_eq!(lookup(DIRECTIVES, "dcb").map(|d| d.id), Some("dcb"));
        assert_eq!(bytes("dcb.w 2,3"), vec![0x00, 0x03, 0x00, 0x03]);
        assert_eq!(bytes("dc.w 3"), vec![0x00, 0x03]);
    }

    /// A bare stem is a **word**, which is Motorola's default and vasm's.
    ///
    /// This test used to assert bytes and called that "the documented
    /// default"; it was pinning our own bug, and no probe contradicted it
    /// because none exercised a bare stem. `vasmm68k_mot` assembles `dc 1,2`
    /// to `0001 0002` and `dcb 3,$aa` to three `$00aa` words.
    #[test]
    fn a_bare_stem_is_a_word() {
        assert_eq!(bytes("dc 1"), vec![0x00, 0x01]);
        assert_eq!(bytes("dcb 2,3"), vec![0x00, 0x03, 0x00, 0x03]);
        assert_eq!(bytes("ds 1"), vec![0x00, 0x00]);
    }

    /// An unknown size reaches its stem, so the arm reports the real problem
    /// rather than the word being refused as an unknown mnemonic.
    #[test]
    fn an_unknown_size_keeps_its_own_diagnostic() {
        for body in ["dc.y 1", "dcb.y 1,2", "ds.y 1"] {
            let err =
                asm(&format!("        section code,code\n        {body}\n")).expect_err("bad size");
            assert!(
                err.to_string().contains("bad data size"),
                "`{body}` should report a bad data size, got: {err}"
            );
        }
    }

    /// R3: every declared spelling is recognised as a directive.
    #[test]
    fn every_declared_spelling_is_recognised() {
        for directive in DIRECTIVES {
            if directive.category != Category::Operation {
                continue;
            }
            for spelling in &directive.spellings() {
                assert_eq!(
                    lookup(DIRECTIVES, spelling).map(|d| d.id),
                    Some(directive.id),
                    "`{spelling}` should reach `{}`",
                    directive.id
                );
            }
        }
    }

    /// A word outside the declaration is not a directive: it falls through to
    /// instruction resolution.
    #[test]
    fn an_undeclared_spelling_is_not_a_directive() {
        assert!(lookup(DIRECTIVES, "frobnicate").is_none());
        let err =
            asm("        section code,code\n        frobnicate 1\n").expect_err("not a thing");
        assert!(
            !err.to_string().contains("declared but not dispatched"),
            "should be refused as a mnemonic, got: {err}"
        );
    }

    // -----------------------------------------------------------------------
    // Conditionals and repetition. Measured against vasm 1.9 (m68k mot).
    // -----------------------------------------------------------------------

    /// The numeric forms compare against **zero**; `ifd`/`ifnd` test a symbol.
    #[test]
    fn each_comparison_tests_against_zero() {
        // nop = 4E71, rts = 4E75.
        for (src, want) in [
            ("\tifne 1\n\tnop\n\tendif\n", vec![0x4E, 0x71]),
            ("\tifne 0\n\tnop\n\tendif\n\trts\n", vec![0x4E, 0x75]),
            ("\tifeq 0\n\tnop\n\tendif\n", vec![0x4E, 0x71]),
            ("\tifgt 1\n\tnop\n\tendif\n", vec![0x4E, 0x71]),
            ("\tifge 0\n\tnop\n\tendif\n", vec![0x4E, 0x71]),
            ("\tiflt 1\n\tnop\n\tendif\n\trts\n", vec![0x4E, 0x75]),
            ("\tifle 0\n\tnop\n\tendif\n", vec![0x4E, 0x71]),
            ("\tif 1\n\tnop\n\tendif\n", vec![0x4E, 0x71]),
        ] {
            assert_eq!(crate::assemble_vasm(src).expect(src).bytes, want, "{src}");
        }
    }

    /// `==` and `!=` are equality spellings beside `=`, in a condition and in
    /// any expression; true is -1, as `=` gives. Measured against vasm 2.0f.
    #[test]
    fn double_equals_and_bang_equals_compare() {
        for (src, want) in [
            ("A equ 2\n if A==2\n dc.b $ff\n endif\n", vec![0xFF]),
            ("A equ 3\n if A==2\n dc.b $ff\n endif\n", vec![]),
            ("A equ 3\n if A!=2\n dc.b $ff\n endif\n", vec![0xFF]),
            ("A equ 2\n if A!=2\n dc.b $ff\n endif\n", vec![]),
            (
                " dc.b (2==2),(3==2),(3!=2),(2!=2)\n",
                vec![0xFF, 0x00, 0xFF, 0x00],
            ),
            // `!` on its own is still inclusive or.
            (" dc.b (1!2)\n", vec![0x03]),
        ] {
            assert_eq!(crate::assemble_vasm(src).expect(src).bytes, want, "{src}");
        }
    }

    /// `ifd`/`ifnd` — and **not** `ifdef`, which vasm answers with `unknown
    /// mnemonic`. Declaring that spelling would accept source vasm refuses.
    #[test]
    fn the_defined_tests_are_ifd_and_ifnd() {
        assert_eq!(
            crate::assemble_vasm("sym\tequ 1\n\tifd sym\n\tnop\n\tendif\n")
                .expect("assembles")
                .bytes,
            vec![0x4E, 0x71]
        );
        assert_eq!(
            crate::assemble_vasm("\tifnd nosuch\n\tnop\n\tendif\n")
                .expect("assembles")
                .bytes,
            vec![0x4E, 0x71]
        );
        crate::assemble_vasm("sym\tequ 1\n\tifdef sym\n\tnop\n\tendif\n")
            .expect_err("vasm: unknown mnemonic <ifdef>");
    }

    /// **`REPTN` is implicit** — vasm names no loop parameter — 0-based, and it
    /// tracks the *innermost* repetition. Outside every one it reads **-1**,
    /// which is why it is baked into each projected statement rather than only
    /// those inside a `rept`.
    #[test]
    fn reptn_is_an_implicit_zero_based_counter() {
        assert_eq!(
            crate::assemble_vasm("\trept 3\n\tdc.b REPTN\n\tendr\n")
                .expect("assembles")
                .bytes,
            vec![0, 1, 2]
        );
        assert_eq!(
            crate::assemble_vasm("\trept 2\n\trept 2\n\tdc.b REPTN\n\tendr\n\tendr\n")
                .expect("assembles")
                .bytes,
            vec![0, 1, 0, 1],
            "the innermost loop's counter"
        );
        assert_eq!(
            crate::assemble_vasm("\tdc.b REPTN\n")
                .expect("assembles")
                .bytes,
            vec![0xFF],
            "-1 outside every repetition"
        );
    }

    /// A negative count runs the body no times — vasm's answer, where ca65
    /// gives `Range error` for the same shape.
    #[test]
    fn a_negative_repeat_count_is_empty_rather_than_an_error() {
        assert_eq!(
            crate::assemble_vasm("\trept -1\n\tdc.b 1\n\tendr\n\tdc.b 2\n")
                .expect("assembles")
                .bytes,
            vec![2]
        );
        assert_eq!(
            crate::assemble_vasm("\trept 0\n\tdc.b 1\n\tendr\n\tdc.b 2\n")
                .expect("assembles")
                .bytes,
            vec![2]
        );
    }

    /// A condition on the location counter is refused rather than folded
    /// against the wrong address. vasm folds one against the **unrelaxed**
    /// address — measured — and this pass runs before layout deliberately, so
    /// that a condition and the relaxation fixpoint cannot feed each other.
    /// See `decisions/conditionals-in-multipass-dialects.md`.
    #[test]
    fn a_condition_on_the_location_counter_is_refused_not_guessed() {
        let err =
            crate::assemble_vasm("\tifne *\n\tnop\n\tendif\n").expect_err("not supported here");
        assert!(err.message.contains("unrelaxed"), "{err:?}");
    }

    /// Formatting a block changes the layout and not the program — including
    /// the closer, which keeps the author's spelling.
    #[test]
    fn a_formatted_block_assembles_to_the_same_bytes() {
        for src in [
            "n\tequ 1\n\tifne n\n\tnop\n\telse\n\trts\n\tendif\n",
            "\trept 3\n\tdc.b REPTN\n\tendr\n",
        ] {
            let before = crate::assemble_vasm(src).expect(src).bytes;
            let formatted = crate::format_vasm(src).expect(src);
            let after = crate::assemble_vasm(&formatted)
                .unwrap_or_else(|e| panic!("the formatted source assembles: {e:?}\n{formatted}"))
                .bytes;
            assert_eq!(
                before, after,
                "formatting changed the program:\n{formatted}"
            );
            let again = crate::format_vasm(&formatted).expect("formats");
            assert_eq!(formatted, again, "{formatted}");
        }
        // The repetition closer is the author's word, not a chosen one.
        let out = crate::format_vasm("\trept 2\n\tnop\n\tendr\n").expect("formats");
        assert!(out.contains("endr"), "{out}");
    }

    /// A name defined twice is refused, however the two are spelled (#126).
    /// Every label and every `equ` is a unique definition, and colliding with
    /// one (including with `set`) is refused with the reference's wording.
    #[test]
    fn a_name_defined_twice_is_refused() {
        let err = |src: &str| {
            crate::assemble_vasm(src)
                .expect_err("duplicate")
                .to_string()
        };
        assert!(err("spin nop\nspin nop\n").contains("label `spin` redefined"));
        assert!(err("lbl:\nlbl:\n nop\n").contains("label `lbl` redefined"));
        assert!(err("a equ 1\na equ 2\n dc.b a\n").contains("repeatedly defined symbol `a`"));
        assert!(err("lbl nop\nlbl equ 4\n").contains("repeatedly defined symbol `lbl`"));
        assert!(err("a equ 3\na set 4\n dc.b a\n").contains("repeatedly defined symbol `a`"));
        assert!(err("a set 3\na equ 4\n dc.b a\n").contains("repeatedly defined symbol `a`"));
        // vasmm68k_mot 2.0 stops here with an internal error rather than a
        // message; refusing it is the agreement, and this wording is ours.
        assert!(err("a: nop\na set 4\n").contains("repeatedly defined symbol `a`"));
        assert!(err("a set 3\na: nop\n").contains("label `a` redefined"));
    }

    #[test]
    fn set_redefines_symbols_at_each_point_in_source() {
        for (src, expected) in [
            ("A set 3\nA set A-1\n dc.b A\n", vec![0x02]),
            ("A set 3\n dc.b A\nA set 5\n dc.b A\n", vec![0x03, 0x05]),
            (
                "A set 3\n rept 3\n dc.b A\nA set A+1\n endr\n",
                vec![0x03, 0x04, 0x05],
            ),
            (
                "A set 3\n move.w #A,d0\nA set 5\n move.w #A,d0\n",
                vec![0x30, 0x3C, 0x00, 0x03, 0x30, 0x3C, 0x00, 0x05],
            ),
            (
                "A set 3\nB set A+1\nA set 10\n dc.b A,B\n",
                vec![0x0A, 0x04],
            ),
            ("A set 3\nB equ A\nA set 5\n dc.b A,B\n", vec![0x05, 0x03]),
            ("A set B\n dc.b A\nB equ 4\n dc.b A\n", vec![0x04, 0x04]),
            (
                "A set s\n dc.w A\n dc.w 0\ns: nop\n",
                vec![0x00, 0x04, 0x00, 0x00, 0x4E, 0x71],
            ),
            (
                " section c,code\nstart: nop\nA set *-start\n dc.b A\nA set *-start\n dc.b A\n",
                vec![0x4E, 0x71, 0x02, 0x03],
            ),
            (
                "A set 0\n rept 4\n if A=2\n dc.b $ff\n else\n dc.b A\n endif\nA set A+1\n endr\n",
                vec![0x00, 0x01, 0xFF, 0x03],
            ),
            ("A SET 3\nA Set A-1\n dc.b A\n", vec![0x02]),
        ] {
            assert_eq!(
                crate::assemble_vasm(src).expect(src).bytes,
                expected,
                "source: {src:?}"
            );
        }
        let hundred = crate::assemble_vasm("A set 0\n rept 100\n dc.b A\nA set A+1\n endr\n")
            .expect("100 set updates")
            .bytes;
        assert_eq!(hundred, (0u8..100).collect::<Vec<_>>());
    }

    /// The two things that must still assemble: distinct names, and the
    /// local labels that repeat under different globals by design.
    #[test]
    fn distinct_names_and_locals_still_assemble() {
        assert_eq!(
            crate::assemble_vasm(" nop\nlbl nop\n")
                .expect("assemble")
                .bytes,
            vec![0x4E, 0x71, 0x4E, 0x71]
        );
        assert_eq!(
            crate::assemble_vasm("a nop\n.l nop\nb nop\n.l nop\n")
                .expect("assemble")
                .bytes,
            vec![0x4E, 0x71, 0x4E, 0x71, 0x4E, 0x71, 0x4E, 0x71],
            "`.l` under `a` and under `b` are different names"
        );
    }

    /// A mnemonic the reference knows is never refused as *unknown*. `adda`
    /// with a data-register destination has no form — vasm says "instruction
    /// not supported", not "unknown mnemonic", and the difference is whether
    /// the reader goes looking for a typo.
    #[test]
    fn a_known_mnemonic_is_refused_for_its_operands() {
        let err = |src: &str| crate::assemble_vasm(src).expect_err("refused").to_string();
        assert!(err("\tadda\n").contains("`ADDA` has no form for those operands"));
        assert!(err("\tadda d0,d1\n").contains("`ADDA` has no form for those operands"));
        assert!(err("\tzzqq\n").contains("unknown instruction `ZZQQ`"));
        assert_eq!(
            crate::assemble_vasm("\tadda.l #4,a0\n")
                .expect("assemble")
                .bytes,
            vec![0x58, 0x88],
            "the form that does exist is unaffected"
        );
    }

    #[test]
    fn unsigned_condition_aliases_cover_branch_decrement_and_set_families() {
        for (alias, canonical, operands) in [
            ("bhs", "bcc", "target"),
            ("blo", "bcs", "target"),
            ("dbhs", "dbcc", "d0,target"),
            ("dblo", "dbcs", "d0,target"),
            ("shs", "scc", "d0"),
            ("slo", "scs", "d0"),
        ] {
            for suffix in match alias.as_bytes()[0] {
                b'b' => ["", ".b", ".w"].as_slice(),
                b'd' => ["", ".w"].as_slice(),
                _ => ["", ".b"].as_slice(),
            } {
                let source = format!("\t{alias}{suffix} {operands}\n\tnop\ntarget:\tnop\n");
                let reference = format!("\t{canonical}{suffix} {operands}\n\tnop\ntarget:\tnop\n");
                assert_eq!(
                    crate::assemble_vasm(&source).expect(&source).bytes,
                    crate::assemble_vasm(&reference).expect(&reference).bytes,
                    "{alias}{suffix} must encode as {canonical}{suffix}"
                );
            }
        }
    }

    #[test]
    fn unsigned_condition_aliases_reject_near_misses_and_disassemble_canonically() {
        for near_miss in ["bhis", "blos", "dbhis", "dblos", "shis", "slos"] {
            let source = format!("\t{near_miss} d0\n");
            crate::assemble_vasm(&source).expect_err("vasm rejects this near-miss");
        }
        for bad_size in ["bhs.l target", "dblo.b d0,target", "shs.w d0"] {
            let source = format!("\t{bad_size}\ntarget:\tnop\n");
            crate::assemble_vasm(&source).expect_err("vasm rejects this size");
        }

        // Not a branch to the next instruction: vasm turns a short one into
        // `lea (a6),a6`.
        let bytes = crate::assemble_vasm("\tblo.b target\n\tnop\ntarget:\tnop\n")
            .expect("alias")
            .bytes;
        let listing = crate::listing_68000(&bytes, 0);
        assert!(listing.contains("bcs."), "canonical listing:\n{listing}");
        assert!(!listing.contains("blo"), "canonical listing:\n{listing}");
        assert_eq!(
            crate::assemble_vasm(&listing)
                .expect("canonical listing")
                .bytes,
            bytes
        );
    }
}

#[cfg(test)]
mod origins {
    #[test]
    fn a_leading_origin_sets_addresses_without_padding_the_file() {
        // vasmm68k_mot -Fbin: initial alignment, absolute LEA and DC.L, and
        // relative BRA all use CPU addresses. The binary starts at BASE+1.
        let source = "BASE equ $20000\n org BASE+1\nstart: lea target.l,a0\n bra.s done\ntarget: dc.l start,*\ndone: rts\n";
        let (bytes, _, debug) = super::assemble_warned_with_debug(source).expect("flat binary");
        assert_eq!(
            bytes,
            [
                0, 0x41, 0xf9, 0, 2, 0, 10, 0x60, 8, 0, 2, 0, 2, 0, 2, 0, 14, 0x4e, 0x75
            ]
        );
        assert_eq!(debug.sections[0].base, Some(0x20001));
        let start = debug
            .symbols
            .iter()
            .find(|symbol| symbol.name == "start")
            .expect("debug symbol for start");
        assert!(matches!(
            start.kind,
            debug198x::SymbolKind::Label {
                section: 0,
                offset: 1,
                ..
            }
        ));
    }

    #[test]
    fn an_origin_cannot_be_a_forward_reference() {
        let error = super::assemble(" org BASE\nBASE equ 4\n").expect_err("vasm: error 31");
        assert!(error.to_string().contains("`org`"), "{error}");
    }
}

#[cfg(test)]
mod smaller_words {
    //! What the reference comparisons in `tests/differential.rs` can't show:
    //! the messages and warnings. Each was read from vasmm68k_mot 2.0f.
    use super::{assemble, assemble_exe, assemble_warned};

    /// The messages a program is warned with.
    fn warnings(source: &str) -> Vec<String> {
        assemble_warned(source)
            .unwrap_or_else(|e| panic!("{source}: {e}"))
            .1
            .into_iter()
            .map(|warning| warning.message)
            .collect()
    }

    #[test]
    fn mistakes_are_named() {
        let deep = " inline\n".repeat(101);
        let pushed = format!(" nop\n{}", " pushsection\n".repeat(65));
        for (source, expected) in [
            (" ifmacrod\n endc\n", "identifier expected"),
            (" near d4\n", "not a valid small data register"),
            (" near A7,0\n", "not a valid small data register"),
            (" einline\n", "`einline` without `inline`"),
            (deep.as_str(), "maximum inline nesting depth exceeded (100)"),
            (" cargs\n", "identifier expected"),
            (" cargs a,,b\n", "identifier expected"),
            (" cargs a,\n", "identifier expected"),
            (" cargs a.x\n", "invalid extension"),
            (" cargs a\n cargs a\n", "a"),
            (" pushsection\n", "no current section specified"),
            (" nop\n popsection\n", "section stack is empty"),
            (pushed.as_str(), "section stack overflow"),
            (" rorg x\n", "expression must be constant"),
            (" rorg -1\n", "before the start of the section"),
            (" fequ 1.5\n", "`fequ` needs a label"),
            ("a fequ 1.5,2\n", "`fequ` takes one number"),
            ("a fequ a\n dc.s a\n", "`a` is defined by itself"),
            (" dc.s 1/0\n", "division by zero"),
            (" dc.s $1ffffffff\n", "does not fit in 32 bits"),
            (
                " dc.s 1.5<<2\n",
                "cannot evaluate floating point expression",
            ),
            ("l: nop\n dc.s l\n", "`l` has no value"),
        ] {
            let error = assemble(source).expect_err(source);
            assert!(error.message.contains(expected), "{source}: {error}");
        }
    }

    #[test]
    fn a_rorg_target_must_not_move_with_its_section() {
        let source = " section c,code\nl: nop\n rorg 8,l\n";
        let error = assemble_exe(source).expect_err("relocatable fill");
        assert!(error.message.contains("must be constant"), "{error}");
    }

    #[test]
    fn a_decimal_name_in_data_too_small_for_it_is_refused_and_not_misread() {
        for data in ["dc.w a", "dc.b a"] {
            let source = format!("a fequ 1.5\n {data}\n");
            let error = assemble(&source).expect_err("vasm: error 2041");
            assert!(error.message.contains("`a` is a decimal number"), "{error}");
            assert_eq!(error.line, 2);
        }
    }

    #[test]
    fn what_vasm_doubts_is_warned_about() {
        for (source, expected) in [
            (
                " if1\n endc\n",
                "conditional assembly for pass 1 is not really supported, assuming true",
            ),
            (
                " if2\n endc\n",
                "conditional assembly for pass 2 is not really supported, assuming false",
            ),
            (
                " nop\n pushsection\nl: popsection\n",
                "label defined on the same line as a new section",
            ),
            (
                " rorg 4,$123456789\n",
                "target data type overflow (32 bits)",
            ),
            (" dc.s 1e\n", "trailing garbage in operand"),
            (" dc.x 0.1\n", "53 bits"),
            (" dc.x 1/3\n", "53 bits"),
            (" dc.x 1e-310\n", "outside the range of a double"),
        ] {
            let warnings = warnings(source);
            assert!(
                matches!(&warnings[..], [one] if one.contains(expected)),
                "{source}: {warnings:?}"
            );
        }
        for source in [
            " if 0\n if1\n endc\n endc\n",
            " dc.x 1.5,0.15625,1e22,3*0.25\n",
            " dc.s 0.1\n dc.d 0.1\n",
        ] {
            assert_eq!(warnings(source), [""; 0], "{source}");
        }
    }

    #[test]
    fn extended_numbers_a_double_rounds_match_vasm_on_apple_silicon() {
        let (bytes, _) = assemble_warned(" dc.x 0.1,1e400\n").expect("dc.x");
        assert_eq!(
            bytes,
            [
                0x3f, 0xfb, 0, 0, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xd0, 0, //
                0x43, 0xff, 0, 0, 0x80, 0, 0, 0, 0, 0, 0, 0,
            ]
        );
    }

    #[test]
    fn the_formatter_reads_inline_in_branches_it_cannot_choose_between() {
        let source = " if 0\n einline\n else\n inline\n endc\n einline\n einline\n";
        crate::format_vasm(source).expect("format");
    }
}
