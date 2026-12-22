//! lwasm's side of the shared in-order reader, probed against lwasm 4.25
//! (#1281).

use super::{LwasmEval, LwasmMacros, LwasmText, SEMANTICS, Walker};
use crate::ast::{CondEval as _, Program};
use crate::dialects::flat_walk::WalkSemantics;
use crate::dialects::live::{self, LiveSource};
use crate::dialects::text::{self, TextState};
use crate::engine::{AsmError, Statement};
use crate::source::{SourceLoader, SourceMap};
use crate::span::Span;

/// What a read produces.
pub(super) struct Read {
    /// The lines it acted on, as parsed.
    pub(super) program: Program,
    /// What they lower to.
    pub(super) statements: Vec<Statement>,
}

struct Lwasm<'a> {
    w: Walker,
    text: TextState,
    /// Lowers each line as it is read, so a condition sees every value and
    /// label above it.
    eval: &'a mut LwasmEval,
    out: Vec<Statement>,
}

/// Read one source, leaving its includes unresolved.
pub(super) fn read_source(source: &str, eval: &mut LwasmEval) -> Result<Read, AsmError> {
    let mut read = Lwasm::new(eval);
    live::read_source(&mut read, source)?;
    Ok(read.finish(source.lines().count()))
}

/// Read the program whose root is `map`'s first file.
pub(super) fn read_files(
    map: &mut SourceMap,
    loader: &dyn SourceLoader,
    eval: &mut LwasmEval,
) -> Result<Read, AsmError> {
    let mut read = Lwasm::new(eval);
    live::read_files(&mut read, map, loader)?;
    let root = map.contents(crate::span::FileId(0)).unwrap_or_default();
    let last = root.lines().count();
    Ok(read.finish(last))
}

impl<'a> Lwasm<'a> {
    fn new(eval: &'a mut LwasmEval) -> Self {
        Self {
            w: Walker::new(),
            text: TextState::default(),
            eval,
            out: Vec::new(),
        }
    }

    fn finish(mut self, last_line: usize) -> Read {
        self.w.flush_trailing(last_line as u32);
        Read {
            program: Program {
                nodes: self.w.nodes,
            },
            statements: self.out,
        }
    }
}

impl LiveSource for Lwasm<'_> {
    type Walk = Walker;
    type Macros = LwasmMacros;

    const MACROS: LwasmMacros = LwasmMacros;
    const SEMANTICS: WalkSemantics = SEMANTICS;
    const CONDITIONALS_CROSS: bool = true;
    const ELSE_FLIPS: bool = true;
    const MACROS_REPLACED: bool = false;
    const MACROS_IN_REPETITIONS: bool = true;

    fn walk(&mut self) -> &mut Walker {
        &mut self.w
    }

    fn resolve_text(&mut self, line: &str, at: usize) -> Result<String, AsmError> {
        text::resolve_line(&LwasmText, &mut self.text, line, at)
    }

    fn condition(&mut self, head: &str, at: &Span) -> Result<bool, AsmError> {
        if let Some(op) = self.eval.condition_diagnostic(head) {
            self.out.push(Statement {
                line: at.line as usize,
                file: at.file,
                label: None,
                op: Some(op),
                operand_span: None,
                xor_mask: 0,
                instruction_set: None,
                extension_set: None,
            });
        }
        self.eval.eval(head, at.line)
    }

    fn accept(&mut self, from: usize) -> Result<bool, AsmError> {
        for node in &self.w.nodes[from..] {
            self.eval.lower(node, &mut self.out)?;
        }
        Ok(self.w.ended)
    }
}
