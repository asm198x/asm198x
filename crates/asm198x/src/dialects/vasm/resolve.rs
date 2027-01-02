//! What a vasm symbol is worth, and where it stands (#969).
//!
//! vasm's optimiser asks two questions of an operand: its value, and whether
//! that value moves when the sections load. Only an *absolute* value may
//! become `abs.w`, `moveq`, `addq` and the rest; a label in a relocatable
//! section may become PC-relative, and only from its own section. This module
//! answers both from the symbols as they stand at the point of a pass, the way
//! vasm's `eval_expr` and `find_base` do.
//!
//! Labels take their new value in place as a pass reaches them, so a backward
//! reference reads this pass's value and a forward one the last pass's. An
//! `equ` is evaluated when it is read, from whatever its own symbols hold then.
//! A name not yet defined (a forward reference while the source is first read)
//! has no value at all, which is how vasm sizes its first pass.

use std::collections::BTreeMap;

use super::evaluate;
use crate::engine::{AsmError, BinOp, Expr};

/// How deep an `equ` may refer to other `equ`s before it is taken as circular.
pub(super) const EQU_DEPTH: u32 = 64;

/// Where a value stands relative to the sections — vasm's `find_base`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Base {
    /// The same wherever the sections load: a number, an `equ` of one, a label
    /// in an `org` section, or the difference of two labels in one section.
    Abs,
    /// An offset into this section, fixed up when it loads.
    Rel(usize),
    /// Names a symbol that is not defined yet.
    Undefined,
    /// How far a label in another section is from one in the section reading
    /// it. Known once the sections are placed, which only an Atari ST program
    /// does before it loads. vasm calls it PC-relative, and has no arithmetic
    /// for it: `far - here + 2` is [`Complex`](Self::Complex).
    ///
    /// Where a field does want a place, vasm reads the distance as one: the
    /// far label's section, offset by how far the field is from the near one.
    /// The section carried here is the far label's.
    Distance(usize),
    /// Anything else, such as the sum of two labels: not absolute, and not an
    /// offset into one section either.
    Complex,
}

/// A label: the section it is in and its offset there.
struct Label {
    sec: usize,
    pc: i64,
}

/// An `equ`: its expression, the section it was written in, and the location
/// counter there, which is what `*` in it reads.
struct Equ {
    expr: Expr,
    sec: usize,
    star: i64,
}

/// Every symbol a vasm program has defined so far.
pub(super) struct Syms {
    labels: BTreeMap<String, Label>,
    equs: BTreeMap<String, Equ>,
    /// Per section: is it an `org` section, whose labels are absolute?
    absolute: Vec<bool>,
    /// Where each section starts. Zero unless the file fixes their distances.
    bases: Vec<i64>,
    /// The section a relocated `*` is read in; see [`Self::star_section`].
    star: Option<usize>,
    /// Where a TOS program's small data starts, once its segments are placed.
    small_data: Option<i64>,
    /// How many sections there are. An `org` block is numbered after them.
    sections: usize,
    /// The section each `org` block's bytes are in.
    homes: Vec<usize>,
}

impl Syms {
    /// No symbols yet, over sections whose kinds are already known.
    pub(super) fn new(absolute: Vec<bool>) -> Self {
        Self {
            labels: BTreeMap::new(),
            equs: BTreeMap::new(),
            bases: vec![0; absolute.len()],
            star: None,
            small_data: None,
            sections: absolute.len(),
            homes: Vec::new(),
            absolute,
        }
    }

    /// Say that places from `sections` on are `org` blocks, and in which
    /// section each one's bytes are.
    pub(super) fn blocks_in(&mut self, sections: usize, homes: Vec<usize>) {
        self.sections = sections;
        self.homes = homes;
    }

    /// Where the segment holding this section or block starts.
    pub(super) fn segment_start(&self, place: usize) -> i64 {
        let home = place
            .checked_sub(self.sections)
            .and_then(|block| self.homes.get(block));
        self.bases
            .get(*home.unwrap_or(&place))
            .copied()
            .unwrap_or(0)
    }

    /// How many sections there are, not counting `org` blocks.
    pub(super) fn sections(&self) -> usize {
        self.sections
    }

    /// Whether `sec` is an `org` section.
    pub(super) fn is_absolute(&self, sec: usize) -> bool {
        self.absolute.get(sec).copied().unwrap_or(false)
    }

    /// Place a label. Answers whether it moved, which keeps another pass
    /// coming; a label placed for the first time has moved.
    pub(super) fn place_label(&mut self, name: &str, sec: usize, pc: i64) -> bool {
        match self.labels.get_mut(name) {
            Some(label) if label.sec == sec && label.pc == pc => false,
            Some(label) => {
                label.sec = sec;
                label.pc = pc;
                true
            }
            None => {
                self.labels.insert(name.to_string(), Label { sec, pc });
                true
            }
        }
    }

    /// Define an `equ`, with `star` the location counter where it stands.
    /// Answers whether that moved, which matters when the expression reads it:
    /// vasm places a temporary label there, and a label that moves keeps
    /// another pass coming.
    pub(super) fn place_equ(&mut self, name: &str, expr: &Expr, sec: usize, star: i64) -> bool {
        match self.equs.get_mut(name) {
            Some(equ) if equ.sec == sec && equ.star == star => false,
            Some(equ) => {
                equ.sec = sec;
                equ.star = star;
                true
            }
            None => {
                self.equs.insert(
                    name.to_string(),
                    Equ {
                        expr: expr.clone(),
                        sec,
                        star,
                    },
                );
                true
            }
        }
    }

    /// Define a `set` binding (given a unique internal name by `rename_sets`).
    /// Pure constant expressions fold to `Expr::Num` so long chains such as
    /// `A set A+1` inside `rept 1000` never exhaust `EQU_DEPTH`.
    pub(super) fn place_set(&mut self, name: &str, expr: &Expr, sec: usize, star: i64) -> bool {
        let folded = self.eval_pure_const(expr).map(Expr::Num);
        let stored = folded.as_ref().unwrap_or(expr);
        self.place_equ(name, stored, sec, star)
    }

    fn eval_pure_const(&self, expr: &Expr) -> Option<i64> {
        if !self.is_pure_const(expr) {
            return None;
        }
        evaluate(
            expr,
            &|s| match self.equs.get(s)?.expr {
                Expr::Num(n) => Some(n),
                _ => None,
            },
            None,
            0,
        )
        .ok()
    }

    fn is_pure_const(&self, expr: &Expr) -> bool {
        match expr {
            Expr::Num(_) => true,
            Expr::Pc => false,
            Expr::Sym(s) => matches!(
                self.equs.get(s),
                Some(Equ {
                    expr: Expr::Num(_),
                    ..
                })
            ),
            Expr::Neg(x)
            | Expr::Lo(x)
            | Expr::Hi(x)
            | Expr::Bank(x)
            | Expr::BitNot(x)
            | Expr::LogNot(x)
            | Expr::FixRound(x)
            | Expr::TrailingZeros(x) => self.is_pure_const(x),
            Expr::Bin(_, l, r) => self.is_pure_const(l) && self.is_pure_const(r),
        }
    }

    /// Move every symbol to where its section starts, once their places are
    /// settled.
    pub(super) fn load_at(&mut self, bases: &[i64]) {
        self.bases = bases.to_vec();
        for label in self.labels.values_mut() {
            label.pc += bases[label.sec];
        }
        for equ in self.equs.values_mut() {
            equ.star += bases[equ.sec];
        }
    }

    /// Say where a TOS program's data segment starts.
    pub(super) fn small_data_at(&mut self, start: i64) {
        self.small_data = Some(start);
    }

    /// The displacement that reaches the address `v` from a register holding
    /// vasm's small-data base, 32K into the data. `None` outside a TOS program.
    pub(super) fn small_data(&self, v: i64) -> Option<i64> {
        Some(v - self.small_data? - 0x8000)
    }

    /// Say which section last read `*`, once every statement's place is known.
    ///
    /// vasm keeps one symbol for `*` and moves it to each section as it reads
    /// it. A relocation names that symbol, and is written out after every
    /// section is assembled, so each `dc.l *` in the program points into the
    /// last section that read `*`, at the offset it had in its own.
    pub(super) fn star_section(&mut self, sec: Option<usize>) {
        self.star = sec;
    }

    /// The section a longword holding `e` is relocated by, when `e` is one
    /// label or `*` and an offset.
    pub(super) fn relocated_by(&self, e: &Expr, sec: usize) -> Option<usize> {
        match self.base(e, sec) {
            Base::Rel(_) if self.moved_star(e, sec).is_some() => self.star,
            Base::Rel(target) => Some(target),
            _ => None,
        }
    }

    /// How far vasm's shared `*` is out for a relocated `e` read in `sec`, if
    /// `e` rests on it and another section read it last.
    pub(super) fn moved_star(&self, e: &Expr, sec: usize) -> Option<i64> {
        let star = self.star.filter(|star| *star != sec)?;
        self.rests_on_star(e, sec)
            .then(|| self.bases[star] - self.bases[sec])
    }

    /// Whether the relocatable part of `e` is `*` itself.
    fn rests_on_star(&self, e: &Expr, sec: usize) -> bool {
        match e {
            Expr::Pc => !self.is_absolute(sec),
            Expr::Bin(BinOp::Add | BinOp::Sub, l, r) => match self.base(l, sec) {
                Base::Rel(_) => self.rests_on_star(l, sec),
                _ => self.rests_on_star(r, sec),
            },
            _ => false,
        }
    }

    /// The value of a symbol, if it has one yet.
    pub(super) fn value(&self, name: &str) -> Option<i64> {
        self.value_at(name, 0, true)
    }

    fn value_at(&self, name: &str, depth: u32, allow_addresses: bool) -> Option<i64> {
        if allow_addresses && let Some(label) = self.labels.get(name) {
            return Some(label.pc);
        }
        let equ = self.equs.get(name)?;
        if depth >= EQU_DEPTH {
            return None;
        }
        evaluate(
            &equ.expr,
            &|s| self.value_at(s, depth + 1, allow_addresses),
            allow_addresses.then_some(equ.star),
            0,
        )
        .ok()
    }

    /// Record a binding as it appeared in the source. Capture an already
    /// known value (in particular a mutable `set`). A deferred expression
    /// can resolve once all of its own names have appeared.
    pub(super) fn bind_source_constant(&mut self, name: &str, expr: &Expr, line: usize) {
        let expr = self
            .read_constant(expr, line)
            .map_or_else(|_| expr.clone(), Expr::Num);
        self.equs.insert(
            name.to_string(),
            Equ {
                expr,
                sec: 0,
                star: 0,
            },
        );
    }

    pub(super) fn source_constant(&self, name: &str) -> Option<i64> {
        self.value_at(name, 0, false)
    }

    /// Fold a read-time expression without using any address, even if it
    /// would cancel out. Only definitions already in the table are visible.
    pub(super) fn read_constant(&self, expr: &Expr, line: usize) -> Result<i64, AsmError> {
        evaluate(expr, &|name| self.source_constant(name), None, line)
    }

    /// Evaluate `e` with `*` reading `here`.
    ///
    /// # Errors
    /// An undefined symbol, or arithmetic the expression cannot do.
    pub(super) fn eval(&self, e: &Expr, here: i64, line: usize) -> Result<i64, AsmError> {
        evaluate(e, &|s| self.value(s), Some(here), line)
    }

    /// Where `e` stands, read in section `sec` (which `*` belongs to).
    pub(super) fn base(&self, e: &Expr, sec: usize) -> Base {
        self.base_at(e, sec, 0)
    }

    fn base_at(&self, e: &Expr, sec: usize, depth: u32) -> Base {
        let located = |s: usize| {
            if self.is_absolute(s) {
                Base::Abs
            } else {
                Base::Rel(s)
            }
        };
        match e {
            Expr::Num(_) => Base::Abs,
            Expr::Pc => located(sec),
            Expr::Sym(name) => {
                if let Some(label) = self.labels.get(name) {
                    located(label.sec)
                } else if let Some(equ) = self.equs.get(name) {
                    if depth >= EQU_DEPTH {
                        Base::Undefined
                    } else {
                        match self.base_at(&equ.expr, equ.sec, depth + 1) {
                            Base::Distance(_) => Base::Complex,
                            base => base,
                        }
                    }
                } else {
                    Base::Undefined
                }
            }
            Expr::Neg(x)
            | Expr::Lo(x)
            | Expr::Hi(x)
            | Expr::Bank(x)
            | Expr::BitNot(x)
            | Expr::LogNot(x)
            | Expr::FixRound(x)
            | Expr::TrailingZeros(x) => match self.base_at(x, sec, depth) {
                Base::Abs => Base::Abs,
                Base::Undefined => Base::Undefined,
                _ => Base::Complex,
            },
            Expr::Bin(op, left, right) => {
                let l = self.base_at(left, sec, depth);
                let r = self.base_at(right, sec, depth);
                // vasm takes the distance between an address in an `org` block
                // and one in the section around it for a number.
                let across = |block: &Expr, s| self.home(block, sec, depth) == Some(s);
                // In a later segment of a TOS program it is not the one the
                // finished program would have, so say nothing.
                let number = |s: usize| {
                    if self.bases[s] == 0 {
                        Base::Abs
                    } else {
                        Base::Complex
                    }
                };
                match (op, l, r) {
                    (BinOp::Sub, Base::Rel(s), Base::Abs) if across(right, s) => number(s),
                    (BinOp::Sub, Base::Abs, Base::Rel(s)) if across(left, s) => number(s),
                    (_, Base::Undefined, _) | (_, _, Base::Undefined) => Base::Undefined,
                    (_, Base::Abs, Base::Abs) => Base::Abs,
                    (BinOp::Add, Base::Rel(s), Base::Abs)
                    | (BinOp::Add, Base::Abs, Base::Rel(s)) => Base::Rel(s),
                    (BinOp::Sub, Base::Rel(s), Base::Abs) => Base::Rel(s),
                    (BinOp::Sub, Base::Rel(a), Base::Rel(b)) if a == b => Base::Abs,
                    (BinOp::Sub, Base::Rel(a), Base::Rel(b)) if b == sec => Base::Distance(a),
                    _ => Base::Complex,
                }
            }
        }
    }

    /// The section around the `org` block that `e` is an address in.
    fn home(&self, e: &Expr, sec: usize, depth: u32) -> Option<usize> {
        let around = |place: usize| self.homes.get(place.checked_sub(self.sections)?).copied();
        match e {
            Expr::Pc => around(sec),
            Expr::Sym(name) => match (self.labels.get(name), self.equs.get(name)) {
                (Some(label), _) => around(label.sec),
                (None, Some(equ)) if depth < EQU_DEPTH => self.home(&equ.expr, equ.sec, depth + 1),
                _ => None,
            },
            Expr::Bin(BinOp::Add, l, r) => {
                match (self.home(l, sec, depth), self.home(r, sec, depth)) {
                    (Some(s), None) | (None, Some(s)) => Some(s),
                    _ => None,
                }
            }
            Expr::Bin(BinOp::Sub, l, r) if self.home(r, sec, depth).is_none() => {
                self.home(l, sec, depth)
            }
            _ => None,
        }
    }

    /// Every symbol with a value, for the passes that read a finished table.
    pub(super) fn values(&self) -> BTreeMap<String, i64> {
        let mut out: BTreeMap<String, i64> = self
            .labels
            .iter()
            .map(|(name, label)| (name.clone(), label.pc))
            .collect();
        for name in self.equs.keys() {
            if let Some(v) = self.value(name) {
                out.insert(name.clone(), v);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sym(name: &str) -> Expr {
        Expr::Sym(name.to_string())
    }

    fn bin(op: BinOp, l: Expr, r: Expr) -> Expr {
        Expr::Bin(op, Box::new(l), Box::new(r))
    }

    /// Section 0 relocatable, section 1 relocatable, section 2 an `org`.
    fn table() -> Syms {
        let mut syms = Syms::new(vec![false, false, true]);
        syms.place_label("a", 0, 4);
        syms.place_label("b", 0, 10);
        syms.place_label("d", 1, 2);
        syms.place_label("o", 2, 6);
        syms.place_equ("n", &Expr::Num(5), 0, 0);
        syms.place_equ("la", &sym("a"), 0, 0);
        syms
    }

    #[test]
    fn numbers_and_org_labels_are_absolute() {
        let syms = table();
        assert_eq!(syms.base(&Expr::Num(3), 0), Base::Abs);
        assert_eq!(syms.base(&sym("n"), 0), Base::Abs);
        assert_eq!(syms.base(&sym("o"), 0), Base::Abs);
        assert_eq!(syms.base(&Expr::Pc, 2), Base::Abs);
    }

    #[test]
    fn a_label_is_an_offset_into_its_section() {
        let syms = table();
        assert_eq!(syms.base(&sym("a"), 1), Base::Rel(0));
        assert_eq!(syms.base(&sym("la"), 1), Base::Rel(0));
        assert_eq!(
            syms.base(&bin(BinOp::Add, sym("a"), Expr::Num(2)), 0),
            Base::Rel(0)
        );
        assert_eq!(syms.base(&Expr::Pc, 1), Base::Rel(1));
        assert_eq!(syms.value("la"), Some(4));
    }

    #[test]
    fn a_difference_of_labels_in_one_section_is_absolute() {
        let syms = table();
        assert_eq!(
            syms.base(&bin(BinOp::Sub, sym("b"), sym("a")), 1),
            Base::Abs
        );
        assert_eq!(
            syms.base(&bin(BinOp::Sub, sym("b"), sym("d")), 1),
            Base::Distance(0)
        );
        assert_eq!(
            syms.base(&bin(BinOp::Sub, sym("d"), sym("b")), 1),
            Base::Complex
        );
        assert_eq!(
            syms.base(&bin(BinOp::Add, sym("b"), sym("a")), 1),
            Base::Complex
        );
        assert_eq!(
            syms.base(&bin(BinOp::Mul, sym("a"), Expr::Num(2)), 1),
            Base::Complex
        );
    }

    #[test]
    fn an_unknown_name_is_undefined_until_placed() {
        let mut syms = table();
        let later = bin(BinOp::Add, sym("later"), Expr::Num(1));
        assert_eq!(syms.base(&later, 0), Base::Undefined);
        assert!(syms.eval(&later, 0, 1).is_err());
        assert!(syms.place_label("later", 0, 20));
        assert!(!syms.place_label("later", 0, 20));
        assert_eq!(syms.base(&later, 0), Base::Rel(0));
        assert_eq!(syms.eval(&later, 0, 1).ok(), Some(21));
    }

    #[test]
    fn an_equ_reads_star_where_it_stands() {
        let mut syms = Syms::new(vec![false]);
        syms.place_label("start", 0, 0);
        let len = bin(BinOp::Sub, Expr::Pc, sym("start"));
        syms.place_equ("len", &len, 0, 12);
        assert_eq!(syms.value("len"), Some(12));
        assert_eq!(syms.base(&sym("len"), 0), Base::Abs);
        assert!(syms.place_equ("len", &len, 0, 14));
        assert_eq!(syms.value("len"), Some(14));
    }

    #[test]
    fn a_circular_equ_has_no_value() {
        let mut syms = Syms::new(vec![false]);
        syms.place_equ("x", &sym("y"), 0, 0);
        syms.place_equ("y", &sym("x"), 0, 0);
        assert_eq!(syms.value("x"), None);
        assert_eq!(syms.base(&sym("x"), 0), Base::Undefined);
    }
}
