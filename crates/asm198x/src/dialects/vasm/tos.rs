//! The Atari ST's relocatable program file (`.PRG`, `.TOS`, `.TTP`), as
//! `vasmm68k_mot -Ftos -nosym` writes it.
//!
//! GEMDOS loads a program's text, data and BSS one after another wherever it
//! has room, then adds the text's address to each longword the file lists. A
//! program therefore holds three segments, never more, and every address in it
//! counts from the start of the text. The layout is in Scott Sanders' *The
//! Atari Compendium* (1992), "GEMDOS Processes".

use std::collections::BTreeMap;

use super::hunk::{HunkKind, SecOut};
use crate::debug198x::SectionId;
use crate::engine::Warning;
use crate::listing::DebugCaptureMulti;

/// The three segments, in the order GEMDOS loads them.
pub(super) const SEGMENTS: [(&str, HunkKind); 3] = [
    ("text", HunkKind::Code),
    ("data", HunkKind::Data),
    ("bss", HunkKind::Bss),
];

/// Where a segment's bytes go when it follows one ending at `end`. Each is
/// padded to an even length.
pub(super) fn padded(end: i64) -> i64 {
    end + (end & 1)
}

/// The longest gap one byte of the fix-up list can cross. A gap that is longer
/// takes [`SKIP`] first, as often as it needs.
const LONGEST_GAP: u32 = 254;
const SKIP: u8 = 1;

/// The bytes of a program file before its text.
const HEADER: u64 = 28;

/// Where each segment's bytes start in the file. The BSS has none there.
pub(super) fn file_offsets(segments: &[SecOut]) -> BTreeMap<SectionId, u64> {
    let mut at = HEADER;
    let mut placed = BTreeMap::new();
    for (id, segment) in segments.iter().enumerate() {
        if segment.kind != HunkKind::Bss {
            placed.insert(id as SectionId, at);
            at += padded(segment.bytes.len() as i64) as u64;
        }
    }
    placed
}

/// Write the segments as a program file.
///
/// Fix-ups GEMDOS cannot make are written as vasm writes them, with a warning
/// it does not give: one at the very start of the text, because a first offset
/// of 0 means there are none; one at an odd address, where the 68000 cannot
/// write a longword; and one an odd distance from the last that leaves 1 byte
/// to cross, which reads back as a skip.
pub(super) fn serialize(
    segments: &[SecOut],
    capture: &DebugCaptureMulti,
    warnings: &mut Vec<Warning>,
) -> Vec<u8> {
    let mut out = vec![0x60, 0x1a];
    let size = |s: &SecOut| padded(s.bytes.len() as i64) as u32;
    for segment in segments {
        out.extend_from_slice(&size(segment).to_be_bytes());
    }
    // No symbol table, the reserved longword, no program flags, and an
    // ABSFLAG of 0: the fix-up list below is always there to be read, because
    // early versions of TOS mishandle a file that says it has none.
    out.extend_from_slice(&[0; 14]);

    let mut fixups: Vec<u32> = Vec::new();
    for segment in segments.iter().filter(|s| s.kind != HunkKind::Bss) {
        out.extend_from_slice(&segment.bytes);
        out.resize(out.len() + (segment.bytes.len() & 1), 0);
        fixups.extend(segment.relocs.iter().map(|(offset, _)| *offset));
    }
    fixups.sort_unstable();

    let place = |offset: u32| place_of(segments, capture, offset);
    out.extend_from_slice(&fixups.first().copied().unwrap_or(0).to_be_bytes());
    if fixups.first() == Some(&0) {
        warnings.push(warning(
            place(0),
            "TOS will not fix up the address at the start of the program: it reads a first \
             fix-up of 0 as none at all. Put an instruction before it",
        ));
    }
    if let Some(&odd) = fixups.iter().find(|offset| *offset % 2 == 1) {
        warnings.push(warning(
            place(odd),
            "address to fix up is at an odd address, which a 68000 cannot write: put `even` \
             before it",
        ));
    }
    for pair in fixups.windows(2) {
        let mut gap = pair[1] - pair[0];
        while gap > LONGEST_GAP {
            out.push(SKIP);
            gap -= LONGEST_GAP;
        }
        if gap == u32::from(SKIP) {
            // Only odd addresses are ever this far apart.
            warnings.push(warning(
                place(pair[1]),
                "TOS will not fix up this address or any after it: its odd distance from the \
                 last cannot be listed. Put `even` before it",
            ));
        }
        out.push(gap as u8);
    }
    if !fixups.is_empty() {
        out.push(0);
    }
    out
}

fn warning((file, line): (crate::span::FileId, usize), message: &str) -> Warning {
    Warning::new(line, message).in_file(file)
}

/// The source line that emitted the byte at `offset` from the start of the
/// text.
fn place_of(
    segments: &[SecOut],
    capture: &DebugCaptureMulti,
    offset: u32,
) -> (crate::span::FileId, usize) {
    let offset = u64::from(offset);
    capture
        .lines
        .iter()
        .find(|(_, _, section, start, len)| {
            let start = segments[*section as usize].base as u64 + start;
            (start..start + len).contains(&offset)
        })
        .map_or((crate::span::FileId(0), 0), |(file, line, ..)| {
            (*file, *line as usize)
        })
}

/// The segment index a section goes in.
pub(super) fn segment(kind: HunkKind) -> SectionId {
    match kind {
        HunkKind::Code => 0,
        HunkKind::Data => 1,
        HunkKind::Bss => 2,
    }
}

/// The content an untyped `section` names. In a program that has only three
/// segments, vasm takes the name itself as the type.
pub(super) fn named_type(name: &str) -> Option<HunkKind> {
    let name = name.trim_matches(['"', '\'']);
    match name.to_ascii_lowercase().as_str() {
        "code" | "text" => Some(HunkKind::Code),
        "data" => Some(HunkKind::Data),
        "bss" => Some(HunkKind::Bss),
        _ => None,
    }
}
