//! The TI TMS9900 dialect front-end (`asl` syntax).
//!
//! Assembles against [`isa::tms9900`] and produces a flat **big-endian** binary
//! at the `org`. Numbers are Intel `h`-suffix hex (shared with the 8080 dialect)
//! and decimal; registers are `r0`–`r15`. The general-addressing operand shapes
//! — `Rn`, `*Rn`, `@addr` / `@addr(Rn)`, `*Rn+` — parse into a 2-bit `T` mode +
//! 4-bit register field; a symbolic/indexed operand appends one absolute address
//! word.
//!
//! Every instruction is one 16-bit opcode word plus 0–2 extension words, emitted
//! through the engine's computed-operand seam ([`Operation::Encoded`]). The
//! opcode word is usually two literal bytes (the register / mode / count fields
//! resolve at parse time); the jump and CRU-bit classes pack a range-checked
//! displacement into the word via [`Piece::Packed`] (the jumps word-scaled, so a
//! `scale` of 2 that also enforces `asl`'s even-distance rule). Extension words —
//! symbolic addresses and immediates — are plain 16-bit [`Piece::Val`]s; the
//! source operand's precedes the destination's.
//!
//! Validated byte-identical against `asl` (`cpu TMS9900`).

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use super::asl::{self, AslChip};
use super::i8080::parse_number_intel;
use super::mos6502::{
    self, BytePrec, Caret, ExprOpts, fold_const, is_ident, split_data_items, split_first_word,
    split_top_level, string_literal,
};
use crate::ast::map_sym_expr;
use crate::dialect::Dialect;
use crate::directives::{Category, Directive, Pattern, lookup};
use crate::engine::{AsmError, BinOp, Expr, Operation, Piece, Statement};
use crate::source::{SourceLoader, SourceMap};
use isa::tms9900::{Class, Insn};

/// The TI TMS9900 dialect, optionally pricing a machine's memory wait states.
pub(crate) struct Tms9900 {
    machine: Option<&'static machine198x::MemoryTiming>,
    /// `; asm198x: workspace(<label>) = <addr>`: the workspace each asserted
    /// routine is entered with.
    entered: RefCell<BTreeMap<String, u16>>,
    /// The workspace the next instruction runs with, when the program says:
    /// set at an asserted label or by `LWPI`, and forgotten at any other
    /// label, after a context switch, or where the code is not straight-line.
    workspace: Cell<Option<u16>>,
    /// Where the next instruction follows on, if the last one was priced.
    next: Cell<Option<i64>>,
    /// Whether the last priced instruction can run on into the next: false
    /// after `JMP`, `B` and `RTWP`.
    falls: Cell<bool>,
}

impl Tms9900 {
    /// The CPU alone: cycle figures are its own clock cycles.
    pub(crate) const fn plain() -> Self {
        Self::new(None)
    }

    /// Cycle figures that include `machine`'s memory wait states.
    pub(crate) const fn on(machine: &'static machine198x::MemoryTiming) -> Self {
        Self::new(Some(machine))
    }

    const fn new(machine: Option<&'static machine198x::MemoryTiming>) -> Self {
        Self {
            machine,
            entered: RefCell::new(BTreeMap::new()),
            workspace: Cell::new(None),
            next: Cell::new(None),
            falls: Cell::new(false),
        }
    }

    /// Follow the workspace past one instruction: `LWPI` sets it from its
    /// immediate; `BLWP`, `XOP` and `RTWP` switch to one the assembler cannot
    /// see, and `X` may run any of them.
    fn follow(&self, bytes: &[u8]) {
        let word = |at: usize| Some(u16::from_be_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]));
        let mnemonic = word(0).and_then(isa::tms9900::decode).map(|i| i.mnemonic);
        self.falls
            .set(!matches!(mnemonic, Some("JMP" | "B" | "RTWP")));
        match mnemonic {
            Some("LWPI") => self.workspace.set(word(2)),
            Some("BLWP" | "XOP" | "RTWP" | "X") | None => self.workspace.set(None),
            Some(_) => {}
        }
    }
}

impl Dialect for Tms9900 {
    fn instruction_set(&self) -> &'static isa::InstructionSet {
        &isa::tms9900::SET
    }

    fn cycle_coverage(&self) -> crate::engine::CycleCoverage {
        crate::engine::CycleCoverage::Full
    }

    fn computed_timing(&self, bytes: &[u8]) -> Option<crate::engine::CycleBounds> {
        cycles(bytes, None)
    }

    fn computed_timing_at(&self, bytes: &[u8], address: i64) -> Option<crate::engine::CycleBounds> {
        // Code that does not follow on from the last priced instruction may
        // be entered with any workspace.
        if self.next.get().is_some_and(|next| next != address) {
            self.workspace.set(None);
        }
        let workspace = self.workspace.get();
        self.follow(bytes);
        self.next.set(Some(address + bytes.len() as i64));
        cycles(bytes, self.machine.map(|m| (m, address, workspace)))
    }

    fn cycle_assumptions(&self, workspaces: &BTreeMap<String, u32>) {
        *self.entered.borrow_mut() = workspaces
            .iter()
            .filter_map(|(label, &address)| Some((label.clone(), u16::try_from(address).ok()?)))
            .collect();
    }

    fn cycle_reset(&self) {
        self.workspace.set(None);
        self.next.set(None);
    }

    fn cycle_label(&self, name: &str, address: i64) -> Result<Option<u32>, String> {
        let asserted = self.entered.borrow().get(name).copied();
        // Code that runs straight on into the label is one way in the
        // assembler can see; an assertion that contradicts it is wrong.
        let falling = self.next.get() == Some(address) && self.falls.get();
        if let (Some(asserted), Some(known), true) = (asserted, self.workspace.get(), falling)
            && asserted != known
        {
            return Err(format!(
                "`workspace({name})` asserts ${asserted:04X}, but the code before it runs on \
                 into `{name}` with workspace ${known:04X}"
            ));
        }
        self.workspace.set(asserted);
        self.next.set(None);
        Ok(asserted.map(u32::from))
    }

    fn cycle_machine(&self) -> Option<&'static str> {
        self.machine.map(|m| m.machine)
    }

    fn parse(&self, source: &str) -> Result<Vec<Statement>, AsmError> {
        // Route assembly through the semantic AST (0b field-packed migration):
        // parse into a `Program`, then lower to the engine's statement stream —
        // byte-identical to the old direct parse (AE1).
        crate::ast::lower(parse_program(source)?)
    }

    fn parse_ast(&self, source: &str) -> Result<Option<crate::ast::Program>, AsmError> {
        Ok(Some(parse_program(source)?))
    }

    /// The include-capable parse (language-surface U4): the shared asl-family
    /// walk, resolving `include`/`binclude` lazily through the loader — see
    /// [`parse_program_multi`].
    fn parse_multi(
        &self,
        map: &mut SourceMap,
        loader: &dyn SourceLoader,
    ) -> Result<Vec<Statement>, AsmError> {
        crate::ast::lower(parse_program_multi(map, loader)?)
    }

    /// asl `equ` (and `name = expr`) takes no colon on its label; a colon would
    /// fail to reassemble, since the label is disambiguated by the keyword / `=`.
    fn equ_label_colon(&self) -> bool {
        false
    }
}

/// Parse TMS9900 source into the semantic [`Program`](crate::ast::Program)
/// via the shared asl-family walk ([`asl::parse_single`]): each line becomes
/// a node with its (global) label, operation, verbatim source, span, and
/// comment trivia — [`lower`](crate::ast::lower) reproduces the old
/// statements exactly. An `include`/`binclude` stays an unresolved item — the
/// target is never opened here (U4, KTD1).
pub(crate) fn parse_program(source: &str) -> Result<crate::ast::Program, AsmError> {
    asl::parse_single(Chip, source)
}

/// Parse a multi-file TMS9900 program (language-surface U4): the shared
/// asl-family interleaved walk with asl's probe-pinned semantics — see
/// [`asl::parse_multi_files`].
///
/// # Errors
/// Any per-line parse failure (stamped with its file), a missing target, an
/// include cycle, a bad `binclude` window, or the depth backstop — all at the
/// directive's span.
pub(crate) fn parse_program_multi(
    map: &mut SourceMap,
    loader: &dyn SourceLoader,
) -> Result<crate::ast::Program, AsmError> {
    asl::parse_multi_files(Chip, map, loader, &asl::SEMANTICS)
}

/// The TMS9900's hooks into the shared asl-family walk (its own comment
/// scanner, constant recogniser, label split, number lexer, and operation
/// parse).
struct Chip;

impl AslChip for Chip {
    fn processors(&self) -> &'static [&'static str] {
        &[
            "TMS9900", "TMS9940", "TMS9995", "TMS99105", "TMS99110", "TI990/*",
        ]
    }

    fn split_comment<'a>(&self, line: &'a str) -> (&'a str, Option<&'a str>) {
        split_comment(line)
    }

    fn constant(
        &self,
        code: &str,
        line: usize,
    ) -> Result<Option<(String, Expr, String)>, AsmError> {
        constant(code, line)
    }

    fn split_label<'a>(&self, code: &'a str) -> (Option<String>, &'a str) {
        split_label(code)
    }

    fn parse_op(
        &mut self,
        rest: &str,
        consts: &BTreeMap<String, i64>,
        line: usize,
    ) -> Result<Option<Operation>, AsmError> {
        parse_op(rest, consts, line)
    }

    fn value(&self, raw: &str, line: usize) -> Result<Expr, AsmError> {
        value(raw, line)
    }
}

/// Split a line into its code and its `;` comment (leading `;` and whitespace
/// trimmed) for carrying comments as AST trivia. Defined via [`strip_comment`] so
/// the comment is exactly what it removes — no behaviour change to assembly.
fn split_comment(line: &str) -> (&str, Option<&str>) {
    let code = strip_comment(line);
    let comment = (code.len() < line.len()).then(|| line[code.len()..].trim_end());
    (code, comment)
}

fn strip_comment(line: &str) -> &str {
    let (mut in_char, mut in_str) = (false, false);
    for (i, b) in line.bytes().enumerate() {
        match b {
            b'\'' if !in_str => in_char = !in_char,
            b'"' if !in_char => in_str = !in_str,
            b';' if !in_char && !in_str => return &line[..i],
            _ => {}
        }
    }
    line
}

/// `NAME EQU expr` or `NAME = expr`. Returns the name, the value expression, and
/// the operation's source text (`EQU expr` / `= expr`) so the formatter can
/// re-emit `NAME <source>` with the label kept on the same line.
fn constant(code: &str, line: usize) -> Result<Option<(String, Expr, String)>, AsmError> {
    let (first, rest) = split_first_word(code);
    if !rest.is_empty() {
        let (kw, tail) = split_first_word(rest);
        if kw.eq_ignore_ascii_case("equ") && is_ident(first) {
            return Ok(Some((
                first.to_string(),
                value(tail, line)?,
                rest.trim().to_string(),
            )));
        }
    }
    if let Some(eq) = mos6502::assignment_split(code) {
        let name = code[..eq].trim();
        if is_ident(name) {
            return Ok(Some((
                name.to_string(),
                value(code[eq + 1..].trim(), line)?,
                code[eq..].trim().to_string(),
            )));
        }
    }
    Ok(None)
}

fn split_label(code: &str) -> (Option<String>, &str) {
    if code.starts_with([' ', '\t']) {
        return (None, code.trim());
    }
    let trimmed = code.trim();
    let (word, rest) = split_first_word(trimmed);
    match word.strip_suffix(':') {
        Some(name) if is_ident(name) => (Some(name.to_string()), rest),
        _ => (None, trimmed),
    }
}

/// What this dialect accepts beyond its instruction set.
///
/// asl is the reference for this chip. The ignored spellings emit no bytes
/// and change no encoding, so source carrying them assembles unchanged.
pub const DIRECTIVES: &[Directive] = &[
    Directive {
        id: "org",
        pattern: Pattern::Exact(&["org", "aorg", "rorg"]),
        category: Category::Operation,
    },
    Directive {
        id: "bytes",
        pattern: Pattern::Exact(&["byte", "db", "dc.b"]),
        category: Category::Operation,
    },
    Directive {
        id: "words",
        pattern: Pattern::Exact(&["word", "data", "dw", "dc.w"]),
        category: Category::Operation,
    },
    Directive {
        id: "ignored",
        pattern: Pattern::Exact(&["end", "title", "page", "aseg", "listing", "supmode"]),
        category: Category::Ignored,
    },
];

fn parse_op(
    rest: &str,
    consts: &BTreeMap<String, i64>,
    line: usize,
) -> Result<Option<Operation>, AsmError> {
    let (word, args) = split_first_word(rest);
    // Dispatch through the declared surface: a spelling the declaration
    // does not carry cannot be accepted here. See `crate::directives`.
    let op = match lookup(DIRECTIVES, word)
        .or_else(|| lookup(super::asl::SEMANTIC_DIRECTIVES, word))
    {
        Some(directive) => match directive.category {
            Category::Ignored => return Ok(None),
            Category::ExpressionWord => {
                return Err(AsmError::new(
                    line,
                    crate::directives::not_a_statement(word),
                ));
            }
            Category::KnownUnsupported => {
                return Err(AsmError::unsupported(
                    line,
                    format!(
                        "`{word}` is a real directive here and asm198x does not implement it yet"
                    ),
                ));
            }
            // Declared for `tms9900` only where asl itself refuses the word for the
            // binary we emit; the refusal is the match, not a gap.
            Category::RefusedByReference(rule) => {
                return Err(AsmError::new(
                    line,
                    crate::directives::refused_by_reference("asl", word, rule),
                ));
            }
            Category::Operation => match directive.id {
                "org" => Operation::Org(value(args, line)?),
                "bytes" => Operation::Bytes(byte_list(args, line)?),
                "words" => Operation::Words(value_list(args, line)?),
                other => {
                    return Err(AsmError::new(
                        line,
                        format!("`{other}` is declared but not dispatched"),
                    ));
                }
            },
        },
        None => encode(&word.to_ascii_uppercase(), args, consts, line)?,
    };
    Ok(Some(op))
}

fn byte_list(args: &str, line: usize) -> Result<Vec<Expr>, AsmError> {
    let mut out = Vec::new();
    for item in split_data_items(args) {
        if let Some(s) = string_literal(item) {
            out.extend(super::mos6502::asl_string_bytes(s).map(|b| Expr::Num(i64::from(b))));
        } else {
            out.push(value(item, line)?);
        }
    }
    Ok(out)
}

fn value_list(args: &str, line: usize) -> Result<Vec<Expr>, AsmError> {
    split_top_level(args, ',')
        .iter()
        .map(|p| value(p, line))
        .collect()
}

/// Parse a TMS9900 expression: Intel `h`-suffix hex, decimal, `'c'` character.
fn value(raw: &str, line: usize) -> Result<Expr, AsmError> {
    mos6502::parse_expr(
        raw,
        line,
        parse_number_intel,
        ExprOpts {
            logical: false,
            logical_not_tight: false,
            scoped_names: false,
            fixed_point: false,
            compare: crate::dialects::mos6502::Compare::default(),
            function: None,
            bang_is_or: false,
            prec: BytePrec::Tight,
            byte_prefix: false,
            caret: Caret::Xor,
            pc: crate::dialects::mos6502::Pc::Dollar,
        },
    )
}

fn address(raw: &str, line: usize) -> Result<Expr, AsmError> {
    // ASL reads workspace-register names as numbers in address expressions.
    Ok(map_sym_expr(
        value(raw, line)?,
        &mut |name| match parse_reg(&name) {
            Some(reg) => Expr::Num(i64::from(reg)),
            None => Expr::Sym(name),
        },
    ))
}

// ---------------------------------------------------------------------------
// Instruction encoding
// ---------------------------------------------------------------------------

/// A parsed general-addressing operand: its 2-bit `T` mode, 4-bit register, and,
/// for symbolic / indexed modes, the absolute address extension word.
struct General {
    t: u16,
    reg: u16,
    ext: Option<Expr>,
}

/// The two literal bytes of an opcode word, big-endian (high byte first).
fn word_lit(w: u16) -> [Piece; 2] {
    [Piece::Lit((w >> 8) as u8), Piece::Lit(w as u8)]
}

/// A plain 16-bit extension word (an absolute address or an immediate).
fn ext_piece(ext: Option<Expr>) -> Option<Piece> {
    ext.map(|expr| Piece::Val {
        expr,
        bytes: 2,
        rel: false,
        signed: false,
    })
}

fn encode(
    mn: &str,
    args: &str,
    consts: &BTreeMap<String, i64>,
    line: usize,
) -> Result<Operation, AsmError> {
    let insn = isa::tms9900::lookup(mn)
        .ok_or_else(|| AsmError::new(line, format!("unknown instruction `{mn}`")))?;
    let ops: Vec<&str> = split_top_level(args.trim(), ',')
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    let mut pieces = Vec::new();

    match insn.class {
        Class::DualGeneral => {
            let [s, d] = two(&ops, insn, line)?;
            let (src, dst) = (general(s, line)?, general(d, line)?);
            let w = insn.base | (dst.t << 10) | (dst.reg << 6) | (src.t << 4) | src.reg;
            pieces.extend(word_lit(w));
            pieces.extend(ext_piece(src.ext));
            pieces.extend(ext_piece(dst.ext));
        }
        Class::DualRegDst => {
            let [s, d] = two(&ops, insn, line)?;
            let src = general(s, line)?;
            let reg = register(d, line)?;
            pieces.extend(word_lit(insn.base | (reg << 6) | (src.t << 4) | src.reg));
            pieces.extend(ext_piece(src.ext));
        }
        Class::Xop => {
            let [s, d] = two(&ops, insn, line)?;
            let src = general(s, line)?;
            let num = field(d, consts, 0, 15, "XOP number", line)?;
            pieces.extend(word_lit(insn.base | (num << 6) | (src.t << 4) | src.reg));
            pieces.extend(ext_piece(src.ext));
        }
        Class::CruMulti => {
            let [s, c] = two(&ops, insn, line)?;
            let src = general(s, line)?;
            // Count is 1..=16; 16 encodes as the 4-bit field 0.
            let count = field(c, consts, 1, 16, "CRU count", line)? & 0xF;
            pieces.extend(word_lit(insn.base | (count << 6) | (src.t << 4) | src.reg));
            pieces.extend(ext_piece(src.ext));
        }
        Class::Shift => {
            let [r, c] = two(&ops, insn, line)?;
            let reg = register(r, line)?;
            // Count is 0..=15; 0 means "count in R0".
            let count = field(c, consts, 0, 15, "shift count", line)?;
            pieces.extend(word_lit(insn.base | (count << 4) | reg));
        }
        Class::SingleGeneral => {
            let s = one(&ops, insn, line)?;
            let src = general(s, line)?;
            pieces.extend(word_lit(insn.base | (src.t << 4) | src.reg));
            pieces.extend(ext_piece(src.ext));
        }
        Class::Control => {
            if !ops.is_empty() {
                return Err(AsmError::new(line, format!("`{mn}` takes no operand")));
            }
            pieces.extend(word_lit(insn.base));
        }
        Class::ImmReg => {
            let [r, imm] = two(&ops, insn, line)?;
            let reg = register(r, line)?;
            pieces.extend(word_lit(insn.base | reg));
            pieces.extend(ext_piece(Some(value(imm, line)?)));
        }
        Class::ImmOnly => {
            let imm = one(&ops, insn, line)?;
            pieces.extend(word_lit(insn.base));
            pieces.push(asl::unsigned_word(value(imm, line)?, "control operand"));
        }
        Class::StoreReg => {
            let r = one(&ops, insn, line)?;
            pieces.extend(word_lit(insn.base | register(r, line)?));
        }
        Class::Jump => {
            let target = one(&ops, insn, line)?;
            let target = address(target.strip_prefix('@').unwrap_or(target), line)?;
            // Byte distance from the following word, word-scaled to the field.
            pieces.push(Piece::Packed {
                expr: sub(target, add(Expr::Pc, Expr::Num(2))),
                bytes: 2,
                scale: 2,
                min: -128,
                max: 127,
                mask: 0xFF,
                or_bits: u32::from(insn.base),
                what: "jump distance",
            });
        }
        Class::Cru => {
            let disp = value(one(&ops, insn, line)?, line)?;
            pieces.push(Piece::Packed {
                expr: disp,
                bytes: 2,
                scale: 1,
                min: -128,
                max: 127,
                mask: 0xFF,
                or_bits: u32::from(insn.base),
                what: "CRU bit displacement",
            });
        }
    }
    Ok(Operation::ComputedInstruction(pieces))
}

/// Clock cycles for one encoded instruction, from [`isa::tms9900::timing`].
///
/// Without a machine these are the TMS9900's own clock cycles. With one, they
/// add its memory wait states, TI's `C + W·M`, pricing each access where it
/// lands ([`isa::tms9900::timing::access_split`]):
///
/// - the instruction's own words, at their addresses;
/// - workspace registers, across WP to WP + 31 when the workspace is known;
/// - a symbolic operand, at the address in its extension word;
/// - anything else (an operand reached through a register, a context switch's
///   new workspace, or the workspace when it is not known), across the whole
///   machine, from its fewest wait states to its most.
///
/// A region whose device can stretch an access leaves the maximum open, as
/// does `X`, whose total includes an instruction chosen at run time.
fn cycles(
    bytes: &[u8],
    machine: Option<(&machine198x::MemoryTiming, i64, Option<u16>)>,
) -> Option<crate::engine::CycleBounds> {
    use isa::tms9900::timing::{Accesses, Mode, Timing, access_split, timing};
    let word = u16::from_be_bytes([*bytes.first()?, *bytes.get(1)?]);
    let timing = timing(word)?;
    let (lo, hi) = match timing.bounds() {
        Some((lo, hi)) => (lo, Some(hi)),
        None => match timing {
            Timing::Execute(own) => (own, None),
            _ => return None,
        },
    };
    let Some((machine, address, workspace)) = machine else {
        return Some(crate::engine::CycleBounds {
            min: u32::from(lo.cycles),
            max: hi.map(|h| u32::from(h.cycles)),
        });
    };
    let (low, high) = access_split(word)?;
    let blwp = isa::tms9900::decode(word).is_some_and(|i| i.mnemonic == "BLWP");
    let words: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&w| u16::from_be_bytes(w))
        .collect();
    let anywhere = Waits {
        min: u32::from(machine.fewest()),
        max: machine.most().map(u32::from),
    };
    let span = |start: u32, end: u32| {
        let mut regions = machine
            .regions
            .iter()
            .filter(|r| r.start <= end && r.end >= start)
            .peekable();
        regions.peek()?;
        Some(regions.fold(
            Waits {
                min: u32::MAX,
                max: Some(0),
            },
            |w, r| {
                Waits {
                    min: w.min.min(u32::from(r.wait_states.min())),
                    max: w
                        .max
                        .zip(r.wait_states.max())
                        .map(|(a, b)| a.max(u32::from(b))),
                }
            },
        ))
    };
    let at = |address: u32| span(address, address).unwrap_or(anywhere);
    let price = |split: &Accesses| {
        let mut total = Waits {
            min: 0,
            max: Some(0),
        };
        let fetched = usize::from(split.fetch).min(words.len());
        for i in 0..fetched {
            let pc = ((address + 2 * i as i64) & 0xFFFF) as u32;
            total = total.plus(at(pc), 1);
        }
        let ws = workspace
            .and_then(|wp| span(u32::from(wp), (u32::from(wp) + 31).min(0xFFFF)))
            .unwrap_or(anywhere);
        total = total.plus(ws, split.workspace);
        // Extension words follow the opcode, source first.
        let mut extension = 1;
        for operand in [split.source, split.destination].into_iter().flatten() {
            let waits = match operand.mode {
                Mode::Symbolic => {
                    let Some(&base) = words.get(extension) else {
                        extension += 1;
                        total = total.plus(anywhere, operand.count);
                        continue;
                    };
                    extension += 1;
                    let base = u32::from(base & !1);
                    // BLWP reads its vector's two words, at the address and
                    // the next word (MAME's blwp_mp); every other repeated
                    // access reads and then writes the same word.
                    if blwp {
                        for i in 0..u32::from(operand.count) {
                            total = total.plus(at((base + 2 * i).min(0xFFFE)), 1);
                        }
                        continue;
                    }
                    at(base)
                }
                Mode::Indexed => {
                    extension += 1;
                    anywhere
                }
                _ => anywhere,
            };
            total = total.plus(waits, operand.count);
        }
        total.plus(anywhere, split.elsewhere)
    };
    let low = price(&low);
    let high = price(&high);
    let min = u32::from(lo.cycles) + low.min;
    let max = hi.and_then(|hi| Some(u32::from(hi.cycles) + high.max?));
    Some(crate::engine::CycleBounds { min, max })
}

/// A range of wait states, open-ended when `max` is `None`.
#[derive(Clone, Copy)]
struct Waits {
    min: u32,
    max: Option<u32>,
}

impl Waits {
    /// This total plus `count` accesses that each take `each`.
    fn plus(self, each: Self, count: u8) -> Self {
        let count = u32::from(count);
        Self {
            min: self.min + each.min * count,
            max: if count == 0 {
                self.max
            } else {
                self.max.zip(each.max).map(|(a, b)| a + b * count)
            },
        }
    }
}

fn add(a: Expr, b: Expr) -> Expr {
    Expr::Bin(BinOp::Add, Box::new(a), Box::new(b))
}
fn sub(a: Expr, b: Expr) -> Expr {
    Expr::Bin(BinOp::Sub, Box::new(a), Box::new(b))
}

/// Require exactly one operand.
fn one<'a>(ops: &[&'a str], insn: &Insn, line: usize) -> Result<&'a str, AsmError> {
    match ops {
        [a] => Ok(a),
        _ => Err(AsmError::new(
            line,
            format!("`{}` takes one operand", insn.mnemonic),
        )),
    }
}

/// Require exactly two operands.
fn two<'a>(ops: &[&'a str], insn: &Insn, line: usize) -> Result<[&'a str; 2], AsmError> {
    match ops {
        [a, b] => Ok([*a, *b]),
        _ => Err(AsmError::new(
            line,
            format!("`{}` takes two operands", insn.mnemonic),
        )),
    }
}

/// Evaluate a parse-time constant field (a shift/CRU count, XOP or register
/// number) and range-check it. These fields must resolve to a constant, so a
/// forward reference is an error — as it is in `asl`.
fn field(
    tok: &str,
    consts: &BTreeMap<String, i64>,
    min: i64,
    max: i64,
    what: &str,
    line: usize,
) -> Result<u16, AsmError> {
    let v = fold_const(&value(tok, line)?, consts, line)?;
    if !(min..=max).contains(&v) {
        return Err(AsmError::new(
            line,
            format!("{what} out of range ({v}; must be {min}..={max})"),
        ));
    }
    Ok(v as u16)
}

/// Parse a bare workspace-register operand (`r0`–`r15`) to its number.
fn register(tok: &str, line: usize) -> Result<u16, AsmError> {
    parse_reg(tok).ok_or_else(|| AsmError::new(line, format!("expected a register, got `{tok}`")))
}

fn parse_reg(tok: &str) -> Option<u16> {
    tok.trim()
        .strip_prefix(['r', 'R'])
        .and_then(|n| n.parse::<u16>().ok())
        .filter(|&n| n < 16)
}

/// Parse a general-addressing operand into its `T` mode, register, and optional
/// absolute address extension word.
///
/// `Rn` (0), `*Rn` (1), `@addr` (2, reg 0), `@addr(Rn)` (2, reg n≠0), `*Rn+` (3).
fn general(tok: &str, line: usize) -> Result<General, AsmError> {
    let t = tok.trim();
    let bad = || AsmError::new(line, format!("bad operand `{tok}`"));

    // Symbolic / indexed: @addr or @addr(Rn).
    if let Some(rest) = t.strip_prefix('@') {
        if let Some(open) = rest.find('(') {
            let close = rest.rfind(')').ok_or_else(bad)?;
            let reg = parse_reg(&rest[open + 1..close]).ok_or_else(bad)?;
            if reg == 0 {
                // @addr(R0) is illegal — R0 cannot index.
                return Err(AsmError::new(line, "invalid register: R0 cannot index"));
            }
            let addr = address(&rest[..open], line)?;
            return Ok(General {
                t: 2,
                reg,
                ext: Some(addr),
            });
        }
        return Ok(General {
            t: 2,
            reg: 0,
            ext: Some(address(rest, line)?),
        });
    }

    // Indirect / autoincrement: *Rn or *Rn+.
    if let Some(rest) = t.strip_prefix('*') {
        let (body, auto) = match rest.strip_suffix('+') {
            Some(r) => (r, true),
            None => (rest, false),
        };
        let reg = parse_reg(body).ok_or_else(bad)?;
        return Ok(General {
            t: if auto { 3 } else { 1 },
            reg,
            ext: None,
        });
    }

    // Workspace register.
    let reg = parse_reg(t).ok_or_else(bad)?;
    Ok(General {
        t: 0,
        reg,
        ext: None,
    })
}
