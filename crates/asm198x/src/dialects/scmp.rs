//! The National SC/MP (INS8060) dialect front-end (asl syntax).
//!
//! Assembles against [`isa::scmp`] and produces a flat binary at the `org`.
//! Numbers are C-style (`0x..` hex, `0b..` binary, decimal), matching `asl`'s
//! SC/MP mode. Operand resolution dispatches on syntax:
//!
//! - no operand → an **inherent** form;
//! - `disp(ptr)` / `@disp(ptr)` → a **memory reference**: the pointer 0..3 and
//!   the optional `@` auto-index select the form (mode `"0"`..`"3"`/`"@1"`..
//!   `"@3"`), the signed displacement is emitted as the following byte. The
//!   literal `e` is the E-register index (displacement byte `0x80`);
//! - a bare operand → an **immediate** byte for `LDI`/`ANI`/…/`DLY`, a
//!   **pointer number** for `XPAL`/`XPAH`/`XPPC`, or a **PC-relative address**
//!   for jumps and memory references.
//!
//! Every form is fixed-slot; no engine seam. Output is validated byte-identical
//! against `asl` (`cpu SC/MP`).

use std::collections::BTreeMap;

use super::asl::{self, AslChip};
use super::mos6502::{
    self, BytePrec, Caret, ExprOpts, fold_const, is_ident, split_data_items, split_first_word,
    split_top_level, string_literal,
};
use crate::dialect::Dialect;
use crate::directives::{Category, Directive, Pattern, lookup};
use crate::engine::{AsmError, BinOp, Expr, Operation, Statement};
use crate::source::{SourceLoader, SourceMap};

/// The National SC/MP (INS8060) dialect.
pub(crate) struct Scmp;

impl Dialect for Scmp {
    /// Every instruction lowers by form; the only piece-encoded emissions
    /// are data directives, so an absent cycle record means data (#497).
    fn cycle_coverage(&self) -> crate::dialect::CycleCoverage {
        crate::dialect::CycleCoverage::Full
    }
    fn instruction_set(&self) -> &'static isa::InstructionSet {
        &isa::scmp::SET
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

    fn resolved_operand(
        &self,
        _mnemonic: &str,
        form: &isa::Form,
        _slot: &isa::Operand,
        _pc: i64,
        value: i64,
    ) -> Result<i64, &'static str> {
        if form.mode != "imm" && !(-128..=127).contains(&value) {
            return Err("pointer displacement out of range");
        }
        Ok(value)
    }

    fn parse(&self, source: &str) -> Result<Vec<Statement>, AsmError> {
        // Route assembly through the semantic AST (U6, fixed-slot): parse into a
        // `Program`, then lower to the engine's statement stream — byte-identical
        // to the old direct parse (AE1). Other CPUs stay on direct lowering
        // behind the dialect boundary (KTD6).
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

/// Parse SC/MP source into the semantic [`Program`](crate::ast::Program)
/// via the shared asl-family walk ([`asl::parse_single`]): each line becomes
/// a node with its (global) label, operation, verbatim source, span, and
/// comment trivia — [`lower`](crate::ast::lower) reproduces the old
/// statements exactly. An `include`/`binclude` stays an unresolved item — the
/// target is never opened here (U4, KTD1).
pub(crate) fn parse_program(source: &str) -> Result<crate::ast::Program, AsmError> {
    asl::parse_single(Chip, source)
}

/// Parse a multi-file SC/MP program (language-surface U4): the shared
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

/// The SC/MP's hooks into the shared asl-family walk (its own comment
/// scanner, constant recogniser, label split, number lexer, and operation
/// parse).
struct Chip;

impl AslChip for Chip {
    fn processors(&self) -> &'static [&'static str] {
        &["SC/MP"]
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
        parse_op(&isa::scmp::SET, rest, consts, line)
    }

    fn value(&self, raw: &str, line: usize) -> Result<Expr, AsmError> {
        value(raw, line)
    }

    fn operand_span(&self, raw: &str, rest: &str, line: usize) -> Option<crate::ast::Span> {
        crate::ast::operand_span(raw, rest, line as u32)
    }
}

/// Split a line into its code and its `;` comment (delimiter kept, trailing
/// whitespace trimmed) for carrying comments as AST trivia; defined via
/// [`strip_comment`] so the comment is exactly what it removes.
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

/// `NAME EQU expr` / `NAME = expr`. Returns the name, the value expression, and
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
            // Declared for `scmp` only where asl itself refuses the word for the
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
        None => resolve(set, &word.to_ascii_uppercase(), args, consts, line)?,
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
        parse_number_c,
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

/// C-style number lexer: `0x`/`0X` hex, `0b`/`0B` binary, `'c'` char, decimal.
fn parse_number_c(tok: &str, line: usize) -> Result<i64, AsmError> {
    let t = tok.trim();
    let bad = || AsmError::new(line, format!("invalid number `{tok}`"));
    if t.starts_with('\'') && t.ends_with('\'') && t.chars().count() == 3 {
        return t.chars().nth(1).map(|c| c as i64).ok_or_else(bad);
    }
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return i64::from_str_radix(hex, 16).map_err(|_| bad());
    }
    if let Some(bin) = t.strip_prefix("0b").or_else(|| t.strip_prefix("0B")) {
        return i64::from_str_radix(bin, 2).map_err(|_| bad());
    }
    t.parse::<i64>().map_err(|_| bad())
}

/// Resolve an instruction by its operand syntax.
fn resolve(
    set: &'static isa::InstructionSet,
    mn: &str,
    args: &str,
    consts: &BTreeMap<String, i64>,
    line: usize,
) -> Result<Operation, AsmError> {
    let insn = set
        .instruction(mn)
        .ok_or_else(|| AsmError::new(line, format!("unknown instruction `{mn}`")))?;
    let instr = |mode: &'static str, operands: Vec<Expr>| Operation::Instruction {
        mnemonic: mn.to_string(),
        mode,
        operands,
    };
    let t = args.trim();

    if t.is_empty() {
        return match insn.form("") {
            Some(f) => Ok(instr(f.mode, vec![])),
            None => Err(AsmError::new(line, format!("`{mn}` requires an operand"))),
        };
    }

    // Memory reference: `disp(ptr)` or `@disp(ptr)`.
    if let Some(open) = t.find('(') {
        let close = t
            .rfind(')')
            .ok_or_else(|| AsmError::new(line, "missing `)` in operand"))?;
        let ptr = fold_const(&value(t[open + 1..close].trim(), line)?, consts, line)?;
        if !(0..=3).contains(&ptr) {
            return Err(AsmError::new(line, "pointer register must be 0..3"));
        }
        let mut disp = t[..open].trim();
        let at = disp.starts_with('@');
        if at {
            disp = disp[1..].trim();
        }
        let label = format!("{}{ptr}", if at { "@" } else { "" });
        let f = insn.form(&label).ok_or_else(|| {
            AsmError::new(line, format!("`{mn}` has no `{}` addressing mode", label))
        })?;
        // The literal `e` is the E-register index (displacement byte 0x80).
        let disp = if disp.eq_ignore_ascii_case("e") {
            Expr::Num(-128)
        } else {
            value(disp, line)?
        };
        return Ok(instr(f.mode, vec![disp]));
    }

    // A bare operand is an immediate, a PC-relative address, or a pointer number.
    if let Some(f) = insn.form("imm") {
        return Ok(instr(f.mode, vec![value(t, line)?]));
    }
    if let Some(f) = insn.form("0").filter(|f| !f.operands.is_empty()) {
        let target = value(t, line)?;
        // Jumps measure from the next instruction; memory references measure
        // from the address of the displacement byte itself.
        let bias = if matches!(mn, "JMP" | "JP" | "JZ" | "JNZ") {
            2
        } else {
            1
        };
        return Ok(instr(f.mode, vec![pc_relative(target, bias)]));
    }
    let n = fold_const(&value(t, line)?, consts, line)?;
    if !(0..=3).contains(&n) {
        return Err(AsmError::new(line, "pointer register must be 0..3"));
    }
    match insn.form(&n.to_string()) {
        Some(f) => Ok(instr(f.mode, vec![])),
        None => Err(AsmError::new(line, format!("`{mn}` takes no operand"))),
    }
}

fn pc_relative(target: Expr, bias: i64) -> Expr {
    const PAGE_BITS: i64 = 12;
    const PAGE_MASK: i64 = (1 << PAGE_BITS) - 1;
    const SIGN_BIT: i64 = 0x80;
    let bin = |op, left, right| Expr::Bin(op, Box::new(left), Box::new(right));
    let page_offset = |addr| bin(BinOp::And, addr, Expr::Num(PAGE_MASK));
    let page = |addr| bin(BinOp::Shr, addr, Expr::Num(PAGE_BITS));

    // PC arithmetic wraps within the 4 KiB page. Bias the signed displacement
    // before wrapping so the result uses the signed range around zero.
    let distance = bin(
        BinOp::Sub,
        page_offset(target.clone()),
        page_offset(Expr::Pc),
    );
    let biased = page_offset(bin(BinOp::Add, distance, Expr::Num(SIGN_BIT - bias)));
    let displacement = bin(BinOp::Sub, biased, Expr::Num(SIGN_BIT));

    // Flag a different page with a value outside the signed byte range.
    let wrong_page = bin(BinOp::Ne, page(target), page(Expr::Pc));
    bin(
        BinOp::Add,
        displacement,
        bin(BinOp::Shl, wrong_page, Expr::Num(PAGE_BITS)),
    )
}

#[cfg(test)]
mod tests {
    use crate::assemble_scmp as asm;

    fn bytes(src: &str) -> Vec<u8> {
        asm(src).expect("assemble").bytes
    }

    #[test]
    fn inherent_and_pointer_exchange() {
        assert_eq!(bytes(" nop\n"), vec![0x08]);
        assert_eq!(bytes(" cae\n"), vec![0x78]);
        assert_eq!(bytes(" xpal 1\n"), vec![0x31]);
        assert_eq!(bytes(" xppc 3\n"), vec![0x3F]);
    }

    #[test]
    fn memory_reference() {
        assert_eq!(bytes(" ld 5(1)\n"), vec![0xC1, 0x05]);
        assert_eq!(bytes(" ld @5(2)\n"), vec![0xC6, 0x05]);
        assert_eq!(bytes(" ld -1(1)\n"), vec![0xC1, 0xFF]);
        assert_eq!(bytes(" st @1(1)\n"), vec![0xCD, 0x01]);
        assert_eq!(bytes(" ld e(1)\n"), vec![0xC1, 0x80]);
        assert_eq!(bytes(" cad 7(1)\n"), vec![0xF9, 0x07]);
        assert_eq!(bytes(" jmp 0(0)\n"), vec![0x90, 0x00]);
        assert_eq!(bytes(" ild 2(1)\n"), vec![0xA9, 0x02]);
    }

    #[test]
    fn immediates_c_hex() {
        assert_eq!(bytes(" ldi 0x42\n"), vec![0xC4, 0x42]);
        assert_eq!(bytes(" ani 0x0f\n"), vec![0xD4, 0x0F]);
        assert_eq!(bytes(" xri 0b10101010\n"), vec![0xE4, 0xAA]);
        assert_eq!(bytes(" dly 5\n"), vec![0x8F, 0x05]);
    }

    #[test]
    fn explicit_pointer_displacements_are_signed() {
        assert_eq!(
            bytes(" ld -127(1)\n ld @127(1)\n ld e(1)\n ldi 255\n"),
            [0xC1, 0x81, 0xC5, 0x7F, 0xC1, 0x80, 0xC4, 0xFF]
        );
        for source in [" ld -129(1)\n", " ld 128(1)\n", " ld @255(1)\n"] {
            assert!(asm(source).is_err(), "{source}");
        }
    }

    #[test]
    fn bare_addresses_use_pointer_zero() {
        let src = " org 256\n jmp done\n ld 300\ndone:\n st 250\n jnz $\n";
        assert_eq!(bytes(src), [0x90, 2, 0xC0, 0x29, 0xC8, 0xF5, 0x9C, 0xFE]);
    }

    #[test]
    fn bare_addresses_have_signed_displacements_within_the_page() {
        assert_eq!(bytes(" org 256\n jmp 130\n"), [0x90, 0x80]);
        assert_eq!(bytes(" org 256\n ld 384\n"), [0xC0, 0x7F]);
        assert_eq!(bytes(" org 0x0ffe\n jmp 0\n"), [0x90, 0]);
        assert_eq!(bytes(" org 0x1000\n ld 0x1fff\n"), [0xC0, 0xFE]);
        for src in [
            " org 256\n jmp 129\n",
            " org 256\n ld 385\n",
            " org 0x0ffd\n jmp 0x1000\n",
            " org 0x1000\n ld 0x0fff\n",
            " org 256\n ld -1\n",
        ] {
            assert!(asm(src).is_err(), "{src}");
        }
    }

    /// U6 — the SC/MP front-end routes through the AST, carrying comments as
    /// trivia without changing the emitted bytes (AE1).
    #[test]
    fn comments_are_carried_as_trivia() {
        let src = "; header\nstart:\n ldi 0x42   ; load\n nop\n";
        let prog = super::parse_program(src).expect("parses");
        assert!(
            prog.nodes[0]
                .trivia
                .leading
                .iter()
                .any(|c| c.text == "; header"),
            "own-line comment attaches as leading trivia"
        );
        assert!(
            prog.nodes.iter().any(|n| n
                .trivia
                .trailing
                .as_ref()
                .is_some_and(|c| c.text == "; load")),
            "same-line comment attaches as trailing trivia"
        );
        assert_eq!(
            bytes(src),
            bytes("start:\n ldi 0x42\n nop\n"),
            "comments do not change bytes"
        );
    }
}
