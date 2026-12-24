//! The tape SjASMPlus's `SAVETAP "file"[,start]` writes: the whole of a ZX
//! Spectrum, behind a loader that puts it back and starts it.

use format198x_sinclair_zx_spectrum_tap as tap;

use crate::tape_loaders::{self, Paged, Settings};

/// The first byte of the main memory on the tape, in the page at $4000. What
/// is below it, down to the screen, is left out: the loader runs there.
const MAIN: usize = 0x1E00;

/// The tape for a machine with `pages`, of which `slots` are mapped in, that
/// starts at `start`. `stack` is what a `DEVICE` puts at the top of a 48K
/// Spectrum's memory, which doesn't go on the tape if it is all that's there.
pub(crate) fn tape(
    pages: &[Vec<u8>],
    slots: &[usize],
    stack: &[u8],
    start: u16,
) -> Result<Vec<u8>, tap::EncodeError> {
    let low = &pages[slots[1]];
    let mut main = [&low[MAIN..], &pages[slots[2]]].concat();
    let small = pages.len() == 4;
    if small {
        main.extend(&pages[slots[3]]);
        if main.ends_with(stack) {
            let kept = main.len() - stack.len();
            main[kept..].fill(0);
        }
    }
    let (base, main) = used(&main);
    let screen = &low[..0x1B00];
    let (pixels, colours) = screen.split_at(0x1800);
    let drawn = pixels.iter().any(|byte| *byte != 0) || colours.iter().any(|byte| *byte != 0x38);

    let mut entries = Vec::new();
    let mut parts = Vec::new();
    if drawn {
        parts.push(screen);
    }
    if !small {
        for (index, page) in pages.iter().enumerate() {
            let (base, part) = used(page);
            if !slots[1..3].contains(&index) && !part.is_empty() {
                // SjASMPlus cuts a page number over 255 to a byte.
                entries.push((index as u8, 0xC000 + base as u16, part.len() as u16));
                parts.push(part);
            }
        }
    }
    parts.push(main);

    let origin = tape_loaders::ORG;
    let loader = tape_loaders::machine_code(&Settings {
        screen: drawn,
        start,
        base: origin + base as u16,
        length: main.len() as u16,
        paged: (!small).then_some(Paged {
            count: pages.len(),
            top: slots[3] as u8,
            entries: &entries,
        }),
    });
    let basic = tape_loaders::basic();
    let (basic_size, loader_size) = (basic.len() as u16, loader.len() as u16);
    let program = tap::HeaderKind::Program;
    let mut blocks = vec![
        tap::Header::new(program, "LOADER", basic_size, 10, basic_size).block(),
        tap::TapBlock::data(basic),
        tap::Header::new(tap::HeaderKind::Code, "loader", loader_size, origin, 0).block(),
        tap::TapBlock::data(loader),
    ];
    blocks.extend(parts.into_iter().map(|p| tap::TapBlock::data(p.to_vec())));
    tap::encode(&blocks)
}

/// `memory` without the zeros at each end, and where that starts.
fn used(memory: &[u8]) -> (usize, &[u8]) {
    let end = memory.iter().rposition(|byte| *byte != 0);
    let memory = &memory[..end.map_or(0, |last| last + 1)];
    let start = memory.iter().position(|byte| *byte != 0).unwrap_or(0);
    (start, &memory[start..])
}
