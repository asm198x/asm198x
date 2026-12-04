//! SjASMPlus 1.24.0 through Lang198x's Z80 front end, as a second path.
//!
//! `lang198x-z80-asm`'s SjASMPlus runner reads the source a piece at a time,
//! as SjASMPlus does, and runs its defines, conditionals, macros and repeats;
//! its lowering turns each line into statements. This walk does what that
//! crate leaves to an assembler: SjASMPlus's three passes, its symbols and
//! the address, kept with [`next_pc`] so sizes have one source. The engine
//! then assembles the last pass's statements.
//!
//! This is step 5 of Lang198x's SjASMPlus plan
//! (`docs/plans/2026-12-01-sjasmplus-lowering-and-walk.md` in
//! `lang198x/z80-asm`). Lowering is still PasmoNext's, so much of SjASMPlus
//! stops here with an error that names this path; the gate in
//! `tests/sjasmplus_lang198x.rs` names each verdict that differs, and each
//! later step shrinks that list. The shared Z80 core stays the default.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use lang198x_z80_asm::Profile;
use lang198x_z80_asm::ast::Expr as SourceExpr;
use lang198x_z80_asm::expand::sjasmplus::{Defines, Evaluated, GlobalDevice, Host, Names, Runner};
use lang198x_z80_asm::expand::{ActiveLine, Location};
use lang198x_z80_asm::lower::{self, Cpu, Known};
use lang198x_z80_asm::syntax::{self, DiagnosticKind};

use crate::engine::{AsmError, BinOp, Expr, Operation, Statement, Warning, next_pc};
use crate::source::{SourceLoader, SourceMap};
use crate::span::{ExpansionFrame, FileId, Span};

/// The name the root file has in the front end's own table.
const ROOT: &str = "<source>";

/// SjASMPlus always makes three passes, and the last one's output is the
/// program: `decisions/forward-conditions-and-passes.md`.
const PASSES: u8 = 3;

/// What this path says where it has not caught up with SjASMPlus.
const NOT_YET: &str = "(Lang198x's SjASMPlus front end)";

/// What a walk gives: the statements, the warnings, and each file and line
/// where SjASMPlus's `OPT --syntax=w` makes a warning an error.
type Walked = (Vec<Statement>, Vec<Warning>, HashSet<(u32, usize)>);

/// Statements for a single source, with no includes. `raw` is whether the
/// caller writes the file SjASMPlus's `--raw` names.
pub(crate) fn statements(source: &str, z80n: bool, raw: bool) -> Result<Walked, AsmError> {
    Walk::new(z80n, raw).run(source, &mut |_| None, &mut |_| None)
}

/// Statements for the program whose root `map` holds, reading the files it
/// includes or `INCBIN`s through `loader`. The runner opens an include as
/// it runs, in each pass, so a file is registered in `map` the first time
/// and found there after.
pub(crate) fn statements_multi(
    map: &mut SourceMap,
    loader: &dyn SourceLoader,
    z80n: bool,
    raw: bool,
) -> Result<Walked, AsmError> {
    let root = map.contents(FileId(0)).unwrap_or_default().to_owned();
    let walk = Walk::new(z80n, raw);
    let files = Rc::clone(&walk.files);
    let mut load = |path: &str| {
        let id = map.load(loader, path, FileId(0), 0).ok()?;
        files.borrow_mut().insert(path.to_owned(), id);
        map.contents(id).map(str::to_owned)
    };
    let mut binaries = |name: &str| loader.load_binary(name, None).ok();
    walk.run(&root, &mut load, &mut binaries)
}

/// A file the runner reads, by the path it opened it at.
type Load<'a> = &'a mut dyn FnMut(&str) -> Option<String>;

/// A binary file `INCBIN` reads, by name.
type Binaries<'a> = &'a mut dyn FnMut(&str) -> Option<Vec<u8>>;

/// How a symbol was defined.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    /// A label or `EQU`: once a pass.
    Fixed,
    /// `DEFL` or `=`: again and again.
    Defl,
}

#[derive(Clone, Copy, Debug)]
struct Symbol {
    value: i64,
    kind: Kind,
    /// The pass that last defined it.
    pass: u8,
}

struct Walk {
    profile: Profile,
    cpu: Cpu,
    set: &'static isa::InstructionSet,
    ext: Option<&'static isa::InstructionSet>,
    pass: u8,
    /// Every name defined so far, kept from pass to pass as SjASMPlus keeps
    /// its label table.
    symbols: HashMap<String, Symbol>,
    /// The address, which SjASMPlus keeps in 16 bits.
    pc: i64,
    /// The file each path the runner opened is in the source map, which
    /// the root, `ROOT`, is not: it is file 0.
    files: Rc<RefCell<HashMap<String, FileId>>>,
    /// The warnings SjASMPlus gives before its last pass only, as its
    /// `W_EARLY` ones, from the passes so far, in order.
    early: Vec<Warning>,
    /// Whether the caller writes the file SjASMPlus's `--raw` names. With no
    /// output file open, SjASMPlus has none for an `ORG` jump to skip bytes
    /// in, and does not warn of one.
    raw: bool,
    /// Whether this pass has put a byte in the output yet, as
    /// `DidWriteOutputByte` asks with `--raw`.
    written: bool,
    /// The warnings the walk itself has given for the line being applied.
    noted: Vec<Note>,
    /// Whether a device is set, which keeps the address in its 64K.
    in_device: bool,
    /// Whether the address has gone past $FFFF since it was last below,
    /// which SjASMPlus warns of once each time.
    past_limit: bool,
    /// The device a pass that ran one `DEVICE` line only sets before the
    /// next begins, with the device's description from that line.
    global: Option<(GlobalDevice, Box<Operation>)>,
    /// This pass's first `DEVICE` operation.
    first_device: Option<Operation>,
    /// The warnings SjASMPlus gives once an assembly already given.
    once: HashSet<String>,
    /// Each file and line where a warning is an error, under
    /// `OPT --syntax=w`.
    strict: HashSet<(u32, usize)>,
    /// What the runner says the names in the expression it asks for next
    /// are read under.
    names: Option<Names>,
}

/// A warning the walk gives about a line itself.
enum Note {
    /// One with a name, which the line's `-ok` comment may silence.
    Named(lower::Warning),
    /// One SjASMPlus gives without a name, as worded.
    Text(String),
}

impl Walk {
    fn new(z80n: bool, raw: bool) -> Self {
        let profile = if z80n {
            Profile::SJASMPLUS_1_24_0.with_zxnext()
        } else {
            Profile::SJASMPLUS_1_24_0
        };
        Self {
            profile,
            cpu: if z80n { Cpu::Z80N } else { Cpu::Z80 },
            set: &isa::z80::SET,
            ext: z80n.then_some(&isa::z80::NEXT),
            pass: 1,
            symbols: HashMap::new(),
            pc: 0,
            files: Rc::default(),
            early: Vec::new(),
            raw,
            written: false,
            noted: Vec::new(),
            in_device: false,
            past_limit: false,
            global: None,
            first_device: None,
            once: HashSet::new(),
            strict: HashSet::new(),
            names: None,
        }
    }

    /// The three passes; the last one's statements are the program.
    fn run(
        mut self,
        source: &str,
        load: Load<'_>,
        binaries: Binaries<'_>,
    ) -> Result<Walked, AsmError> {
        let mut out = (Vec::new(), Vec::new());
        for pass in 1..=PASSES {
            self.pass = pass;
            let last = pass == PASSES;
            self.pass_over(source, &mut *load, &mut *binaries, last.then_some(&mut out))?;
        }
        // The early warnings were shown first, in the passes before.
        let mut warnings = std::mem::take(&mut self.early);
        warnings.append(&mut out.1);
        Ok((out.0, warnings, std::mem::take(&mut self.strict)))
    }

    fn last(&self) -> bool {
        self.pass == PASSES
    }

    /// One pass over `source`. `out` collects the statements on the last.
    fn pass_over(
        &mut self,
        source: &str,
        load: Load<'_>,
        binaries: Binaries<'_>,
        mut out: Option<&mut (Vec<Statement>, Vec<Warning>)>,
    ) -> Result<(), AsmError> {
        self.pc = 0;
        self.written = false;
        self.in_device = false;
        self.past_limit = false;
        let mut runner = Runner::new(
            ROOT,
            source,
            Vec::new(),
            load,
            self.profile,
            Defines::predefined(u32::from(self.pass), 0, 0),
        )
        .map_err(|error| AsmError::new(0, error.to_string()))?;
        self.first_device = None;
        self.once.clear();
        // A lone `DEVICE` in the pass before sets the device before this
        // one begins, so every line is assembled for it.
        if let Some((device, op)) = self.global.take() {
            runner.set_global_device(device);
            self.in_device = true;
            if let Some((statements, _)) = out.as_deref_mut() {
                statements.push(statement(&Span::in_file(FileId(0), 0, 0), None, Some(*op)));
            }
        }
        loop {
            let line = runner.next_line(self);
            self.check(&runner)?;
            // The runner's warnings, for what it read to reach this line,
            // come before the line's own. An early one is kept from the
            // passes before the last, any other from the last.
            let strict = runner.warnings_are_errors();
            for (at, given) in runner.take_warnings() {
                let last = self.last();
                if given.is_early() == last {
                    continue;
                }
                let span = at.map(|at| locate(&runner, &self.files.borrow(), at));
                let mut warning = Warning::new(
                    span.as_ref().map_or(0, |span| span.line as usize),
                    given.message(),
                );
                if let Some(span) = span {
                    warning.file = span.file;
                }
                if strict {
                    self.strict.insert((warning.file.0, warning.line));
                }
                match out.as_deref_mut() {
                    Some((_, warnings)) if last => warnings.push(warning),
                    _ => self.early.push(warning),
                }
            }
            let Some(line) = line else {
                self.global = runner
                    .global_device()
                    .zip(self.first_device.take().map(Box::new));
                return Ok(());
            };
            let at = place(&runner, &self.files.borrow(), &line);
            if self.last() && line.warnings_are_errors() {
                self.strict.insert((at.file.0, at.line as usize));
            }
            let lowered = lower::line(&line, &self.profile, self.cpu, self, &mut *binaries)
                .map_err(|diagnostic| {
                    let span = syntax::Span::new(line.text(), diagnostic.range());
                    let message = match diagnostic.kind() {
                        DiagnosticKind::Unsupported => {
                            format!("{} {NOT_YET}", diagnostic.message())
                        }
                        _ => diagnostic.message().to_owned(),
                    };
                    let mut error =
                        AsmError::at(locate(&runner, &self.files.borrow(), span), message);
                    if let Some(span) = error.span.as_mut() {
                        span.expansion_frames = frames(&runner, &self.files.borrow(), &line);
                    }
                    error
                })?;
            if lowered.scope.is_some() || lowered.definition.is_some() || lowered.message.is_some()
            {
                return Err(AsmError::at(
                    at,
                    format!("this line is not assembled yet {NOT_YET}"),
                ));
            }
            // A warning SjASMPlus gives once an assembly is kept the first
            // time only.
            let repeated: Vec<String> = lowered
                .warned
                .iter()
                .filter(|warning| warning.is_once())
                .map(|warning| warning.message())
                .filter(|message| !self.once.insert(message.clone()))
                .collect();
            let messages: Vec<String> = lowered
                .warnings()
                .filter(|message| !repeated.contains(message))
                .collect();
            for item in lowered.items {
                let value = self
                    .apply(item.label.as_deref(), item.op.as_ref())
                    .map_err(|message| AsmError::at(at.clone(), message))?;
                if let Some((statements, _)) = out.as_deref_mut() {
                    // The engine reads an `EQU` or `DEFL` value where it
                    // stands, so one defined from a name further on would
                    // fail there. The walk has SjASMPlus's value, so the
                    // engine is given it.
                    let op = match (item.op, value) {
                        (Some(Operation::Equ(_)), Some(value)) => {
                            Some(Operation::Equ(Expr::Num(value)))
                        }
                        (Some(Operation::Set(_)), Some(value)) => {
                            Some(Operation::Set(Expr::Num(value)))
                        }
                        (op, _) => op,
                    };
                    statements.push(statement(&at, item.label, op));
                }
            }
            // The walk's own warnings follow lowering's, unless the line's
            // comment silences them.
            let noted: Vec<String> = std::mem::take(&mut self.noted)
                .into_iter()
                .filter_map(|note| match note {
                    Note::Named(warning) => (!line.silences(&warning)).then(|| warning.message()),
                    Note::Text(text) => Some(text),
                })
                .collect();
            let messages = messages.into_iter().chain(noted);
            if let Some((_, warnings)) = out.as_deref_mut() {
                for message in messages {
                    let mut warning = Warning::new(at.line as usize, message);
                    warning.file = at.file;
                    warnings.push(warning);
                }
            }
        }
    }

    /// Stops at the runner's first problem: SjASMPlus refuses the program.
    fn check<L>(&self, runner: &Runner<L>) -> Result<(), AsmError>
    where
        L: FnMut(&str) -> Option<String>,
    {
        let Some((text, diagnostic)) = runner.diagnostics().into_iter().next() else {
            return Ok(());
        };
        let span = syntax::Span::new(text, diagnostic.range());
        let message = match diagnostic.kind() {
            DiagnosticKind::Unsupported => format!("{} {NOT_YET}", diagnostic.message()),
            _ => diagnostic.message().to_owned(),
        };
        Err(AsmError::at(
            locate(runner, &self.files.borrow(), span),
            message,
        ))
    }

    /// Applies a statement to the symbols and the address. Returns the
    /// value an `EQU` or `DEFL` gave its name.
    fn apply(
        &mut self,
        label: Option<&str>,
        op: Option<&Operation>,
    ) -> Result<Option<i64>, String> {
        match op {
            Some(Operation::Equ(value)) => {
                let value = self.read(value)?;
                self.define(label.unwrap_or_default(), value, Kind::Fixed)?;
                Ok(Some(value))
            }
            Some(Operation::Set(value)) => {
                let value = self.read(value)?;
                self.define(label.unwrap_or_default(), value, Kind::Defl)?;
                Ok(Some(value))
            }
            Some(Operation::Org(address)) => {
                let address = self.read(address)? & 0xFFFF;
                // `dirORG` warns of a jump once bytes are in an open output
                // file, which here is only the `--raw` one.
                if self.last() && self.raw && self.written && address != self.pc {
                    self.noted
                        .push(Note::Named(lower::Warning::FileOrg(address - self.pc)));
                }
                self.pc = address;
                self.past_limit = false;
                Ok(None)
            }
            Some(Operation::Device(spec)) => {
                if let Some(label) = label {
                    self.define(label, self.pc, Kind::Fixed)?;
                }
                self.in_device = spec.is_some();
                if self.first_device.is_none() {
                    self.first_device = op.cloned();
                }
                Ok(None)
            }
            _ => {
                if let Some(label) = label {
                    self.define(label, self.pc, Kind::Fixed)?;
                }
                let Some(op) = op else {
                    return Ok(None);
                };
                let next = next_pc(op, self.pc, self.set, self.ext, 1, 0)
                    .map_err(|error| error.message)?;
                if next != self.pc {
                    self.written = true;
                }
                // Without a device SjASMPlus keeps counting past $FFFF,
                // warning once as it writes the first byte there.
                if self.in_device {
                    self.pc = next & 0xFFFF;
                } else {
                    if next > 0x1_0000 && !self.past_limit {
                        self.past_limit = true;
                        if self.last() {
                            let at = self.pc.max(0x1_0000);
                            self.noted
                                .push(Note::Text(format!("RAM limit exceeded 0x{at:X} by ORG")));
                        }
                    }
                    self.pc = next;
                }
                Ok(None)
            }
        }
    }

    /// A value: a name not defined yet reads as 0 before the last pass, and
    /// is an error in it.
    fn read(&self, expr: &Expr) -> Result<i64, String> {
        let divided = Cell::new(false);
        let expr = self.zero_divisions(expr, &divided);
        let value = self.read_as_is(&expr)?;
        // `ParseExpMul` makes a division by zero 0, and its error counts
        // only on the last pass, as `Error`'s does by default.
        if divided.get() && self.last() {
            return Err("Division by zero".to_owned());
        }
        Ok(value)
    }

    /// Evaluates `expr` as it stands: a name not defined yet is 0 before the
    /// last pass.
    fn read_as_is(&self, expr: &Expr) -> Result<i64, String> {
        let missing = RefCell::new(None);
        let resolve = |name: &str| match self.symbols.get(name) {
            Some(symbol) => Some(symbol.value),
            None if !self.last() => Some(0),
            None => {
                missing.borrow_mut().get_or_insert_with(|| name.to_owned());
                None
            }
        };
        expr.eval_with(&resolve, Some(self.pc), 0)
            .map_err(|error| match missing.into_inner() {
                Some(name) => format!("Label not found: {name}"),
                None => error.message,
            })
    }

    /// `expr` with each `/` or `%` whose right side is 0 made 0, as
    /// SjASMPlus's `ParseExpMul` makes it, setting `divided` if it found
    /// one. This matters before the last pass, where a name defined
    /// further down is still 0.
    fn zero_divisions(&self, expr: &Expr, divided: &Cell<bool>) -> Expr {
        let inner = |inner: &Expr| Box::new(self.zero_divisions(inner, divided));
        match expr {
            Expr::Bin(op @ (BinOp::Div | BinOp::Mod), lhs, rhs) => {
                let rhs = inner(rhs);
                if self.read_as_is(&rhs) == Ok(0) {
                    divided.set(true);
                    return Expr::Num(0);
                }
                Expr::Bin(*op, inner(lhs), rhs)
            }
            Expr::Bin(op, lhs, rhs) => Expr::Bin(*op, inner(lhs), inner(rhs)),
            Expr::Lo(value) => Expr::Lo(inner(value)),
            Expr::Hi(value) => Expr::Hi(inner(value)),
            Expr::Bank(value) => Expr::Bank(inner(value)),
            Expr::Neg(value) => Expr::Neg(inner(value)),
            Expr::BitNot(value) => Expr::BitNot(inner(value)),
            Expr::LogNot(value) => Expr::LogNot(inner(value)),
            other => other.clone(),
        }
    }

    /// Defines `name`. A label or `EQU` is defined once a pass, and a
    /// `DEFL` name may be set again, but neither becomes the other.
    fn define(&mut self, name: &str, value: i64, kind: Kind) -> Result<(), String> {
        if let Some(old) = self.symbols.get(name) {
            match (old.kind, kind) {
                (Kind::Fixed, Kind::Fixed) if old.pass == self.pass => {
                    return Err(format!("Duplicate label: {name}"));
                }
                (Kind::Fixed, Kind::Defl) | (Kind::Defl, Kind::Fixed) => {
                    return Err(format!("Label already defined differently: {name}"));
                }
                // SjASMPlus keeps pass 2's values and warns where the last
                // pass gives another.
                (Kind::Fixed, Kind::Fixed) if self.last() && old.value != value => {
                    // A temporary label is named `number:n`.
                    self.noted.push(if name.contains(':') {
                        Note::Text("Temporary label has different address".to_owned())
                    } else {
                        Note::Named(lower::Warning::LabelChanged {
                            previous: old.value,
                            now: value,
                        })
                    });
                }
                _ => {}
            }
        }
        self.symbols.insert(
            name.to_owned(),
            Symbol {
                value,
                kind,
                pass: self.pass,
            },
        );
        Ok(())
    }

    /// Whether `expr`, lowered, reads a name not defined yet.
    fn forward(&self, expr: &Expr) -> bool {
        let forward = RefCell::new(false);
        let resolve = |name: &str| {
            let value = self.symbols.get(name).map(|symbol| symbol.value);
            if value.is_none() {
                *forward.borrow_mut() = true;
            }
            Some(value.unwrap_or(0))
        };
        let _ = expr.eval_with(&resolve, Some(self.pc), 0);
        forward.into_inner()
    }

    /// Evaluates an expression the runner needs now.
    fn now(&self, expr: &SourceExpr) -> Result<(i64, bool), String> {
        let ir = match &self.names {
            Some(names) => lower::expression_in(expr, &self.profile, self, names),
            None => lower::expression(expr, &self.profile, self),
        }
        .map_err(|diagnostic| diagnostic.message().to_owned())?;
        let forward = self.forward(&ir);
        self.read(&ir).map(|value| (value, forward))
    }
}

impl Known for Walk {
    fn defined(&self, name: &str) -> bool {
        self.symbols.contains_key(name)
    }

    /// As [`read`](Self::read): a name not defined yet is 0 before the last
    /// pass, so a `DS` count may reach forward.
    fn value(&self, name: &str) -> Option<i64> {
        match self.symbols.get(name) {
            Some(symbol) => Some(symbol.value),
            None => (!self.last()).then_some(0),
        }
    }

    fn pc(&self) -> Option<i64> {
        Some(self.pc)
    }

    /// Lowering refuses a division by zero only on the last pass.
    fn last_pass(&self) -> bool {
        self.last()
    }
}

impl Host for Walk {
    fn names(&mut self, names: &Names) {
        self.names = Some(names.clone());
    }

    fn evaluate(&mut self, expr: &SourceExpr) -> Result<i64, String> {
        self.now(expr).map(|(value, _)| value)
    }

    /// Which labels the program uses is not tracked yet.
    fn is_used(&mut self, _: Option<&str>) -> bool {
        false
    }

    /// A label with no value yet in this pass is a forward reference,
    /// which SjASMPlus warns of before its last pass.
    fn evaluate_condition(&mut self, expr: &SourceExpr) -> Result<Evaluated, String> {
        self.now(expr)
            .map(|(value, forward)| Evaluated::new(value, forward))
    }

    fn evaluate_repeat(&mut self, expr: &SourceExpr) -> Result<Evaluated, String> {
        self.now(expr)
            .map(|(value, forward)| Evaluated::new(value, forward))
    }

    /// A `DUP` index is a `DEFL` name.
    fn set_index(&mut self, name: &str, value: i64) -> Result<(), String> {
        self.define(name, value, Kind::Defl)
    }
}

/// The files the runner opened, by path, as the source map numbers them.
type Files = HashMap<String, FileId>;

/// Where `line` was written, with the calls that ran it.
fn place<L>(runner: &Runner<L>, files: &Files, line: &ActiveLine) -> Span
where
    L: FnMut(&str) -> Option<String>,
{
    let mut span = locate(runner, files, line.span());
    span.expansion_frames = frames(runner, files, line);
    span
}

/// The macro calls and repeats running `line`, innermost first.
fn frames<L>(runner: &Runner<L>, files: &Files, line: &ActiveLine) -> Vec<ExpansionFrame>
where
    L: FnMut(&str) -> Option<String>,
{
    let at = |location| in_file(runner, files, location);
    runner
        .calls(line)
        .into_iter()
        .map(|call| ExpansionFrame::new(call.name, call.defined.map(at), at(call.at)))
        .collect()
}

fn locate<L>(runner: &Runner<L>, files: &Files, span: syntax::Span) -> Span
where
    L: FnMut(&str) -> Option<String>,
{
    runner.locate(span).map_or_else(
        || Span::in_file(FileId(0), 0, 0),
        |at| in_file(runner, files, at),
    )
}

/// A place in the file the runner read it from: the root, or an include.
fn in_file<L>(runner: &Runner<L>, files: &Files, at: Location) -> Span
where
    L: FnMut(&str) -> Option<String>,
{
    let file = runner
        .path(at.file)
        .and_then(|path| files.get(path))
        .copied()
        .unwrap_or(FileId(0));
    Span::in_file(file, at.line, at.column)
}

fn statement(at: &Span, label: Option<String>, op: Option<Operation>) -> Statement {
    Statement {
        line: at.line as usize,
        file: at.file,
        label,
        op,
        operand_span: Some(at.clone()),
        xor_mask: 0,
        instruction_set: None,
        extension_set: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_is_defined_once_a_pass_and_a_defl_again_and_again() {
        let mut walk = Walk::new(false, true);
        walk.define("x", 1, Kind::Fixed).expect("first");
        assert_eq!(
            walk.define("x", 1, Kind::Fixed),
            Err("Duplicate label: x".to_owned())
        );
        walk.pass = 2;
        walk.define("x", 2, Kind::Fixed).expect("again in pass 2");
        walk.define("n", 1, Kind::Defl).expect("defl");
        walk.define("n", 2, Kind::Defl).expect("defl again");
        assert!(walk.define("n", 3, Kind::Fixed).is_err());
        assert!(walk.define("x", 3, Kind::Defl).is_err());
    }

    #[test]
    fn a_name_not_defined_yet_is_zero_until_the_last_pass() {
        let mut walk = Walk::new(false, true);
        assert_eq!(walk.read(&Expr::Sym("later".into())), Ok(0));
        assert!(walk.forward(&Expr::Sym("later".into())));
        walk.pass = PASSES;
        assert_eq!(
            walk.read(&Expr::Sym("later".into())),
            Err("Label not found: later".to_owned())
        );
    }

    #[test]
    fn a_division_by_zero_is_zero_and_refused_only_on_the_last_pass() {
        // `TOTAL EQU 12/N` above `N EQU 3` assembled `db TOTAL` as 4, and
        // `DISPLAY 1/0` was refused with "Division by zero".
        let by =
            |divisor: Expr, op: BinOp| Expr::Bin(op, Box::new(Expr::Num(12)), Box::new(divisor));
        let mut walk = Walk::new(false, true);
        for op in [BinOp::Div, BinOp::Mod] {
            assert_eq!(walk.read(&by(Expr::Sym("N".into()), op)), Ok(0));
            assert_eq!(walk.read(&Expr::Neg(Box::new(by(Expr::Num(0), op)))), Ok(0));
        }
        assert_eq!(walk.read(&by(Expr::Num(5), BinOp::Div)), Ok(2));
        assert_eq!(walk.read(&by(Expr::Num(5), BinOp::Mod)), Ok(2));
        walk.pass = PASSES;
        assert_eq!(
            walk.read(&by(Expr::Num(0), BinOp::Div)),
            Err("Division by zero".to_owned())
        );
        assert_eq!(walk.read(&by(Expr::Num(3), BinOp::Div)), Ok(4));
    }

    #[test]
    fn a_value_needed_now_reads_names_as_any_value_does() {
        let mut walk = Walk::new(false, true);
        let read = |walk: &Walk| walk.read(&Expr::Sym("later".into())).ok();
        assert_eq!(Known::value(&walk, "later"), read(&walk));
        walk.define("later", 3, Kind::Fixed).expect("defined");
        walk.pass = PASSES;
        assert_eq!(Known::value(&walk, "later"), read(&walk));
        assert_eq!(Known::value(&walk, "never"), None);
    }
}
