//! ACME source, read by Lang198x's `lang198x-acme`.
//!
//! The crate runs a program as ACME 0.97 does: it reads the source again until
//! every symbol is known, and says what the last pass wrote. This module gives
//! it what it does not have, the opcodes and the files, and turns what it says
//! into the engine's statements. Each value in them is a number by then, so
//! the engine only places the bytes and records where they came from.
//!
//! The formatter and `convert` still use the reader in [`super::acme`].

use std::collections::{HashMap, HashSet};

use lang198x_acme::run::{
    Chunk, Event, File, FileRequest, Format, Host, Instruction, Location, Message, Program, Runner,
    Severity, Zone,
};
use lang198x_acme::syntax::TextRange;
use lang198x_acme::value::{Amount, Number};
use lang198x_acme::{Cpu, Mode, Profile, Value};

use crate::contract::Code;
use crate::dialect::Dialect;
use crate::directives::{Category, Directive, Pattern};
use crate::engine::{AsmError, Expr, Operation, OutputFormat, Piece, Statement, Warning};
use crate::source::{SourceLoader, SourceMap};
use crate::span::{ExpansionFrame, FileId, Span};

/// The ACME dialect for assembly.
pub(crate) struct AcmeWalk;

impl Dialect for AcmeWalk {
    fn cycle_coverage(&self) -> crate::dialect::CycleCoverage {
        crate::dialect::CycleCoverage::Full
    }

    fn instruction_set(&self) -> &'static isa::InstructionSet {
        &isa::mos6502::SET
    }

    fn requires_explicit_origin(&self) -> bool {
        true
    }

    fn org_starts_address_run(&self) -> bool {
        true
    }

    fn later_run_overwrites(&self) -> bool {
        true
    }

    /// ACME says this itself, unless `!nowarn` or a word such as `overlay`
    /// tells it not to.
    fn warns_of_overlaps(&self) -> bool {
        false
    }

    /// ACME writes from the lowest *written* address to the highest, so a
    /// `!skip` at either end is absent rather than filled.
    fn trims_trailing_gap(&self) -> bool {
        true
    }

    /// ACME reads source as bytes, and copies a string's bytes as they are.
    fn reads_bytes(&self) -> bool {
        true
    }

    fn equ_label_colon(&self) -> bool {
        false
    }

    fn parse(&self, source: &str) -> Result<Vec<Statement>, AsmError> {
        self.parse_warned(source).map(|(statements, _)| statements)
    }

    fn parse_warned(&self, source: &str) -> Result<(Vec<Statement>, Vec<Warning>), AsmError> {
        run(&mut SourceMap::new("input", source), None)
    }

    fn parse_multi_warned(
        &self,
        map: &mut SourceMap,
        loader: &dyn SourceLoader,
    ) -> Result<(Vec<Statement>, Vec<Warning>), AsmError> {
        run(map, Some(loader))
    }
}

fn run(
    map: &mut SourceMap,
    loader: Option<&dyn SourceLoader>,
) -> Result<(Vec<Statement>, Vec<Warning>), AsmError> {
    let root = FileId(0);
    let name = map.path(root).unwrap_or_default().to_owned();
    let source = map.bytes(root).map_or_else(
        || map.contents(root).unwrap_or_default().as_bytes().to_vec(),
        <[u8]>::to_vec,
    );
    let mut files = Files {
        map,
        loader,
        ids: HashMap::from([(name.clone(), root)]),
        lines: HashMap::new(),
        failures: Vec::new(),
    };
    let program = Runner::new(Profile::ACME_0_97).run(&name, &source, &mut files);
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    for message in program.messages() {
        match message.severity() {
            Severity::Note => warnings.push(files.warning(message, true)),
            Severity::Warning => warnings.push(files.warning(message, false)),
            _ => errors.push(files.error(message)),
        }
    }
    if let Some(error) = AsmError::gather(errors) {
        return Err(error);
    }
    if !program.is_accepted() {
        return Err(AsmError::new(0, "ACME refuses this program"));
    }
    let mut lowering = Lowering {
        files,
        statements: Vec::new(),
        address: None,
        offset: 0,
        names: HashSet::new(),
    };
    lowering.program(&program);
    Ok((lowering.statements, warnings))
}

/// The files of a program, and where a place in one is.
struct Files<'a> {
    map: &'a mut SourceMap,
    /// `None` when the caller gave one source and nothing to load others with.
    loader: Option<&'a dyn SourceLoader>,
    ids: HashMap<String, FileId>,
    /// Where each line of a file starts.
    lines: HashMap<u32, Vec<usize>>,
    /// Why a file could not be read, by what asked for it.
    failures: Vec<(FileId, TextRange, String)>,
}

impl Host for Files<'_> {
    fn opcode(&mut self, one: &Instruction<'_>) -> Option<Vec<u8>> {
        if is_empty_wdm(one) {
            return Some(vec![0x42]);
        }
        form(one).map(|form| form.row.opcode.to_vec())
    }

    fn read(&mut self, request: &FileRequest<'_>) -> Option<File> {
        let from = self.id(request.from());
        let line = self.position(from, request.range().start().to_usize()).0;
        match self.load(request, from, line) {
            Ok(file) => Some(file),
            Err(why) => {
                self.failures.push((from, request.range(), why));
                None
            }
        }
    }
}

impl Files<'_> {
    fn load(&mut self, request: &FileRequest<'_>, from: FileId, line: u32) -> Result<File, String> {
        let name = request.name();
        let Some(loader) = self.loader else {
            let what = self.word(from, request.range());
            return Err(format!(
                "cannot resolve `{what} \"{name}\"` here — the single-source API assembles one \
                 file; use the multi-file entry point (the CLI resolves files automatically)"
            ));
        };
        if !request.is_source() {
            let from = self.map.path(from).map(str::to_owned);
            return loader
                .load_binary(name, from.as_deref())
                .map(|bytes| File::new(name, bytes))
                .map_err(|why| why.to_string());
        }
        let id = self
            .map
            .load(loader, name, from, line)
            .map_err(|why| why.to_string())?;
        let path = self.map.path(id).unwrap_or(name).to_owned();
        self.ids.insert(path.clone(), id);
        let bytes = self.map.bytes(id).map_or_else(
            || self.map.contents(id).unwrap_or_default().as_bytes(),
            |bytes| bytes,
        );
        Ok(File::new(path, bytes))
    }

    fn id(&self, name: &str) -> FileId {
        self.ids.get(name).copied().unwrap_or_default()
    }

    /// The line and the byte column of a place in a file, both from 1.
    fn position(&mut self, file: FileId, at: usize) -> (u32, u32) {
        let map = &self.map;
        let starts = self
            .lines
            .entry(file.0)
            .or_insert_with(|| line_starts(map.contents(file).unwrap_or_default()));
        let line = starts.partition_point(|&start| start <= at).max(1);
        let start = starts.get(line - 1).copied().unwrap_or(0);
        let number = |value: usize| u32::try_from(value).unwrap_or(u32::MAX);
        (number(line), number(at.saturating_sub(start) + 1))
    }

    /// The name of the pseudo opcode at a place.
    fn word(&self, file: FileId, range: TextRange) -> &str {
        let text = self.text(file, range);
        let end = text
            .get(1..)
            .and_then(|rest| rest.find(|c: char| !c.is_ascii_alphanumeric()));
        end.and_then(|end| text.get(..=end)).unwrap_or(text)
    }

    fn text(&self, file: FileId, range: TextRange) -> &str {
        self.map
            .contents(file)
            .and_then(|text| text.get(range.start().to_usize()..range.end().to_usize()))
            .unwrap_or_default()
    }

    fn span(&mut self, location: &Location) -> Span {
        let file = self.id(location.file());
        let (line, column) = self.position(file, location.range().start().to_usize());
        Span::in_file(file, line, column)
    }

    /// Whether `next` is more data from the line that wrote `size` bytes from
    /// `first` on.
    fn follows(&mut self, first: &Chunk, size: usize, next: &Chunk) -> bool {
        let is_data = first.instruction().is_none() && next.instruction().is_none();
        is_data
            && next.address() as usize == first.address() as usize + size
            && next.location().macro_use() == first.location().macro_use()
            && self.is_padding(next.location()) == self.is_padding(first.location())
            && {
                let (first, next) = (self.span(first.location()), self.span(next.location()));
                (first.file, first.line) == (next.file, next.line)
            }
    }

    /// Whether a place is an `!align`, whose bytes only fill a gap.
    fn is_padding(&self, location: &Location) -> bool {
        self.word(self.id(location.file()), location.range())
            .eq_ignore_ascii_case("!align")
    }

    /// Where the source as written asks for this: in a macro, where it is used.
    fn written(&mut self, location: &Location) -> Span {
        let mut outer = location;
        while let Some(place) = outer.called_from() {
            outer = place;
        }
        self.span(outer)
    }

    fn error(&mut self, message: &Message) -> AsmError {
        let unsupported = message.severity() == Severity::Unsupported;
        let Some(location) = message.location() else {
            let error = AsmError::new(0, message.text());
            return if unsupported {
                error.with_code(Code::UnsupportedFeature)
            } else {
                error
            };
        };
        let mut span = self.written(location);
        let mut uses = location.macro_use();
        while let Some(one) = uses {
            let definition = self.span(one.definition());
            let place = self.span(one.location());
            span.expansion_frames
                .push(ExpansionFrame::new(one.name(), Some(definition), place));
            uses = one.location().macro_use();
        }
        let file = self.id(location.file());
        let why = self
            .failures
            .iter()
            .find(|(from, range, _)| (*from, *range) == (file, location.range()))
            .map(|(_, _, why)| why.clone());
        let is_missing = why.is_some();
        if location.macro_use().is_none() {
            let text = self.text(file, location.range());
            let start = location.range().start().to_usize();
            if is_missing {
                // Point at the name of the file.
                let name = text.find(['"', '<']).unwrap_or(0);
                span.col += u32::try_from(name).unwrap_or(0);
            } else if self
                .map
                .contents(file)
                .is_some_and(|all| all.get(..start).is_some_and(|before| before.ends_with('#')))
            {
                // The `#` is a part of the operand.
                span.col -= 1;
            }
        }
        let error = AsmError::at(span, why.unwrap_or_else(|| message.text().to_owned()));
        if unsupported {
            error.with_code(Code::UnsupportedFeature)
        } else if !is_missing && message.text().starts_with("The target of this branch is") {
            error.with_code(Code::BranchOutOfRange)
        } else {
            error
        }
    }

    fn warning(&mut self, message: &Message, is_note: bool) -> Warning {
        let place = message.location().map(|location| self.written(location));
        let (line, file) = place.map_or((0, FileId(0)), |at| (at.line as usize, at.file));
        if is_note {
            Warning::note(line, message.text()).in_file(file)
        } else {
            Warning::new(line, message.text()).in_file(file)
        }
    }
}

/// Where each line starts. ACME ends one at a line feed, a carriage return, or
/// both.
fn line_starts(text: &str) -> Vec<usize> {
    let bytes = text.as_bytes();
    std::iter::once(0)
        .chain(
            bytes
                .iter()
                .enumerate()
                .filter(|&(at, &byte)| {
                    byte == b'\n' || (byte == b'\r' && bytes.get(at + 1) != Some(&b'\n'))
                })
                .map(|(at, _)| at + 1),
        )
        .collect()
}

/// Turns what a program does into statements.
struct Lowering<'a> {
    files: Files<'a>,
    statements: Vec<Statement>,
    /// Where the next byte goes, once `*=` has said.
    address: Option<i64>,
    /// How far the address that the program sees is from it, in `!pseudopc`.
    offset: i64,
    /// The names that have a statement.
    names: HashSet<String>,
}

impl Lowering<'_> {
    fn program(&mut self, program: &Program) {
        let start = Span::in_file(FileId(0), 1, 1);
        let range = i64::from(program.range().start)..i64::from(program.range().end);
        if program.empty_byte() != 0 {
            self.push(&start, None, Operation::InitMem(program.empty_byte()));
        }
        self.edges(program, &range, &start);
        let mut events = program.events().peekable();
        while let Some(event) = events.next() {
            match event {
                Event::Write(chunk) => {
                    // The runner writes each value on its own. The bytes of one
                    // statement are one piece of data.
                    let mut bytes = chunk.bytes().to_vec();
                    while let Some(Event::Write(next)) = events.next_if(|event| {
                        matches!(event, Event::Write(next)
                            if self.files.follows(chunk, bytes.len(), next))
                    }) {
                        bytes.extend_from_slice(next.bytes());
                    }
                    self.write(chunk, bytes, &range);
                }
                Event::Skip(skip) => {
                    let at = self.files.written(skip.location());
                    let size = i64::from(skip.size());
                    self.go_to(&at, skip.address().into(), skip.program_counter().into());
                    self.push(&at, None, Operation::Reserve(skip.size() as usize));
                    self.address = Some(i64::from(skip.address()) + size);
                }
                Event::Define(one) => {
                    let Value::Number(number) = one.value() else {
                        continue;
                    };
                    let Some(value) = whole(number) else { continue };
                    let name = full_name(one.name(), one.zone());
                    if !self.names.insert(name.clone()) {
                        continue;
                    }
                    let at = self.files.written(one.location());
                    match one.address() {
                        Some(address) => {
                            self.go_to(&at, address.into(), value);
                            self.statement(&at, Some(name), None, None);
                        }
                        None => {
                            self.push(&at, Some(name), Operation::Equ(Expr::Num(value)));
                        }
                    }
                }
                _ => {}
            }
        }
        self.other_symbols(program, &start);
        if let Some(file) = program.output_file() {
            let format = match file.format() {
                Format::Plain => OutputFormat::Plain,
                Format::Apple => OutputFormat::Apple,
                _ => OutputFormat::Cbm,
            };
            let request = Operation::RequestOutput {
                path: file.name().to_owned(),
                format,
                defaulted_format: false,
            };
            self.push(&start, None, request);
        }
        if let Some(path) = program.symbol_list() {
            let path = path.to_owned();
            self.push(&start, None, Operation::RequestSymbols { path });
        }
    }

    /// Makes the file as long as `!outfilestart` and `!outfilelimit` say, where
    /// the program writes nothing at its ends.
    fn edges(&mut self, program: &Program, range: &std::ops::Range<i64>, at: &Span) {
        if range.is_empty() {
            return;
        }
        for edge in [range.start, range.end - 1] {
            let is_written = program.chunks().iter().any(|chunk| {
                let start = i64::from(chunk.address());
                (start..start + chunk.bytes().len() as i64).contains(&edge)
            });
            if !is_written {
                self.go_to(at, edge, edge);
                self.push(
                    at,
                    None,
                    Operation::Fill {
                        count: Expr::Num(1),
                        value: program.empty_byte(),
                    },
                );
                self.address = Some(edge + 1);
            }
        }
    }

    /// The symbols that the last pass gives no lasting value: those that can
    /// change, and those that `!ifndef` defines in the first pass alone. ACME's
    /// symbol list has them too, with the value they have at the end.
    fn other_symbols(&mut self, program: &Program, at: &Span) {
        let left: Vec<(String, i64)> = program
            .symbols()
            .iter()
            .filter(|one| !one.name().starts_with(['+', '-']) && !self.names.contains(one.name()))
            .filter_map(|one| match one.value() {
                Value::Number(number) => Some((one.name().to_owned(), whole(number)?)),
                _ => None,
            })
            .collect();
        if !left.is_empty() {
            self.push(at, None, Operation::DefineSymbols(left));
        }
    }

    fn write(&mut self, chunk: &Chunk, bytes: Vec<u8>, range: &std::ops::Range<i64>) {
        let at = self.files.written(chunk.location());
        let (start, seen) = (
            i64::from(chunk.address()),
            i64::from(chunk.program_counter()),
        );
        let end = start + bytes.len() as i64;
        // The file can start after the first byte, or stop before the last one.
        let kept = start.max(range.start)..end.min(range.end);
        if kept.is_empty() {
            return;
        }
        let is_whole = kept == (start..end);
        self.go_to(&at, kept.start, seen + kept.start - start);
        self.address = Some(kept.end);
        if is_whole && let Some(one) = chunk.instruction() {
            return self.instruction(&at, one, &bytes, seen);
        }
        let bytes = bytes[(kept.start - start) as usize..(kept.end - start) as usize].to_vec();
        let operation = match bytes.first() {
            Some(&value) if self.files.is_padding(chunk.location()) => Operation::Fill {
                count: Expr::Num(bytes.len() as i64),
                value,
            },
            _ => Operation::Binary(bytes),
        };
        self.push(&at, None, operation);
    }

    /// An instruction goes to the engine by its form, which has the timing.
    fn instruction(&mut self, at: &Span, one: &Instruction<'_>, bytes: &[u8], seen: i64) {
        let found = form(one).and_then(|form| Some((form, form.mask(bytes)?)));
        let Some((form, mask)) = found else {
            let pieces = bytes.iter().copied().map(Piece::Lit).collect();
            return self.push(at, None, Operation::ComputedInstruction(pieces));
        };
        let plain: Vec<u8> = bytes.iter().map(|byte| byte ^ mask).collect();
        let operation = Operation::Instruction {
            mnemonic: form.mnemonic.to_owned(),
            mode: form.row.mode,
            operands: form.operands(&plain, seen),
        };
        self.statement(at, None, Some(operation), Some((form.extension, mask)));
    }

    /// Makes the next statement start at `address`, and look as if it is at
    /// `seen`.
    fn go_to(&mut self, at: &Span, address: i64, seen: i64) {
        let is_there = self.address == Some(address);
        if self.offset != 0 && (!is_there || seen - address != self.offset) {
            self.push(at, None, Operation::PseudoPc(None));
            self.offset = 0;
        }
        if !is_there {
            self.push(at, None, Operation::Org(Expr::Num(address)));
            self.address = Some(address);
        }
        if seen - address != self.offset {
            self.push(at, None, Operation::PseudoPc(Some(Expr::Num(seen))));
            self.offset = seen - address;
        }
    }

    fn push(&mut self, at: &Span, label: Option<String>, operation: Operation) {
        self.statement(at, label, Some(operation), None);
    }

    fn statement(
        &mut self,
        at: &Span,
        label: Option<String>,
        op: Option<Operation>,
        instruction: Option<(Option<&'static isa::InstructionSet>, u8)>,
    ) {
        let (extension_set, xor_mask) = instruction.unwrap_or((None, 0));
        self.statements.push(Statement {
            line: at.line as usize,
            file: at.file,
            label,
            op,
            operand_span: None,
            xor_mask,
            instruction_set: Some(&isa::mos6502::SET),
            extension_set,
        });
    }
}

/// The value of a number without a fraction.
fn whole(number: &Number) -> Option<i64> {
    match number.amount() {
        Amount::Integer(value) => Some(value.into()),
        _ => None,
    }
}

/// The name a symbol has in Asm198x's results, where a name with a `.` or `@`
/// also has its zone.
fn full_name(name: &str, zone: Option<&Zone>) -> String {
    match zone {
        Some(zone) if zone.number() > 0 => {
            format!(
                "{}@{}{name}",
                zone.title().unwrap_or_default(),
                zone.number()
            )
        }
        _ => name.to_owned(),
    }
}

/// The instructions that a processor has beside the 6502's.
fn extension(cpu: Cpu) -> Option<&'static isa::InstructionSet> {
    Some(match cpu {
        Cpu::Nmos6502 => &isa::nmos6502_undocumented::SET,
        Cpu::C64Dtv2 => &isa::c64dtv2::SET,
        Cpu::Cmos65C02 => &isa::mos65c02::SET,
        Cpu::R65C02 => &isa::mos65c02::ROCKWELL_SET,
        Cpu::W65C02 => &isa::mos65c02::WDC_SET,
        Cpu::W65816 => &isa::mos65816::SET,
        Cpu::Csg65CE02 => &isa::csg65ce02::SET,
        Cpu::Csg4502 => &isa::csg65ce02::CSG4502_SET,
        Cpu::Mega65 => &isa::mega45gs02::SET,
        _ => return None,
    })
}

/// ACME lets a `wdm` have no operand, which its data sheet does not.
fn is_empty_wdm(one: &Instruction<'_>) -> bool {
    (one.name(), one.operand_size()) == ("wdm", 0)
}

/// A row of an instruction set.
#[derive(Clone, Copy)]
struct Form {
    mnemonic: &'static str,
    row: &'static isa::Form,
    extension: Option<&'static isa::InstructionSet>,
}

/// Finds what the instruction sets call an instruction of ACME.
fn form(one: &Instruction<'_>) -> Option<Form> {
    let size = one.operand_size();
    let name = match (one.name(), size) {
        ("alr", _) => "ASR".to_owned(),
        ("cpq", _) => "CMPQ".to_owned(),
        ("jsr", 3) => "JSL".to_owned(),
        (name, _) => name.to_ascii_uppercase(),
    };
    let extension = extension(one.cpu());
    [Some(&isa::mos6502::SET), extension]
        .into_iter()
        .flatten()
        .find_map(|set| {
            modes(one.mode(), size).iter().find_map(|mode| {
                set.instructions
                    .iter()
                    .filter(|row| row.mnemonic == name)
                    .find_map(|row| {
                        Some(Form {
                            mnemonic: row.mnemonic,
                            row: row.form(mode)?,
                            extension,
                        })
                    })
            })
        })
}

/// The names that the instruction sets have for one of ACME's modes.
fn modes(mode: Option<Mode>, size: usize) -> &'static [&'static str] {
    match (mode, size) {
        (None, 0) => &["implied"],
        (None, 1) => &["relative", "zeropage"],
        (None, 2) => &["relative16", "zeropage,relative", "block-move"],
        (Some(Mode::Implied), 0) => &["accumulator", "implied"],
        (Some(Mode::Immediate), 1) => &["immediate", "signature"],
        (Some(Mode::Immediate), 2) => &["immediate16"],
        (Some(Mode::Absolute), 1) => &["zeropage", "signature"],
        (Some(Mode::Absolute), 2) => &["absolute"],
        (Some(Mode::Absolute), 3) => &["long"],
        (Some(Mode::AbsoluteX), 1) => &["zeropage,x"],
        (Some(Mode::AbsoluteX), 2) => &["absolute,x"],
        (Some(Mode::AbsoluteX), 3) => &["long,x"],
        (Some(Mode::AbsoluteY), 1) => &["zeropage,y"],
        (Some(Mode::AbsoluteY), 2) => &["absolute,y"],
        (Some(Mode::Stack), 1) => &["stack,s"],
        (Some(Mode::Indirect), 1) => &["(indirect)"],
        (Some(Mode::Indirect), 2) => &["indirect"],
        (Some(Mode::IndirectX), 1) => &["(indirect,x)"],
        (Some(Mode::IndirectX), 2) => &["(absolute,x)"],
        (Some(Mode::IndirectY), 1) => &["(indirect),y"],
        (Some(Mode::IndirectZ), 1) => &["(indirect),z"],
        (Some(Mode::StackIndirectY), 1) => &["(stack,s),y", "(stack-indirect),y"],
        (Some(Mode::Long), 1) => &["[indirect]"],
        (Some(Mode::Long), 2) => &["[absolute]"],
        (Some(Mode::LongY), 1) => &["[indirect],y"],
        (Some(Mode::LongZ), 1) => &["[indirect],z"],
        _ => &[],
    }
}

impl Form {
    /// What `!xor` did to the bytes, if they are this form.
    fn mask(&self, bytes: &[u8]) -> Option<u8> {
        let mask = bytes.first()? ^ self.row.opcode.first()?;
        let is_same = bytes.len() == self.row.len()
            && self
                .row
                .opcode
                .iter()
                .zip(bytes)
                .all(|(opcode, byte)| opcode ^ mask == *byte);
        is_same.then_some(mask)
    }

    /// The operands' values. A branch has its target.
    fn operands(&self, bytes: &[u8], seen: i64) -> Vec<Expr> {
        let next = seen + bytes.len() as i64;
        let mut rest = bytes.get(self.row.opcode.len()..).unwrap_or_default();
        self.row
            .operands
            .iter()
            .map(|slot| {
                let (value, others) = rest.split_at(usize::from(slot.bytes).min(rest.len()));
                rest = others;
                let number = value
                    .iter()
                    .rev()
                    .fold(0, |number, byte| number << 8 | i64::from(*byte));
                Expr::Num(if slot.kind == isa::OperandKind::RelativePc {
                    let limit = 1 << (8 * value.len());
                    next + number - if number * 2 >= limit { limit } else { 0 }
                } else {
                    number
                })
            })
            .collect()
    }
}

const fn accepted(id: &'static str, names: &'static [&'static str]) -> Directive {
    Directive {
        id,
        pattern: Pattern::Sigilled {
            sigil: '!',
            names,
            required: true,
        },
        category: Category::Operation,
    }
}

const fn retired(
    id: &'static str,
    names: &'static [&'static str],
    rule: &'static str,
) -> Directive {
    Directive {
        category: Category::RefusedByReference(rule),
        ..accepted(id, names)
    }
}

/// The pseudo opcodes that the assembler takes and the formatter's older reader
/// does not know by all their names.
pub(crate) const DIRECTIVES: &[Directive] = &[
    accepted("bytes", &["byte", "byt", "by", "8", "08"]),
    accepted(
        "sized",
        &["24", "32", "be16", "be24", "be32", "le16", "le24", "le32"],
    ),
    accepted("text", &["text", "txt", "tx"]),
    accepted("hex", &["hex", "h"]),
    accepted("register-width", &["as", "al", "rs", "rl"]),
    accepted("symbol-list", &["symbollist", "sl"]),
    accepted("diagnose", &["error", "serious", "warn", "info", "debug"]),
    accepted("leave", &["break", "continue", "return"]),
    accepted("nowarn", &["nowarn"]),
    accepted(
        "output-range",
        &["outfilestart", "outfilestop", "outfilelimit"],
    ),
    retired(
        "obsolete-cbm",
        &["cbm"],
        "ACME 0.97 has `!ct pet` in place of this",
    ),
    retired(
        "obsolete-subzone",
        &["subzone", "sz"],
        "ACME 0.97 has `!zone` in place of this",
    ),
    retired(
        "obsolete-realpc",
        &["realpc"],
        "ACME 0.97 has no `!realpc`, because `!pseudopc` needs a block",
    ),
];
