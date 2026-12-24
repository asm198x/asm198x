//! The loaders SjASMPlus's `SAVECDT FULL` puts on a CPC tape.
//!
//! This is an altered version of `io_cpc_ldrs.h`, and of the BASIC program in
//! `io_cpc.cpp`, from SjASMPlus: the same bytes, turned into Rust for Asm198x.
//! It is not the original software. It stays under the notice below, which
//! must not be removed, whatever licence the rest of this crate has. The
//! same notice is in `LICENSE-SJASMPLUS`, which ships with the binaries.

// SjASMPlus Z80 Cross Compiler - modified - SAVECPCSNA extension
//
// Copyright (c) 2006 Sjoerd Mastijn (original SW)
//
// This software is provided 'as-is', without any express or implied warranty.
// In no event will the authors be held liable for any damages arising from the
// use of this software.
//
// Permission is granted to anyone to use this software for any purpose,
// including commercial applications, and to alter it and redistribute it freely,
// subject to the following restrictions:
//
// 1. The origin of this software must not be misrepresented; you must not claim
// that you wrote the original software. If you use this software in a product,
// an acknowledgment in the product documentation would be appreciated but is
// not required.
//
// 2. Altered source versions must be plainly marked as such, and must not be
// misrepresented as being the original software.
//
// 3. This notice may not be removed or altered from any source distribution.

/// Where both machine-code loaders load and start.
pub(crate) const ORG: u16 = 0x8000;

/// The CPC 464's loader, up to its settings.
const CPC464: [u8; 0x26] = [
    0x3E, 0xFF, 0xCD, 0x6B, 0xBC, 0x3A, 0x26, 0x80, 0xB7, 0x28, 0x0B, 0x21, 0x00, 0xC0, 0x11, 0x00,
    0x40, 0x3E, 0x16, 0xCD, 0xA1, 0xBC, 0x2A, 0x27, 0x80, 0xE5, 0x2A, 0x29, 0x80, 0xED, 0x5B, 0x2B,
    0x80, 0x3E, 0x16, 0xC3, 0xA1, 0xBC,
];

/// The CPC 6128's loader, up to its settings.
const CPC6128: [u8; 0x56] = [
    0x3E, 0xFF, 0xCD, 0x6B, 0xBC, 0x3A, 0x56, 0x80, 0xB7, 0x28, 0x0B, 0x21, 0x00, 0xC0, 0x11, 0x00,
    0x40, 0x3E, 0x16, 0xCD, 0xA1, 0xBC, 0x21, 0x5D, 0x80, 0x7E, 0x23, 0xB7, 0x28, 0x28, 0xF5, 0x7E,
    0x23, 0xF6, 0xC0, 0x06, 0x74, 0x4F, 0xF3, 0xED, 0x49, 0x4E, 0x23, 0x46, 0x23, 0x5E, 0x23, 0x56,
    0x23, 0xE5, 0x21, 0x00, 0x40, 0x09, 0x3E, 0x16, 0xCD, 0xA1, 0xBC, 0x01, 0xC0, 0x74, 0xED, 0x49,
    0xE1, 0xFB, 0xF1, 0x3D, 0x20, 0xD8, 0x2A, 0x57, 0x80, 0xE5, 0x2A, 0x59, 0x80, 0xED, 0x5B, 0x5B,
    0x80, 0x3E, 0x16, 0xC3, 0xA1, 0xBC,
];

/// What a loader is told of the program after it on the tape.
pub(crate) struct Settings<'a> {
    /// Whether a screen comes first.
    pub screen: bool,
    /// Where the program starts running.
    pub start: u16,
    /// Where the main memory loads, and how much of it there is.
    pub base: u16,
    pub length: u16,
    /// For the 6128, each page of its second 64K on the tape: its number,
    /// where in it the bytes load, and how many there are.
    pub pages: Option<&'a [(u8, u16, u16)]>,
}

/// The machine-code loader for `settings`.
pub(crate) fn machine_code(settings: &Settings) -> Vec<u8> {
    let mut code = match settings.pages {
        None => CPC464.to_vec(),
        Some(_) => CPC6128.to_vec(),
    };
    code.push(settings.screen.into());
    for word in [settings.start, settings.base, settings.length] {
        code.extend(word.to_le_bytes());
    }
    if let Some(pages) = settings.pages {
        code.push(pages.len() as u8);
        for (page, base, length) in pages {
            code.push(*page);
            code.extend(base.to_le_bytes());
            code.extend(length.to_le_bytes());
        }
    }
    code
}

/// The tokenised BASIC program that sets the screen up and runs the
/// machine-code loader:
///
/// ```text
/// 10 MODE mode:CLS:BORDER border
/// 20 DATA the 16 inks
/// 30 FOR i=0 TO 15
/// 40 READ v:INK i,v,v
/// 50 NEXT i
/// 60 MEMORY &7FFF:LOAD "!code"
/// 70 CALL &8000
/// ```
pub(crate) fn basic(mode: u8, border: u8, inks: &[u8; 16]) -> Vec<u8> {
    let mut data = vec![0x8C, 0x20];
    for (index, ink) in inks.iter().enumerate() {
        if index > 0 {
            data.push(b',');
        }
        // An ink past 99 has no two digits, and comes out as SjASMPlus's does.
        data.extend([b'0' + ink / 10, b'0' + ink % 10]);
    }
    let [low, high] = ORG.to_le_bytes();
    let [top_low, top_high] = (ORG - 1).to_le_bytes();
    let mut load = vec![0xAA, 0x20, 0x1C, top_low, top_high, 0x01, 0xA8, 0x20];
    load.extend(b"\"!code\"");
    let lines: [&[u8]; 7] = [
        &[
            0xAD,
            0x20,
            0x0E + mode,
            0x01,
            0x8A,
            0x01,
            0x82,
            0x20,
            0x19,
            border,
        ],
        &data,
        &[
            0x9E, 0x20, 0x0D, 0x00, 0x00, 0xE9, 0xEF, 0x0E, 0x20, 0xEC, 0x20, 0x19, 0x0F,
        ],
        &[
            0xC3, 0x20, 0x0D, 0x00, 0x00, 0xF6, 0x01, 0xA2, 0x20, 0x0D, 0x00, 0x00, 0xE9, 0x2C,
            0x20, 0x0D, 0x00, 0x00, 0xF6, 0x2C, 0x20, 0x0D, 0x00, 0x00, 0xF6,
        ],
        &[0xB0, 0x20, 0x0D, 0x00, 0x00, 0xE9],
        &load,
        &[0x83, 0x20, 0x1C, low, high],
    ];
    let mut program = Vec::new();
    for (number, line) in (10u16..).step_by(10).zip(lines) {
        // The length counts itself, the line number and the zero at the end.
        program.extend((line.len() as u16 + 5).to_le_bytes());
        program.extend(number.to_le_bytes());
        program.extend(line);
        program.push(0);
    }
    program.extend([0, 0]);
    program
}
