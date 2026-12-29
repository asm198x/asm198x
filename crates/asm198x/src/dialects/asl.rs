//! Shared `INCLUDE`/`BINCLUDE` machinery for the **asl-syntax chips** — the
//! twelve dialects whose reference arbiter is `asl` (Macroassembler AS):
//! 8080, 6800, 1802, 8048, SC/MP, F8, 2650, TMS7000, PDP-11, TMS9900, CP1610,
//! Z8000. Language-surface U4, KTD1/KTD5/KTD8.
//!
//! asl's multi-file surface is **uniform across chips** (probe-pinned on the
//! 8080, spot-checked on the TMS9900 and CP1610 — asl 1.42), so one skin
//! serves the family. The chips also share one parse-loop shape — comment
//! split, `NAME EQU expr` constants, a column-0 `label:`, then the operation
//! parse with the live constants — so the whole per-line walk lives here as a
//! generic [`Walker`] over the small per-dialect [`AslChip`] seam; a dialect
//! supplies its own helpers (its comment scanner, its number lexer for the
//! `BINCLUDE` window arguments, its operation parse) and inherits the
//! multi-file walk. The recursion driver itself is
//! [`flat_walk::walk_file`] with asl's probe-pinned [`WalkSemantics`].
//!
//! **The probe-pinned asl semantics (KTD5):**
//!
//! - `INCLUDE file` / `INCLUDE "file"` — the name may be **quoted or bare**
//!   (a bare name ends at whitespace or a comma); the keyword is
//!   case-insensitive. An **extensionless** request tries `name.inc` first
//!   and the exact spelling second (probe: with both `bare` and `bare.inc`
//!   present, `.inc` wins; with only `bare`, it is found) — the
//!   [`WalkSemantics::include_default_ext`] hook.
//! - **Resolution** anchors at the requesting file's **own directory only**
//!   ([`Resolution::Requester`]): the process cwd is *not* searched and a
//!   root-directory copy is *not* found from inside a subdirectory include
//!   (probe p3). asl's `-i` search paths apply after that — our `-I` dirs
//!   ride the loader's per-attempt fallback, the same surface.
//! - A label on the directive line binds at the include point / payload
//!   start (`here: INCLUDE …` then `lxi h,here` → the include's address).
//! - State threads through the boundary in both directions: an `EQU` defined
//!   inside an include is consumed by the includer's later lines (KTD1's
//!   interleaved walk).
//! - `BINCLUDE "file"[, offset[, length]]` — quoted or bare, **no** extension
//!   defaulting. The window is **strict** ([`slice_binclude`]): a negative
//!   offset or length is an error (asl: "unexpected end of file" / "address
//!   overflow" — no ca65-style rest-of-file sentinel, no lwasm-style
//!   from-EOF counting), any window past EOF is an error, and offset-at-EOF /
//!   length-0 are legal and empty.
//! - **CP1610** (`cpu CP-1600`): `BINCLUDE`'s offset/length count **bytes**,
//!   and an N-byte window advances the location counter by **N decles** with
//!   the image carrying the N raw file bytes followed by N zero bytes (probed
//!   with 3-, 4- and 8-byte assets; an odd count is *not* an error and is
//!   *not* packed two-per-decle). [`slice_binclude_cp1610`] reproduces that
//!   byte-identically: window ++ zeros(window.len()) is 2N bytes = exactly N
//!   address units under the CP1610's `addr_unit = 2`.

use std::collections::BTreeMap;

use super::flat_walk::{self, DirectiveLine, FlatWalk, Resolution, WalkDirective, WalkSemantics};
use crate::ast::{Comment, Node, Program, Scope, Span, Symbol, Trivia};
use crate::engine::{AsmError, Expr, Operation, Piece};
use crate::source::{SourceLoader, SourceMap};
use crate::span::FileId;

use super::mos6502::{fold_const, split_first_word, split_top_level};

use crate::directives::{Category, Directive, Pattern};

/// A page branch keeps the high bits of the address of its operand byte.
pub(super) fn page_branch_operand(pc: i64, target: i64) -> Result<i64, &'static str> {
    if target >> 8 != (pc + 1) >> 8 {
        return Err("jump target not on same page");
    }
    Ok(target & 0xFF)
}

/// ASL checks the absolute address before computing a branch displacement.
pub(super) fn branch_address(target: i64, max: i64) -> Result<i64, &'static str> {
    if target < 0 {
        Err("branch target out of range (negative address)")
    } else if target > max {
        Err("branch target out of range (address too large)")
    } else {
        Ok(target)
    }
}

/// A full unsigned word checked after forward symbols have resolved.
pub(super) fn unsigned_word(expr: Expr, what: &'static str) -> Piece {
    Piece::Packed {
        expr,
        bytes: 2,
        scale: 1,
        min: 0,
        max: 0xFFFF,
        mask: 0xFFFF,
        or_bits: 0,
        what,
    }
}

/// The file directives every asl-syntax chip accepts, handled by the walk in
/// this module rather than by any chip's `parse_op`.
///
/// They are declared all the same. The surface describes the **dialect**, not
/// one parser inside it — the same split acme's `!src`/`!bin` already have —
/// and a matrix built from a surface that only knew about `parse_op` would say
/// twelve dialects cannot include a file, which is the opposite of true.
pub const WALK_DIRECTIVES: &[Directive] = &[
    Directive {
        id: "include",
        pattern: Pattern::Exact(&["include"]),
        category: Category::Operation,
    },
    Directive {
        id: "incbin",
        pattern: Pattern::Exact(&["binclude"]),
        category: Category::Operation,
    },
];

/// asl's chip-independent directives beyond the multi-file pair: the ones #87
/// was filed to decide rather than sweep.
///
/// Every spelling here was offered to asl on 8080, CP-1600, 6800, Z8001 and
/// SC/MP (asl 1.42, 2026-08-23) and recognised on all five, so the list is the
/// family's rather than any chip's. `supmode` is the exception and stays with
/// the chips that have a supervisor mode — asl answers `unknown instruction`
/// for it on 8080, CP-1600, 6800 and SC/MP.
///
/// # Why most of them are refused rather than ignored
///
/// An ignore list is only honest for a directive that changes nothing.
/// Sweeping a *semantic* directive into one assembles the wrong bytes and
/// reports success, which is strictly worse than refusing it.
///
/// `relaxed` is the case that proves it, and it is the one that was already
/// being ignored — on the CP1610, alone, for no probed reason. It switches asl
/// to accepting foreign literal syntaxes, and it changes what an *existing*
/// literal means:
///
/// ```text
///              db 012      ->  0C     twelve, decimal
///     relaxed on
///              db 012      ->  0A     ten, octal
/// ```
///
/// Ignoring that directive does not fail to assemble a program; it assembles a
/// different one. So it is refused, and the refusal says the source is valid
/// and the gap is ours — which is what `Category::KnownUnsupported` exists to
/// say.
pub const SEMANTIC_DIRECTIVES: &[Directive] = &[
    // Inert: probed, byte-for-byte identical with and without.
    Directive {
        id: "listing-radix",
        pattern: Pattern::Exact(&["outradix"]),
        category: Category::Ignored,
    },
    // asl prints the text and reports **zero warnings** for `warning`, so both
    // of these are messages to a console rather than anything the object
    // carries. Dropping them changes no bytes.
    Directive {
        id: "diagnostic",
        pattern: Pattern::Exact(&["message", "warning"]),
        category: Category::Ignored,
    },
    Directive {
        id: "printer-init",
        pattern: Pattern::Exact(&["prtinit"]),
        category: Category::Ignored,
    },
    // Writes a side file of shared symbols; the object is unchanged.
    Directive {
        id: "shared-symbols",
        pattern: Pattern::Exact(&["shared"]),
        category: Category::Ignored,
    },
    // Semantic. Unsupported entries change what the source means, so they are
    // refused until implemented, with the probe that settled each one named.
    Directive {
        // `db 012` is 12 without it and 10 with it.
        id: "relaxed-literals",
        pattern: Pattern::Exact(&["relaxed"]),
        category: Category::KnownUnsupported,
    },
    Directive {
        // Selects the processor every later line is encoded for. Only the
        // processors the front end is for are taken; see `processors`.
        id: "cpu",
        pattern: Pattern::Exact(&["cpu"]),
        category: Category::Operation,
    },
    Directive {
        // `radix 16` makes `db 10` emit $10.
        id: "radix",
        pattern: Pattern::Exact(&["radix"]),
        category: Category::Operation,
    },
    Directive {
        // Labels take addresses the output pointer never reaches. The shared
        // walk lowers nested `phase`/`dephase` pairs to the engine's pseudo-PC
        // stack; asl accepts a stray `dephase` as an inert directive.
        id: "phase",
        pattern: Pattern::Exact(&["phase", "dephase"]),
        category: Category::Operation,
    },
    Directive {
        // Pads to the next multiple of *n*, for any `n` — `align 3` from $01
        // reaches $03. The shared walk lowers it to the boundary-based
        // `Operation::AlignTo`; an optional second value supplies one address
        // unit of fill (a byte on most chips, a decle on CP-1600).
        id: "align-modulo",
        pattern: Pattern::Exact(&["align"]),
        category: Category::Operation,
    },
    Directive {
        // Defines symbols: `enum red,green` then `db green` emits 1.
        id: "enum",
        pattern: Pattern::Exact(&["enum"]),
        category: Category::Operation,
    },
    Directive {
        // `charset 97,65` makes `db "a"` emit $41 instead of $61.
        id: "charset",
        pattern: Pattern::Exact(&["charset"]),
        category: Category::Operation,
    },
    Directive {
        id: "segment",
        pattern: Pattern::Exact(&["segment"]),
        category: Category::KnownUnsupported,
    },
    Directive {
        // Save and restore the directive state around a region. Inert only
        // when nothing between them changed anything, which is not a property
        // of the directive.
        id: "save-state",
        pattern: Pattern::Exact(&["save", "restore"]),
        category: Category::KnownUnsupported,
    },
    Directive {
        // An assertion that a region *fails*: `expect 1` with no error is
        // itself an error. Ignoring it turns a failing build into a passing
        // one, which is the worst direction available.
        id: "expect",
        pattern: Pattern::Exact(&["expect", "endexpect"]),
        category: Category::KnownUnsupported,
    },
    Directive {
        // Register assumptions the encoder is entitled to rely on.
        id: "assume",
        pattern: Pattern::Exact(&["assume"]),
        category: Category::KnownUnsupported,
    },
    Directive {
        // `sq function x,x*x` then `db sq(3)` emits 9.
        id: "function",
        pattern: Pattern::Exact(&["function"]),
        category: Category::KnownUnsupported,
    },
];

/// asl's probe-pinned multi-file semantics, shared by eleven of the twelve
/// chips: requester-directory resolution, the strict `BINCLUDE` window, and
/// the `.inc` extension default on `INCLUDE`.
pub(crate) const SEMANTICS: WalkSemantics = WalkSemantics {
    resolution: Resolution::Requester,
    window: slice_binclude,
    include_default_ext: Some("inc"),
};

/// The CP1610's semantics: identical to [`SEMANTICS`] except the window,
/// which appends the probe-pinned zero tail so an N-byte window occupies N
/// decles ([`slice_binclude_cp1610`]).
pub(crate) const CP1610_SEMANTICS: WalkSemantics = WalkSemantics {
    resolution: Resolution::Requester,
    window: slice_binclude_cp1610,
    include_default_ext: Some("inc"),
};

/// The per-dialect seam the shared walk drives: each asl chip supplies its
/// own helpers — the functions its `parse_program` loop already used — and
/// the generic [`Walker`] owns the loop itself, so the twelve dialects cannot
/// drift apart on the multi-file surface.
pub(crate) trait AslChip {
    /// The names asl's `cpu` directive has for a processor this front end
    /// encodes, in upper case. A name ending in `*` stands for every name that
    /// starts that way. Each gives the same bytes in asl as the processor the
    /// front end is for, so a source may name any of them; `cpu` naming
    /// anything else is refused.
    fn processors(&self) -> &'static [&'static str];

    /// Split a line into its code and its comment (the module's own scanner —
    /// they differ in string/char quoting details).
    fn split_comment<'a>(&self, line: &'a str) -> (&'a str, Option<&'a str>);

    /// `NAME EQU expr` / `NAME = expr` recognition: the name, the value
    /// expression, and the operation's verbatim source for the formatter.
    ///
    /// # Errors
    /// A malformed constant line (a bad value expression).
    fn constant(&self, code: &str, line: usize)
    -> Result<Option<(String, Expr, String)>, AsmError>;

    /// Split a leading column-0 `label:` from the line.
    fn split_label<'a>(&self, code: &'a str) -> (Option<String>, &'a str);

    /// Parse the operation part with the live constants. `&mut self` so a
    /// stateful dialect (the CP1610's `SDBD` prefix flag) can thread its
    /// state through the walk.
    ///
    /// # Errors
    /// Any tokenising or mode-resolution failure.
    fn parse_op(
        &mut self,
        rest: &str,
        consts: &BTreeMap<String, i64>,
        line: usize,
    ) -> Result<Option<Operation>, AsmError>;

    /// The dialect's expression parser (its own number lexer), for folding
    /// `BINCLUDE`'s offset/length arguments against the live constants.
    ///
    /// # Errors
    /// An unparseable expression.
    fn value(&self, raw: &str, line: usize) -> Result<Expr, AsmError>;

    /// The operand-field span for an operation line — `Some` only on the
    /// dialects that carry column-accurate spans (core-contract U3: 8080,
    /// 6800, 1802, SC/MP); everything else stays line-granular.
    fn operand_span(&self, _raw: &str, _rest: &str, _line: usize) -> Option<Span> {
        None
    }

    /// Render one `ALIGN` fill value as one address unit. Most asl targets are
    /// byte-addressed; CP-1600 overrides this for its big-endian decle.
    fn alignment_fill(&self, value: i64) -> Vec<u8> {
        vec![value as u8]
    }
}

/// The shared per-line walk (the family's one parse-loop shape), generic over
/// the [`AslChip`] seam. The environment — the `EQU` constants and pending
/// comment trivia — lives here, so in the multi-file walk it threads
/// *through* include boundaries in both directions (KTD1, probe-pinned).
pub(crate) struct Walker<C> {
    chip: C,
    /// `EQU`/`=` bindings, consulted by the chip's operation parse (form
    /// selection: `rst` vectors, `ds` counts) and `BINCLUDE` argument folding.
    consts: BTreeMap<String, i64>,
    /// Own-line comments seen since the last node, attached as leading trivia
    /// to the next one. Comments never reach the encoder, so bytes are
    /// unchanged.
    pending_leading: Vec<Comment>,
    /// Number of open `PHASE` regions. asl nests them, permits one to remain
    /// open at EOF, and treats a `DEPHASE` at depth zero as a no-op.
    phase_depth: usize,
    /// Base for unadorned alphanumeric number tokens. `RADIX`'s own operand
    /// is always decimal; the selected base then applies through includes.
    radix: u32,
    /// ASL's byte-for-byte character translation table. `CHARSET from,to`
    /// replaces one entry; bare `CHARSET` restores the identity table.
    charset: [u8; 256],
    nodes: Vec<Node>,
}

/// Parse a single-source asl-chip program: the same walk as the multi-file
/// entry, but an `INCLUDE`/`BINCLUDE` stays an **unresolved**
/// [`Item::Include`](crate::ast::Item) / [`Item::Incbin`](crate::ast::Item) —
/// the target is never opened (KTD1), so `--fmt` renders the directive
/// verbatim and works with a missing target, and `lower` rejects assembly
/// with a pointer to the multi-file entry points.
///
/// # Errors
/// Any per-line parse failure.
pub(crate) fn parse_single<C: AslChip>(chip: C, source: &str) -> Result<Program, AsmError> {
    let mut w = Walker::new(chip);
    for (i, raw) in source.lines().enumerate() {
        if let Some(d) = w.walk_line(raw, i + 1, FileId(0))? {
            w.push_node(flat_walk::unresolved_node(d));
        }
    }
    w.flush_trailing(source.lines().count() as u32);
    Ok(Program { nodes: w.nodes })
}

/// Parse a multi-file asl-chip program (language-surface U4, KTD1): the
/// **interleaved, environment-threaded walk**. The root (`FileId(0)` in
/// `map`) parses line by line with the environment accumulated so far; when
/// the walk reaches an `INCLUDE` live, the target loads through `loader`
/// (anchored at the requesting file's own directory — asl's probe-pinned
/// order, with the `.inc` extension default), its lines parse with the same
/// environment, and an `EQU` it defined feeds the includer's later lines.
///
/// # Errors
/// Any per-line parse failure (stamped with the file it occurred in), a
/// missing target, an include cycle, a bad `BINCLUDE` window, or the depth
/// backstop — all at the directive's span.
pub(crate) fn parse_multi_files<C: AslChip>(
    chip: C,
    map: &mut SourceMap,
    loader: &dyn SourceLoader,
    sem: &WalkSemantics,
) -> Result<Program, AsmError> {
    let mut w = Walker::new(chip);
    let root = map.contents(FileId(0)).unwrap_or_default().to_owned();
    let mut stack = vec![FileId(0)];
    flat_walk::walk_file(&mut w, &root, FileId(0), map, loader, &mut stack, sem)?;
    Ok(Program { nodes: w.nodes })
}

impl<C: AslChip> Walker<C> {
    fn new(chip: C) -> Self {
        Self {
            chip,
            consts: BTreeMap::new(),
            pending_leading: Vec::new(),
            phase_depth: 0,
            radix: 10,
            charset: std::array::from_fn(|i| i as u8),
            nodes: Vec::new(),
        }
    }

    /// Flush comments after the last node (a trailing block or comment-only
    /// file) as a label-less, op-less node so the formatter keeps them.
    fn flush_trailing(&mut self, last_line: u32) {
        if !self.pending_leading.is_empty() {
            self.nodes.push(Node {
                operand_span: None,
                label: None,
                item: None,
                source: String::new(),
                span: Span::at(last_line, 1),
                trivia: Trivia {
                    leading: std::mem::take(&mut self.pending_leading),
                    trailing: None,
                },
            });
        }
    }

    /// Recognise a walk-handled `INCLUDE`/`BINCLUDE` operation (keywords are
    /// case-insensitive) and parse its arguments with the live environment:
    /// the file name may be quoted **or bare** (probe-pinned), junk after a
    /// name is rejected, and `BINCLUDE`'s offset/length fold against the
    /// constants known so far through the chip's own expression parser.
    fn walk_directive(&self, rest: &str, line: usize) -> Result<Option<WalkDirective>, AsmError> {
        let (word, args) = split_first_word(rest);
        match word.to_ascii_lowercase().as_str() {
            "include" => {
                let (request, tail) = file_name(args, line, "include")?;
                if !tail.trim().is_empty() {
                    return Err(AsmError::new(
                        line,
                        format!("unexpected `{}` after the `include` file name", tail.trim()),
                    ));
                }
                Ok(Some(WalkDirective::Include { request }))
            }
            "binclude" => {
                let (request, tail) = file_name(args, line, "binclude")?;
                let tail = tail.trim();
                let (offset, size) = if tail.is_empty() {
                    (None, None)
                } else if let Some(list) = tail.strip_prefix(',') {
                    let pieces = split_top_level(list, ',');
                    if pieces.len() > 2 {
                        return Err(AsmError::new(
                            line,
                            "`binclude` takes at most a file name, an offset, and a length",
                        ));
                    }
                    let fold = |what: &str, piece: &str| -> Result<i64, AsmError> {
                        fold_const(&self.chip.value(piece.trim(), line)?, &self.consts, line)
                            .map_err(|e| {
                                AsmError::new(
                                    line,
                                    format!(
                                        "`binclude` {what} must be a constant expression: {}",
                                        e.message
                                    ),
                                )
                            })
                    };
                    let offset = fold("offset", pieces[0])?;
                    let size = pieces.get(1).map(|p| fold("length", p)).transpose()?;
                    (Some(offset), size)
                } else {
                    return Err(AsmError::new(
                        line,
                        format!(
                            "expected `,offset[,length]` after the `binclude` file name, \
                             found `{tail}`"
                        ),
                    ));
                };
                Ok(Some(WalkDirective::Incbin {
                    request,
                    offset,
                    size,
                }))
            }
            _ => Ok(None),
        }
    }

    /// Refuse a `cpu` line that names a processor this front end does not
    /// encode. asl switches to it, so dropping the line would encode the rest
    /// of the source for the wrong processor and report success (#1372).
    fn check_processor(&self, args: &str, line: usize) -> Result<(), AsmError> {
        // asl takes settings after the name, as `cpu name:setting=value`.
        let name = args.trim().split(':').next().unwrap_or_default().trim_end();
        if name.is_empty() {
            return Err(AsmError::new(line, "`cpu` needs a processor name"));
        }
        let upper = name.to_ascii_uppercase();
        let known = self.chip.processors();
        if known.iter().any(|p| match p.strip_suffix('*') {
            Some(prefix) => upper.starts_with(prefix),
            None => upper == *p,
        }) {
            return Ok(());
        }
        Err(AsmError::unsupported(
            line,
            format!(
                "`cpu {name}` switches to a processor this assembly is not for: it is for the \
                 {}, and Asm198x assembles one processor family at a time",
                known[0].trim_end_matches(['/', '*'])
            ),
        ))
    }

    /// Chip-independent operations whose meaning is uniform across asl's
    /// targets. Keeping them here makes one implementation serve all twelve
    /// front ends, like `INCLUDE`/`BINCLUDE` above.
    fn shared_operation(&mut self, rest: &str, line: usize) -> Result<Option<Operation>, AsmError> {
        let (word, args) = split_first_word(rest);
        if word.eq_ignore_ascii_case("cpu") {
            self.check_processor(args, line)?;
            return Ok(Some(Operation::Bytes(Vec::new())));
        }
        if word.eq_ignore_ascii_case("phase") {
            if args.trim().is_empty() {
                return Err(AsmError::new(line, "`phase` needs an address"));
            }
            self.phase_depth += 1;
            return Ok(Some(Operation::PseudoPc(Some(
                self.chip.value(args.trim(), line)?,
            ))));
        }
        if word.eq_ignore_ascii_case("radix") {
            let radix = args
                .trim()
                .parse::<u32>()
                .map_err(|_| AsmError::new(line, "`radix` needs a decimal base from 2 to 36"))?;
            if !(2..=36).contains(&radix) {
                return Err(AsmError::new(line, "`radix` base must be between 2 and 36"));
            }
            self.radix = radix;
            return Ok(Some(Operation::Bytes(Vec::new())));
        }
        if word.eq_ignore_ascii_case("enum") {
            let parts = split_top_level(args, ',');
            if args.trim().is_empty() || parts.iter().any(|part| part.trim().is_empty()) {
                return Err(AsmError::new(line, "`enum` needs one or more names"));
            }
            let mut next = 0i64;
            let mut definitions = Vec::with_capacity(parts.len());
            for part in parts {
                let assignment = split_top_level(part, '=');
                if assignment.len() > 2 {
                    return Err(AsmError::new(line, format!("invalid enum member `{part}`")));
                }
                let name = assignment[0].trim();
                if !super::mos6502::is_ident(name) {
                    return Err(AsmError::new(line, format!("invalid enum name `{name}`")));
                }
                if self.consts.contains_key(name) {
                    return Err(AsmError::new(line, format!("duplicate label `{name}`")));
                }
                if let Some(value) = assignment.get(1) {
                    next = fold_const(&self.chip.value(value.trim(), line)?, &self.consts, line)?;
                }
                definitions.push((name.to_string(), next));
                self.consts.insert(name.to_string(), next);
                next = next
                    .checked_add(1)
                    .ok_or_else(|| AsmError::new(line, "enum value overflow"))?;
            }
            return Ok(Some(Operation::DefineSymbols(definitions)));
        }
        if word.eq_ignore_ascii_case("charset") {
            if args.trim().is_empty() {
                self.charset = std::array::from_fn(|i| i as u8);
                return Ok(Some(Operation::Bytes(Vec::new())));
            }
            let parts = split_top_level(args, ',');
            if parts.len() != 2 || parts.iter().any(|part| part.trim().is_empty()) {
                return Err(AsmError::new(
                    line,
                    "`charset` needs `source,replacement` or no operands",
                ));
            }
            let source = fold_const(&self.chip.value(parts[0].trim(), line)?, &self.consts, line)?;
            let replacement =
                fold_const(&self.chip.value(parts[1].trim(), line)?, &self.consts, line)?;
            let source = u8::try_from(source)
                .map_err(|_| AsmError::new(line, "`charset` source must be between 0 and 255"))?;
            let replacement = u8::try_from(replacement).map_err(|_| {
                AsmError::new(line, "`charset` replacement must be between 0 and 255")
            })?;
            self.charset[usize::from(source)] = replacement;
            return Ok(Some(Operation::Bytes(Vec::new())));
        }
        if word.eq_ignore_ascii_case("dephase") {
            if !args.trim().is_empty() {
                return Err(AsmError::new(line, "`dephase` takes no operands"));
            }
            if self.phase_depth == 0 {
                return Ok(Some(Operation::Bytes(Vec::new())));
            }
            self.phase_depth -= 1;
            return Ok(Some(Operation::PseudoPc(None)));
        }
        if word.eq_ignore_ascii_case("align") {
            let parts = split_top_level(args, ',');
            if args.trim().is_empty() || !(1..=2).contains(&parts.len()) {
                return Err(AsmError::new(line, "`align` needs `boundary[,fill]`"));
            }
            let modulus = fold_const(&self.chip.value(parts[0].trim(), line)?, &self.consts, line)?;
            if modulus < 1 {
                return Err(AsmError::new(line, "`align` boundary must be positive"));
            }
            let value = match parts.get(1) {
                Some(raw) => fold_const(&self.chip.value(raw.trim(), line)?, &self.consts, line)?,
                None => -1,
            };
            return Ok(Some(Operation::AlignTo {
                modulus,
                fill: self.chip.alignment_fill(value),
            }));
        }
        Ok(None)
    }
}

impl<C: AslChip> FlatWalk for Walker<C> {
    fn nodes_mut(&mut self) -> &mut Vec<Node> {
        &mut self.nodes
    }

    fn walk_line(
        &mut self,
        raw: &str,
        line: usize,
        file: FileId,
    ) -> Result<Option<DirectiveLine>, AsmError> {
        let radix = self.radix;
        let charset = self.charset;
        super::mos6502::with_implicit_radix(radix, || {
            super::mos6502::with_asl_charset(charset, || self.walk_line_inner(raw, line, file))
        })
    }

    fn push_node(&mut self, node: Node) {
        self.nodes.push(node);
    }
}

impl<C: AslChip> Walker<C> {
    fn walk_line_inner(
        &mut self,
        raw: &str,
        line: usize,
        file: FileId,
    ) -> Result<Option<DirectiveLine>, AsmError> {
        let (code, comment) = self.chip.split_comment(raw);
        if code.trim().is_empty() {
            if let Some(text) = comment {
                self.pending_leading.push(Comment {
                    text: text.to_string(),
                    span: Span::in_file(file, line as u32, 1),
                });
            }
            return Ok(None);
        }
        let trailing = comment.map(|text| Comment {
            text: text.to_string(),
            span: Span::in_file(file, line as u32, (code.len() + 1) as u32),
        });

        // `NAME EQU expr` / `NAME = expr` — a constant binds its label on the
        // same line, so the label cannot split off (the formatter keeps it
        // there).
        if let Some((name, expr, op_source)) = self.chip.constant(code.trim(), line)? {
            if let Ok(v) = fold_const(&expr, &self.consts, line) {
                self.consts.insert(name.clone(), v);
            }
            self.nodes.push(Node {
                operand_span: None,
                label: Some(global_symbol(name)),
                item: Some(crate::ast::item_from_operation(Operation::Equ(expr))),
                source: op_source,
                span: Span::in_file(file, line as u32, 1),
                trivia: Trivia {
                    leading: std::mem::take(&mut self.pending_leading),
                    trailing,
                },
            });
            return Ok(None);
        }

        let (label, rest) = self.chip.split_label(code);
        // `INCLUDE`/`BINCLUDE` are walk-handled, not directives: the target
        // must not be opened here (KTD1 — `--fmt` succeeds with a missing
        // target), so hand them back for the driver to resolve (or keep
        // unresolved, in the single-source parse). A label on the line binds
        // at the include point / payload start (probe-pinned).
        if let Some(kind) = self.walk_directive(rest, line)? {
            return Ok(Some(DirectiveLine {
                kind,
                label: label.map(global_symbol),
                source: rest.trim().to_string(),
                span: Span::in_file(file, line as u32, 1),
                operand_span: flat_walk::directive_operand_span(raw, rest, line, file),
                trivia: Trivia {
                    leading: std::mem::take(&mut self.pending_leading),
                    trailing,
                },
            }));
        }
        let op = if rest.is_empty() {
            None
        } else if let Some(op) = self.shared_operation(rest, line)? {
            Some(op)
        } else {
            self.chip.parse_op(rest, &self.consts, line)?
        };
        if label.is_none() && op.is_none() {
            return Ok(None);
        }
        self.nodes.push(Node {
            operand_span: self.chip.operand_span(raw, rest, line).map(|mut s| {
                s.file = file;
                s
            }),
            label: label.map(global_symbol),
            item: op.map(crate::ast::item_from_operation),
            source: rest.trim().to_string(),
            span: Span::in_file(file, line as u32, 1),
            trivia: Trivia {
                leading: std::mem::take(&mut self.pending_leading),
                trailing,
            },
        });
        Ok(None)
    }
}

/// The asl chips have no local-label scoping: every label is a global symbol
/// whose qualified name is the source name.
fn global_symbol(name: String) -> Symbol {
    Symbol {
        qualified: name.clone(),
        scope: Scope::Global,
        name,
    }
}

/// The file-name operand of an asl `include`/`binclude`: a quoted string
/// (the rest of the line after the closing quote is returned for the caller)
/// or a bare name ending at whitespace or a comma — probe-pinned: asl accepts
/// both spellings on both directives.
fn file_name<'a>(
    args: &'a str,
    line: usize,
    directive: &str,
) -> Result<(String, &'a str), AsmError> {
    let t = args.trim_start();
    if let Some(inner) = t.strip_prefix('"') {
        let end = inner
            .find('"')
            .ok_or_else(|| AsmError::new(line, format!("unterminated `{directive}` file name")))?;
        let name = &inner[..end];
        if name.is_empty() {
            return Err(AsmError::new(
                line,
                format!("`{directive}` needs a file name"),
            ));
        }
        return Ok((name.to_string(), &inner[end + 1..]));
    }
    let end = t
        .find(|c: char| c.is_whitespace() || c == ',')
        .unwrap_or(t.len());
    let name = &t[..end];
    if name.is_empty() {
        return Err(AsmError::new(
            line,
            format!("`{directive}` needs a file name"),
        ));
    }
    Ok((name.to_string(), &t[end..]))
}

/// Apply asl's `BINCLUDE` window to the loaded asset — probe-pinned (see the
/// module docs): a negative offset or length is an error (asl: "unexpected
/// end of file" / "address overflow"), offset at EOF or length 0 are legal
/// and empty, any window past EOF is an error. `Err` carries the message
/// body; the driver wraps it with the request name and the directive's span.
fn slice_binclude(data: &[u8], offset: Option<i64>, size: Option<i64>) -> Result<Vec<u8>, String> {
    let len = data.len() as i64;
    let off = offset.unwrap_or(0);
    if off < 0 {
        return Err(format!("offset {off} must not be negative"));
    }
    if off > len {
        return Err(format!(
            "offset {off} is past the end of the {len}-byte file"
        ));
    }
    let remaining = len - off;
    let take = match size {
        None => remaining,
        Some(s) if s < 0 => {
            return Err(format!("length must not be negative, got {s}"));
        }
        Some(s) => s,
    };
    if take > remaining {
        return Err(format!(
            "length {take} exceeds the {remaining} byte(s) after offset {off}"
        ));
    }
    Ok(data[off as usize..(off + take) as usize].to_vec())
}

/// The CP1610's `BINCLUDE` window: asl's strict byte window, then the
/// probe-pinned zero tail — an N-byte window occupies N **decles**, the image
/// carrying the N raw bytes followed by N zeros (`cpu CP-1600` + p2bin,
/// probed with 3-, 4- and 8-byte assets and windows). 2N bytes is exactly N
/// address units under `addr_unit = 2`, so pass-1/pass-2 accounting and the
/// emitted bytes both match asl with no engine special-casing.
fn slice_binclude_cp1610(
    data: &[u8],
    offset: Option<i64>,
    size: Option<i64>,
) -> Result<Vec<u8>, String> {
    let mut window = slice_binclude(data, offset, size)?;
    let tail = window.len();
    window.extend(std::iter::repeat_n(0u8, tail));
    Ok(window)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slice_binclude_matches_the_probe_matrix() {
        let data: &[u8] = &[0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17];
        // Plain, offset, offset+length — the happy windows.
        assert_eq!(
            slice_binclude(data, None, None).expect("window"),
            data.to_vec()
        );
        assert_eq!(
            slice_binclude(data, Some(2), None).expect("window"),
            vec![0x12, 0x13, 0x14, 0x15, 0x16, 0x17]
        );
        assert_eq!(
            slice_binclude(data, Some(2), Some(3)).expect("window"),
            vec![0x12, 0x13, 0x14]
        );
        // Offset at EOF and length 0 are legal and empty (probe-pinned).
        assert_eq!(
            slice_binclude(data, Some(8), None).expect("window"),
            Vec::<u8>::new()
        );
        assert_eq!(
            slice_binclude(data, Some(0), Some(0)).expect("window"),
            Vec::<u8>::new()
        );
        // The error postures, all probe-pinned: negative offset, negative
        // length (asl has no sentinels), offset past EOF, length past the
        // remaining bytes.
        assert!(slice_binclude(data, Some(-2), None).is_err());
        assert!(slice_binclude(data, Some(2), Some(-2)).is_err());
        assert!(slice_binclude(data, Some(9), None).is_err());
        assert!(slice_binclude(data, Some(2), Some(7)).is_err());
    }

    #[test]
    fn cp1610_window_appends_the_decle_zero_tail() {
        let data: &[u8] = &[0x10, 0x11, 0x12];
        // 3 bytes -> 3 decles: the raw bytes then 3 zeros (probe-pinned).
        assert_eq!(
            slice_binclude_cp1610(data, None, None).expect("window"),
            vec![0x10, 0x11, 0x12, 0x00, 0x00, 0x00]
        );
        // A window slices in bytes, then tails: `,1,2` -> 11 12 00 00.
        assert_eq!(
            slice_binclude_cp1610(data, Some(1), Some(2)).expect("window"),
            vec![0x11, 0x12, 0x00, 0x00]
        );
        // Empty stays empty; the strict errors pass through.
        assert_eq!(
            slice_binclude_cp1610(data, Some(3), None).expect("window"),
            Vec::<u8>::new()
        );
        assert!(slice_binclude_cp1610(data, Some(4), None).is_err());
    }

    #[test]
    fn file_name_accepts_quoted_and_bare_spellings() {
        assert_eq!(
            file_name(" \"a.inc\" ", 1, "include").expect("quoted"),
            ("a.inc".to_string(), " ")
        );
        assert_eq!(
            file_name(" defs.inc", 1, "include").expect("bare"),
            ("defs.inc".to_string(), "")
        );
        // A bare binclude name ends at the window's comma.
        assert_eq!(
            file_name("data.bin,2", 1, "binclude").expect("bare + args"),
            ("data.bin".to_string(), ",2")
        );
        assert!(file_name(" \"a.inc", 1, "include").is_err());
        assert!(file_name(" \"\"", 1, "include").is_err());
        assert!(file_name("", 1, "include").is_err());
    }
}

#[cfg(test)]
mod semantic_tests {
    use crate::assemble_i8080 as asm;

    /// A directive that changes what the source means is refused, and the
    /// refusal says whose gap it is. Sweeping these into an ignore list would
    /// assemble a different program and report success (#87).
    #[test]
    fn a_semantic_directive_is_refused_as_a_known_directive() {
        for d in [
            "relaxed on",
            "segment code",
            "save",
            "restore",
            "expect 1",
            "endexpect",
            "assume",
            "function",
        ] {
            let e = asm(&format!(" {d}\n db 10\n")).expect_err(d).to_string();
            assert!(
                e.contains("does not implement"),
                "`{d}` should be refused as a real directive, got: {e}"
            );
        }
    }

    #[test]
    fn align_is_shared_across_byte_and_word_addressed_asl_chips() {
        assert_eq!(
            asm(" org 0\n db 1\n align 3\n db 2\n")
                .expect("8080 alignment")
                .bytes,
            vec![0x01, 0xFF, 0xFF, 0x02]
        );
        assert_eq!(
            asm(" org 0\n db 1\n align 3,0\n db 2\n")
                .expect("custom 8080 fill")
                .bytes,
            vec![0x01, 0x00, 0x00, 0x02]
        );
        assert_eq!(
            crate::assemble_cp1610(" org 0\n word 1\n align 3\n word 2\n")
                .expect("CP-1600 alignment")
                .bytes,
            vec![0x00, 0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x02]
        );
        assert_eq!(
            crate::assemble_cp1610(" org 0\n word 1\n align 3,x'1234'\n word 2\n")
                .expect("custom CP-1600 fill")
                .bytes,
            vec![0x00, 0x01, 0x12, 0x34, 0x12, 0x34, 0x00, 0x02]
        );
    }

    /// `cpu` changes what every later line encodes to, so a processor this
    /// front end does not have is refused, wherever the line is (#1372).
    #[test]
    fn a_change_of_processor_is_refused() {
        for (chip, result) in [
            ("8080", asm(" cpu 8080\n nop\n cpu 6800\n nop\n")),
            ("8080", asm(" cpu 6800\n nop\n")),
            ("8080", asm(" cpu z80\n db 1\n")),
            ("6800", crate::assemble_m6800(" CPU 8080\n nop\n")),
            ("1802", crate::assemble_1802(" cpu 6800\n nop\n")),
            ("8048", crate::assemble_8048(" cpu 6800\n nop\n")),
            ("tms9900", crate::assemble_tms9900(" cpu 6800\n word 1\n")),
            // The Z8001 and Z8002 encode an address differently.
            ("z8002", crate::assemble_z8000(" cpu Z8001\n word 1\n")),
        ] {
            let e = result.expect_err(chip);
            assert!(
                e.to_string().contains("switches to a processor"),
                "{chip}: {e}"
            );
        }
        assert_eq!(
            asm(" cpu 8080\n nop\n cpu 6800\n nop\n")
                .expect_err("switch")
                .line,
            3
        );
        assert!(asm(" cpu\n").is_err());
    }

    /// The formatter keeps the line, which says what the source is for.
    #[test]
    fn the_formatter_keeps_the_processor() {
        let out = crate::format_i8080(" cpu 8080\n org 100h\n nop\n").expect("formats");
        assert!(out.contains("cpu 8080"), "{out}");
    }

    /// The names asl gives the same bytes for, compared over the recorded
    /// verdicts of each family.
    #[test]
    fn a_processor_of_the_same_family_is_accepted() {
        for name in ["8080", "8085", "8085undoc", "V30EMU", "8080:x=1"] {
            assert_eq!(
                asm(&format!(" cpu {name}\n db 10\n")).expect(name).bytes,
                vec![10]
            );
        }
        assert!(crate::assemble_m6800(" cpu 6811\n fcb 10\n").is_ok());
        assert!(crate::assemble_tms9900(" cpu TMS9995\n word 10\n").is_ok());
        assert!(crate::assemble_z8000(" cpu Z8004\n word 10\n").is_ok());
    }

    /// The inert ones, each probed byte-for-byte against asl before being
    /// swept: they print, or they write a side file, and the object is the
    /// same either way.
    #[test]
    fn an_inert_directive_is_accepted_and_dropped() {
        for d in [
            "outradix 16",
            "message \"m\"",
            "warning \"w\"",
            "prtinit \"p\"",
            "shared",
        ] {
            assert_eq!(
                asm(&format!(" {d}\n db 10\n")).expect(d).bytes,
                vec![10],
                "`{d}` should change nothing"
            );
        }
    }

    /// `supmode` is the one spelling that is genuinely per-chip, and now
    /// matches asl: it answers `unknown instruction` on a chip with no
    /// supervisor mode, and takes it on one that has.
    #[test]
    fn supmode_belongs_to_the_chips_that_have_one() {
        assert!(
            asm(" supmode on\n db 10\n")
                .expect_err("8080 has no supervisor mode")
                .to_string()
                .contains("unknown instruction"),
        );
        // Data rather than an instruction, so the assertion is about the
        // directive and not about each chip's mnemonic set.
        assert!(crate::assemble_z8000(" supmode on\n word 10\n").is_ok());
        assert!(crate::assemble_tms9900(" supmode on\n word 10\n").is_ok());
    }

    /// Every asl chip's *declared* surface carries the family list, not just
    /// its dispatch.
    ///
    /// This is pinned because it drifted while being written: three of the
    /// twelve compose their surface over several lines, a search-and-replace
    /// missed them, and their pages went on describing a vocabulary the parser
    /// had already gained. Declared and dispatched disagreeing is the failure
    /// the declared surface exists to prevent, so it is worth an assertion
    /// rather than a careful edit.
    #[test]
    fn every_asl_chip_declares_the_family_list() {
        let chips = [
            "8080", "6800", "1802", "8048", "8039", "scmp", "f8", "2650", "tms7000", "pdp11",
            "tms9900", "cp1610", "z8000", "z8001",
        ];
        for surface in crate::directives::surfaces() {
            if !chips.contains(&surface.dialect) {
                continue;
            }
            let declared: std::collections::BTreeSet<String> = surface
                .directives
                .iter()
                .flat_map(crate::directives::Directive::spellings)
                .collect();
            for shared in super::SEMANTIC_DIRECTIVES {
                for spelling in shared.spellings() {
                    assert!(
                        declared.contains(&spelling),
                        "`{}` does not declare `{spelling}`",
                        surface.dialect
                    );
                }
            }
        }
    }
    /// No chip ignores `relaxed` any more (#214). The CP1610 was the last,
    /// and only because `listing_cp1610` emitted hex strict CP-1600 asl
    /// rejects; it speaks the chip's own `x'XXXX'` now, so the family rule has
    /// no exception in it. Pinned so one cannot creep back.
    #[test]
    fn no_chip_ignores_relaxed() {
        for (chip, r) in [
            (
                "cp1610",
                crate::assemble_cp1610("    relaxed on\n    word 10\n"),
            ),
            ("6800", crate::assemble_m6800(" relaxed on\n fcb 10\n")),
            ("1802", crate::assemble_1802(" relaxed on\n db 10\n")),
            ("z8000", crate::assemble_z8000(" relaxed on\n word 10\n")),
        ] {
            assert!(
                r.expect_err(chip)
                    .to_string()
                    .contains("does not implement"),
                "`{chip}` must refuse a directive that changes what a literal means"
            );
        }
    }

    #[test]
    fn phase_is_shared_and_matches_asls_stack_rules() {
        assert_eq!(
            asm(" org 100h\n phase 200h\na: dw a\n phase 300h\nb: dw b\n dephase\nc: dw c\n dephase\nd: dw d\n")
                .expect("nested phases")
                .bytes,
            vec![0x00, 0x02, 0x00, 0x03, 0x04, 0x02, 0x06, 0x01]
        );
        assert_eq!(
            asm(" org 100h\n dephase\n db 1\n")
                .expect("stray dephase is inert")
                .bytes,
            vec![1]
        );
        assert_eq!(
            crate::assemble_cp1610(
                " org x'0100'\n phase x'0200'\na: word a\n dephase\nb: word b\n",
            )
            .expect("word-addressed phase")
            .bytes,
            vec![0x02, 0x00, 0x01, 0x01]
        );
        assert!(asm(" org 100h\n phase\n").is_err());
        assert!(asm(" org 100h\n dephase 1\n").is_err());
        assert!(asm(" org 100h\n phase 200h\n db 1\n").is_ok());
    }

    #[test]
    fn radix_is_shared_parser_state() {
        assert_eq!(
            asm(" org 0\n db 10\n radix 16\n db 10,ff\n mvi a,10\n radix 2\n db 10\n radix 10\n db 10\n")
                .expect("radix changes")
                .bytes,
            vec![10, 0x10, 0xFF, 0x3E, 0x10, 2, 10]
        );
        assert_eq!(
            asm(" org 0\n radix 16\nn equ 10\n db n\n radix 36\n dw 10h\n")
                .expect("radix constants")
                .bytes,
            vec![0x10, 0x21, 0x05]
        );
        for invalid in ["radix", "radix one", "radix 1", "radix 37"] {
            assert!(asm(&format!(" org 0\n {invalid}\n db 1\n")).is_err());
        }
    }

    #[test]
    fn charset_translates_strings_and_characters_but_not_numbers() {
        assert_eq!(
            asm(" org 0\n charset 97,65\n db \"abz\",'a',97\n charset 98,66\n charset 122,90\n db \"abz\"\n charset\n db \"abz\"\n")
                .expect("charset changes and reset")
                .bytes,
            // Probe-pinned against ASL 1.42: mappings accumulate, character
            // literals use the table, numeric 97 does not, and bare CHARSET
            // restores the identity mapping.
            vec![0x41, 0x62, 0x7A, 0x41, 0x61, 0x41, 0x42, 0x5A, 0x61, 0x62, 0x7A]
        );
        for invalid in [
            "charset 1",
            "charset 1,2,3",
            "charset -1,2",
            "charset 1,256",
        ] {
            assert!(asm(&format!(" org 0\n {invalid}\n db 1\n")).is_err());
        }
    }

    #[test]
    fn charset_is_shared_by_every_asl_front_end() {
        macro_rules! byte_chip {
            ($assemble:path) => {
                assert_eq!(
                    $assemble(" org 0\n charset 97,65\n db \"a\",'a',97\n")
                        .expect("charset")
                        .bytes,
                    vec![0x41, 0x41, 0x61]
                );
            };
        }
        byte_chip!(crate::assemble_i8080);
        byte_chip!(crate::assemble_m6800);
        byte_chip!(crate::assemble_1802);
        byte_chip!(crate::assemble_8048);
        byte_chip!(crate::assemble_scmp);
        byte_chip!(crate::assemble_f8);
        byte_chip!(crate::assemble_2650);
        byte_chip!(crate::assemble_tms7000);
        byte_chip!(crate::assemble_pdp11);
        byte_chip!(crate::assemble_tms9900);
        byte_chip!(crate::assemble_z8000);

        // CP-1600 strings in BYTE/WORD are reference-defined no-ops, but its
        // character expression still uses CHARSET and occupies one decle.
        assert_eq!(
            crate::assemble_cp1610(" org 0\n charset 97,65\n word 'a',97\n")
                .expect("CP-1600 charset")
                .bytes,
            vec![0x00, 0x41, 0x00, 0x61]
        );
    }

    #[test]
    fn enum_defines_a_fresh_sequence_of_constants() {
        let result =
            asm(" org 0\n enum red=5,green,blue=red+10,white\n enum black,grey\n db red,green,blue,white,black,grey\n")
                .expect("enum constants");
        assert_eq!(result.bytes, vec![5, 6, 15, 16, 0, 1]);
        assert_eq!(result.symbols.get("white"), Some(&16));
        assert_eq!(result.symbols.get("grey"), Some(&1));
        assert!(asm(" org 0\n enum\n").is_err());
        assert!(asm(" org 0\n enum a,,b\n").is_err());
        assert!(asm(" org 0\n enum a,a\n").is_err());
    }
}
