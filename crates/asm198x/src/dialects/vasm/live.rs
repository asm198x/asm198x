//! The assembling read: source in, a flat [`Program`](crate::ast::Program) of
//! the lines vasm would assemble out.
//!
//! vasm reads its source once, in order, acting on each line as it reaches it,
//! and so does this. A macro is defined from its definition onwards, in
//! whichever file holds it. An untaken branch is skipped as text: nothing in it
//! is parsed, defined or opened. An `include` or a macro's body is read where
//! it stands, so either may open a conditional that the text after it closes.
//! All of it was probed against vasmm68k_mot 2.0f (#1281).
//!
//! The formatter never comes here. It keeps every branch, definition and call
//! as written, through [`flat_walk::walk_source_expanded`].

use std::collections::BTreeSet;

use super::project::{REPTN, fold_vasm_condition};
use super::{
    Stmt, VASM_SEMANTICS, VasmMacros, Walker, bake_reptn, eval, parse_value, split_comment,
    split_first_word,
};
use crate::ast::{Item, Node, Program, Trivia};
use crate::dialects::flat_walk::{
    self, BlockKw, DirectiveLine, FlatWalk as _, WalkDirective, incbin_payload, open_include,
};
use crate::dialects::macros::{self, LineOrigin, MacroLine, MacroState, MacroSyntax as _};
use crate::engine::AsmError;
use crate::source::{SourceLoader, SourceMap};
use crate::span::{FileId, Span};

/// How deep macro calls may nest. vasm stops at 1000.
const MAX_MACRO_DEPTH: usize = 64;

/// Where includes are loaded from.
struct Files<'a> {
    map: &'a mut SourceMap,
    loader: &'a dyn SourceLoader,
    /// The files being read, outermost first.
    stack: Vec<FileId>,
}

/// A line to read, and where the author wrote it.
struct SourceLine {
    text: String,
    origin: LineOrigin,
}

impl SourceLine {
    /// Its place, at column `col`, with the expansions it came through.
    fn span(&self, file: FileId, col: u32) -> Span {
        let mut span = Span::in_file(file, self.origin.line as u32, col);
        span.expansion_frames.clone_from(&self.origin.frames);
        span
    }

    /// Put an error raised by this line at its place.
    fn stamp(&self, error: AsmError, file: FileId) -> AsmError {
        let mut error = flat_walk::stamp_file(error, file);
        if let Some(span) = error.span.as_mut()
            && span.expansion_frames.is_empty()
        {
            span.expansion_frames.clone_from(&self.origin.frames);
        }
        error
    }
}

/// An open conditional.
struct Conditional {
    /// Whether the current branch is being assembled.
    live: bool,
    /// Whether a branch has been taken, or none may be: later ones are skipped.
    spent: bool,
    opened: Span,
}

struct Reader<'a> {
    w: Walker,
    macros: MacroState,
    conditionals: Vec<Conditional>,
    /// The counters of the repetitions being read, innermost last.
    reptn: Vec<i64>,
    /// Labels bound so far, which `ifd` sees as it does an `equ`.
    labels: BTreeSet<String>,
    files: Option<Files<'a>>,
}

/// Read one source, leaving its includes unresolved.
pub(super) fn read_source(source: &str) -> Result<Program, AsmError> {
    read_root(source, None)
}

/// Read the program whose root is `map`'s first file.
pub(super) fn read_files(
    map: &mut SourceMap,
    loader: &dyn SourceLoader,
) -> Result<Program, AsmError> {
    let root = map.contents(FileId(0)).unwrap_or_default().to_owned();
    let stack = vec![FileId(0)];
    read_root(&root, Some(Files { map, loader, stack }))
}

fn read_root(source: &str, files: Option<Files<'_>>) -> Result<Program, AsmError> {
    let mut reader = Reader {
        w: Walker::default(),
        macros: MacroState::default(),
        conditionals: Vec::new(),
        reptn: Vec::new(),
        labels: BTreeSet::new(),
        files,
    };
    let ended = reader.read(&source_lines(source), FileId(0), false)?;
    if !ended && let Some(open) = reader.conditionals.pop() {
        return Err(AsmError::at(
            open.opened,
            "conditional block is never closed".to_string(),
        ));
    }
    Ok(reader.w.finish(source.lines().count() as u32))
}

fn source_lines(source: &str) -> Vec<SourceLine> {
    source
        .lines()
        .enumerate()
        .map(|(i, text)| SourceLine {
            text: text.to_string(),
            origin: LineOrigin {
                line: i + 1,
                frames: Vec::new(),
            },
        })
        .collect()
}

impl Reader<'_> {
    /// Read `lines`, in order. True if an `end` stopped the assembly.
    fn read(
        &mut self,
        lines: &[SourceLine],
        file: FileId,
        repeated: bool,
    ) -> Result<bool, AsmError> {
        let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
        let mut next = 0;
        while let Some(line) = lines.get(next) {
            let at = next;
            next += 1;
            let head = split_comment(&line.text).0.trim();
            let keyword = self.w.block_keyword(head);
            if self
                .conditional(keyword, head, line, file)
                .map_err(|e| line.stamp(e, file))?
                || self.conditionals.last().is_some_and(|c| !c.live)
            {
                continue;
            }
            if keyword == Some(BlockKw::RepeatOpen) {
                let close = self.closer(&texts, next).ok_or_else(|| {
                    AsmError::at(
                        line.span(file, 1),
                        "repetition block is never closed".to_string(),
                    )
                })?;
                if self.repeat(head, line, &lines[next..close], file)? {
                    return Ok(true);
                }
                next = close + 1;
            } else if let Some(definition) = VasmMacros.collect(&texts, at) {
                let definition = definition
                    .and_then(|d| {
                        if repeated {
                            Err("vasm does not take a macro definition inside a repetition".into())
                        } else {
                            Ok(d)
                        }
                    })
                    .map_err(|msg| line.stamp(AsmError::new(line.origin.line, msg), file))?;
                next = definition.last_line + 1;
                self.macros.define(definition, line.span(file, 1));
            } else if matches!(
                macros::macro_line(&VasmMacros, &line.text, &|name| self.macros.defines(name)),
                MacroLine::Invokes
            ) {
                let body = self.expand(line, file).map_err(|e| line.stamp(e, file))?;
                if self.read(&body, file, false)? {
                    return Ok(true);
                }
            } else if self.assemble(line, file)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Act on a line that opens, turns or closes a conditional. False if it
    /// does none of those, or has no conditional to do it to.
    fn conditional(
        &mut self,
        keyword: Option<BlockKw>,
        head: &str,
        line: &SourceLine,
        file: FileId,
    ) -> Result<bool, AsmError> {
        let at = line.origin.line;
        match keyword {
            Some(BlockKw::CondOpen) => {
                let live = self.conditionals.last().is_none_or(|c| c.live);
                let taken = live && self.condition(head, at)?;
                self.conditionals.push(Conditional {
                    live: taken,
                    spent: taken || !live,
                    opened: line.span(file, 1),
                });
            }
            Some(BlockKw::ElseIf) if !self.conditionals.is_empty() => {
                let spent = self.conditionals.last().is_some_and(|c| c.spent);
                let taken = !spent && self.condition(head, at)?;
                if let Some(open) = self.conditionals.last_mut() {
                    open.live = taken;
                    open.spent |= taken;
                }
            }
            Some(BlockKw::Else) if !self.conditionals.is_empty() => {
                if let Some(open) = self.conditionals.last_mut() {
                    open.live = !open.spent;
                    open.spent = true;
                }
            }
            Some(BlockKw::CondClose) if !self.conditionals.is_empty() => {
                self.conditionals.pop();
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn condition(&self, head: &str, line: usize) -> Result<bool, AsmError> {
        let (word, args) = split_first_word(head);
        if let Some(name) = args.split_whitespace().next()
            && self.labels.contains(name)
        {
            if word.eq_ignore_ascii_case("ifd") {
                return Ok(true);
            } else if word.eq_ignore_ascii_case("ifnd") {
                return Ok(false);
            }
        }
        fold_vasm_condition(head, &self.w.consts, &self.reptn, line)
    }

    /// The line that closes the repetition whose body starts at `from`.
    fn closer(&self, texts: &[&str], from: usize) -> Option<usize> {
        let mut depth = 1;
        for (i, text) in texts.iter().enumerate().skip(from) {
            match self.w.block_keyword(split_comment(text).0.trim()) {
                Some(BlockKw::RepeatOpen) => depth += 1,
                Some(BlockKw::RepeatClose) => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                return Some(i);
            }
        }
        None
    }

    fn repeat(
        &mut self,
        head: &str,
        line: &SourceLine,
        body: &[SourceLine],
        file: FileId,
    ) -> Result<bool, AsmError> {
        let at = line.origin.line;
        let counter = self.counter();
        self.w.consts.insert(REPTN.to_string(), counter);
        let count = parse_value(split_first_word(head).1.trim(), at)
            .and_then(|count| eval(&count, &self.w.consts, 0, at))
            .map_err(|e| line.stamp(e, file))?;
        // vasm runs a negative count zero times rather than refusing it,
        // where ca65 answers `Range error`. Measured, not assumed.
        let mut ended = false;
        for i in 0..count.max(0) {
            self.reptn.push(i);
            self.w.consts.insert(REPTN.to_string(), i);
            let read = self.read(body, file, true);
            self.reptn.pop();
            ended = read?;
            if ended {
                break;
            }
        }
        self.w.consts.insert(REPTN.to_string(), counter);
        Ok(ended)
    }

    /// `REPTN`: the innermost repetition's counter, or -1 outside them all.
    fn counter(&self) -> i64 {
        self.reptn.last().copied().unwrap_or(-1)
    }

    /// The lines a macro call stands for. A call among them is still a call.
    fn expand(&mut self, call: &SourceLine, file: FileId) -> Result<Vec<SourceLine>, AsmError> {
        let at = call.origin.line;
        if call.origin.frames.len() >= MAX_MACRO_DEPTH {
            let name = &call.origin.frames[0].macro_name;
            return Err(AsmError::new(
                at,
                format!(
                    "macro `{name}` is still expanding after {MAX_MACRO_DEPTH} levels — is it recursive?"
                ),
            ));
        }
        let expanded = macros::expand_one_at(&VasmMacros, &call.text, file, at, &mut self.macros)?;
        Ok(expanded
            .text
            .lines()
            .zip(expanded.origins)
            .map(|(text, mut origin)| {
                origin.frames.extend(call.origin.frames.iter().cloned());
                SourceLine {
                    text: text.to_string(),
                    origin,
                }
            })
            .collect())
    }

    /// Read an ordinary line into the program, and any file it names. True if
    /// it, or a line in that file, was `end`.
    fn assemble(&mut self, line: &SourceLine, file: FileId) -> Result<bool, AsmError> {
        let start = self.w.nodes.len();
        let directive = self
            .w
            .walk_line(&line.text, line.origin.line, file)
            .map_err(|e| line.stamp(e, file))?;
        let counter = self.counter();
        let mut ended = false;
        for node in &mut self.w.nodes[start..] {
            node.span.expansion_frames.clone_from(&line.origin.frames);
            if let Some(label) = &node.label {
                self.labels.insert(label.qualified.clone());
            }
            if let Some(Item::Native(native)) = &mut node.item
                && let Some(stmt) = native.as_any().downcast_ref::<Stmt>()
            {
                ended |= matches!(stmt, Stmt::End);
                if !self.reptn.is_empty() {
                    let mut stmt = stmt.clone();
                    bake_reptn(&mut stmt, counter);
                    *native = Box::new(stmt);
                }
            }
        }
        match directive {
            Some(directive) => self.open(directive, line),
            None => Ok(ended),
        }
    }

    /// Read an `include`, or load an `incbin`, where it stands.
    fn open(&mut self, mut d: DirectiveLine, line: &SourceLine) -> Result<bool, AsmError> {
        for span in std::iter::once(&mut d.span).chain(d.operand_span.as_mut()) {
            span.expansion_frames.clone_from(&line.origin.frames);
        }
        if let Some(label) = &d.label {
            self.labels.insert(label.qualified.clone());
        }
        let Some(files) = self.files.as_mut() else {
            // One source on its own: the projection says why it can't.
            self.w.push_node(flat_walk::unresolved_node(d));
            return Ok(false);
        };
        // Diagnostics point at the file's name when the parse knew its column.
        let at = d.operand_span.clone().unwrap_or_else(|| d.span.clone());
        match d.kind {
            WalkDirective::Include { request } => {
                let (id, contents) = open_include(
                    &request,
                    &at,
                    files.map,
                    files.loader,
                    &files.stack,
                    &VASM_SEMANTICS,
                    line.origin.line as u32,
                )?;
                files.stack.push(id);
                // A label on the line is bound before anything in the file.
                if d.label.is_some() {
                    self.w.push_node(Node {
                        operand_span: None,
                        label: d.label,
                        item: None,
                        source: String::new(),
                        span: d.span,
                        trivia: d.trivia,
                    });
                }
                let ended = self.read(&source_lines(&contents), id, false)?;
                if let Some(files) = self.files.as_mut() {
                    files.stack.pop();
                }
                Ok(ended)
            }
            WalkDirective::Incbin {
                request,
                offset,
                size,
            } => {
                let payload = incbin_payload(
                    &request,
                    offset,
                    size,
                    &at,
                    files.map,
                    files.loader,
                    &files.stack,
                    &VASM_SEMANTICS,
                )?;
                self.w.push_node(Node {
                    operand_span: d.operand_span,
                    label: d.label,
                    item: Some(Item::Binary(payload)),
                    source: d.source,
                    span: d.span,
                    trivia: Trivia { ..d.trivia },
                });
                Ok(false)
            }
        }
    }
}
