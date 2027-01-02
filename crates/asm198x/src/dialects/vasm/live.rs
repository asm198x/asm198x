//! vasm's side of the shared in-order reader, probed against vasmm68k_mot 2.0f
//! (#1281).

use std::collections::BTreeSet;

use super::project::{NARG, REPTN, fold_vasm_condition};
use super::{
    Stmt, VASM_SEMANTICS, VasmMacros, Walker, Warning, bake_symbol, closes_comment, eval,
    label_before, leading_name, operand_field, parse_value, split_comment, split_first_word,
};
use crate::ast::{Item, Program};
use crate::dialects::flat_walk::WalkSemantics;
use crate::dialects::live::{self, LiveSource};
use crate::engine::AsmError;
use crate::source::{SourceLoader, SourceMap};
use crate::span::Span;

#[derive(Default)]
pub(super) struct Vasm {
    w: Walker,
    /// The counters of the repetitions being read, innermost last.
    reptn: Vec<i64>,
    /// The argument counts of the macros being read, innermost last.
    narg: Vec<i64>,
    /// Labels bound so far, which `ifd` sees as it does an `equ`.
    labels: BTreeSet<String>,
    /// Names `equr` has given a register, which it may do only once.
    registers: BTreeSet<String>,
    /// Macros defined so far, which `ifmacrod` asks about.
    macros: BTreeSet<String>,
}

/// Read one source, leaving its includes unresolved.
pub(super) fn read_source(source: &str, warnings: &mut Vec<Warning>) -> Result<Program, AsmError> {
    let mut vasm = Vasm::new();
    live::read_source(&mut vasm, source)?;
    warnings.append(&mut vasm.w.warnings);
    Ok(vasm.w.finish(source.lines().count() as u32))
}

/// Read the program whose root is `map`'s first file.
pub(super) fn read_files(
    map: &mut SourceMap,
    loader: &dyn SourceLoader,
    spaces: bool,
    warnings: &mut Vec<Warning>,
) -> Result<Program, AsmError> {
    let mut vasm = Vasm::new();
    vasm.w.spaces = spaces;
    live::read_files(&mut vasm, map, loader)?;
    warnings.append(&mut vasm.w.warnings);
    let root = map.contents(crate::span::FileId(0)).unwrap_or_default();
    let last = root.lines().count() as u32;
    Ok(vasm.w.finish(last))
}

impl Vasm {
    fn new() -> Self {
        let mut vasm = Self::default();
        vasm.w.assembling = true;
        vasm.set_arguments();
        vasm
    }

    /// `REPTN`: the innermost repetition's counter, or -1 outside them all.
    fn counter(&self) -> i64 {
        self.reptn.last().copied().unwrap_or(-1)
    }

    /// `NARG`: the innermost macro's argument count, or -1 outside them all.
    fn arguments(&self) -> i64 {
        self.narg.last().copied().unwrap_or(-1)
    }

    fn set_arguments(&mut self) {
        let arguments = self.arguments();
        self.w.consts.insert(NARG.to_string(), arguments);
    }

    fn set_counter(&mut self) {
        let counter = self.counter();
        self.w.consts.insert(REPTN.to_string(), counter);
    }
}

impl LiveSource for Vasm {
    type Walk = Walker;
    type Macros = VasmMacros;

    const MACROS: VasmMacros = VasmMacros { spaces: false };
    const SEMANTICS: WalkSemantics = VASM_SEMANTICS;
    const CONDITIONALS_CROSS: bool = true;
    const MACROS_REPLACED: bool = true;
    const MACROS_IN_REPETITIONS: bool = false;

    fn macro_syntax(&self) -> VasmMacros {
        VasmMacros {
            spaces: self.w.spaces,
        }
    }

    fn walk(&mut self) -> &mut Walker {
        &mut self.w
    }

    fn code<'a>(&self, line: &'a str) -> &'a str {
        split_comment(line).0
    }

    fn condition(&mut self, head: &str, at: &Span) -> Result<bool, AsmError> {
        let head = self.w.read_operand_field(head, at.line as usize, at.file);
        let (word, args) = split_first_word(head);
        // vasm reads the source once, and answers for the first of two passes.
        let word = word.to_ascii_lowercase();
        let pass = match word.as_str() {
            "if1" | "ifp1" => Some((1, true)),
            "if2" => Some((2, false)),
            _ => None,
        };
        if let Some((pass, taken)) = pass {
            self.w.warnings.push(
                Warning::new(
                    at.line as usize,
                    format!(
                        "conditional assembly for pass {pass} is not really supported, \
                         assuming {taken}"
                    ),
                )
                .in_file(at.file),
            );
            return Ok(taken);
        }
        if word == "ifmacrod" || word == "ifmacrond" {
            let name = leading_name(args)
                .ok_or_else(|| AsmError::new(at.line as usize, "identifier expected"))?;
            return Ok((word == "ifmacrod") == self.macros.contains(name));
        }
        if let Some(name) = args.split_whitespace().next()
            && self.labels.contains(name)
        {
            if word == "ifd" {
                return Ok(true);
            } else if word == "ifnd" {
                return Ok(false);
            }
        }
        fold_vasm_condition(head, &self.w.consts, &self.reptn, at.line as usize)
    }

    /// vasm reads a body no times for a negative count rather than refusing it,
    /// where ca65 answers `Range error`. Measured, not assumed.
    fn repetitions(&mut self, head: &str, line: usize) -> Result<i64, AsmError> {
        self.set_counter();
        parse_value(
            split_first_word(operand_field(head, self.w.spaces).0).1,
            line,
        )
        .and_then(|count| eval(&count, &self.w.consts, 0, line))
    }

    fn begin_pass(&mut self, pass: i64) {
        self.reptn.push(pass);
        self.set_counter();
    }

    fn end_pass(&mut self) {
        self.reptn.pop();
        self.set_counter();
    }

    /// vasm counts no further than the nine a body can name, as `\#` does.
    fn begin_macro(&mut self, arguments: usize) {
        self.narg.push(arguments.min(9) as i64);
        self.set_arguments();
    }

    fn end_macro(&mut self) {
        self.narg.pop();
        self.set_arguments();
    }

    fn macro_exit<'a>(&self, line: &'a str) -> Option<&'a str> {
        label_before(line, "mexit")
    }

    fn comment_open<'a>(&self, line: &'a str) -> Option<&'a str> {
        label_before(line, "rem")
    }

    fn comment_close(&self, line: &str) -> bool {
        closes_comment(line)
    }

    fn macro_defined(&mut self, name: &str) {
        self.macros.insert(name.to_string());
    }

    fn include_dirs(&self) -> &[String] {
        &self.w.include_dirs
    }

    fn accept(&mut self, from: usize) -> Result<bool, AsmError> {
        let (counter, arguments) = (self.counter(), self.arguments());
        let mut ended = false;
        for node in &mut self.w.nodes[from..] {
            // A register's name is not a symbol, so `ifd` does not see it.
            let names_register = matches!(
                &node.item,
                Some(Item::Native(native))
                    if matches!(native.as_any().downcast_ref(), Some(Stmt::Register))
            );
            if let Some(label) = &node.label {
                let name = label.qualified.clone();
                if !names_register {
                    self.labels.insert(name);
                } else if !self.registers.insert(name) {
                    return Err(AsmError::at(
                        node.span.clone(),
                        format!("register name `{}` is already defined", label.name),
                    ));
                }
            }
            if let Some(Item::Native(native)) = &mut node.item
                && let Some(stmt) = native.as_any().downcast_ref::<Stmt>()
            {
                if let Stmt::Arguments(_, names) = stmt {
                    self.labels
                        .extend(names.iter().map(|(name, _)| name.clone()));
                }
                ended |= matches!(stmt, Stmt::End);
                if !self.reptn.is_empty() || !self.narg.is_empty() {
                    let mut stmt = stmt.clone();
                    bake_symbol(&mut stmt, REPTN, counter);
                    bake_symbol(&mut stmt, NARG, arguments);
                    *native = Box::new(stmt);
                }
            }
        }
        Ok(ended)
    }
}
