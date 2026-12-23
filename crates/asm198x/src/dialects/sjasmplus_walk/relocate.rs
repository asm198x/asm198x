//! `RELOCATE_START` and its table, as SjASMPlus 1.24.0's `relocate.cpp`
//! keeps it: the address of each word that holds an address in the block,
//! for a program that corrects them when it is loaded somewhere else.
//!
//! SjASMPlus works each expression out twice, the second time with the
//! block's labels moved, and compares the two. So does this.

use lang198x_z80_asm::expand::sjasmplus::Moved;
use lang198x_z80_asm::lower::{Relocation, Warning};

use super::{Note, Walk, statement};
use crate::engine::{Expr, Operation, Piece};
use crate::span::{FileId, Span};

/// How far labels move for the second reading, as in SjASMPlus. The low
/// three bits matter: a value masked with 7 is seen to move.
const WORD: i64 = 0x0272;
/// The same for `HIGH`, where only the high byte may move.
const HIGH: i64 = 0x0300;

/// How a value changes when the block moves.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum Moves {
    /// It does not.
    #[default]
    No,
    /// As an address does.
    Address,
    /// As the high byte of an address does, which counts with `HIGH` only.
    Page,
    /// In some other way.
    Otherwise,
}

impl From<Moves> for Option<Moved> {
    fn from(moves: Moves) -> Self {
        match moves {
            Moves::No => None,
            Moves::Address => Some(Moved::Address),
            Moves::Page => Some(Moved::Page),
            Moves::Otherwise => Some(Moved::Otherwise),
        }
    }
}

/// The block and the table.
#[derive(Default)]
pub(super) struct Relocated {
    /// Whether the open block is `HIGH`, and where it started.
    pub(super) block: Option<(bool, Span)>,
    /// Whether the program's blocks are `HIGH`, once one has started.
    high: Option<bool>,
    /// Whether the open `DISP` block started in a relocated one.
    displaced: Option<bool>,
    /// How the address a structure's label is put at moves, while it is.
    placed: Option<Moves>,
    /// Whether a byte in the line moves and cannot be corrected.
    unstable: bool,
    /// The addresses found so far in this pass.
    found: Vec<i64>,
    /// Those of the pass before.
    before: Vec<i64>,
    /// How many there are, as far as is known yet.
    count: usize,
    /// Whether the last pass has written the table, so an address that
    /// differs from the pass before is worth a warning.
    written: bool,
}

impl Relocated {
    /// Begins a pass.
    pub(super) fn begin(&mut self) {
        self.block = None;
        self.displaced = None;
        self.placed = None;
        self.before = std::mem::take(&mut self.found);
        self.count = self.before.len();
        self.written = false;
    }

    /// Whether the address moves: not in a `DISP` block that started in the
    /// relocated one.
    fn here(&self) -> bool {
        self.block.is_some() && self.displaced != Some(true)
    }

    /// How a label defined here moves: with the address, or with the one
    /// its structure was given.
    pub(super) fn labels(&self) -> Moves {
        match self.placed {
            Some(Moves::Address) => Moves::Address,
            None if self.here() => Moves::Address,
            _ => Moves::No,
        }
    }

    /// Labels are at an address that moves like this, until
    /// [`leave`](Self::leave).
    pub(super) fn place(&mut self, moves: Moves) {
        self.placed = Some(moves);
    }

    /// Labels are at the line's address again.
    pub(super) fn leave(&mut self) {
        self.placed = None;
    }

    fn is_high(&self) -> bool {
        self.block.as_ref().is_some_and(|(high, _)| *high)
    }

    /// `DISP`.
    pub(super) fn displace(&mut self) {
        self.displaced = Some(self.block.is_some());
    }

    /// `ENT`, which must be in the relocated block if `DISP` was.
    pub(super) fn end_displaced(&mut self) -> Result<(), String> {
        if self.displaced == Some(false) && self.block.is_some() {
            return Err(
                "The DISP block did start outside of relocation block, can't end inside it"
                    .to_owned(),
            );
        }
        self.displaced = None;
        Ok(())
    }
}

impl Walk {
    /// Starts or ends a block, after the line's label. The table's words are
    /// filled in by [`relocation_table`](Self::relocation_table) before it.
    pub(super) fn relocate(&mut self, relocation: Relocation, at: &Span) -> Result<(), String> {
        let relocated = &mut self.relocated;
        match relocation {
            Relocation::Start { high } => {
                if relocated.block.is_some() {
                    return Err("Relocation block already started here".to_owned());
                }
                if relocated.high.is_some_and(|before| before != high) {
                    return Err("HIGH mode can't be mixed with regular mode".to_owned());
                }
                relocated.high = Some(high);
                relocated.block = Some((high, at.clone()));
            }
            Relocation::End => {
                if relocated.block.is_none() {
                    return Err("Relocation block start for this end is missing".to_owned());
                }
                if relocated.displaced == Some(true) {
                    return Err("End the current DISP block first".to_owned());
                }
                relocated.block = None;
            }
            _ => return Ok(()),
        }
        Ok(())
    }

    /// The count of addresses, once SjASMPlus has names for it.
    pub(super) fn relocation_count(&mut self) -> Option<i64> {
        let relocated = &mut self.relocated;
        relocated.count = relocated.count.max(relocated.found.len());
        (relocated.block.is_some() || relocated.count > 0).then_some(relocated.count as i64)
    }

    /// `RELOCATE_TABLE`'s words: this pass's addresses, or the pass
    /// before's where this one has not reached them.
    pub(super) fn relocation_table(&mut self, subtract: i64) -> Vec<Expr> {
        self.relocation_count();
        let last = self.last();
        let relocated = &mut self.relocated;
        relocated.written = last;
        (0..relocated.count)
            .filter_map(|at| relocated.found.get(at).or(relocated.before.get(at)))
            .map(|address| Expr::Num((address - subtract) & 0xFFFF))
            .collect()
    }

    /// How `expr` moves with the open block.
    pub(super) fn moves(&self, expr: &Expr) -> Moves {
        let Some((high, _)) = self.relocated.block else {
            return Moves::No;
        };
        let by = if high { HIGH } else { WORD };
        let expr = self.zero_divisions(expr, &Default::default());
        let here = self.pc + if self.relocated.here() { by } else { 0 };
        let moved = |name: &str| {
            let symbol = self.symbols.get(name);
            Some(symbol.map_or(0, |symbol| {
                symbol.value
                    + match symbol.moves {
                        Moves::Address => by,
                        Moves::Page => by >> 8,
                        _ => 0,
                    }
            }))
        };
        let (Ok(value), Ok(moved)) = (
            self.read_as_is(&expr),
            expr.eval_with(&moved, Some(here), 0),
        ) else {
            return Moves::No;
        };
        match moved - value {
            0 => Moves::No,
            delta if delta == by => Moves::Address,
            delta if high && delta == by >> 8 => Moves::Page,
            _ => Moves::Otherwise,
        }
    }

    /// Adds the addresses `op`, about to go to the current address, has to
    /// the table, and warns of values that move but cannot be corrected.
    pub(super) fn record_moves(&mut self, op: &Operation) -> Result<(), String> {
        if self.relocated.block.is_none() {
            return Ok(());
        }
        let start = self.relocated_at();
        match op {
            Operation::Words(values) => {
                for (at, value) in (start..).step_by(2).zip(values) {
                    self.record_word(self.moves(value), at, at + 1);
                }
            }
            Operation::Bytes(values) => {
                let moves: Vec<_> = values.iter().map(|value| self.moves(value)).collect();
                self.record_bytes((start..).zip(moves));
                self.record_unstable();
            }
            Operation::Instruction { .. }
            | Operation::Encoded(_)
            | Operation::ComputedInstruction(_) => self.record_instruction(op, start)?,
            _ => {}
        }
        Ok(())
    }

    /// As [`record_moves`](Self::record_moves), for a structure member's
    /// default, which moves as it did where the structure was defined.
    pub(super) fn record_default(&mut self, op: &Operation, moved: Moved) {
        if self.relocated.block.is_none() {
            return;
        }
        let start = self.relocated_at();
        let moves = match moved {
            Moved::Address => Moves::Address,
            Moved::Page => Moves::Page,
            Moved::Otherwise => Moves::Otherwise,
        };
        match op {
            Operation::Words(_) => self.record_word(moves, start, start + 1),
            Operation::Bytes(_) if self.relocated.is_high() => {
                self.record_bytes([(start, moves)].into_iter());
            }
            _ => {}
        }
    }

    /// Where the table says the next byte is.
    fn relocated_at(&self) -> i64 {
        match self.relocated.displaced {
            Some(true) => self.physical(),
            _ => self.pc,
        }
    }

    /// Gives the one warning for a line's instructions, however many of its
    /// bytes move.
    pub(super) fn record_unstable(&mut self) {
        if std::mem::take(&mut self.relocated.unstable) {
            self.relocation_warning(Warning::RelocationUnstable);
        }
    }

    /// Warns if one of `values`, already used, moves.
    pub(super) fn check_fixed(&mut self, values: &[Expr]) {
        for value in values {
            if self.moves(value) != Moves::No {
                self.relocation_warning(Warning::RelocationUnstable);
            }
        }
    }

    /// A word with its bytes at `low` and `high`.
    fn record_word(&mut self, moves: Moves, low: i64, high: i64) {
        match moves {
            Moves::No => {}
            Moves::Address if self.relocated.is_high() => self.record(high),
            Moves::Address | Moves::Page => self.record(low),
            Moves::Otherwise => self.relocation_warning(Warning::RelocationDiverts),
        }
    }

    /// Single bytes, which only `HIGH` can correct. Without it SjASMPlus
    /// warns once for them all.
    fn record_bytes(&mut self, bytes: impl Iterator<Item = (i64, Moves)>) {
        let high = self.relocated.is_high();
        for (at, moves) in bytes {
            match moves {
                Moves::No => {}
                Moves::Page => self.record(at),
                Moves::Otherwise if high => {
                    self.relocation_warning(Warning::RelocationDiverts);
                }
                Moves::Address if high => self.relocation_warning(Warning::RelocationUnstable),
                _ => self.relocated.unstable = true,
            }
        }
    }

    /// An instruction. Where each value goes in it, and how wide it is, is
    /// found by assembling it with two others in its place.
    fn record_instruction(&mut self, op: &Operation, start: i64) -> Result<(), String> {
        let count = values(&mut op.clone()).len();
        let mut bytes = Vec::new();
        for at in 0..count {
            let moves = self.moves(values(&mut op.clone())[at]);
            if moves == Moves::No {
                continue;
            }
            match placed(op, at) {
                // A relative jump goes with the block.
                None => {}
                Some((from, [Some(low), Some(high)])) => {
                    let (low, high) = (start + from + low, start + from + high);
                    if high < low && !self.relocated.is_high() {
                        return Err(
                            "PUSH imm16 is big-endian encoded and can't be part of RELOCATE_TABLE"
                                .to_owned(),
                        );
                    }
                    self.record_word(moves, low, high);
                }
                Some((from, _)) => bytes.push((start + from, moves)),
            }
        }
        self.record_bytes(bytes.into_iter());
        Ok(())
    }

    fn record(&mut self, address: i64) {
        let relocated = &mut self.relocated;
        let differs = relocated.before.get(relocated.found.len()) != Some(&address);
        // SjASMPlus keeps 16 bits but compares them all.
        relocated.found.push(address & 0xFFFF);
        if relocated.written && differs {
            relocated.written = false;
            self.noted.push(Note::Text(
                "Relocation table seems internally inconsistent: table content differs in last \
                 pass"
                    .to_owned(),
            ));
        }
    }

    fn relocation_warning(&mut self, warning: Warning) {
        if self.last() {
            self.noted.push(Note::Named(warning));
        }
    }
}

/// The values an instruction holds.
fn values(op: &mut Operation) -> Vec<&mut Expr> {
    match op {
        Operation::Instruction { operands, .. } => operands.iter_mut().collect(),
        Operation::Encoded(pieces) | Operation::ComputedInstruction(pieces) => pieces
            .iter_mut()
            .filter_map(|piece| match piece {
                Piece::Val { expr, .. } | Piece::Packed { expr, .. } => Some(expr),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Where value `at` goes in the instruction: the first byte that holds it,
/// then from there its low and high bytes if it has both. `None` for a jump's
/// distance.
fn placed(op: &Operation, at: usize) -> Option<(i64, [Option<i64>; 2])> {
    let with = |value: i64| {
        let mut op = op.clone();
        for (number, held) in values(&mut op).into_iter().enumerate() {
            *held = Expr::Num(if number == at { value } else { 0 });
        }
        let nowhere = Span::in_file(FileId(0), 0, 0);
        crate::engine::sjasmplus_bytes(vec![
            // Too far for a relative jump to reach the values.
            statement(&nowhere, None, Some(Operation::Org(Expr::Num(0x8000)))),
            statement(&nowhere, None, Some(op)),
        ])
    };
    let (one, two) = with(0x0102)
        .zip(with(0x0304))
        .or_else(|| with(1).zip(with(2)))?;
    let changed: Vec<usize> = (0..one.len().min(two.len()))
        .filter(|&byte| one[byte] != two[byte])
        .collect();
    let first = *changed.first()?;
    let find = |held: u8| {
        let byte = changed.iter().find(|&&byte| one[byte] == held)?;
        Some((byte - first) as i64)
    };
    let both = if changed.len() > 1 {
        [find(2), find(1)]
    } else {
        [None, None]
    };
    Some((first as i64, both))
}
