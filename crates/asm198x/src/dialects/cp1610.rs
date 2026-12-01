//! The General Instrument CP1610 dialect front-end (`asl` syntax).
//!
//! Assembles against [`isa::cp1610`] and produces a flat **big-endian** binary at
//! the `org`, one 16-bit word per decle. Numbers are Intel `h`-suffix hex (shared
//! with the 8080 dialect) and decimal; registers are `r0`–`r7`. The jzIntv /
//! as1600 mnemonics `asl` accepts under `cpu CP-1600` are the homebrew standard.
//!
//! **Increments 1–2** cover the single-decle register / implied and shift / rotate
//! groups — one opcode word, register fields resolved at parse time.
//! **Increment 3** adds the two-decle relative branches: `Bcc`/`BEXT`/`NOPP`
//! emit a [`Piece::Branch`], whose opcode word takes a direction bit from the
//! sign of the displacement (forward `EA = PC + d`, backward `EA = PC − d − 1`).
//! **Increment 4** adds the memory / immediate addressing modes. **Increment 5**
//! adds `JUMP`/`JSR` (a three-decle absolute form whose address is split across
//! two words) and makes the engine **word-addressed** for this dialect
//! ([`addr_unit`](Dialect::addr_unit) = 2), so a label is a decle number and an
//! absolute-address operand matches `asl`. **Increment 6** adds the stateful
//! `SDBD` prefix: after it, the next immediate is emitted as two low-byte-first
//! decles (tracked by an `after_sdbd` flag through the parse loop). All ride the
//! engine's computed-operand seam ([`Operation::ComputedInstruction`]) — the
//! CP1610 is **complete**.
//!
//! Each instruction's cycles come from [`isa::cp1610::timing`]: GI's CPU
//! cycles, with no wait cycles, since what a memory access costs belongs to
//! the machine.
//!
//! Validated byte-identical against `asl` (`cpu CP-1600`).

use std::cell::Cell;
use std::collections::BTreeMap;

use super::asl::{self, AslChip};
use super::i8080::parse_number_intel;
use super::mos6502::{
    self, BytePrec, Caret, ExprOpts, fold_const, is_ident, split_data_items, split_first_word,
    split_top_level, string_literal,
};
use crate::dialect::Dialect;
use crate::directives::{Category, Directive, Pattern, lookup};
use crate::engine::{AsmError, BinOp, DiagSeverity, Expr, Operation, Piece, Statement};
use crate::source::{SourceLoader, SourceMap};
use isa::cp1610::{Class, Insn};

/// The GI CP1610 dialect, optionally pricing a machine's memory wait cycles.
#[derive(Default)]
pub(crate) struct Cp1610 {
    machine: Option<&'static machine198x::MemoryTiming>,
    /// Whether the instruction at the next address runs after `SDBD`, which
    /// changes what it costs: known when the last priced instruction runs
    /// straight on into it, unknown (`None`) after a label between them.
    sdbd: Cell<Sdbd>,
}

/// What the cycle analysis knows about `SDBD` before the next instruction.
#[derive(Clone, Copy, Default)]
enum Sdbd {
    /// Nothing priced yet, or the last instruction was not `SDBD`.
    #[default]
    Clear,
    /// The `SDBD` ends at this address.
    Before(i64),
    /// A label sits between an `SDBD` and this address, so the instruction
    /// here can be reached with or without it.
    Either(i64),
}

impl Cp1610 {
    /// The CPU alone: cycle figures are its own cycles.
    pub(crate) fn plain() -> Self {
        Self::default()
    }

    /// Cycle figures that include `machine`'s memory wait cycles.
    pub(crate) fn on(machine: &'static machine198x::MemoryTiming) -> Self {
        Self {
            machine: Some(machine),
            ..Self::default()
        }
    }
}

impl Dialect for Cp1610 {
    fn instruction_set(&self) -> &'static isa::InstructionSet {
        &isa::cp1610::SET
    }

    fn cycle_coverage(&self) -> crate::engine::CycleCoverage {
        crate::engine::CycleCoverage::Full
    }

    /// The cost with no `SDBD` before it.
    fn computed_timing(&self, bytes: &[u8]) -> Option<crate::engine::CycleBounds> {
        cycles(bytes, &[false], self.machine)
    }

    fn computed_timing_at(&self, bytes: &[u8], address: i64) -> Option<crate::engine::CycleBounds> {
        let after = match self.sdbd.get() {
            Sdbd::Before(at) if at == address => &[true][..],
            Sdbd::Either(at) if at == address => &[false, true][..],
            _ => &[false][..],
        };
        let is_sdbd = bytes == [0x00, 0x01];
        self.sdbd.set(if is_sdbd {
            Sdbd::Before(address + bytes.len() as i64 / 2)
        } else {
            Sdbd::Clear
        });
        cycles(bytes, after, self.machine)
    }

    fn cycle_machine(&self) -> Option<&'static str> {
        self.machine.map(|m| m.machine)
    }

    fn cycle_reset(&self) {
        self.sdbd.set(Sdbd::Clear);
    }

    /// A label right after `SDBD` can be reached by a jump that skips it.
    fn cycle_label(&self, _name: &str, address: i64) -> Result<Option<u32>, String> {
        if let Sdbd::Before(at) = self.sdbd.get()
            && at == address
        {
            self.sdbd.set(Sdbd::Either(at));
        }
        Ok(None)
    }

    /// The CP1610 is word-addressed: each decle is two bytes, and `asl` counts
    /// addresses in decles, so a label advances by one per two emitted bytes.
    fn addr_unit(&self) -> i64 {
        2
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

/// Parse CP1610 source into the semantic [`Program`](crate::ast::Program)
/// via the shared asl-family walk ([`asl::parse_single`]): each line becomes
/// a node with its (global) label, operation, verbatim source, span, and
/// comment trivia — [`lower`](crate::ast::lower) reproduces the old
/// statements exactly. An `include`/`binclude` stays an unresolved item — the
/// target is never opened here (U4, KTD1).
pub(crate) fn parse_program(source: &str) -> Result<crate::ast::Program, AsmError> {
    asl::parse_single(Chip { after_sdbd: false }, source)
}

/// Cycles for one instruction, from [`isa::cp1610::timing`], over each case
/// in `after`: run after `SDBD` or not. `None` when any case has no documented
/// cost, such as `SDBD` before an instruction that reads no data.
///
/// On a machine, each memory access adds that machine's wait cycles, `C + W·M`.
/// GI gives how many accesses an instruction makes but not where each lands,
/// so every access takes the machine's fewest to its most; on a machine whose
/// accesses all cost the same, such as the Intellivision, that is exact.
fn cycles(
    bytes: &[u8],
    after: &[bool],
    machine: Option<&machine198x::MemoryTiming>,
) -> Option<crate::engine::CycleBounds> {
    let word = u16::from_be_bytes([*bytes.first()?, *bytes.get(1)?]);
    let (fewest, most) = machine.map_or((0, Some(0)), |m| (m.fewest(), m.most()));
    let mut bounds: Option<crate::engine::CycleBounds> = None;
    for &sdbd in after {
        let (lo, hi) = isa::cp1610::timing::timing(word, sdbd)?.bounds();
        let min = u8::try_from(lo.total(fewest)).ok()?;
        let max = match most {
            Some(most) => Some(u8::try_from(hi.total(most)).ok()?),
            None => None,
        };
        bounds = Some(match bounds {
            None => crate::engine::CycleBounds { min, max },
            Some(b) => crate::engine::CycleBounds {
                min: b.min.min(min),
                max: b.max.zip(max).map(|(a, b)| a.max(b)),
            },
        });
    }
    bounds
}

/// Parse a multi-file CP1610 program (language-surface U4): the shared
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
    asl::parse_multi_files(
        Chip { after_sdbd: false },
        map,
        loader,
        &asl::CP1610_SEMANTICS,
    )
}

/// The CP1610's hooks into the shared asl-family walk. The one stateful
/// piece: the `SDBD` prefix flag, set by an `sdbd` line and consumed by the
/// next operation (its immediate becomes two low-byte-first decles) —
/// threaded through the walk exactly as the old parse loop did, so it also
/// crosses include boundaries in the multi-file walk.
struct Chip {
    after_sdbd: bool,
}

impl AslChip for Chip {
    fn alignment_fill(&self, value: i64) -> Vec<u8> {
        (value as u16).to_be_bytes().to_vec()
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
        _consts: &BTreeMap<String, i64>,
        line: usize,
    ) -> Result<Option<Operation>, AsmError> {
        let (word, _) = split_first_word(rest);
        let op = parse_op(rest, line, self.after_sdbd)?;
        self.after_sdbd = word.eq_ignore_ascii_case("sdbd");
        Ok(op)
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
        pattern: Pattern::Exact(&["org"]),
        category: Category::Operation,
    },
    // `byte` and `word` only. `db`, `dc.b`, `data`, `dw` and `dc.w` were
    // declared here too and asl has none of them on this chip — each answers
    // `unknown instruction` (asl 1.42, probed 2026-08-24). They came in with a
    // sweep and were never checked against the tool, so source asl refuses
    // assembled here.
    Directive {
        id: "bytes",
        pattern: Pattern::Exact(&["byte"]),
        category: Category::Operation,
    },
    Directive {
        id: "words",
        pattern: Pattern::Exact(&["word"]),
        category: Category::Operation,
    },
    Directive {
        id: "ignored",
        pattern: Pattern::Exact(&["cpu", "end", "title", "page", "aseg", "listing"]),
        category: Category::Ignored,
    },
];

fn parse_op(rest: &str, line: usize, after_sdbd: bool) -> Result<Option<Operation>, AsmError> {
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
            // Declared for `cp1610` only where asl itself refuses the word for the
            // binary we emit; the refusal is the match, not a gap.
            Category::RefusedByReference(rule) => {
                return Err(AsmError::new(
                    line,
                    crate::directives::refused_by_reference("asl", word, rule),
                ));
            }
            Category::Operation => match directive.id {
                "org" => Operation::Org(value(args, line)?),
                // asl's CP-1600 `BYTE` takes a **16-bit** operand and emits
                // its two bytes, low first, one byte per decle: `byte x'1234'`
                // is the decle pair `0034 0012`, and `byte 1` is `0001 0000`.
                // So it is a word list of half-selections, not a byte list —
                // `Operation::Bytes` packs two raw bytes into a decle, which is
                // what #227 saw. Probed against asl 1.42 by reading the
                // listing's location counter, which advances 2 per operand.
                "bytes" => byte_directive(args, line)?,
                "words" => Operation::Words(value_list(args, line)?),
                other => {
                    return Err(AsmError::new(
                        line,
                        format!("`{other}` is declared but not dispatched"),
                    ));
                }
            },
        },
        None => encode(&word.to_ascii_uppercase(), args, line, after_sdbd)?,
    };
    Ok(Some(op))
}

/// One `byte` statement.
///
/// asl's CP-1600 `BYTE` is not a byte list. Each operand is a **16-bit value**
/// whose two bytes are emitted low-first, one byte per decle: `byte x'1234'`
/// is `0034 0012` and `byte 1` is `0001 0000`. Read from asl 1.42's listing,
/// whose location counter advances two per operand whatever the value.
///
/// A string or character operand anywhere in the list makes the **whole
/// statement** emit nothing. `byte "AB"`, `byte 'A'`, `byte 1,"AB"` and
/// `byte "AB",1` all contribute no decles and advance the counter by zero —
/// the `1` does not survive its neighbour — and asl reports `0 errors, 0
/// warnings` for every one.
///
/// We emit the same nothing and **say so**. The bytes match asl exactly, which
/// is what [`syntax-stance.md`] protects; the warning is ours, and it exists
/// because a statement that vanishes without a word costs an afternoon to
/// find. Adding a diagnostic is not out-converging — no source that asl
/// accepts is refused here, and no byte changes.
///
/// [`syntax-stance.md`]: https://github.com/asm198x/asm198x/blob/main/decisions/syntax-stance.md
fn byte_directive(args: &str, line: usize) -> Result<Operation, AsmError> {
    let items = split_data_items(args);
    if items.iter().any(|i| is_text_operand(i)) {
        return Ok(Operation::Diagnose {
            severity: DiagSeverity::Warning,
            message: "asl drops this whole `byte` statement — an operand is a string or \
                      character, and that silences the numeric operands beside it too. No \
                      decles are emitted. Use `word` for text, or give each byte as a number"
                .to_string(),
        });
    }
    let mut out = Vec::new();
    for item in items {
        let v = value(item, line)?;
        out.push(Expr::Lo(Box::new(v.clone())));
        out.push(Expr::Hi(Box::new(v)));
    }
    Ok(Operation::Words(out))
}

/// A double-quoted string or a single-quoted character — the two operand
/// shapes that silence a whole `byte` statement.
fn is_text_operand(item: &str) -> bool {
    let t = item.trim();
    if string_literal(t).is_some() {
        return true;
    }
    t.len() >= 2 && t.starts_with('\'') && t.ends_with('\'')
}

fn value_list(args: &str, line: usize) -> Result<Vec<Expr>, AsmError> {
    split_top_level(args, ',')
        .iter()
        .map(|p| value(p, line))
        .collect()
}

/// Rewrite asl's CP-1600 hex — `x'1234'` — into the Intel `h`-suffix form the
/// shared tokenizer reads.
///
/// It is the chip's *native* spelling and the only hex strict asl takes here:
/// `0AAAAH`, `$AAAA` and `0xAAAA` are all refused on `cpu CP-1600` unless
/// `relaxed on` is in force, and `relaxed` changes what other literals mean, so
/// the family refuses it (#214). Our own listings speak `x'…'` for that reason,
/// which makes reading it a requirement rather than a courtesy.
///
/// Done as a rewrite before tokenizing rather than as a token: to the shared
/// lexer `x'41'` is an identifier followed by a character literal, and teaching
/// it otherwise would change every dialect that shares it for one chip's form.
/// Text inside `"…"` is left alone.
fn strict_hex(raw: &str) -> std::borrow::Cow<'_, str> {
    if !raw.contains('\'') {
        return std::borrow::Cow::Borrowed(raw);
    }
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let (mut i, mut in_str) = (0usize, false);
    while i < bytes.len() {
        if bytes[i] == b'"' {
            in_str = !in_str;
        }
        if !in_str
            && (bytes[i] == b'x' || bytes[i] == b'X')
            && bytes.get(i + 1) == Some(&b'\'')
            && let Some(end) = bytes[i + 2..].iter().position(|&b| b == b'\'')
            && end > 0
            && bytes[i + 2..i + 2 + end].iter().all(u8::is_ascii_hexdigit)
        {
            out.push('0');
            out.push_str(&raw[i + 2..i + 2 + end]);
            out.push('h');
            i += end + 3;
            continue;
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    std::borrow::Cow::Owned(out)
}

/// Parse a CP1610 expression: asl's `x'1234'` hex, Intel `h`-suffix hex,
/// decimal, `'c'` character.
fn value(raw: &str, line: usize) -> Result<Expr, AsmError> {
    let raw = &strict_hex(raw);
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
            at_is_pc: false,
        },
    )
}

// ---------------------------------------------------------------------------
// Instruction encoding
// ---------------------------------------------------------------------------

/// The two literal bytes of a decle, big-endian (high byte first). The decle is
/// 10-bit, so the high byte carries only its top two bits.
fn word_lit(w: u16) -> [Piece; 2] {
    [Piece::Lit((w >> 8) as u8), Piece::Lit(w as u8)]
}

/// A CP1610 branch piece: a two-decle relative branch whose opcode word takes a
/// direction bit (`0x20`) from the sign of the displacement. `base` is the opcode
/// with that bit clear; the decle displacement comes straight from the
/// word-addressed location counter.
fn branch(target: Expr, base: u16) -> Piece {
    Piece::Branch {
        target,
        base,
        dir_bit: 0x20,
        what: "branch",
    }
}

fn encode(mn: &str, args: &str, line: usize, after_sdbd: bool) -> Result<Operation, AsmError> {
    // Branches are multi-word with a computed, sign-directed target, so they are
    // handled ahead of the single-decle table.
    if mn.eq_ignore_ascii_case("NOPP") {
        // "Branch never" — a two-word no-op: opcode 0x0208, zero magnitude.
        if !args.trim().is_empty() {
            return Err(AsmError::new(line, "`NOPP` takes no operand"));
        }
        return Ok(Operation::ComputedInstruction(vec![
            Piece::Lit(0x02),
            Piece::Lit(0x08),
            Piece::Lit(0x00),
            Piece::Lit(0x00),
        ]));
    }
    if mn.eq_ignore_ascii_case("BEXT") {
        // `BEXT target, ec` — external-condition branch; `ec` (0–15) sits in the
        // low nibble with bit 4 set (0x210 page).
        let ops = split_top_level(args.trim(), ',');
        let [t, e] = ops.as_slice() else {
            return Err(AsmError::new(line, "`BEXT` takes a target and a condition"));
        };
        let ec = const_field(e, 0, 15, "external condition", line)?;
        return Ok(Operation::ComputedInstruction(vec![branch(
            value(t, line)?,
            0x210 | ec,
        )]));
    }
    if let Some(cond) = isa::cp1610::branch_cond(mn) {
        let target = one_str(args, mn, line)?;
        return Ok(Operation::ComputedInstruction(vec![branch(
            value(target, line)?,
            0x200 | u16::from(cond),
        )]));
    }
    if let Some(op) = encode_jump(mn, args, line)? {
        return Ok(op);
    }
    if let Some(op) = encode_mem(mn, args, line, after_sdbd)? {
        return Ok(op);
    }

    let insn = isa::cp1610::lookup(mn)
        .ok_or_else(|| AsmError::new(line, format!("unknown instruction `{mn}`")))?;
    let ops: Vec<&str> = split_top_level(args.trim(), ',')
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();

    let word = match insn.class {
        Class::Implied => {
            if !ops.is_empty() {
                return Err(AsmError::new(line, format!("`{mn}` takes no operand")));
            }
            insn.base
        }
        Class::RegUnary => {
            let r = reg(one(&ops, insn, line)?, 7, line)?;
            insn.base | r
        }
        Class::GetStatus => {
            let r = reg(one(&ops, insn, line)?, 3, line)?;
            insn.base | r
        }
        Class::RegReg => {
            let [s, d] = two(&ops, insn, line)?;
            let (src, dst) = (reg(s, 7, line)?, reg(d, 7, line)?);
            insn.base | (src << 3) | dst
        }
        Class::Shift => {
            // `mn Rd` (shift once) or `mn Rd,2` (shift twice); R0–R3 only.
            let (r, count) = match ops.as_slice() {
                [r] => (reg(r, 3, line)?, 1),
                [r, c] => (reg(r, 3, line)?, shift_count(c, line)?),
                _ => {
                    return Err(AsmError::new(
                        line,
                        format!("`{mn}` takes a register and an optional count"),
                    ));
                }
            };
            insn.base | ((count - 1) << 2) | r
        }
    };
    Ok(Operation::ComputedInstruction(Vec::from(word_lit(word))))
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

/// Parse a register operand `r0`–`rMAX` to its number, rejecting out-of-range
/// registers (e.g. `GSWD` allows only `R0`–`R3`).
fn reg(tok: &str, max: u16, line: usize) -> Result<u16, AsmError> {
    let n = tok
        .trim()
        .strip_prefix(['r', 'R'])
        .and_then(|n| n.parse::<u16>().ok())
        .filter(|&n| n <= max);
    n.ok_or_else(|| AsmError::new(line, format!("expected register r0..r{max}, got `{tok}`")))
}

fn bin(op: BinOp, a: Expr, b: Expr) -> Expr {
    Expr::Bin(op, Box::new(a), Box::new(b))
}

/// Encode a `J`/`JE`/`JD` jump or `JSR`/`JSRE`/`JSRD` call, or `None` if `mn` is
/// neither. The three-decle form is `0x0004`, then a word carrying the return
/// register (`rr`: R4–R6 = 0–2, or 3 for a plain `J`) in bits `9:8`, the
/// interrupt action (`ii`: none / enable / disable = 0 / 1 / 2) in bits `1:0`,
/// and the address's high six bits (`addr >> 10`) in bits `7:2`; then a word with
/// the low ten bits (`addr & 0x3FF`). Both address words are built as expressions
/// so a forward label resolves in pass two.
fn encode_jump(mn: &str, args: &str, line: usize) -> Result<Option<Operation>, AsmError> {
    let (is_call, ii): (bool, u16) = match mn.to_ascii_uppercase().as_str() {
        "J" => (false, 0),
        "JE" => (false, 1),
        "JD" => (false, 2),
        "JSR" => (true, 0),
        "JSRE" => (true, 1),
        "JSRD" => (true, 2),
        _ => return Ok(None),
    };
    let (rr, addr) = if is_call {
        // `JSR Rr, addr` — the return register is R4–R6 (rr 0–2).
        let ops = split_top_level(args.trim(), ',');
        let [r, a] = ops.as_slice() else {
            return Err(AsmError::new(
                line,
                format!("`{mn}` takes a register and an address"),
            ));
        };
        let n = reg(r, 7, line)?;
        if !(4..=6).contains(&n) {
            return Err(AsmError::new(
                line,
                "`JSR` return register must be r4, r5 or r6",
            ));
        }
        (n - 4, value(a, line)?)
    } else {
        // `J addr` — no return register; rr is 3.
        (3, value(one_str(args, mn, line)?, line)?)
    };
    let regint = (rr << 8) | ii;
    // decle2 = regint | ((addr >> 10) & 0x3F) << 2
    let hi = bin(
        BinOp::Shl,
        bin(
            BinOp::And,
            bin(BinOp::Shr, addr.clone(), Expr::Num(10)),
            Expr::Num(0x3F),
        ),
        Expr::Num(2),
    );
    let decle2 = bin(BinOp::Or, Expr::Num(i64::from(regint)), hi);
    let decle3 = bin(BinOp::And, addr, Expr::Num(0x3FF));
    Ok(Some(Operation::ComputedInstruction(vec![
        Piece::Lit(0x00),
        Piece::Lit(0x04),
        ext_word(decle2),
        ext_word(decle3),
    ])))
}

/// A plain 16-bit extension word — a direct address or an immediate, in the
/// following decle.
fn ext_word(expr: Expr) -> Piece {
    Piece::Val {
        expr,
        bytes: 2,
        rel: false,
        signed: false,
    }
}

/// Parse an indirect pointer register `R1`–`R6` to its mode (1–6). The `@` sits
/// on the mnemonic (`MVI@`), not the operand, so the register is written bare.
/// `R0` is not a pointer (mode 0 is direct addressing) and `R7` is the immediate
/// mode, so both are rejected here — matching `asl`.
fn ptr_reg(tok: &str, line: usize) -> Result<u16, AsmError> {
    let n = tok
        .trim()
        .strip_prefix(['r', 'R'])
        .and_then(|n| n.parse::<u16>().ok())
        .filter(|&n| (1..=6).contains(&n));
    n.ok_or_else(|| AsmError::new(line, format!("expected pointer r1..r6, got `{tok}`")))
}

/// Encode a memory-referencing instruction (`MVI`/`MVO`/`ADD`/… and `PSHR`/
/// `PULR`), or `None` if `mn` is not one — leaving it to the single-decle table.
/// The mnemonic suffix picks the addressing mode: bare = direct (`mm=0`, a
/// following address word), `@` = indirect `@R1`–`@R6` (`mm=1..6`), `I` =
/// immediate (`mm=7`, a following value word). `MVO` is a store, so its register
/// operand comes first; the loads/ALU ops take the register last.
fn encode_mem(
    mn: &str,
    args: &str,
    line: usize,
    after_sdbd: bool,
) -> Result<Option<Operation>, AsmError> {
    let upper = mn.to_ascii_uppercase();
    // `PSHR`/`PULR` are the R6-stack aliases of `MVO@ Rs,R6` / `MVI@ R6,Rd`.
    if upper == "PSHR" || upper == "PULR" {
        let r = reg(one_str(args, mn, line)?, 7, line)?;
        let base = if upper == "PSHR" { 0x240 } else { 0x280 };
        return Ok(Some(Operation::ComputedInstruction(Vec::from(word_lit(
            base | (6 << 3) | r,
        )))));
    }

    // Classify the mnemonic into its family and addressing mode by suffix.
    let (fam_name, mode): (&str, MemMode) = if let Some(f) = upper.strip_suffix('@') {
        (f, MemMode::Indirect)
    } else if let Some(f) = upper.strip_suffix('I').filter(|f| is_mem_family(f)) {
        (f, MemMode::Immediate)
    } else {
        (upper.as_str(), MemMode::Direct)
    };
    let Some(fam) = isa::cp1610::mem_family_by_name(fam_name) else {
        return Ok(None); // not a memory instruction
    };

    let ops: Vec<&str> = split_top_level(args.trim(), ',')
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    let [a, b] = ops.as_slice() else {
        return Err(AsmError::new(line, format!("`{mn}` takes two operands")));
    };

    let pieces = match mode {
        MemMode::Direct => {
            // Loads/ALU: `MN addr, Rd`. Store: `MN Rs, addr`.
            let (reg_tok, addr_tok) = if fam.store { (a, b) } else { (b, a) };
            let r = reg(reg_tok, 7, line)?;
            vec![
                Piece::Lit((fam.base >> 8) as u8),
                Piece::Lit((fam.base | r) as u8),
                ext_word(value(addr_tok, line)?),
            ]
        }
        MemMode::Indirect => {
            // Loads/ALU: `MN@ @Rp, Rd`. Store: `MN@ Rs, @Rp`.
            let (ptr_tok, reg_tok) = if fam.store { (b, a) } else { (a, b) };
            let m = ptr_reg(ptr_tok, line)?;
            let r = reg(reg_tok, 7, line)?;
            Vec::from(word_lit(fam.base | (m << 3) | r))
        }
        MemMode::Immediate => {
            if fam.store {
                return Err(AsmError::new(line, "`MVO` has no immediate form"));
            }
            // `MNI imm, Rd`.
            let r = reg(b, 7, line)?;
            let imm = value(a, line)?;
            let mut v = vec![
                Piece::Lit((fam.base >> 8) as u8),
                Piece::Lit((fam.base | (7 << 3) | r) as u8),
            ];
            if after_sdbd {
                // Under `SDBD` the immediate is two decles, low byte first.
                v.push(ext_word(bin(BinOp::And, imm.clone(), Expr::Num(0xFF))));
                v.push(ext_word(bin(
                    BinOp::And,
                    bin(BinOp::Shr, imm, Expr::Num(8)),
                    Expr::Num(0xFF),
                )));
            } else {
                v.push(ext_word(imm));
            }
            v
        }
    };
    Ok(Some(Operation::ComputedInstruction(pieces)))
}

/// Whether `name` (already upper-case) is a memory family mnemonic.
fn is_mem_family(name: &str) -> bool {
    isa::cp1610::mem_family_by_name(name).is_some()
}

/// The addressing mode a memory mnemonic's suffix selects.
enum MemMode {
    Direct,
    Indirect,
    Immediate,
}

/// Require exactly one operand from a raw argument string (a branch target).
fn one_str<'a>(args: &'a str, mn: &str, line: usize) -> Result<&'a str, AsmError> {
    let ops: Vec<&str> = split_top_level(args.trim(), ',')
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    match ops.as_slice() {
        [a] => Ok(a),
        _ => Err(AsmError::new(line, format!("`{mn}` takes one operand"))),
    }
}

/// Evaluate a constant field (e.g. `BEXT`'s external condition) and range-check
/// it. It must resolve to a constant, so a forward reference is an error.
fn const_field(tok: &str, min: i64, max: i64, what: &str, line: usize) -> Result<u16, AsmError> {
    let v = fold_const(&value(tok, line)?, &BTreeMap::new(), line)?;
    if !(min..=max).contains(&v) {
        return Err(AsmError::new(
            line,
            format!("{what} out of range ({v}; must be {min}..={max})"),
        ));
    }
    Ok(v as u16)
}

/// Parse a shift count — either `1` or `2` (a shift shifts once or twice).
fn shift_count(tok: &str, line: usize) -> Result<u16, AsmError> {
    match tok.trim() {
        "1" => Ok(1),
        "2" => Ok(2),
        other => Err(AsmError::new(
            line,
            format!("shift count must be 1 or 2, got `{other}`"),
        )),
    }
}

#[cfg(test)]
mod tests {
    use crate::assemble_cp1610 as asm;

    fn bytes(src: &str) -> Vec<u8> {
        asm(&format!("\tcpu CP-1600\n\torg x'0000'\n{src}"))
            .expect(src)
            .bytes
    }

    /// asl's `BYTE` takes a 16-bit operand and emits its two bytes low-first,
    /// one byte per decle — so an operand is two decles whatever its value,
    /// and `word` beside it is one. Byte-compared against asl 1.42 + p2bin
    /// (#227); the differential holds the arbitrated version.
    #[test]
    fn byte_emits_two_decles_per_operand() {
        assert_eq!(bytes("\tbyte x'1234'\n"), vec![0x00, 0x34, 0x00, 0x12]);
        assert_eq!(bytes("\tbyte 1\n"), vec![0x00, 0x01, 0x00, 0x00]);
        assert_eq!(bytes("\tbyte x'100'\n"), vec![0x00, 0x00, 0x00, 0x01]);
        assert_eq!(
            bytes("\tbyte 1,2\n"),
            vec![0x00, 0x01, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00]
        );
        // A `word` is one decle, which is what makes `byte` the odd one.
        assert_eq!(bytes("\tword x'1234'\n"), vec![0x12, 0x34]);
    }

    /// A string or character operand silences the whole statement — the
    /// numeric operands beside it do not survive. asl says nothing about it;
    /// we emit the same bytes and warn, which is additive rather than a
    /// divergence: no source asl accepts is refused, and no byte changes.
    ///
    /// The wording is pinned here rather than diffed against a reference,
    /// per `decisions/verifying-non-byte-behaviour.md`: the diagnostic is ours.
    #[test]
    fn a_text_operand_silences_the_statement_and_warns() {
        for src in [
            "\tbyte \"AB\"\n",
            "\tbyte 'A'\n",
            "\tbyte 1,\"AB\"\n",
            "\tbyte \"AB\",1\n",
            "\tbyte 1,'A'\n",
        ] {
            let out = asm(&format!(
                "\tcpu CP-1600\n\torg x'0000'\n{src}\tword x'FFFF'\n"
            ))
            .unwrap_or_else(|e| panic!("{src} must still assemble: {e}"));
            assert_eq!(out.bytes, vec![0xFF, 0xFF], "{src} emits no decles");
            let w = out
                .warnings
                .first()
                .unwrap_or_else(|| panic!("{src} must warn"));
            assert!(w.message.contains("string or character"), "{w}");
            assert!(w.message.contains("silences"), "{w}");
        }
        // And a numeric list warns about nothing.
        let out = asm("\tcpu CP-1600\n\torg x'0000'\n\tbyte 1,2\n").expect("numeric");
        assert!(out.warnings.is_empty(), "{:?}", out.warnings);
    }
}
