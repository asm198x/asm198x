//! The projection sweep (#486's legibility split on the phase seam): the
//! layer of `decisions/conditionals-in-multipass-dialects.md` that folds each
//! conditional and repetition once, in source order, before layout, and
//! projects the semantic tree into the multi-pass driver's statement stream.
//! It is its own file so a change to how a branch folds is found without
//! opening the parse walk or the 68000 encoder. Moved verbatim from the
//! parent; the seam is the boundary, not a rewrite.

use std::collections::BTreeMap;

use crate::ast::Item;

use super::{
    AsmError, Counters, Expr, Line, Opnd, Stmt, Syms, bake_symbol, eval, parse_value,
    resolve_counter_symbols, split_first_word, split_operands, unsupported_opt,
};

/// Project the semantic [`Program`](crate::ast::Program) into the assembler's
/// statement stream — the multi-pass driver runs on an owned `Vec<Line>`. Each
/// node's qualified label and native [`Stmt`] payload (built and qualified by
/// the reader) are read straight back out of the tree; nothing is
/// re-parsed. A resolved `incbin` payload (the multi-file walk's lowering)
/// becomes [`Stmt::Raw`]; a label-only node becomes an empty statement
/// carrying its label; the comment-only flush node (no label, no item)
/// carries no statement.
///
/// # Errors
/// An **unresolved** `include`/`incbin` cannot assemble: it needs a loader,
/// which only the multi-file entry has (U6, KTD1). The single-source API
/// keeps meaning "one file, no includes" — with a pointer, not the old
/// unknown-directive rejection.
pub(super) fn lines_from_program(program: &crate::ast::Program) -> Result<Vec<Line>, AsmError> {
    let mut out = Vec::new();
    let mut env = Syms::new(Vec::new());
    let mut counters = Counters::default();
    for node in &program.nodes {
        if matches!(
            node.item.as_ref(),
            Some(Item::Native(n)) if matches!(n.as_any().downcast_ref::<Stmt>(), Some(Stmt::End))
        ) {
            break;
        }
        project_one_line(node, &mut out, &mut env, &mut counters)?;
    }
    name_register_lists(&mut out);
    switch_optimizer(&mut out)?;
    Ok(out)
}

/// Give each line the state `opt` left the optimiser in.
fn switch_optimizer(lines: &mut [Line]) -> Result<(), AsmError> {
    let mut on = true;
    for line in lines {
        if let Stmt::Opt(opt) = &line.kind {
            if let Some(option) = &opt.needs_on
                && !on
            {
                let error = unsupported_opt(option, line.line);
                return Err(crate::dialects::flat_walk::stamp_file(error, line.file));
            }
            on = opt.set.unwrap_or(on);
            line.kind = Stmt::Nothing;
        }
        line.optimize = on;
    }
    Ok(())
}

/// Put each `reg` list where a `movem` names it. The name may be defined below
/// the `movem`, so this waits for the whole program. It is an ordinary number
/// everywhere else.
fn name_register_lists(lines: &mut [Line]) {
    let mut lists = BTreeMap::new();
    for line in lines.iter_mut() {
        if let Stmt::RegisterList(name, mask) = &line.kind {
            let (name, mask) = (name.clone(), *mask);
            line.kind = Stmt::Equ(name.clone(), Expr::Num(i64::from(mask)));
            lists.insert(name, mask);
        }
    }
    if lists.is_empty() {
        return;
    }
    let named = |op: &Opnd| match op {
        Opnd::Abs(Expr::Sym(name)) => lists.get(name).copied(),
        _ => None,
    };
    let is_registers = |op: &Opnd| {
        matches!(
            op,
            Opnd::RegList(_) | Opnd::DReg(_) | Opnd::AReg(_) | Opnd::Imm(_)
        )
    };
    for line in lines {
        let Stmt::Insn {
            mnemonic, operands, ..
        } = &mut line.kind
        else {
            continue;
        };
        let [from, to] = operands.as_mut_slice() else {
            continue;
        };
        if mnemonic != "MOVEM" {
            continue;
        }
        // With a list on both sides, the first is the registers.
        if !is_registers(to)
            && let Some(mask) = named(from)
        {
            *from = Opnd::RegList(mask);
        } else if !is_registers(from)
            && let Some(mask) = named(to)
        {
            *to = Opnd::RegList(mask);
        }
    }
}

/// vasm's `REPTN`: the innermost repetition's 0-based counter.
pub(super) const REPTN: &str = "REPTN";

/// vasm's `NARG`: how many arguments the innermost macro was given.
pub(super) const NARG: &str = "NARG";

/// The environment a fold sees: the `equ` constants plus `REPTN`, which is the
/// innermost repetition's counter, or -1 outside every one.
fn reptn_env(env: &BTreeMap<String, i64>, reptn: &[i64]) -> BTreeMap<String, i64> {
    let mut e = env.clone();
    e.insert(REPTN.to_string(), reptn.last().copied().unwrap_or(-1));
    e
}

/// Fold one conditional head.
pub(super) fn fold_vasm_condition(
    head: &str,
    env: &BTreeMap<String, i64>,
    reptn: &[i64],
    line: usize,
) -> Result<bool, AsmError> {
    let (word, args) = split_first_word(head.trim());
    let word = word.to_ascii_lowercase();
    let args = args.trim();
    let env = reptn_env(env, reptn);
    if word == "ifd" || word == "ifnd" {
        let name = args
            .split_whitespace()
            .next()
            .ok_or_else(|| AsmError::new(line, format!("`{word}` needs a name")))?;
        let defined = env.contains_key(name);
        return Ok(if word == "ifd" { defined } else { !defined });
    }
    // `ifb`/`ifnb` ask whether anything follows, which is how a macro tests an
    // argument it may not have been given — the expansion is textual, so an
    // omitted one leaves nothing behind.
    if word == "ifb" || word == "ifnb" {
        return Ok((word == "ifb") == args.is_empty());
    }
    // `ifc`/`ifnc` compare two pieces of *text*, quoted or not. vasm takes
    // `ifc "a","a"` and `ifc a,a` alike, and compares what is between the
    // quotes when they are there.
    if word == "ifc" || word == "ifnc" {
        let parts = split_operands(args);
        let [a, b] = parts.as_slice() else {
            return Err(AsmError::new(
                line,
                format!("`{word}` compares two pieces of text, separated by a comma"),
            ));
        };
        let unquote = |t: &str| {
            let t = t.trim();
            t.strip_prefix('"')
                .and_then(|t| t.strip_suffix('"'))
                .unwrap_or(t)
                .to_string()
        };
        return Ok((word == "ifc") == (unquote(a) == unquote(b)));
    }
    if args.is_empty() {
        return Err(AsmError::new(line, format!("`{word}` needs a condition")));
    }
    let expr = parse_value(args, line)?;
    // `*` in a condition folds against the **unrelaxed** address in vasm, which
    // this projection does not compute — it runs before layout, deliberately, so
    // that a condition and the relaxation fixpoint cannot feed each other. A
    // condition that reads `*` is refused rather than folded against the wrong
    // address; see `decisions/conditionals-in-multipass-dialects.md`.
    if mentions_pc(&expr) {
        return Err(AsmError::new(
            line,
            "a condition on the location counter `*` is not supported here — vasm folds \
             one against the *unrelaxed* address, which this pass does not compute",
        ));
    }
    let value = eval(&expr, &env, 0, line).map_err(|_| {
        AsmError::new(
            line,
            format!(
                "`{args}` must be a constant here — vasm folds a condition against the \
                 values above it, and refuses a forward reference"
            ),
        )
    })?;
    Ok(match word.as_str() {
        "if" | "ifne" | "elif" => value != 0,
        "ifeq" => value == 0,
        // `ifmi`/`ifpl` read the value's sign — minus, or plus-or-zero.
        "ifmi" => value < 0,
        "ifpl" => value >= 0,
        "ifgt" => value > 0,
        "ifge" => value >= 0,
        "iflt" => value < 0,
        "ifle" => value <= 0,
        _ => {
            return Err(AsmError::new(
                line,
                format!("internal error: `{head}` is not a conditional head"),
            ));
        }
    })
}

/// Whether an expression reads the location counter.
fn mentions_pc(e: &Expr) -> bool {
    match e {
        Expr::Pc => true,
        Expr::Lo(i)
        | Expr::Hi(i)
        | Expr::Bank(i)
        | Expr::Neg(i)
        | Expr::BitNot(i)
        | Expr::LogNot(i)
        | Expr::FixRound(i)
        | Expr::TrailingZeros(i) => mentions_pc(i),
        Expr::Bin(_, l, r) => mentions_pc(l) || mentions_pc(r),
        Expr::Num(_) | Expr::Sym(_) => false,
    }
}

/// Project one ordinary node.
fn project_one_line(
    node: &crate::ast::Node,
    out: &mut Vec<Line>,
    env: &mut Syms,
    counters: &mut Counters,
) -> Result<(), AsmError> {
    {
        let label = node.label.as_ref().map(|s| s.qualified.clone());
        let kind = match &node.item {
            Some(Item::Native(n)) => n
                .as_any()
                .downcast_ref::<Stmt>()
                .expect("vasm stores a Stmt in every native node")
                .clone(),
            Some(Item::Binary(payload)) => Stmt::Raw(payload.clone()),
            Some(Item::Include { request }) => {
                return Err(AsmError::at(
                    node.span.clone(),
                    format!(
                        "cannot resolve `include \"{request}\"` here — the single-source \
                         API assembles one file; use the multi-file entry point \
                         (the CLI resolves includes automatically)"
                    ),
                ));
            }
            Some(Item::Incbin { request }) => {
                return Err(AsmError::at(
                    node.span.clone(),
                    format!(
                        "cannot resolve `incbin \"{request}\"` here — the single-source \
                         API assembles one file; use the multi-file entry point \
                         (the CLI resolves binary inclusions automatically)"
                    ),
                ));
            }
            None if label.is_some() => Stmt::Empty,
            // A comment-only flush node, or any other shared item (vasm
            // produces only native/binary items) — nothing to assemble.
            _ => return Ok(()),
        };
        // The reader has put the register where its name was used.
        if matches!(kind, Stmt::Register) {
            return Ok(());
        }
        let mut kind = kind;
        // The reader has filled `REPTN` in inside a repetition, and `NARG`
        // inside a macro. Outside one, vasm reads each as -1.
        bake_symbol(&mut kind, REPTN, -1);
        bake_symbol(&mut kind, NARG, -1);
        let line = node.span.line as usize;
        let kind = match resolve_counter_symbols(kind, counters) {
            Stmt::Offset(op, directive, expr) => counters
                .lower(
                    op,
                    &directive,
                    &expr,
                    label.as_deref(),
                    |name| env.source_constant(name),
                    line,
                )
                .map_err(|e| AsmError::at(node.span.clone(), e.message))?,
            Stmt::Cnop(offset, alignment) => {
                let fold = |expr: &Expr| {
                    env.read_constant(expr, line)
                        .map(Expr::Num)
                        .map_err(|_| AsmError::at(node.span.clone(), "expression must be constant"))
                };
                Stmt::Cnop(fold(&offset)?, fold(&alignment)?)
            }
            other => other,
        };
        // Only the definitions reached in source order can feed a read-time
        // directive, including those supplied by a taken branch or an include.
        if let Stmt::Equ(name, e) | Stmt::Set(name, e) = &kind {
            env.bind_source_constant(name, e, line);
        }
        out.push(Line {
            line,
            file: node.span.file,
            frames: node.span.expansion_frames.clone(),
            label,
            kind,
            optimize: true,
        });
    }
    Ok(())
}
