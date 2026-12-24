//! The Amstrad CPC tapes SjASMPlus's `SAVECDT` writes.
//!
//! A CDT is a TZX file of the CPC's own blocks. `format198x-tzx` has the
//! container and `format198x-amstrad-cpc-cassette` the files and records in
//! it, with their sources. What is here is SjASMPlus 1.24.0's own: the
//! timings it gives, the order it puts things in and the loader's settings.

use format198x_amstrad_cpc_cassette::{CassetteFile, FileType, Record, RecordKind};
use format198x_tzx::{Block, Tzx, Version, encode};

use lang198x_z80_asm::expand::sjasmplus::source;

use crate::cdt_loader::{self, Settings};

/// What a line puts on a tape, with its values worked out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Tape {
    /// `EMPTY`: a file with nothing on it.
    Empty,
    /// `FULL`: the whole program behind a loader. `start` is where it starts
    /// running, or `None` for the first byte that isn't zero.
    Full {
        start: Option<u16>,
        mode: u8,
        border: u8,
        inks: [u8; 16],
    },
    /// `BASIC`: `length` bytes from `start` on as a BASIC program.
    Basic {
        name: String,
        start: u16,
        length: u16,
    },
    /// `CODE`: the same as a binary file that runs from `entry`.
    Code {
        name: String,
        start: u16,
        length: u16,
        entry: u16,
    },
    /// `HEADLESS`: the same as a block with no header, in the CPC's form or
    /// the ZX Spectrum's.
    Headless {
        start: u16,
        length: u16,
        sync: u8,
        spectrum: bool,
    },
}

impl Tape {
    /// The mode and colours `FULL` has unless it is given a mode: the ones
    /// the ROM starts BASIC with.
    pub(crate) const ROM_SCREEN: (u8, u8, [u8; 16]) = (
        1,
        1,
        [1, 24, 20, 6, 26, 0, 2, 8, 10, 12, 14, 16, 18, 22, 24, 16],
    );

    /// Whether the file is started afresh, not added to.
    pub(crate) fn starts_file(&self) -> bool {
        matches!(self, Self::Empty | Self::Full { .. })
    }
}

/// Silence after a block, in milliseconds.
const PAUSE: u16 = 1000;
/// Silence between a header and its data.
const HEADER_PAUSE: u16 = 10;
/// Silence before a `FULL` tape's first block.
const LEAD_IN: u16 = 2000;

/// The start of a tape file, and `blocks`.
pub(crate) fn file(blocks: Vec<Block>) -> Vec<u8> {
    encode(&Tzx::new(Version::new(1, 10), blocks))
}

/// `blocks` as they are added to a file that has been started.
pub(crate) fn added(blocks: &[Block]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for block in blocks {
        bytes.push(block.id());
        bytes.extend(block.payload());
    }
    bytes
}

/// `data` as a file of type `file_type` called `name`, of which 16 bytes
/// count.
pub(crate) fn named(
    name: &str,
    file_type: FileType,
    load_address: u16,
    entry_address: u16,
    data: Vec<u8>,
) -> Result<Vec<Block>, String> {
    let name = source::to_bytes(name);
    let records = CassetteFile {
        name: name[..name.len().min(16)].to_vec(),
        file_type,
        load_address,
        entry_address,
        data,
    }
    .to_records()
    .map_err(|error| format!("[SAVECDT] {error}"))?;
    records
        .iter()
        .map(|record| {
            let pause = match record.kind {
                RecordKind::Header => HEADER_PAUSE,
                RecordKind::Data => PAUSE,
            };
            recorded(&record.encode(), pause)
        })
        .collect()
}

/// `data` as one block with no header, after the byte `sync`.
pub(crate) fn headless(data: Vec<u8>, sync: u8) -> Result<Block, String> {
    let mut tape = Record::new(RecordKind::Data, data).encode();
    // The CPC's own records have one of two bytes here, but any will do for
    // a program that reads its own.
    tape[0] = sync;
    recorded(&tape, PAUSE)
}

/// `data` as one block with no header in the ZX Spectrum's form, after the
/// flag byte `sync`.
pub(crate) fn spectrum(data: &[u8], sync: u8) -> Result<Block, String> {
    let mut tape = vec![sync];
    tape.extend(data);
    tape.push(tape.iter().fold(0, |parity, byte| parity ^ byte));
    Block::standard_speed(PAUSE, &tape).map_err(|error| format!("[SAVECDT] {error}"))
}

/// The bytes of a record as a block that times them as the CPC does: TZX
/// block $11, with SjASMPlus's pulse lengths.
fn recorded(tape: &[u8], pause: u16) -> Result<Block, String> {
    /// Half a zero bit, in T-states at 3.5 MHz. Half a one bit is twice this.
    const ZERO: u16 = 0x048D;
    let mut payload = Vec::with_capacity(18 + tape.len());
    // The leader's pulses, the two sync pulses, a zero, a one, and how many
    // pulses the leader has.
    for word in [2 * ZERO, ZERO, ZERO, ZERO, 2 * ZERO, 0x1000] {
        payload.extend(word.to_le_bytes());
    }
    payload.push(8);
    payload.extend(pause.to_le_bytes());
    payload.extend(&(tape.len() as u32).to_le_bytes()[..3]);
    payload.extend(tape);
    Block::new(0x11, payload).map_err(|error| format!("[SAVECDT] {error}"))
}

/// The tape `FULL` writes from `pages`, the device's memory whichever pages
/// are mapped in: the loaders, the screen if page 3 has anything in it, a
/// 6128's other pages, then the main memory up to the screen.
pub(crate) fn full(
    pages: &[Vec<u8>],
    start: Option<u16>,
    mode: u8,
    border: u8,
    inks: &[u8; 16],
) -> Result<Vec<Block>, String> {
    let main = pages[..3].concat();
    let Some((base, end)) = used(&main) else {
        return Err("[SAVECDT] Could not determine the start and end of the program".to_owned());
    };
    let screen = used(&pages[3]).is_some();
    let extra = pages.get(4..).unwrap_or_default();
    let mut entries = Vec::new();
    let mut parts = Vec::new();
    for (index, page) in extra.iter().enumerate() {
        if let Some((base, end)) = used(page) {
            // SjASMPlus takes the end for the length here, so a page that
            // starts with zeros brings as many bytes from after its end.
            // The last page has nothing after it, and gets zeros.
            entries.push((4 + index as u8, base as u16, end as u16));
            let after = extra[index..].iter().flatten().copied();
            let part = after.chain(std::iter::repeat(0)).skip(base).take(end);
            parts.push(part.collect());
        }
    }
    let code = cdt_loader::machine_code(&Settings {
        screen,
        start: start.unwrap_or(base as u16),
        base: base as u16,
        length: (end - base) as u16,
        pages: (!extra.is_empty()).then_some(entries.as_slice()),
    });
    let basic = cdt_loader::basic(mode, border, inks);
    let at = cdt_loader::ORG;

    let silence = Block::new(0x20, LEAD_IN.to_le_bytes().to_vec());
    let mut blocks = vec![silence.map_err(|error| format!("[SAVECDT] {error}"))?];
    blocks.extend(named("LOADER", FileType::BASIC, 0x0170, 0, basic)?);
    blocks.extend(named("CODE", FileType::BINARY, at, at, code)?);
    if screen {
        parts.insert(0, pages[3].clone());
    }
    parts.push(main[base..end].to_vec());
    for part in parts {
        blocks.push(headless(part, RecordKind::Data.sync())?);
    }
    Ok(blocks)
}

/// Where the first byte that isn't zero is, and where the last one ends.
fn used(memory: &[u8]) -> Option<(usize, usize)> {
    let first = memory.iter().position(|byte| *byte != 0)?;
    let last = memory.iter().rposition(|byte| *byte != 0)?;
    Some((first, last + 1))
}
