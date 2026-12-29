//! The Texas Instruments TMS7000 dialect front-end (asl syntax).
//!
//! Assembles against [`isa::tms7000`] and produces a flat binary at the `org`.
//! Numbers are Intel `H`-suffix hex (shared with the 8080 dialect). Operands are
//! classified by spelling: `A`/`B` the accumulators, `%n` or `#n` an
//! immediate, `Rn` a register-file byte, and `Pn` a peripheral byte. Instructions
//! with extended addresses accept an optional `@` on absolute and B-indexed
//! addresses, or `*Rn` for indirect addressing. The classified operands select
//! the spec form (its mode label), and the operand bytes follow in order.
//!
//! Relative offsets (jumps, `BTJO`/`DJNZ`, …) are standard 8-bit signed from the
//! following instruction, so everything is a fixed-slot [`Operation::Instruction`]
//! — only `TRAP n` (opcode `0xFF - n`) is a single computed byte. Validated
//! byte-identical against `asl` (`cpu TMS70C00`).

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
use crate::engine::{AsmError, Expr, Operation, Piece, Statement};
use crate::source::{SourceLoader, SourceMap};

/// The Texas Instruments TMS7000 dialect.
pub(crate) struct Tms7000;

impl Dialect for Tms7000 {
    /// Fixed-slot instructions lower by form and capture cycles; the ones on
    /// the computed-operand seam pre-encode into pieces and capture nothing,
    /// so an absent record is not proof of data (#497).
    fn cycle_coverage(&self) -> crate::dialect::CycleCoverage {
        crate::dialect::CycleCoverage::Partial
    }
    fn instruction_set(&self) -> &'static isa::InstructionSet {
        &isa::tms7000::SET
    }

    fn resolved_operand(
        &self,
        mnemonic: &str,
        _form: &isa::Form,
        slot: &isa::Operand,
        _pc: i64,
        value: i64,
    ) -> Result<i64, &'static str> {
        // ASL's bit-test branches calculate the displacement directly,
        // including signed targets. Its jump and DJNZ forms check the address.
        if matches!(slot.kind, isa::OperandKind::RelativePc)
            && !matches!(mnemonic, "BTJO" | "BTJZ" | "BTJOP" | "BTJZP")
        {
            asl::branch_address(value, 0xFFFF)
        } else {
            Ok(value)
        }
    }

    /// asl leaves reserved space and `org` gaps as holes; `p2bin`, the converter
    /// that turns asl's object into a binary, fills them with `$FF`. Matching the
    /// reference pipeline byte-for-byte means reserving `$FF`, not `$00`.
    fn gap_fill(&self) -> u8 {
        0xFF
    }

    /// asl writes nothing for reserved space, and `p2bin` materialises only the
    /// gaps inside the written range — so a trailing `ds` is absent from the
    /// image rather than filled.
    fn trims_trailing_gap(&self) -> bool {
        true
    }

    fn parse(&self, source: &str) -> Result<Vec<Statement>, AsmError> {
        // Route assembly through the semantic AST (0b straggler migration): parse
        // into a `Program`, then lower to the engine's statement stream —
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

    /// asl `equ` takes no colon on its label (`name equ …`); a colon would fail
    /// to reassemble, since the label is disambiguated by the keyword.
    fn equ_label_colon(&self) -> bool {
        false
    }
}

/// Parse TMS7000 source into the semantic [`Program`](crate::ast::Program)
/// via the shared asl-family walk ([`asl::parse_single`]): each line becomes
/// a node with its (global) label, operation, verbatim source, span, and
/// comment trivia — [`lower`](crate::ast::lower) reproduces the old
/// statements exactly. An `include`/`binclude` stays an unresolved item — the
/// target is never opened here (U4, KTD1).
pub(crate) fn parse_program(source: &str) -> Result<crate::ast::Program, AsmError> {
    asl::parse_single(Chip, source)
}

/// Parse a multi-file TMS7000 program (language-surface U4): the shared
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

/// The TMS7000's hooks into the shared asl-family walk (its own comment
/// scanner, constant recogniser, label split, number lexer, and operation
/// parse).
struct Chip;

impl AslChip for Chip {
    fn processors(&self) -> &'static [&'static str] {
        &["TMS70*"]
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
        parse_op(&isa::tms7000::SET, rest, line)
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
        pattern: Pattern::Exact(&["db", "byte", "dc"]),
        category: Category::Operation,
    },
    Directive {
        id: "words",
        pattern: Pattern::Exact(&["dw", "word", "data"]),
        category: Category::Operation,
    },
    Directive {
        id: "reserve",
        pattern: Pattern::Exact(&["ds", "bss", "block"]),
        category: Category::Operation,
    },
    Directive {
        id: "ignored",
        pattern: Pattern::Exact(&["end", "title", "page", "aseg", "listing"]),
        category: Category::Ignored,
    },
];

fn parse_op(
    set: &'static isa::InstructionSet,
    rest: &str,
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
            // Declared for `tms7000` only where asl itself refuses the word for the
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
                "reserve" => parse_ds(args, line)?,
                other => {
                    return Err(AsmError::new(
                        line,
                        format!("`{other}` is declared but not dispatched"),
                    ));
                }
            },
        },
        None => resolve(set, &word.to_ascii_uppercase(), args, line)?,
    };
    Ok(Some(op))
}

fn parse_ds(args: &str, line: usize) -> Result<Operation, AsmError> {
    let count = fold_const(&value(args.trim(), line)?, &BTreeMap::new(), line)?;
    let count = usize::try_from(count)
        .map_err(|_| AsmError::new(line, "`ds` count must be a non-negative constant"))?;
    Ok(Operation::Reserve(count))
}

fn byte_list(args: &str, line: usize) -> Result<Vec<Expr>, AsmError> {
    if args.trim().is_empty() {
        return Err(AsmError::new(line, "`db` needs a value"));
    }
    let mut out = Vec::new();
    for piece in split_data_items(args) {
        if let Some(text) = string_literal(piece) {
            out.extend(super::mos6502::asl_string_bytes(text).map(|b| Expr::Num(i64::from(b))));
        } else {
            out.push(value(piece, line)?);
        }
    }
    Ok(out)
}

fn value_list(args: &str, line: usize) -> Result<Vec<Expr>, AsmError> {
    if args.trim().is_empty() {
        return Err(AsmError::new(line, "`dw` needs a value"));
    }
    split_top_level(args, ',')
        .iter()
        .map(|p| value(p, line))
        .collect()
}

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

fn operand_value(raw: &str, line: usize) -> Result<Expr, AsmError> {
    Ok(map_sym_expr(
        value(raw, line)?,
        &mut |name| match builtin_address(&name) {
            Some(addr) => Expr::Num(addr),
            None => Expr::Sym(name),
        },
    ))
}

/// ASL's register and peripheral names are numeric addresses. A leading zero
/// makes the index hexadecimal, so R18 is decimal 18 and R018 is hex 18.
fn builtin_address(name: &str) -> Option<i64> {
    let (base, index) = match name.as_bytes() {
        [b'r' | b'R', ..] => (0, &name[1..]),
        [b'p' | b'P', ..] => (0x100, &name[1..]),
        _ => return None,
    };
    let index = match index.strip_prefix('0') {
        Some(hex) if !hex.is_empty() => u8::from_str_radix(hex, 16),
        _ => index.parse::<u8>(),
    };
    index.ok().map(|index| base + i64::from(index))
}

fn split_index(tok: &str) -> (&str, bool) {
    if let Some(base) = tok.strip_suffix("(B)").or_else(|| tok.strip_suffix("(b)")) {
        (base.trim_end(), true)
    } else {
        (tok, false)
    }
}

/// A classified operand.
enum Op {
    A,
    B,
    Imm(Expr),    // %n
    Reg(Expr),    // Rn
    Perip(Expr),  // Pn
    IdxImm(Expr), // %nnnn(B)
    Bare,         // an unrecognised token (e.g. the `ST` of `PUSH ST`)
}

fn classify(tok: &str, line: usize) -> Result<Op, AsmError> {
    let t = tok.trim();
    if t.eq_ignore_ascii_case("a") {
        return Ok(Op::A);
    }
    if t.eq_ignore_ascii_case("b") {
        return Ok(Op::B);
    }
    let (core, indexed) = split_index(t);
    if let Some(imm) = core.strip_prefix(['%', '#']) {
        let e = operand_value(imm, line)?;
        return Ok(if indexed { Op::IdxImm(e) } else { Op::Imm(e) });
    }
    if let Some(addr) = t.strip_prefix('@') {
        // In register/peripheral instructions an absolute address can name a
        // byte in the corresponding file. The instruction still checks the mode.
        let e = operand_value(addr, line)?;
        return Ok(match fold_const(&e, &BTreeMap::new(), line) {
            Ok(n @ 0..=0xff) => Op::Reg(Expr::Num(n)),
            Ok(n @ 0x100..=0x1ff) => Op::Perip(Expr::Num(n - 0x100)),
            _ => Op::Bare,
        });
    }
    if let Some(n) = reg_index(t, 'r') {
        return Ok(Op::Reg(value(n, line)?));
    }
    if let Some(n) = reg_index(t, 'p') {
        return Ok(Op::Perip(value(n, line)?));
    }
    Ok(Op::Bare)
}

/// The `r`/`p` register/peripheral index, e.g. `r5` → `"5"`; `None` if `tok`
/// isn't `<letter><number>`.
fn reg_index(tok: &str, letter: char) -> Option<&str> {
    let rest = tok
        .strip_prefix(letter)
        .or_else(|| tok.strip_prefix(letter.to_ascii_uppercase()))?;
    (!rest.is_empty() && rest.as_bytes()[0].is_ascii_digit()).then_some(rest)
}

/// Parse an `Rn` register operand (after a `*`), yielding its number expression.
fn reg_number(tok: &str, line: usize) -> Result<Expr, AsmError> {
    match reg_index(tok.trim(), 'r') {
        Some(n) => value(n, line),
        None => Err(AsmError::new(
            line,
            format!("expected a register, got `{tok}`"),
        )),
    }
}

/// Emit a fixed-slot instruction for a resolved `(mode, operands)`.
fn instr(mn: &str, mode: &'static str, operands: Vec<Expr>) -> Operation {
    Operation::Instruction {
        mnemonic: mn.to_string(),
        mode,
        operands,
    }
}

fn resolve(
    set: &'static isa::InstructionSet,
    mn: &str,
    args: &str,
    line: usize,
) -> Result<Operation, AsmError> {
    // Condition-code aliases.
    let mn = match mn {
        "JLT" => "JN",
        "JEQ" => "JZ",
        "JHS" => "JC",
        "JGT" => "JP",
        "JGE" => "JPZ",
        "JNE" => "JNZ",
        "JL" => "JNC",
        other => other,
    };

    // TRAP n → opcode 0xFF - n (n = 0..23), a single computed byte.
    if mn == "TRAP" {
        let n = fold_const(&value(args.trim(), line)?, &BTreeMap::new(), line)?;
        if !(0..=23).contains(&n) {
            return Err(AsmError::new(line, "TRAP number must be 0..23"));
        }
        return Ok(Operation::Encoded(vec![Piece::Lit(0xFF - n as u8)]));
    }

    // A word this instruction set does not have is refused as one, before any
    // operand handling. Reaching the operand split first reported "expected two
    // operands", which names nothing and points at operands that were never the
    // problem.
    //
    // It sits **after** `TRAP`, not before: `TRAP n` is computed here rather
    // than held in the spec (opcode `0xFF - n`), so the spec does not carry the
    // mnemonic and a guard above this arm refuses a real instruction. The
    // condition-code aliases above are remapped first for the same reason —
    // `JLT` has to become `JN` before it is judged.
    if set.instruction(mn).is_none() {
        return Err(AsmError::new(line, format!("unknown instruction `{mn}`")));
    }

    let ops: Vec<&str> = if args.trim().is_empty() {
        Vec::new()
    } else {
        split_top_level(args, ',')
    };

    // Implied and single-operand jump-like mnemonics resolve by group.
    match mn {
        // Implied (no operand).
        "NOP" | "IDLE" | "EINT" | "DINT" | "SETC" | "CLRC" | "STSP" | "LDSP" | "RETS" | "RETI"
        | "TSTA" | "TSTB" => return Ok(instr(mn, "", vec![])),
        // Relative jumps: one target.
        "JMP" | "JN" | "JZ" | "JC" | "JP" | "JPZ" | "JNZ" | "JNC" => {
            let target = one(&ops, line)?;
            return Ok(instr(mn, "", vec![value(target, line)?]));
        }
        _ => {}
    }

    // Extended-addressing ops: a single addressing operand.
    if matches!(mn, "LDA" | "STA" | "BR" | "CALL" | "CMPA") {
        return extended(mn, one(&ops, line)?, line);
    }

    // Single-register ops (+ DJNZ, PUSH/POP with status).
    if let Some(op) = single_reg(mn, &ops, line)? {
        return Ok(op);
    }

    // MOVD: the 16-bit-immediate / register-pair / indexed double move.
    if mn == "MOVD" {
        return movd(&ops, line);
    }

    // Peripheral ops.
    if matches!(mn, "MOVP" | "ANDP" | "ORP" | "XORP" | "BTJOP" | "BTJZP") {
        return peripheral(mn, &ops, line);
    }

    // Everything else is a dual-operand ALU op (MOV/AND/…/DSB, BTJO/BTJZ).
    dual(set, mn, &ops, line)
}

fn one<'a>(ops: &[&'a str], line: usize) -> Result<&'a str, AsmError> {
    match ops {
        [a] => Ok(a.trim()),
        _ => Err(AsmError::new(line, "expected one operand")),
    }
}

/// `LDA`/`STA`/`BR`/`CALL`/`CMPA`: absolute, indirect, or B-indexed.
fn extended(mn: &str, arg: &str, line: usize) -> Result<Operation, AsmError> {
    if let Some(reg) = arg.strip_prefix('*') {
        return Ok(instr(mn, "*", vec![reg_number(reg, line)?]));
    }
    if arg.starts_with(['%', '#']) {
        return Err(AsmError::new(
            line,
            format!("`{mn}` needs an absolute, indirect, or B-indexed address"),
        ));
    }
    let (core, indexed) = split_index(arg);
    if mn == "CMPA" && arg.eq_ignore_ascii_case("b") {
        return Ok(instr("CMP", "b,a", vec![]));
    }
    let addr = match arg {
        "A" | "a" => Expr::Num(0),
        "B" | "b" => Expr::Num(1),
        _ => operand_value(core.strip_prefix('@').unwrap_or(core), line)?,
    };
    // CMPA shares CMP's short register-file form, unlike LDA and STA.
    if mn == "CMPA"
        && !indexed
        && fold_const(&addr, &BTreeMap::new(), line).is_ok_and(|n| (0..=0xff).contains(&n))
    {
        return Ok(instr("CMP", "rn,a", vec![addr]));
    }
    Ok(instr(mn, if indexed { "@(b)" } else { "@" }, vec![addr]))
}

/// The single-register op families, keyed by mnemonic. Returns `None` if `mn`
/// isn't one of them (so the caller falls through to the dual-operand path).
fn single_reg(mn: &str, ops: &[&str], line: usize) -> Result<Option<Operation>, AsmError> {
    let plain = matches!(
        mn,
        "DEC" | "INC" | "INV" | "CLR" | "XCHB" | "SWAP" | "DECD" | "RR" | "RRC" | "RL" | "RLC"
    );
    if plain {
        let op = match classify(one(ops, line)?, line)? {
            Op::A => instr(mn, "a", vec![]),
            Op::B => instr(mn, "b", vec![]),
            Op::Reg(e) => instr(mn, "rn", vec![e]),
            _ => return Err(AsmError::new(line, format!("`{mn}` needs A, B, or Rn"))),
        };
        return Ok(Some(op));
    }
    if matches!(mn, "PUSH" | "POP") {
        return match classify(one(ops, line)?, line)? {
            Op::A => Ok(Some(instr(mn, "a", vec![]))),
            Op::B => Ok(Some(instr(mn, "b", vec![]))),
            Op::Reg(e) => Ok(Some(instr(mn, "rn", vec![e]))),
            Op::Bare if one(ops, line)?.eq_ignore_ascii_case("st") => {
                Ok(Some(instr(mn, "st", vec![])))
            }
            _ => Err(AsmError::new(line, format!("`{mn}` needs A, B, Rn, or ST"))),
        };
    }
    if mn == "DJNZ" {
        return match ops {
            [reg, target] => {
                let t = value(target.trim(), line)?;
                match classify(reg, line)? {
                    Op::A => Ok(Some(instr(mn, "a", vec![t]))),
                    Op::B => Ok(Some(instr(mn, "b", vec![t]))),
                    Op::Reg(e) => Ok(Some(instr(mn, "rn", vec![e, t]))),
                    _ => Err(AsmError::new(line, "DJNZ needs A, B, or Rn")),
                }
            }
            _ => Err(AsmError::new(line, "DJNZ needs a register and a target")),
        };
    }
    Ok(None)
}

/// `MOVD`: `%nnnn,Rn` / `Rn,Rn` / `%nnnn(B),Rn`.
fn movd(ops: &[&str], line: usize) -> Result<Operation, AsmError> {
    let [src, dst] = two(ops, line)?;
    let d = match classify(dst, line)? {
        Op::Reg(e) => e,
        Op::A => Expr::Num(0),
        Op::B => Expr::Num(1),
        _ => return Err(AsmError::new(line, "MOVD destination must be a register")),
    };
    match classify(src, line)? {
        Op::Imm(e) => Ok(instr("MOVD", "%n,rn", vec![e, d])),
        Op::IdxImm(e) => Ok(instr("MOVD", "%n(b),rn", vec![e, d])),
        Op::Reg(e) => Ok(instr("MOVD", "rn,rn", vec![e, d])),
        _ => Err(AsmError::new(
            line,
            "MOVD source must be %nnnn, %nnnn(B), or Rn",
        )),
    }
}

/// The peripheral ops: `MOVP` (both directions) and the write/bit-test ops.
fn peripheral(mn: &str, ops: &[&str], line: usize) -> Result<Operation, AsmError> {
    // BTJOP/BTJZP carry a trailing jump target.
    let (pair, target) = if matches!(mn, "BTJOP" | "BTJZP") {
        match ops {
            [a, b, t] => ([*a, *b], Some(value(t.trim(), line)?)),
            _ => {
                return Err(AsmError::new(
                    line,
                    format!("`{mn}` needs src, Pn, and a target"),
                ));
            }
        }
    } else {
        (two(ops, line)?, None)
    };
    let src = classify(pair[0], line)?;
    let dst = classify(pair[1], line)?;
    let push = |mode: &'static str, mut v: Vec<Expr>| {
        if let Some(t) = target.clone() {
            v.push(t);
        }
        instr(mn, mode, v)
    };
    // MOVP additionally reads a peripheral into A/B.
    if mn == "MOVP" {
        if let (Op::Perip(p), Op::A) = (&src, &dst) {
            return Ok(instr(mn, "pn,a", vec![p.clone()]));
        }
        if let (Op::Perip(p), Op::B) = (&src, &dst) {
            return Ok(instr(mn, "pn,b", vec![p.clone()]));
        }
    }
    match (src, dst) {
        (Op::A, Op::Perip(p)) => Ok(push("a,pn", vec![p])),
        (Op::B, Op::Perip(p)) => Ok(push("b,pn", vec![p])),
        (Op::Imm(i), Op::Perip(p)) => Ok(push("%n,pn", vec![i, p])),
        _ => Err(AsmError::new(
            line,
            format!("`{mn}` operands must be A/B/%n and Pn"),
        )),
    }
}

/// The dual-operand ALU ops (and the special `MOV A,B` / `A,Rn` / `B,Rn` forms).
fn dual(
    set: &'static isa::InstructionSet,
    mn: &str,
    ops: &[&str],
    line: usize,
) -> Result<Operation, AsmError> {
    // BTJO/BTJZ carry a relative target as a third operand.
    let (src_s, dst_s, target) = if matches!(mn, "BTJO" | "BTJZ") {
        match ops {
            [s, d, t] => (*s, *d, Some(value(t.trim(), line)?)),
            _ => {
                return Err(AsmError::new(
                    line,
                    format!("`{mn}` needs src, dst, and a target"),
                ));
            }
        }
    } else {
        let [s, d] = two(ops, line)?;
        (s, d, None)
    };
    let src = classify(src_s, line)?;
    let dst = classify(dst_s, line)?;

    // The MOV mnemonic carries three forms the dual grid lacks.
    if mn == "MOV" {
        match (&src, &dst) {
            (Op::A, Op::B) => return Ok(instr(mn, "a,b", vec![])),
            (Op::A, Op::Reg(r)) => return Ok(instr(mn, "a,rn", vec![r.clone()])),
            (Op::B, Op::Reg(r)) => return Ok(instr(mn, "b,rn", vec![r.clone()])),
            _ => {}
        }
    }

    let with_t = |mut v: Vec<Expr>| {
        if let Some(t) = target.clone() {
            v.push(t);
        }
        v
    };

    let (mode, vals): (&'static str, Vec<Expr>) = match (src, dst) {
        (Op::Reg(s), Op::A) => ("rn,a", vec![s]),
        (Op::Imm(i), Op::A) => ("%n,a", vec![i]),
        (Op::Reg(s), Op::B) => ("rn,b", vec![s]),
        (Op::Reg(s), Op::Reg(d)) => ("rn,rn", vec![s, d]),
        (Op::Imm(i), Op::B) => ("%n,b", vec![i]),
        (Op::B, Op::A) => ("b,a", vec![]),
        (Op::Imm(i), Op::Reg(d)) => ("%n,rn", vec![i, d]),
        _ => {
            return Err(AsmError::new(
                line,
                format!("`{mn}`: unsupported operand combination"),
            ));
        }
    };
    let _ = set;
    Ok(instr(mn, mode, with_t(vals)))
}

fn two<'a>(ops: &[&'a str], line: usize) -> Result<[&'a str; 2], AsmError> {
    match ops {
        [a, b] => Ok([a.trim(), b.trim()]),
        _ => Err(AsmError::new(line, "expected two operands")),
    }
}

#[cfg(test)]
mod tests {
    use crate::assemble_tms7000 as asm;

    fn bytes(src: &str) -> Vec<u8> {
        asm(src).expect("assemble").bytes
    }

    #[test]
    fn dual_operand_alu() {
        assert_eq!(bytes(" mov r5,a\n"), vec![0x12, 0x05]);
        assert_eq!(bytes(" mov %42h,a\n"), vec![0x22, 0x42]);
        assert_eq!(bytes(" mov r5,r6\n"), vec![0x42, 0x05, 0x06]);
        assert_eq!(bytes(" mov b,a\n"), vec![0x62]);
        assert_eq!(bytes(" mov %42h,r5\n"), vec![0x72, 0x42, 0x05]);
        assert_eq!(bytes(" add r5,a\n"), vec![0x18, 0x05]);
        assert_eq!(bytes(" cmp b,a\n"), vec![0x6D]);
    }

    #[test]
    fn special_mov_and_single_register() {
        assert_eq!(bytes(" mov a,b\n"), vec![0xC0]);
        assert_eq!(bytes(" mov a,r5\n"), vec![0xD0, 0x05]);
        assert_eq!(bytes(" mov b,r5\n"), vec![0xD1, 0x05]);
        assert_eq!(bytes(" dec a\n"), vec![0xB2]);
        assert_eq!(bytes(" inc b\n"), vec![0xC3]);
        assert_eq!(bytes(" clr r200\n"), vec![0xD5, 0xC8]);
        assert_eq!(bytes(" rlc b\n"), vec![0xCF]);
        assert_eq!(bytes(" tstb\n"), vec![0xC1]);
    }

    #[test]
    fn peripheral_and_extended() {
        assert_eq!(bytes(" movp p6,a\n"), vec![0x80, 0x06]);
        assert_eq!(bytes(" movp a,p6\n"), vec![0x82, 0x06]);
        assert_eq!(bytes(" andp %0fh,p6\n"), vec![0xA3, 0x0F, 0x06]);
        assert_eq!(bytes(" lda @1234h\n"), vec![0x8A, 0x12, 0x34]);
        assert_eq!(bytes(" lda *r5\n"), vec![0x9A, 0x05]);
        assert_eq!(bytes(" br @1234h(b)\n"), vec![0xAC, 0x12, 0x34]);
        assert_eq!(bytes(" call *r5\n"), vec![0x9E, 0x05]);
        assert_eq!(bytes(" movd %1234h,r4\n"), vec![0x88, 0x12, 0x34, 0x04]);
        assert_eq!(bytes(" movd r2,r4\n"), vec![0x98, 0x02, 0x04]);
    }

    #[test]
    fn relative_branch_checks_the_unsigned_address() {
        assert_eq!(bytes(" djnz a,0\n"), [0xBA, 0xFE]);
        assert_eq!(bytes(" org 0fffeh\n djnz a,65535\n"), [0xBA, 0xFF]);
        assert!(asm(" djnz a,-1\n").is_err());
        assert!(asm(" btjo r18,r18,-1\n").is_ok());
        assert!(asm(" org 0fffeh\n djnz a,65536\n").is_err());
    }

    #[test]
    fn jumps_and_bit_tests() {
        // JMP to self at org 0: offset = 0 - 2 = -2 = 0xFE.
        assert_eq!(bytes(" jmp $\n"), vec![0xE0, 0xFE]);
        assert_eq!(bytes(" jeq $\n"), vec![0xE2, 0xFE]); // alias for JZ
        assert_eq!(bytes(" btjo %1,a,$\n"), vec![0x26, 0x01, 0xFD]);
        assert_eq!(bytes(" btjz r5,a,$\n"), vec![0x17, 0x05, 0xFD]);
        assert_eq!(bytes(" btjop a,p6,$\n"), vec![0x86, 0x06, 0xFD]);
        assert_eq!(bytes(" djnz a,$\n"), vec![0xBA, 0xFE]);
        assert_eq!(bytes(" djnz r5,$\n"), vec![0xDA, 0x05, 0xFD]);
    }

    #[test]
    fn implied_and_trap() {
        assert_eq!(bytes(" nop\n"), vec![0x00]);
        assert_eq!(bytes(" eint\n"), vec![0x05]);
        assert_eq!(bytes(" push st\n"), vec![0x0E]);
        assert_eq!(bytes(" pop st\n"), vec![0x08]);
        assert_eq!(bytes(" trap 0\n"), vec![0xFF]);
        assert_eq!(bytes(" trap 23\n"), vec![0xE8]);
    }
}
