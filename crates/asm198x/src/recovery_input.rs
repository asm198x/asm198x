//! The files recovery reads: raw bytes, or a program in a C64 or Spectrum
//! container that says where its bytes load.

use format198x_commodore_c64_prg::PrgFile;
use format198x_sinclair_zx_spectrum_sna::Sna;
use format198x_sinclair_zx_spectrum_tap::{DecodeError, Header, HeaderKind, TapBlock, decode};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Container {
    Prg,
    Sna,
    Tap,
}

/// The program in a container.
pub(super) struct Program {
    pub(super) bytes: Vec<u8>,
    pub(super) origin: u16,
    pub(super) cpu: &'static str,
    /// What the file says about the program that the source can't hold.
    pub(super) note: Option<String>,
}

impl Container {
    pub(super) fn from_flag(flag: &str) -> Option<Self> {
        match flag {
            "--prg" => Some(Self::Prg),
            "--sna" => Some(Self::Sna),
            "--tap" => Some(Self::Tap),
            _ => None,
        }
    }

    /// Take the program out of `file`. `choice` picks one of a tape's machine
    /// code files, counting from 1.
    pub(super) fn read(self, file: &[u8], choice: Option<usize>) -> Result<Program, String> {
        if choice.is_some() && self != Self::Tap {
            return Err("`--file` chooses a program from a tape, so it needs `--tap`".into());
        }
        match self {
            Self::Prg => {
                let prg = PrgFile::parse(file).map_err(|e| e.to_string())?;
                Ok(Program {
                    bytes: prg.data,
                    origin: prg.load_address,
                    cpu: "6502",
                    note: None,
                })
            }
            Self::Sna => {
                let sna = Sna::parse(file).map_err(|e| e.to_string())?;
                if sna.extension.is_some() {
                    return Err("this is a 128K snapshot, and recovery can't describe paged memory; only 48K snapshots work".into());
                }
                let note = sna
                    .pc()
                    .map(|pc| format!("the snapshot resumes at ${pc:04X}"));
                Ok(Program {
                    bytes: sna.ram,
                    origin: 0x4000,
                    cpu: "z80",
                    note,
                })
            }
            Self::Tap => tape(file, choice),
        }
    }
}

fn tape(file: &[u8], choice: Option<usize>) -> Result<Program, String> {
    let blocks = decode(file).map_err(|e| e.to_string())?;
    let files: Vec<_> = blocks
        .iter()
        .enumerate()
        .filter(|(_, block)| block.is_header())
        .filter_map(|(at, block)| Some((code_header(block)?, blocks.get(at + 1))))
        .collect();
    let list = || {
        files
            .iter()
            .enumerate()
            .map(|(i, (header, _))| {
                format!(
                    "\n  {}: \"{}\", {} byte(s) at ${:04X}",
                    i + 1,
                    header.name.escape_debug(),
                    header.length,
                    header.param1
                )
            })
            .collect::<String>()
    };
    let index = match choice {
        Some(choice) => choice,
        None if files.len() > 1 => {
            return Err(format!(
                "the tape has {} machine code files; choose one with `--file N`:{}",
                files.len(),
                list()
            ));
        }
        None => 1,
    };
    let Some((header, data)) = index.checked_sub(1).and_then(|i| files.get(i)) else {
        return Err(if files.is_empty() {
            "the tape has no machine code file with a standard header, so nothing says where its bytes load".into()
        } else {
            format!("the tape has no machine code file {index}:{}", list())
        });
    };
    // The ROM loads this much after a header, and refuses anything else.
    let data = data
        .filter(|block| {
            block.flag == 0xff
                && block.data.len() == usize::from(header.length)
                && block.parity_ok()
        })
        .ok_or_else(|| {
            format!(
                "the data for \"{}\" is missing, damaged or not the length its header gives",
                header.name.escape_debug()
            )
        })?;
    Ok(Program {
        bytes: data.data.clone(),
        origin: header.param1,
        cpu: "z80",
        note: None,
    })
}

fn code_header(block: &TapBlock) -> Option<Header> {
    let header: Result<Header, DecodeError> = Header::from_payload(&block.data);
    header.ok().filter(|header| header.kind == HeaderKind::Code)
}
