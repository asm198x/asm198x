//! The Intel 8048 (MCS-48) dialect front-end (asl syntax).
//!
//! Assembles against [`isa::i8048`] and produces a flat binary at the `org`.
//! Numbers are Intel `H`-suffix hex (shared with the 8080 dialect via
//! [`super::i8080::parse_number_intel`]). Operand resolution builds the spec's
//! **mode label** from the operand text — fixed keywords (`a`, `psw`, `p1`,
//! `@r0`, `r3`, …) map to themselves, a `#`-prefixed operand becomes the `#N`
//! placeholder (emitting the immediate byte), and a bare jump target becomes
//! `rel`. The joined label selects the form. Page-relative branches validate
//! the resolved address against the operand byte's page before encoding it.
//!
//! `JMP`/`CALL` are the exception: their 11-bit absolute address packs its high
//! 3 bits into the opcode byte (`opcode = base | (addr>>8 & 7)<<5`), and the
//! address may be a forward label — so the opcode byte is a *function of the
//! operand*. They go through the computed-operand seam ([`Operation::Encoded`]),
//! the opcode byte laid down as an `Expr` resolved in pass 2. No engine change:
//! the seam already carries computed bytes (first used by the 6809).
//!
//! Output is validated byte-identical against `asl` (`cpu 8048`).

use std::collections::BTreeMap;

use super::asl::{self, AslChip};
use super::i8080::parse_number_intel;
use super::mos6502::{
    self, BytePrec, Caret, ExprOpts, fold_const, is_ident, split_data_items, split_first_word,
    split_top_level, string_literal,
};
use crate::dialect::Dialect;
use crate::directives::{Category, Directive, Pattern, lookup};
use crate::engine::{AsmError, BinOp, Expr, Operation, Piece, Statement};
use crate::source::{SourceLoader, SourceMap};

/// The Intel 8048 (MCS-48) dialect.
///
/// `romless` selects the ROM-less parts (8035/8039/8040 and their CMOS kin),
/// which share the 8048's encoding but forbid the four BUS-port instructions
/// (`ORL`/`ANL BUS,#data`, `OUTL BUS,A`, `INS A,BUS`) — on a ROM-less part the
/// bus is committed to fetching external program memory. `asl` enforces the same
/// restriction for `cpu 8039`.
pub(crate) struct I8048 {
    pub(crate) romless: bool,
}

impl Dialect for I8048 {
    /// Fixed-slot instructions lower by form and capture cycles; the ones on
    /// the computed-operand seam pre-encode into pieces and capture nothing,
    /// so an absent record is not proof of data (#497).
    fn cycle_coverage(&self) -> crate::dialect::CycleCoverage {
        crate::dialect::CycleCoverage::Partial
    }
    fn instruction_set(&self) -> &'static isa::InstructionSet {
        &isa::i8048::SET
    }

    fn resolved_operand(
        &self,
        _mnemonic: &str,
        form: &isa::Form,
        _slot: &isa::Operand,
        pc: i64,
        value: i64,
    ) -> Result<i64, &'static str> {
        if matches!(form.mode, "rel") || form.mode.ends_with(",rel") {
            asl::page_branch_operand(pc, asl::branch_address(value, 0xFFF)?)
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
        // Route assembly through the semantic AST (0b, fixed-slot straggler
        // migration): parse into a `Program`, then lower to the engine's
        // statement stream — byte-identical to the old direct parse (AE1).
        crate::ast::lower(parse_program(source, self.romless)?)
    }

    fn parse_ast(&self, source: &str) -> Result<Option<crate::ast::Program>, AsmError> {
        Ok(Some(parse_program(source, self.romless)?))
    }

    /// The include-capable parse (language-surface U4): the shared asl-family
    /// walk, resolving `include`/`binclude` lazily through the loader — see
    /// [`parse_program_multi`].
    fn parse_multi(
        &self,
        map: &mut SourceMap,
        loader: &dyn SourceLoader,
    ) -> Result<Vec<Statement>, AsmError> {
        crate::ast::lower(parse_program_multi(map, loader, self.romless)?)
    }

    /// Intel `equ` takes no colon on its label (`name equ …`); a colon would
    /// fail to reassemble, since the label is disambiguated by the keyword.
    fn equ_label_colon(&self) -> bool {
        false
    }
}

/// Parse Intel-8048 (MCS-48) source into the semantic [`Program`](crate::ast::Program)
/// via the shared asl-family walk ([`asl::parse_single`]): each line becomes
/// a node with its (global) label, operation, verbatim source, span, and
/// comment trivia — [`lower`](crate::ast::lower) reproduces the old
/// statements exactly. An `include`/`binclude` stays an unresolved item — the
/// target is never opened here (U4, KTD1).
pub(crate) fn parse_program(source: &str, romless: bool) -> Result<crate::ast::Program, AsmError> {
    asl::parse_single(Chip { romless }, source)
}

/// Parse a multi-file Intel-8048 (MCS-48) program (language-surface U4): the shared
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
    romless: bool,
) -> Result<crate::ast::Program, AsmError> {
    asl::parse_multi_files(Chip { romless }, map, loader, &asl::SEMANTICS)
}

/// The Intel-8048 (MCS-48)'s hooks into the shared asl-family walk (its own comment
/// scanner, constant recogniser, label split, number lexer, and operation
/// parse). `romless` threads the dialect's target flag into the parse.
struct Chip {
    romless: bool,
}

impl AslChip for Chip {
    fn processors(&self) -> &'static [&'static str] {
        &[
            "8048", "8039", "80C39", "80C48", "80C382", "MSM80C39", "MSM80C48", "8041", "8042",
            "8021", "8022", "8401", "8421", "8441", "8461",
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
        parse_op(&isa::i8048::SET, rest, self.romless, consts, line)
    }

    fn value(&self, raw: &str, line: usize) -> Result<Expr, AsmError> {
        value(raw, line)
    }
}

/// Split a line into its code and its `;` comment (with the leading `;` and
/// whitespace trimmed) for carrying comments as AST trivia. Defined via
/// [`strip_comment`] so the comment is exactly what it removes — no behaviour
/// change to assembly.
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
    Directive {
        id: "bytes",
        pattern: Pattern::Exact(&["db", "dc", "byte"]),
        category: Category::Operation,
    },
    Directive {
        id: "words",
        pattern: Pattern::Exact(&["dw", "word"]),
        category: Category::Operation,
    },
    Directive {
        id: "reserve",
        pattern: Pattern::Exact(&["ds", "rmb"]),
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
    romless: bool,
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
            // Declared for `i8048` only where asl itself refuses the word for the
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
                "reserve" => parse_ds(args, consts, line)?,
                other => {
                    return Err(AsmError::new(
                        line,
                        format!("`{other}` is declared but not dispatched"),
                    ));
                }
            },
        },
        None => resolve(set, &word.to_ascii_uppercase(), args, romless, line)?,
    };
    Ok(Some(op))
}

fn parse_ds(
    args: &str,
    consts: &BTreeMap<String, i64>,
    line: usize,
) -> Result<Operation, AsmError> {
    let count = fold_const(&value(args.trim(), line)?, consts, line)?;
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

/// Resolve an instruction to an operation. `JMP`/`CALL` take the computed
/// seam; every other mnemonic builds a mode label from its operand text.
fn resolve(
    set: &'static isa::InstructionSet,
    mn: &str,
    args: &str,
    romless: bool,
    line: usize,
) -> Result<Operation, AsmError> {
    if mn == "JMP" || mn == "CALL" {
        return jump(mn, args, line);
    }
    let insn = set
        .instruction(mn)
        .ok_or_else(|| AsmError::new(line, format!("unknown instruction `{mn}`")))?;

    let pieces = if args.trim().is_empty() {
        Vec::new()
    } else {
        split_top_level(args, ',')
    };
    let mut tokens: Vec<String> = Vec::new();
    let mut operands: Vec<Expr> = Vec::new();
    for piece in &pieces {
        let t = piece.trim();
        if let Some(imm) = t.strip_prefix('#') {
            tokens.push("#N".to_string());
            operands.push(value(imm, line)?);
        } else if is_keyword(&t.to_ascii_lowercase()) {
            tokens.push(t.to_ascii_lowercase());
        } else {
            // Keep the whole address for the same-page check in pass 2.
            tokens.push("rel".to_string());
            operands.push(value(t, line)?);
        }
    }
    let label = tokens.join(",");
    if romless && is_bus_op(mn, &label) {
        return Err(AsmError::new(
            line,
            format!(
                "`{mn} {}` is not available on ROM-less MCS-48 parts (8035/8039/8040): \
                 the bus is reserved for external program memory",
                args.trim()
            ),
        ));
    }
    let f = insn
        .form(&label)
        .ok_or_else(|| AsmError::new(line, format!("`{mn}` has no form for `{}`", args.trim())))?;
    Ok(Operation::Instruction {
        mnemonic: mn.to_string(),
        mode: f.mode,
        operands,
    })
}

/// `JMP`/`CALL`: the opcode byte carries address bits 10-8, so it is computed
/// from the (possibly forward) target via the computed-operand seam.
fn jump(mn: &str, args: &str, line: usize) -> Result<Operation, AsmError> {
    let target = value(args.trim(), line)?;
    let base: i64 = if mn == "JMP" { 0x04 } else { 0x14 };
    // (target >> 8) & 7
    let page = Expr::Bin(
        BinOp::And,
        Box::new(Expr::Bin(
            BinOp::Shr,
            Box::new(target.clone()),
            Box::new(Expr::Num(8)),
        )),
        Box::new(Expr::Num(7)),
    );
    // base | (page << 5)
    let opcode = Expr::Bin(
        BinOp::Or,
        Box::new(Expr::Num(base)),
        Box::new(Expr::Bin(
            BinOp::Shl,
            Box::new(page),
            Box::new(Expr::Num(5)),
        )),
    );
    Ok(Operation::Encoded(vec![
        Piece::Val {
            expr: opcode,
            bytes: 1,
            rel: false,
            signed: false,
        },
        Piece::Val {
            expr: Expr::Lo(Box::new(target)),
            bytes: 1,
            rel: false,
            signed: false,
        },
    ]))
}

/// The four BUS-port instructions the ROM-less parts forbid (the bus is busy
/// fetching external program memory): `ORL`/`ANL BUS,#data`, `OUTL BUS,A`,
/// `INS A,BUS`. Keyed by `(mnemonic, mode label)`.
fn is_bus_op(mn: &str, label: &str) -> bool {
    matches!(
        (mn, label),
        ("ORL", "bus,#N") | ("ANL", "bus,#N") | ("OUTL", "bus,a") | ("INS", "a,bus")
    )
}

/// The 8048 fixed operand keywords: the accumulator, ports, registers, control
/// bits — anything that is part of the instruction identity rather than a value.
fn is_keyword(s: &str) -> bool {
    matches!(
        s,
        "a" | "psw"
            | "t"
            | "bus"
            | "c"
            | "f0"
            | "f1"
            | "i"
            | "tcnti"
            | "rb0"
            | "rb1"
            | "mb0"
            | "mb1"
            | "cnt"
            | "tcnt"
            | "clk"
            | "@a"
            | "@r0"
            | "@r1"
            | "p1"
            | "p2"
            | "p4"
            | "p5"
            | "p6"
            | "p7"
            | "r0"
            | "r1"
            | "r2"
            | "r3"
            | "r4"
            | "r5"
            | "r6"
            | "r7"
    )
}

#[cfg(test)]
mod tests {
    use crate::{assemble_8039, assemble_8048 as asm};

    fn bytes(src: &str) -> Vec<u8> {
        asm(src).expect("assemble").bytes
    }

    #[test]
    fn accumulator_ops() {
        assert_eq!(bytes(" add a,r0\n"), vec![0x68]);
        assert_eq!(bytes(" add a,r7\n"), vec![0x6F]);
        assert_eq!(bytes(" add a,@r1\n"), vec![0x61]);
        assert_eq!(bytes(" add a,#12h\n"), vec![0x03, 0x12]);
        assert_eq!(bytes(" anl p2,#0fh\n"), vec![0x9A, 0x0F]);
        assert_eq!(bytes(" orl bus,#55h\n"), vec![0x88, 0x55]);
    }

    #[test]
    fn moves_and_registers() {
        assert_eq!(bytes(" mov a,#42h\n"), vec![0x23, 0x42]);
        assert_eq!(bytes(" mov r7,#01h\n"), vec![0xBF, 0x01]);
        assert_eq!(bytes(" mov a,psw\n"), vec![0xC7]);
        assert_eq!(bytes(" inc @r0\n"), vec![0x10]);
        assert_eq!(bytes(" dec r7\n"), vec![0xCF]);
        assert_eq!(bytes(" movx @r1,a\n"), vec![0x91]);
        assert_eq!(bytes(" sel mb1\n"), vec![0xF5]);
    }

    #[test]
    fn jmp_and_call_pack_the_page() {
        assert_eq!(bytes(" jmp 100h\n"), vec![0x24, 0x00]);
        assert_eq!(bytes(" call 200h\n"), vec![0x54, 0x00]);
        assert_eq!(bytes(" jmp 7ffh\n"), vec![0xE4, 0xFF]);
        // Forward label: the opcode page resolves in pass 2 (target 302h → page 3).
        assert_eq!(
            bytes(" org 300h\n jmp there\nthere: nop\n"),
            vec![0x64, 0x02, 0x00]
        );
    }

    #[test]
    fn conditional_jumps_emit_low_byte() {
        assert_eq!(bytes(" org 100h\n jz 150h\n"), vec![0xC6, 0x50]);
        assert_eq!(bytes(" org 100h\n jb7 1aah\n"), vec![0xF2, 0xAA]);
        assert_eq!(bytes(" org 100h\n djnz r3,150h\n"), vec![0xEB, 0x50]);
    }

    #[test]
    fn conditional_jump_uses_the_operand_byte_page() {
        assert_eq!(
            bytes(" org 0ffh\n djnz r0,next\nnext: nop\n"),
            [0xE8, 0x01, 0x00]
        );
        let error = asm(" org 0ffh\n jnz 0ffh\n").expect_err("opcode is on the previous page");
        assert!(error.message.contains("not on same page"));
        let error = asm(" org 0fffh\n jnz 1000h\n").expect_err("address exceeds 12 bits");
        assert!(error.message.contains("out of range"));
    }

    #[test]
    fn romless_shares_the_8048_encoding() {
        // Every non-BUS instruction encodes identically on the ROM-less parts.
        for src in [
            " add a,r7\n",
            " mov a,#42h\n",
            " orl p1,#5\n",
            " anl p2,#5\n",
            " outl p1,a\n",
            " movx @r0,a\n",
            " movp a,@a\n",
            " sel mb1\n",
            " org 100h\n jz 150h\n",
            " jmp 7ffh\n",
        ] {
            assert_eq!(
                assemble_8039(src).expect("8039 assemble").bytes,
                asm(src).expect("8048 assemble").bytes,
                "8039 vs 8048 differ for `{}`",
                src.trim()
            );
        }
    }

    #[test]
    fn romless_forbids_the_bus_port_ops() {
        // The bus is committed to fetching external program memory (asl agrees).
        for src in [
            " orl bus,#55h\n",
            " anl bus,#0fh\n",
            " outl bus,a\n",
            " ins a,bus\n",
        ] {
            assert!(
                assemble_8039(src).is_err(),
                "ROM-less part should reject `{}`",
                src.trim()
            );
            // ...but the full 8048 still accepts it.
            assert!(asm(src).is_ok(), "8048 should accept `{}`", src.trim());
        }
    }
}
