//! What a Debug198x sidecar says about the image being recovered.
//!
//! The sidecar holds names, and one line record for each statement that wrote
//! bytes. It doesn't say which statements were instructions. What it does
//! settle is where each statement starts and ends, so bytes that no statement
//! wrote, and statements that are not one whole instruction, are data.

use std::collections::{BTreeMap, BTreeSet};

use debug198x::{DebugInfo, SymbolKind};

use super::{Target, error, identifier};
use crate::AsmError;

/// A name as the recovered source writes it.
#[derive(Clone)]
pub(super) struct Name {
    pub(super) text: String,
    /// The sidecar's spelling, where the output can't use it.
    pub(super) original: Option<String>,
}

#[derive(Default)]
pub(super) struct Sidecar {
    /// For each image byte, the length of the statement that starts there.
    pub(super) statements: Vec<usize>,
    /// For each image byte, whether the sidecar's line records cover its part
    /// of the image. Code outside is decoded as it is without a sidecar.
    pub(super) described: Vec<bool>,
    pub(super) labels: BTreeMap<u16, Vec<Name>>,
    pub(super) constants: Vec<(Name, u16)>,
    /// Names with no address or 16-bit value to give them.
    pub(super) left_out: Vec<String>,
}

/// The address of the first byte the sidecar describes, when it describes one
/// run of bytes. Linked sections can be anywhere in the file, so several give
/// no answer.
pub(super) fn origin(info: &DebugInfo) -> Option<u16> {
    let with_bytes: BTreeSet<_> = info
        .lines
        .iter()
        .filter(|line| line.length > 0)
        .map(|line| line.section)
        .collect();
    let mut sections = with_bytes.into_iter();
    let only = sections.next()?;
    if sections.next().is_some() {
        return None;
    }
    base(info, only).and_then(|base| u16::try_from(base).ok())
}

/// A section's address, if it has one that holds however memory is paged.
fn base(info: &DebugInfo, id: debug198x::SectionId) -> Option<u64> {
    info.sections
        .iter()
        .find(|section| section.id == id && section.space.is_none())
        .and_then(|section| section.base)
}

pub(super) fn read(
    info: &DebugInfo,
    target: &Target,
    start: u32,
    length: usize,
    names: &mut BTreeSet<String>,
) -> Result<Sidecar, AsmError> {
    let header = &info.header;
    if header.format != debug198x::FORMAT || header.format_version != debug198x::FORMAT_VERSION {
        return Err(error(format!(
            "the sidecar is `{}` version {}, not `{}` version {}",
            header.format,
            header.format_version,
            debug198x::FORMAT,
            debug198x::FORMAT_VERSION
        )));
    }
    if !target.sidecar_cpus.contains(&header.cpu.as_str()) {
        return Err(error(format!(
            "the sidecar describes a program for the `{}` CPU, not the {}",
            header.cpu, target.cpu
        )));
    }

    let mut sidecar = Sidecar {
        statements: vec![0; length],
        described: vec![false; length],
        ..Sidecar::default()
    };
    read_lines(info, u64::from(start), &mut sidecar)?;

    // A name that can stay as it is keeps its spelling, whatever order the
    // sidecar has them in. Only then do the others get a spelling near theirs.
    let mut symbols = Vec::new();
    let mut seen = BTreeSet::new();
    for symbol in &info.symbols {
        let (value, is_label) = match symbol.kind {
            SymbolKind::Const { value } => (Some(value), false),
            SymbolKind::Label {
                section,
                offset,
                ref space,
            }
            | SymbolKind::Entry {
                section,
                offset,
                ref space,
            } => {
                let place = base(info, section)
                    .filter(|_| space.is_none())
                    .and_then(|base| base.checked_add(offset));
                (place, true)
            }
        };
        match value.and_then(|value| u16::try_from(value).ok()) {
            Some(value) => {
                if seen.insert((symbol.name.as_str(), value, is_label)) {
                    symbols.push((symbol.name.as_str(), value, is_label, None));
                }
            }
            None => sidecar.left_out.push(symbol.name.clone()),
        }
    }
    for (name, .., text) in &mut symbols {
        if identifier(name) && (target.allows)(name) && names.insert((*name).to_string()) {
            *text = Some((*name).to_string());
        }
    }
    for (original, value, is_label, text) in symbols {
        let name = match text {
            Some(text) => Name {
                text,
                original: None,
            },
            None => Name {
                text: respell(original, target, names),
                original: Some(original.to_string()),
            },
        };
        if is_label {
            sidecar.labels.entry(value).or_default().push(name);
        } else {
            sidecar.constants.push((name, value));
        }
    }
    Ok(sidecar)
}

fn read_lines(info: &DebugInfo, start: u64, sidecar: &mut Sidecar) -> Result<(), AsmError> {
    let length = sidecar.statements.len();
    let end = start + length as u64;
    let mut extents: BTreeMap<debug198x::SectionId, (u64, u64)> = BTreeMap::new();
    let mut statements = Vec::new();
    for line in info.lines.iter().filter(|line| line.length > 0) {
        let Some(first) = base(info, line.section).and_then(|b| b.checked_add(line.offset)) else {
            continue;
        };
        let last = first
            .checked_add(line.length)
            .ok_or_else(|| error("a line record in the sidecar runs past the last address"))?;
        let extent = extents.entry(line.section).or_insert((first, last));
        *extent = (extent.0.min(first), extent.1.max(last));
        statements.push((line.section, first, last));
    }
    // A section is in this image or it isn't. One that is partly in it means
    // the sidecar, the binary and the origin don't belong together.
    extents.retain(|_, &mut (first, last)| last > start && first < end);
    if extents.is_empty() {
        return Err(error(format!(
            "the sidecar describes no bytes at ${start:04X}:${end:X}; check the origin and that it belongs to this binary"
        )));
    }
    for &(first, last) in extents.values() {
        if first < start || last > end {
            return Err(error(format!(
                "the sidecar describes ${first:04X}:${last:X}, but the image is ${start:04X}:${end:X}; check the origin and that it belongs to this binary"
            )));
        }
        sidecar.described[(first - start) as usize..(last - start) as usize].fill(true);
    }
    // Where two statements wrote one byte, neither says what is there now.
    let mut writes = vec![0_u32; length];
    statements.retain(|(section, ..)| extents.contains_key(section));
    for &(_, first, last) in &statements {
        for count in &mut writes[(first - start) as usize..(last - start) as usize] {
            *count += 1;
        }
    }
    for (_, first, last) in statements {
        let bytes = (first - start) as usize..(last - start) as usize;
        if writes[bytes.clone()].iter().all(|&count| count == 1) {
            sidecar.statements[bytes.start] = bytes.len();
        }
    }
    Ok(())
}

/// The nearest free spelling the output dialect reads as a name.
fn respell(original: &str, target: &Target, names: &mut BTreeSet<String>) -> String {
    let mut base: String = original
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    if !base.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
        base.insert(0, '_');
    }
    if !(target.allows)(&base) {
        base.push('_');
    }
    super::unused(&base, names)
}
