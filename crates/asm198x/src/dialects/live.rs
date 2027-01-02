//! The assembling read for dialects whose reference reads its source once, in
//! order: source in, the flat run of lines that assembler would act on out.
//!
//! A macro is defined from its definition onwards, in whichever file holds it.
//! An untaken branch is skipped as text: nothing in it is parsed, defined or
//! opened. An include or a macro's body is read where it stands. vasm, lwasm
//! and rgbasm were each probed doing this (#1281), and supply their grammar and
//! the points they differ on through [`LiveSource`].
//!
//! The formatter never comes here. It keeps every branch, definition and call
//! as written, through [`flat_walk::walk_source_expanded`].

use crate::ast::{Item, Node};
use crate::dialects::flat_walk::{
    self, BlockKw, DirectiveLine, FlatWalk, WalkDirective, WalkSemantics, in_include_dirs,
    incbin_payload, open_include,
};
use crate::dialects::macros::{self, LineOrigin, MacroLine, MacroState, MacroSyntax};
use crate::engine::AsmError;
use crate::source::{SourceLoader, SourceMap};
use crate::span::{FileId, Span};

/// How deep macro calls may nest.
const MAX_MACRO_DEPTH: usize = 64;

/// What a dialect supplies to the reader.
pub(crate) trait LiveSource {
    type Walk: FlatWalk;
    type Macros: MacroSyntax;

    const MACROS: Self::Macros;
    fn macro_syntax(&self) -> Self::Macros {
        Self::MACROS
    }
    const SEMANTICS: WalkSemantics;
    /// Whether an include or a macro's body may open a conditional that the
    /// text after it closes, or close one from before it.
    const CONDITIONALS_CROSS: bool;
    /// Whether each `else` turns the last branch round, however many there are.
    /// The rest skip every one after the first branch taken.
    const ELSE_FLIPS: bool = false;
    /// Whether a macro may be defined again, replacing it from there on.
    const MACROS_REPLACED: bool;
    /// Whether a macro may be defined inside a repetition.
    const MACROS_IN_REPETITIONS: bool;

    /// The line parser, holding the lines read so far.
    fn walk(&mut self) -> &mut Self::Walk;

    /// A line's code, without its comment.
    fn code<'a>(&self, line: &'a str) -> &'a str {
        flat_walk::strip_block_comment(line)
    }

    /// Resolve the string symbols and string functions in a line about to be
    /// acted on.
    fn resolve_text(&mut self, line: &str, at: usize) -> Result<String, AsmError> {
        let _ = at;
        Ok(line.to_string())
    }

    /// Whether a conditional's head holds, against the lines read so far.
    fn condition(&mut self, head: &str, at: &Span) -> Result<bool, AsmError>;

    /// How many times a repetition's body is read.
    fn repetitions(&mut self, head: &str, line: usize) -> Result<i64, AsmError> {
        let _ = head;
        Err(AsmError::new(line, "this dialect has no repetition"))
    }

    /// Start a pass of a repetition's body, the first being 0.
    fn begin_pass(&mut self, pass: i64) {
        let _ = pass;
    }

    /// The innermost repetition's pass is over.
    fn end_pass(&mut self) {}

    /// A macro given `arguments` arguments is about to be read.
    fn begin_macro(&mut self, arguments: usize) {
        let _ = arguments;
    }

    /// The innermost macro's body is over.
    fn end_macro(&mut self) {}

    /// If a line leaves the macro it is in, the label in front of it, or `""`.
    fn macro_exit<'a>(&self, line: &'a str) -> Option<&'a str> {
        let _ = line;
        None
    }

    /// If a line opens a comment that runs over several lines, the label in
    /// front of it, or `""`.
    fn comment_open<'a>(&self, line: &'a str) -> Option<&'a str> {
        let _ = line;
        None
    }

    /// Whether a line closes the comment [`comment_open`](Self::comment_open)
    /// opened.
    fn comment_close(&self, line: &str) -> bool {
        let _ = line;
        true
    }

    /// A macro has just been defined, or defined again.
    fn macro_defined(&mut self, name: &str) {
        let _ = name;
    }

    /// The directories the source has named to look for files in, in order,
    /// after the usual place.
    fn include_dirs(&self) -> &[String] {
        &[]
    }

    /// Act on the nodes the walk holds from `from` onwards, just read. True if
    /// one of them ends the assembly.
    fn accept(&mut self, from: usize) -> Result<bool, AsmError>;
}

/// Where includes are loaded from.
struct Files<'a> {
    map: &'a mut SourceMap,
    loader: &'a dyn SourceLoader,
    /// The files being read, outermost first.
    stack: Vec<FileId>,
}

/// A line to read, and where the author wrote it.
#[derive(Clone)]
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
    /// Whether the conditional itself is being assembled.
    reachable: bool,
    opened: Span,
}

struct Reader<'a, D> {
    dialect: &'a mut D,
    macros: MacroState,
    conditionals: Vec<Conditional>,
    /// How many conditionals were open where the current source started, below
    /// which it may not reach unless [`LiveSource::CONDITIONALS_CROSS`].
    floor: usize,
    /// Whether these are a repetition's own lines, not ones they called up.
    repeating: bool,
    files: Option<Files<'a>>,
    /// Whether these are a macro's own lines, not ones they called up.
    in_macro: bool,
    /// Set while a macro's exit unwinds to its call.
    leaving: bool,
}

/// Read one source, leaving its includes unresolved.
pub(crate) fn read_source<D: LiveSource>(dialect: &mut D, source: &str) -> Result<(), AsmError> {
    read_root(dialect, source, None)
}

/// Read the program whose root is `map`'s first file.
pub(crate) fn read_files<D: LiveSource>(
    dialect: &mut D,
    map: &mut SourceMap,
    loader: &dyn SourceLoader,
) -> Result<(), AsmError> {
    let root = map.contents(FileId(0)).unwrap_or_default().to_owned();
    let stack = vec![FileId(0)];
    read_root(dialect, &root, Some(Files { map, loader, stack }))
}

fn read_root<D: LiveSource>(
    dialect: &mut D,
    source: &str,
    files: Option<Files<'_>>,
) -> Result<(), AsmError> {
    let mut reader = Reader {
        dialect,
        macros: MacroState::default(),
        conditionals: Vec::new(),
        floor: 0,
        repeating: false,
        files,
        in_macro: false,
        leaving: false,
    };
    let ended = reader.read(&source_lines(source), FileId(0))?;
    if !ended && let Some(open) = reader.conditionals.pop() {
        return Err(never_closed(open));
    }
    Ok(())
}

fn never_closed(open: Conditional) -> AsmError {
    AsmError::at(open.opened, "conditional block is never closed".to_string())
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

impl<D: LiveSource> Reader<'_, D> {
    /// Read a source of its own: a file, a macro's body, or one pass of a
    /// repetition. True if an `end` stopped the assembly.
    fn read_nested(
        &mut self,
        lines: &[SourceLine],
        file: FileId,
        repeating: bool,
    ) -> Result<bool, AsmError> {
        let outer = std::mem::replace(&mut self.repeating, repeating);
        let in_macro = std::mem::replace(&mut self.in_macro, false);
        let ended = self.read_balanced(lines, file)?;
        self.repeating = outer;
        self.in_macro = in_macro;
        Ok(ended)
    }

    fn read_balanced(&mut self, lines: &[SourceLine], file: FileId) -> Result<bool, AsmError> {
        if D::CONDITIONALS_CROSS {
            return self.read(lines, file);
        }
        let floor = std::mem::replace(&mut self.floor, self.conditionals.len());
        let ended = self.read(lines, file)?;
        if !ended
            && self.conditionals.len() > self.floor
            && let Some(open) = self.conditionals.pop()
        {
            return Err(never_closed(open));
        }
        self.floor = floor;
        Ok(ended)
    }

    fn read(&mut self, lines: &[SourceLine], file: FileId) -> Result<bool, AsmError> {
        let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
        let mut next = 0;
        while let Some(line) = lines.get(next) {
            let at = next;
            next += 1;
            let unlabelled;
            let mut line = line;
            if let Some((label, block)) = self.dialect.walk().labelled_block(&line.text) {
                // In a branch that is not taken, it is skipped with the rest.
                if self.conditionals.last().is_none_or(|c| c.live) {
                    self.label(label, line, file)?;
                }
                unlabelled = SourceLine {
                    text: block.to_string(),
                    origin: line.origin.clone(),
                };
                line = &unlabelled;
            }
            let keyword = self.keyword(&line.text);
            if self
                .conditional(keyword, line, file)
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
                let body = &lines[next..close];
                // A label on the closing line is read at the end of each pass.
                let label =
                    self.dialect
                        .walk()
                        .labelled_block(&lines[close].text)
                        .map(|(label, _)| SourceLine {
                            text: label.to_string(),
                            origin: lines[close].origin.clone(),
                        });
                let ended = match label {
                    Some(label) => {
                        let body: Vec<_> = body.iter().cloned().chain([label]).collect();
                        self.repeat(line, &body, file)?
                    }
                    None => self.repeat(line, body, file)?,
                };
                if ended {
                    return Ok(true);
                }
                next = close + 1;
            } else if let Some(definition) = self.dialect.macro_syntax().collect(&texts, at) {
                let definition = definition
                    .and_then(|d| {
                        if !D::MACROS_REPLACED && self.macros.defines(&d.name) {
                            Err(format!("macro `{}` is already defined", d.name))
                        } else if self.repeating && !D::MACROS_IN_REPETITIONS {
                            Err("a macro can't be defined inside a repetition here".into())
                        } else {
                            Ok(d)
                        }
                    })
                    .map_err(|msg| line.stamp(AsmError::new(line.origin.line, msg), file))?;
                next = definition.last_line + 1;
                self.dialect.macro_defined(&definition.name);
                self.macros.define(definition, line.span(file, 1));
            } else if let Some(label) = self.dialect.comment_open(&line.text) {
                self.label(label, line, file)?;
                let length = texts[next..]
                    .iter()
                    .position(|text| self.dialect.comment_close(text))
                    .ok_or_else(|| {
                        AsmError::at(line.span(file, 1), "comment is never closed".to_string())
                    })?;
                next += length + 1;
            } else if let Some(label) = self.dialect.macro_exit(&line.text) {
                if !self.in_macro {
                    return Err(line.stamp(
                        AsmError::new(line.origin.line, "there is no macro to leave here"),
                        file,
                    ));
                }
                self.label(label, line, file)?;
                self.leaving = true;
                return Ok(true);
            } else if self.act(line, file)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Read the label, if any, in front of a word the reader acts on itself.
    fn label(&mut self, label: &str, line: &SourceLine, file: FileId) -> Result<(), AsmError> {
        if !label.is_empty() {
            let label = SourceLine {
                text: label.to_string(),
                origin: line.origin.clone(),
            };
            self.assemble(&label, file)?;
        }
        Ok(())
    }

    /// Act on a line that is neither structure nor a definition. A call is one
    /// as written, or once its text is resolved.
    fn act(&mut self, line: &SourceLine, file: FileId) -> Result<bool, AsmError> {
        if !self.calls(&line.text) {
            let text = self
                .dialect
                .resolve_text(&line.text, line.origin.line)
                .map_err(|e| line.stamp(e, file))?;
            let line = SourceLine {
                text,
                origin: line.origin.clone(),
            };
            if !self.calls(&line.text) {
                return self.assemble(&line, file);
            }
            return self.call(&line, file);
        }
        self.call(line, file)
    }

    fn calls(&self, line: &str) -> bool {
        matches!(
            macros::macro_line(&self.dialect.macro_syntax(), line, &|name| self
                .macros
                .defines(name)),
            MacroLine::Invokes
        )
    }

    fn call(&mut self, line: &SourceLine, file: FileId) -> Result<bool, AsmError> {
        let (body, given) = self.expand(line, file).map_err(|e| line.stamp(e, file))?;
        self.dialect.begin_macro(given);
        let open = self.conditionals.len();
        let outer = std::mem::replace(&mut self.repeating, false);
        let in_macro = std::mem::replace(&mut self.in_macro, true);
        let ended = self.read_balanced(&body, file);
        self.repeating = outer;
        self.in_macro = in_macro;
        self.dialect.end_macro();
        let ended = ended?;
        if std::mem::take(&mut self.leaving) {
            // What the macro opened and never reached the end of is closed.
            self.conditionals.truncate(open);
            return Ok(false);
        }
        Ok(ended)
    }

    fn keyword(&mut self, line: &str) -> Option<BlockKw> {
        let code = self.dialect.code(line).trim().to_string();
        self.dialect.walk().block_keyword(&code)
    }

    /// The head of a block a line opens, its text resolved.
    fn head(&mut self, line: &SourceLine) -> Result<String, AsmError> {
        let text = self.dialect.resolve_text(&line.text, line.origin.line)?;
        Ok(self.dialect.code(&text).trim().to_string())
    }

    /// Act on a line that opens, turns or closes a conditional. False if it
    /// does none of those, or has no conditional to do it to.
    fn conditional(
        &mut self,
        keyword: Option<BlockKw>,
        line: &SourceLine,
        file: FileId,
    ) -> Result<bool, AsmError> {
        let open = self.conditionals.len() > self.floor;
        match keyword {
            Some(BlockKw::CondOpen) => {
                let live = self.conditionals.last().is_none_or(|c| c.live);
                let taken = live && self.condition(line, file)?;
                self.conditionals.push(Conditional {
                    live: taken,
                    spent: taken || !live,
                    reachable: live,
                    opened: line.span(file, 1),
                });
            }
            Some(BlockKw::ElseIf) if open => {
                let spent = self.conditionals.last().is_some_and(|c| c.spent);
                let taken = !spent && self.condition(line, file)?;
                if let Some(open) = self.conditionals.last_mut() {
                    open.live = taken;
                    open.spent |= taken;
                }
            }
            Some(BlockKw::Else) if open => {
                if let Some(open) = self.conditionals.last_mut() {
                    if D::ELSE_FLIPS && open.reachable {
                        open.live = !open.live;
                    } else {
                        open.live = !open.spent;
                    }
                    open.spent = true;
                }
            }
            Some(BlockKw::CondClose) if open => {
                self.conditionals.pop();
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn condition(&mut self, line: &SourceLine, file: FileId) -> Result<bool, AsmError> {
        let head = self.head(line)?;
        self.dialect.condition(&head, &line.span(file, 1))
    }

    /// The line that closes the repetition whose body starts at `from`.
    fn closer(&mut self, texts: &[&str], from: usize) -> Option<usize> {
        let mut depth = 1;
        for (i, text) in texts.iter().enumerate().skip(from) {
            let text = match self.dialect.walk().labelled_block(text) {
                Some((_, block)) => block,
                None => text,
            };
            match self.keyword(text) {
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
        line: &SourceLine,
        body: &[SourceLine],
        file: FileId,
    ) -> Result<bool, AsmError> {
        let count = self
            .head(line)
            .and_then(|head| self.dialect.repetitions(&head, line.origin.line))
            .map_err(|e| line.stamp(e, file))?;
        for pass in 0..count.max(0) {
            self.dialect.begin_pass(pass);
            let read = self.read_nested(body, file, true);
            self.dialect.end_pass();
            if read? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The lines a macro call stands for, and how many arguments it was given.
    /// A call among them is still a call.
    fn expand(
        &mut self,
        call: &SourceLine,
        file: FileId,
    ) -> Result<(Vec<SourceLine>, usize), AsmError> {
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
        let expanded = macros::expand_one_at(
            &self.dialect.macro_syntax(),
            &call.text,
            file,
            at,
            &mut self.macros,
        )?;
        let lines = expanded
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
            .collect();
        Ok((lines, expanded.given))
    }

    /// Read an ordinary line into the program, and any file it names. True if
    /// it, or a line in that file, ended the assembly.
    fn assemble(&mut self, line: &SourceLine, file: FileId) -> Result<bool, AsmError> {
        let from = self.dialect.walk().nodes_mut().len();
        let directive = self
            .dialect
            .walk()
            .walk_line(&line.text, line.origin.line, file)
            .map_err(|e| line.stamp(e, file))?;
        let ended = self.accept(from, line, file)?;
        match directive {
            Some(directive) if !ended => self.open(directive, line, file),
            _ => Ok(ended),
        }
    }

    /// Hand the dialect the nodes a line made.
    fn accept(&mut self, from: usize, line: &SourceLine, file: FileId) -> Result<bool, AsmError> {
        for node in &mut self.dialect.walk().nodes_mut()[from..] {
            node.span.expansion_frames.clone_from(&line.origin.frames);
        }
        self.dialect.accept(from).map_err(|e| line.stamp(e, file))
    }

    fn push(&mut self, node: Node, line: &SourceLine, file: FileId) -> Result<bool, AsmError> {
        let from = self.dialect.walk().nodes_mut().len();
        self.dialect.walk().push_node(node);
        self.accept(from, line, file)
    }

    /// Read an include, or load a binary, where it stands.
    fn open(
        &mut self,
        mut d: DirectiveLine,
        line: &SourceLine,
        file: FileId,
    ) -> Result<bool, AsmError> {
        for span in std::iter::once(&mut d.span).chain(d.operand_span.as_mut()) {
            span.expansion_frames.clone_from(&line.origin.frames);
        }
        let dirs = self.dialect.include_dirs().to_vec();
        let Some(files) = self.files.as_mut() else {
            // One source on its own: the dialect says why it can't.
            return self.push(flat_walk::unresolved_node(d), line, file);
        };
        // Diagnostics point at the file's name when the parse knew its column.
        let at = d.operand_span.clone().unwrap_or_else(|| d.span.clone());
        match d.kind {
            WalkDirective::Include { request } => {
                let request = in_include_dirs(
                    request,
                    &dirs,
                    files.map,
                    files.loader,
                    &files.stack,
                    &D::SEMANTICS,
                    false,
                );
                let (id, contents) = open_include(
                    &request,
                    &at,
                    files.map,
                    files.loader,
                    &files.stack,
                    &D::SEMANTICS,
                    line.origin.line as u32,
                )?;
                files.stack.push(id);
                // A label on the line is bound before anything in the file.
                if d.label.is_some() {
                    let node = Node {
                        operand_span: None,
                        label: d.label,
                        item: None,
                        source: String::new(),
                        span: d.span,
                        trivia: d.trivia,
                    };
                    self.push(node, line, file)?;
                }
                let ended = self.read_nested(&source_lines(&contents), id, false)?;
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
                let request = in_include_dirs(
                    request,
                    &dirs,
                    files.map,
                    files.loader,
                    &files.stack,
                    &D::SEMANTICS,
                    true,
                );
                let payload = incbin_payload(
                    &request,
                    offset,
                    size,
                    &at,
                    files.map,
                    files.loader,
                    &files.stack,
                    &D::SEMANTICS,
                )?;
                let node = Node {
                    operand_span: d.operand_span,
                    label: d.label,
                    item: Some(Item::Binary(payload)),
                    source: d.source,
                    span: d.span,
                    trivia: d.trivia,
                };
                self.push(node, line, file)
            }
        }
    }
}
