//! Verified, reader-guided recovery of flat binaries: the 6502 as ACME source
//! and the Z80 as PasmoNext source.
//!
//! Isa198x decodes instructions. The reader supplies code/data boundaries;
//! everything outside a code region remains data. A Debug198x sidecar adds the
//! program's own names and its statement boundaries. Recovery adds names, uses
//! the shared AST formatter, and reassembles before returning any source.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::ops::Range;

use debug198x::DebugInfo;

use crate::{AsmError, AssemblyResult};

mod sidecar;
use sidecar::{Name, Sidecar};

/// The reader's interpretation of one flat, non-wrapping image.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct RecoveryOptions {
    /// CPU address of the first input byte; file headers must be removed first.
    pub origin: u16,
    /// Half-open CPU address ranges to decode linearly as instructions.
    pub code: Vec<Range<u32>>,
    /// Half-open CPU address ranges kept as data, overriding any code range.
    pub data: Vec<Range<u32>>,
    /// Reader-supplied names. Addresses outside the image become constants.
    pub labels: BTreeMap<u16, String>,
    /// The program's Debug198x sidecar, if it has one. Its names become labels
    /// and definitions, and its line records say where each statement starts
    /// and ends. It doesn't mark code: `code` still does that, and a byte run
    /// inside it that can't be one whole instruction stays data.
    pub debug: Option<DebugInfo>,
}

impl RecoveryOptions {
    /// Start with an image whose bytes are all data, with no invented names.
    #[must_use]
    pub fn new(origin: u16) -> Self {
        Self {
            origin,
            code: Vec::new(),
            data: Vec::new(),
            labels: BTreeMap::new(),
            debug: None,
        }
    }

    /// The address at which the image in `info` starts, when the sidecar
    /// describes one run of bytes at a fixed address.
    #[must_use]
    pub fn origin_in(info: &DebugInfo) -> Option<u16> {
        sidecar::origin(info)
    }
}

/// A CPU, and the dialect its recovered source is written in.
struct Target {
    cpu: &'static str,
    /// The CPU names a sidecar for it can carry.
    sidecar_cpus: &'static [&'static str],
    dialect: &'static str,
    sets: &'static [&'static isa::InstructionSet],
    decode: fn(&[u8], u16) -> Vec<isa_disasm::Line>,
    origin: &'static str,
    byte: &'static str,
    equate: &'static str,
    /// Whether the dialect reads this identifier as a name everywhere
    /// recovery writes one.
    allows: fn(&str) -> bool,
    format: fn(&str) -> Result<String, AsmError>,
    assemble: fn(&str) -> Result<AssemblyResult, AsmError>,
}

const MOS6502: Target = Target {
    cpu: "6502",
    sidecar_cpus: &["6502"],
    dialect: "ACME",
    sets: &[&isa::mos6502::SET],
    decode: isa_disasm::disassemble_6502,
    origin: "* =",
    byte: "!byte",
    equate: "=",
    allows: acme_allows,
    format: crate::format_acme,
    assemble: crate::assemble_acme,
};

/// The Z80 as PasmoNext source. `$next` adds the Spectrum Next's Z80N opcodes.
macro_rules! z80 {
    ($cpu:literal, $next:literal, $sets:expr, $assemble:path) => {
        Target {
            cpu: $cpu,
            // PasmoNext targets the Next unless told otherwise, so a sidecar
            // for an ordinary Spectrum program can say either.
            sidecar_cpus: &["z80", "z80n"],
            dialect: "PasmoNext",
            sets: $sets,
            decode: |code, origin| isa_disasm::disassemble_z80(code, origin, $next),
            origin: "    ORG",
            byte: "DEFB",
            equate: "EQU",
            allows: pasmonext_allows,
            format: crate::format_pasmonext,
            assemble: $assemble,
        }
    };
}

const Z80: Target = z80!("Z80", false, &[&isa::z80::SET], crate::assemble_pasmo);
const Z80N: Target = z80!(
    "Z80N",
    true,
    &[&isa::z80::SET, &isa::z80::NEXT],
    crate::assemble_pasmonext
);

struct Row {
    address: u32,
    bytes: Vec<u8>,
    instruction: Option<(&'static isa::Instruction, &'static isa::Form)>,
    text: String,
}

/// The names at one address, and who chose them.
struct Names {
    names: Vec<Name>,
    /// Whether the name comes from the sidecar. An assembler can name an
    /// address inside an instruction, so such a name doesn't split it.
    from_sidecar: bool,
}

/// Recover ACME source that reassembles to exactly `bytes` at `options.origin`.
///
/// Only explicit code ranges are decoded. Direct branch, jump, and call targets
/// inside the image receive labels; indirect jumps do not invent a destination.
/// Unknown/truncated encodings, wrapping branches, and instructions split
/// by a target remain data.
/// Named memory operands are substituted only when their encoded width is safe.
///
/// With a sidecar in [`RecoveryOptions::debug`], its labels name their
/// addresses. A name ACME can't read, or one already taken, is respelled with
/// the original in a comment. A name inside an instruction is defined from the
/// instruction's own label. A constant names an address only when a memory
/// operand uses that value and no other constant has it. Inside code ranges, a
/// statement that isn't exactly one instruction stays data.
///
/// # Errors
/// An empty or wrapping image, an invalid range or name, duplicate names, a
/// sidecar for another CPU or other addresses, output rejected by ACME, or any
/// byte/origin mismatch during verification. No source is returned on failure.
pub fn recover_6502(bytes: &[u8], options: &RecoveryOptions) -> Result<String, AsmError> {
    recover(&MOS6502, bytes, options)
}

/// Recover PasmoNext source that reassembles to exactly `bytes` at
/// `options.origin`, as [`recover_6502`] does for the 6502. With `z80n`, the
/// Spectrum Next's extra opcodes are instructions too.
///
/// A restart (`RST`) labels its address when that is inside the image, and
/// keeps its number. A 16-bit immediate, as in `LD HL,nn`, uses the name of the
/// address it equals: nothing in the bytes says whether it was an address.
///
/// # Errors
/// As [`recover_6502`], for output PasmoNext rejects.
pub fn recover_z80(
    bytes: &[u8],
    options: &RecoveryOptions,
    z80n: bool,
) -> Result<String, AsmError> {
    recover(if z80n { &Z80N } else { &Z80 }, bytes, options)
}

fn recover(target: &Target, bytes: &[u8], options: &RecoveryOptions) -> Result<String, AsmError> {
    let start = u32::from(options.origin);
    let end = start
        .checked_add(u32::try_from(bytes.len()).map_err(|_| error("image is too large"))?)
        .filter(|&end| end <= 0x10000)
        .ok_or_else(|| {
            error(format!(
                "the image crosses the {} address-space boundary",
                target.cpu
            ))
        })?;
    if bytes.is_empty() {
        return Err(error("cannot recover an empty image"));
    }
    let mut code = vec![false; bytes.len()];
    for (ranges, is_code) in [(&options.code, true), (&options.data, false)] {
        for range in ranges {
            if range.start >= range.end || range.start < start || range.end > end {
                return Err(error(format!(
                    "range ${:X}:${:X} must be non-empty and inside ${start:04X}:${end:X}",
                    range.start, range.end
                )));
            }
            code[(range.start - start) as usize..(range.end - start) as usize].fill(is_code);
        }
    }
    let mut used = BTreeSet::new();
    for name in options.labels.values() {
        if !identifier(name) {
            return Err(error(format!(
                "invalid {} label `{name}`; use an ASCII letter or underscore, followed by letters, digits or underscores",
                target.dialect
            )));
        }
        if !used.insert(name.clone()) {
            return Err(error(format!("label `{name}` names more than one address")));
        }
    }
    let mut sidecar = match &options.debug {
        Some(info) => sidecar::read(info, target, start, bytes.len(), &mut used)?,
        None => Sidecar::default(),
    };
    let rows = decode(target, bytes, options.origin, &code, &sidecar);

    let mut labels: BTreeMap<u16, Names> = std::mem::take(&mut sidecar.labels)
        .into_iter()
        .map(|(address, names)| {
            let from_sidecar = true;
            (
                address,
                Names {
                    names,
                    from_sidecar,
                },
            )
        })
        .collect();
    name_constant_addresses(&rows, &mut sidecar, &mut labels);
    for (&address, name) in &options.labels {
        labels.insert(address, Names::new(name.clone()));
    }
    name_targets(&rows, start..end, &mut labels, &mut used);

    let source = write_source(target, options, &rows, start..end, &labels, &sidecar);
    let output = (target.format)(&source)?;
    let rebuilt = (target.assemble)(&output)
        .map_err(|e| error(format!("recovered source does not assemble: {e}")))?;
    if rebuilt.bytes != bytes || rebuilt.origin != Some(options.origin) {
        let at = bytes
            .iter()
            .zip(&rebuilt.bytes)
            .position(|(a, b)| a != b)
            .unwrap_or(bytes.len().min(rebuilt.bytes.len()));
        return Err(error(format!(
            "recovery does not verify at byte {at}; no source returned"
        )));
    }
    Ok(output)
}

impl Names {
    fn new(text: String) -> Self {
        Self {
            names: vec![Name {
                text,
                original: None,
            }],
            from_sidecar: false,
        }
    }

    /// The name an operand uses where one address has several. A routine or a
    /// block is named before the loop or variable it starts with, so a call or
    /// jump takes the first name, and a branch or a data access the last.
    fn operand(&self, row: &Row) -> &str {
        let jumps = row.control_target().is_some() && row.relative_target().is_none();
        let name = if jumps {
            self.names.first()
        } else {
            self.names.last()
        };
        &name.expect("an address has a name").text
    }
}

/// Divide the image into instructions and data bytes.
fn decode(
    target: &Target,
    bytes: &[u8],
    origin: u16,
    code: &[bool],
    sidecar: &Sidecar,
) -> Vec<Row> {
    let described = |pos: usize| sidecar.described.get(pos).copied().unwrap_or(false);
    let mut rows = Vec::new();
    let mut pos = 0;
    while pos < bytes.len() {
        let address = origin.wrapping_add(pos as u16);
        if code[pos] && !described(pos) {
            let limit = (pos + 1..bytes.len())
                .find(|&i| !code[i] || described(i))
                .unwrap_or(bytes.len());
            rows.extend(
                (target.decode)(&bytes[pos..limit], address)
                    .into_iter()
                    .map(|line| Row::decoded(target, line)),
            );
            pos = limit;
            continue;
        }
        // The sidecar knows this statement's length. Only a statement that is
        // one whole instruction can have been one.
        let length = if code[pos] {
            sidecar.statements[pos]
        } else {
            0
        };
        if length > 0 && code[pos..pos + length].iter().all(|&is_code| is_code) {
            let mut lines = (target.decode)(&bytes[pos..pos + length], address);
            if lines.len() == 1 {
                let row = Row::decoded(target, lines.remove(0));
                if row.instruction.is_some() {
                    rows.push(row);
                    pos += length;
                    continue;
                }
            }
        }
        let length = length.max(1);
        for (i, &byte) in bytes[pos..pos + length].iter().enumerate() {
            rows.push(Row {
                address: u32::from(origin) + (pos + i) as u32,
                bytes: vec![byte],
                instruction: None,
                text: String::new(),
            });
        }
        pos += length;
    }
    rows
}

impl Row {
    fn decoded(target: &Target, line: isa_disasm::Line) -> Self {
        let instruction = target.sets.iter().find_map(|set| {
            set.instructions.iter().find_map(|insn| {
                insn.forms
                    .iter()
                    .find(|form| {
                        line.bytes.starts_with(form.opcode)
                            && form.len() == line.bytes.len()
                            && line.bytes.ends_with(form.suffix)
                    })
                    .map(|form| (insn, form))
            })
        });
        Self {
            address: line.addr,
            bytes: line.bytes,
            instruction,
            text: line.text,
        }
    }

    fn end(&self) -> u32 {
        self.address + self.bytes.len() as u32
    }

    /// The 16-bit address in the instruction, read from its operand bytes.
    fn address_operand(&self) -> Option<u16> {
        self.word_operand(isa::OperandKind::Address)
    }

    fn word_operand(&self, kind: isa::OperandKind) -> Option<u16> {
        let (_, form) = self.instruction?;
        let operand = form.operands.first()?;
        let at = form.opcode.len();
        (operand.kind == kind && operand.bytes == 2)
            .then(|| u16::from_le_bytes([self.bytes[at], self.bytes[at + 1]]))
    }

    fn relative_target(&self) -> Option<u16> {
        let (_, form) = self.instruction?;
        let operand = form.operands.first()?;
        (operand.kind == isa::OperandKind::RelativePc).then(|| {
            (self.end() as u16).wrapping_add_signed(i16::from(self.bytes[form.opcode.len()] as i8))
        })
    }

    /// Where a direct branch, jump or call goes.
    fn control_target(&self) -> Option<u16> {
        let (insn, form) = self.instruction?;
        if let Some(target) = self.relative_target() {
            return Some(target);
        }
        match insn.mnemonic {
            "JSR" | "JMP" if form.mode == "absolute" => self.address_operand(),
            "JP" | "CALL" => self.address_operand(),
            "RST" => u16::from_str_radix(form.mode, 16).ok(),
            _ => None,
        }
    }

    /// Whether a relative branch crosses the end of the address space.
    fn wraps(&self) -> bool {
        self.relative_target().is_some_and(|target| {
            let displacement = i64::from(*self.bytes.last().expect("a branch has bytes") as i8);
            i64::from(target) != i64::from(self.end()) + displacement
        })
    }
}

/// Let a constant name an address where the program uses it as one.
///
/// A sidecar constant is a value, and nothing says it is an address. A memory
/// operand with that value is the evidence, and two constants with one value
/// leave the choice open, so neither is used.
fn name_constant_addresses(rows: &[Row], sidecar: &mut Sidecar, labels: &mut BTreeMap<u16, Names>) {
    let addressed: BTreeSet<u16> = rows.iter().filter_map(Row::address_operand).collect();
    let mut values: BTreeMap<u16, usize> = BTreeMap::new();
    for &(_, value) in &sidecar.constants {
        *values.entry(value).or_default() += 1;
    }
    for (name, value) in std::mem::take(&mut sidecar.constants) {
        if value >= 0x100
            && values[&value] == 1
            && addressed.contains(&value)
            && !labels.contains_key(&value)
        {
            labels.insert(
                value,
                Names {
                    names: vec![name],
                    from_sidecar: true,
                },
            );
        } else {
            sidecar.constants.push((name, value));
        }
    }
}

/// Name the first instruction in each code run and every direct control-flow
/// destination. A label is not proof of execution.
fn name_targets(
    rows: &[Row],
    image: Range<u32>,
    labels: &mut BTreeMap<u16, Names>,
    used: &mut BTreeSet<String>,
) {
    let mut targets = BTreeSet::new();
    for (index, row) in rows.iter().enumerate() {
        if row.instruction.is_none() {
            continue;
        }
        // A sidecar name inside the instruction is defined from its start.
        if index == 0
            || rows[index - 1].instruction.is_none()
            || inside(labels, row).any(|(_, names)| names.from_sidecar)
        {
            targets.insert(row.address as u16);
        }
        if let Some(target) = row
            .control_target()
            .filter(|&target| image.contains(&u32::from(target)))
        {
            targets.insert(target);
        }
    }
    for target in targets {
        labels
            .entry(target)
            .or_insert_with(|| Names::new(unused(&format!("l_{target:04x}"), used)));
    }
}

/// The names of addresses inside a row, after its first byte.
fn inside<'a>(
    labels: &'a BTreeMap<u16, Names>,
    row: &Row,
) -> impl Iterator<Item = (u32, &'a Names)> {
    let (first, end) = (row.address, row.end());
    labels
        .range((
            std::ops::Bound::Excluded(first as u16),
            std::ops::Bound::Unbounded,
        ))
        .map(|(&address, names)| (u32::from(address), names))
        .take_while(move |&(address, _)| address < end)
}

fn write_source(
    target: &Target,
    options: &RecoveryOptions,
    rows: &[Row],
    image: Range<u32>,
    labels: &BTreeMap<u16, Names>,
    sidecar: &Sidecar,
) -> String {
    let mut out = Writer {
        target,
        source: format!(
            "; Recovered {} source ({}). Unmarked bytes are data.\n",
            target.cpu, target.dialect
        ),
        data: Vec::new(),
    };
    if options.debug.is_some() {
        out.line("; Names come from the program's Debug198x sidecar.");
    }
    if !sidecar.left_out.is_empty() {
        let names: Vec<_> = sidecar.left_out.iter().map(|n| printable(n)).collect();
        out.line(&format!(
            "; Left out, with no fixed 16-bit value: {}",
            names.join(", ")
        ));
    }
    for (name, value) in &sidecar.constants {
        let value = if *value < 0x100 {
            format!("${value:02X}")
        } else {
            format!("${value:04X}")
        };
        out.equate(name, &value);
    }
    for (&address, names) in labels {
        if !image.contains(&u32::from(address)) {
            for name in &names.names {
                out.equate(name, &format!("${address:04X}"));
            }
        }
    }
    out.line("");
    out.line(&format!("{} ${:04X}", target.origin, image.start));
    for row in rows {
        let split = inside(labels, row).any(|(_, names)| !names.from_sidecar);
        let wraps = row.wraps();
        if row.instruction.is_some() && !split && !wraps {
            out.labels(labels, row.address as u16);
            for (address, names) in inside(labels, row) {
                let base = &labels[&(row.address as u16)].names[0].text;
                for name in &names.names {
                    out.equate(name, &format!("{base} + {}", address - row.address));
                }
            }
            out.line(&format!("    {}", render_instruction(row, labels)));
            continue;
        }
        if wraps {
            out.line(&format!(
                "; {} wraps the address space; retain its bytes.",
                row.text
            ));
        }
        if split && row.instruction.is_some() {
            out.line(&format!(
                "; A target splits the instruction at ${:04X}; retain its bytes.",
                row.address
            ));
        }
        for (offset, &byte) in row.bytes.iter().enumerate() {
            out.labels(labels, (row.address + offset as u32) as u16);
            out.byte(byte);
        }
    }
    out.flush();
    out.source
}

/// The source so far, with the data bytes still to share a line.
struct Writer<'a> {
    target: &'a Target,
    source: String,
    data: Vec<u8>,
}

impl Writer<'_> {
    fn line(&mut self, text: &str) {
        self.flush();
        writeln!(self.source, "{text}").expect("string write");
    }

    fn named(&mut self, text: &str, name: &Name) {
        match &name.original {
            Some(original) => self.line(&format!(
                "{text} ; `{}` in the sidecar",
                printable(original)
            )),
            None => self.line(text),
        }
    }

    fn labels(&mut self, labels: &BTreeMap<u16, Names>, address: u16) {
        for name in labels.get(&address).iter().flat_map(|names| &names.names) {
            self.named(&format!("{}:", name.text), name);
        }
    }

    fn equate(&mut self, name: &Name, value: &str) {
        let text = format!("{} {} {value}", name.text, self.target.equate);
        self.named(&text, name);
    }

    fn byte(&mut self, byte: u8) {
        self.data.push(byte);
        if self.data.len() == 8 {
            self.flush();
        }
    }

    fn flush(&mut self) {
        if self.data.is_empty() {
            return;
        }
        let bytes: Vec<_> = self
            .data
            .iter()
            .map(|byte| format!("${byte:02X}"))
            .collect();
        writeln!(self.source, "    {} {}", self.target.byte, bytes.join(", "))
            .expect("string write");
        self.data.clear();
    }
}

fn render_instruction(row: &Row, labels: &BTreeMap<u16, Names>) -> String {
    let target = row.control_target();
    if let Some(address) = target
        .or_else(|| row.address_operand())
        .or_else(|| row.word_operand(isa::OperandKind::Immediate))
        && let Some(names) = labels.get(&address)
        // A low absolute address must keep its written width, and a zero-page
        // forward label would select a different form. Leave those numeric.
        && (address >= 0x100 || target.is_some())
    {
        row.text
            .replace(&format!("${address:04X}"), names.operand(row))
    } else {
        row.text.clone()
    }
}

/// `base`, or `base_2` and so on if it is taken. The result is marked used.
fn unused(base: &str, used: &mut BTreeSet<String>) -> String {
    let mut name = base.to_string();
    let mut suffix = 2;
    while !used.insert(name.clone()) {
        name = format!("{base}_{suffix}");
        suffix += 1;
    }
    name
}

/// A sidecar's text, safe to put in a comment.
fn printable(text: &str) -> String {
    text.escape_debug().to_string()
}

fn error(message: impl Into<String>) -> AsmError {
    AsmError::new(0, message)
}

fn identifier(name: &str) -> bool {
    let mut chars = name.bytes();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

/// Ask ACME's own front end, since a register name such as `a` is an
/// identifier that means something else in an operand.
fn acme_allows(name: &str) -> bool {
    let source = format!(
        "* = $1234\n{name}:\n JMP {name}\n JMP ({name})\n ASL {name}\n LDA {name},X\n BNE {name}\n"
    );
    let bytes = [
        0x4C, 0x34, 0x12, 0x6C, 0x34, 0x12, 0x0E, 0x34, 0x12, 0xBD, 0x34, 0x12, 0xD0, 0xF2,
    ];
    crate::assemble_acme(&source).is_ok_and(|result| result.bytes == bytes)
        && crate::assemble_acme(&format!("* = $1234\n{name} = $12\n !byte {name}\n"))
            .is_ok_and(|result| result.bytes == [0x12])
}

/// Ask PasmoNext's own front end, since register and condition names are
/// identifiers too.
fn pasmonext_allows(name: &str) -> bool {
    let source = format!(
        " ORG $1234\n{name}:\n JP {name}\n LD HL,{name}\n LD A,({name})\n LD BC,({name})\n JR {name}\n"
    );
    let bytes = [
        0xC3, 0x34, 0x12, 0x21, 0x34, 0x12, 0x3A, 0x34, 0x12, 0xED, 0x4B, 0x34, 0x12, 0x18, 0xF1,
    ];
    crate::assemble_pasmonext(&source).is_ok_and(|result| result.bytes == bytes)
        && crate::assemble_pasmonext(&format!(" ORG $1234\n{name} EQU $12\n DEFB {name}\n"))
            .is_ok_and(|result| result.bytes == [0x12])
}
