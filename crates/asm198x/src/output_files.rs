//! The files SjASMPlus writes bytes to as it assembles them: `OUTPUT`,
//! `OUTEND`, `SIZE`, `FPOS`, `TAPOUT` and `TAPEND`.
//!
//! Each statement's bytes go to the open file and the open tape block, one
//! after another whatever their addresses. The rules are those of `sjio.cpp`
//! in SjASMPlus 1.24.0, each measured.

use crate::intel_hex::IntelHex;
use format198x_amstrad_cpc_dsk::amsdos::Header;
use format198x_amstrad_cpc_dsk::plus3::BasicHeader;

use crate::cdt::Tape as CpcTape;
use crate::engine::{Artifact, ArtifactFormat};
use crate::tape;

/// What a line does with the files, with its values worked out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FileOp {
    /// Close the open file and open `name`.
    Open { name: String, mode: Mode },
    /// Close the open file.
    Close,
    /// How long the open file, or the next, is to be; -1 for any length.
    Size(i64),
    /// Where in the open file the next byte goes.
    Seek { to: i64, relative: bool },
    /// Start a tape block at the end of `name`.
    OpenTape { name: String, flag: u8 },
    /// End the open tape block.
    CloseTape,
    /// `SAVESNA`: write the device's memory as a snapshot that starts at
    /// `start`. The engine does this, as it has the memory. `quiet` is
    /// whether the line silences the warning that the screen is overwritten.
    Snapshot {
        name: String,
        start: u16,
        quiet: bool,
    },
    /// `SAVECPCSNA`: write the device's memory as a CPC snapshot that starts
    /// at `start`. The engine does this too.
    CpcSnapshot { name: String, start: u16 },
    /// `SAVEDEV`: write `length` bytes of the device's pages, laid end to
    /// end, from `start` on. The engine does this too.
    Pages {
        name: String,
        start: usize,
        length: usize,
    },
    /// `SAVE3DOS`: write `length` bytes of the 64K the CPU sees, from
    /// `start` on, after a +3DOS header. The engine does this too.
    Plus3Dos {
        name: String,
        start: i64,
        length: i64,
        header: BasicHeader,
    },
    /// `SAVEAMSDOS`: write `header.length` bytes, or 64K where that is 0,
    /// from `header.load` on, after an AMSDOS header. The engine does this
    /// too.
    Amsdos { name: String, header: Header },
    /// `SAVECDT`: write a CPC tape file, or add to one. The engine does this
    /// too.
    CpcTape { name: String, tape: CpcTape },
    /// `SAVENEX`: fill in the ZX Spectrum Next program that is open. The
    /// engine does this.
    Nex(crate::nex::Step),
    /// `HEXOUT`: start an Intel HEX file.
    OpenHex { name: String },
    /// `HEXEND`, or the end of the program: end the Intel HEX file. `start`
    /// is where the program starts running.
    CloseHex { start: Option<u16> },
    /// The labels `EXPORT` lines list, whose file is written at the end.
    Exports { name: String, bytes: Vec<u8> },
    /// `EMPTYTAP`: write a ZX Spectrum tape file with nothing on it.
    EmptyTap { name: String },
    /// `SAVETAP`: add a block to a ZX Spectrum tape file, or start one with
    /// it. The engine does this.
    Tap { name: String, block: tape::Saved },
    /// `SAVETAP` with no kind of block: start a ZX Spectrum tape file with the
    /// whole machine on it, to start at `start`. The engine does this.
    TapeMachine { name: String, start: u16 },
    /// `SAVEHOB`: write `length` bytes of the 64K the CPU sees, from `start`
    /// on, after `header`. The engine does this.
    Hobeta {
        name: String,
        header: [u8; 17],
        start: i64,
        length: i64,
    },
    /// `EMPTYTRD`: write a TR-DOS disk with nothing on it but its label.
    EmptyTrDos { name: String, label: [u8; 8] },
    /// `SAVETRD`: put `file` on a TR-DOS disk the program has written. The
    /// engine does this. `quiet` is whether the line silences the warning
    /// that the name is there already.
    TrDos {
        disk: String,
        file: crate::trdos::File,
        quiet: bool,
    },
    /// `BPLIST`: write the breakpoints listed, once the program ends.
    Breakpoints { name: String, bytes: Vec<u8> },
    /// A `SAVEDEV` of no bytes, which writes nothing, and `BPLIST` and
    /// `SETBREAKPOINT` lines, whose file is written at the end.
    Nothing,
}

/// What opening a file does with what is in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Truncate,
    Rewind,
    Append,
}

/// Why a file could not be written as asked.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum FileError {
    /// SjASMPlus refuses it too, in these words.
    Refused(String),
    /// SjASMPlus goes on with a file from outside the program, which is not
    /// read here.
    Outside(&'static str),
}

struct Open {
    name: String,
    bytes: Vec<u8>,
    /// Where the next byte goes.
    at: usize,
}

struct Tape {
    name: String,
    /// The block's bytes, its flag byte first.
    block: Vec<u8>,
}

/// The files open at a point in the program.
#[derive(Default)]
pub(crate) struct OutputFiles {
    file: Option<Open>,
    tape: Option<Tape>,
    hex: Option<(String, IntelHex)>,
    size: Option<i64>,
    /// How many bytes have been written since a file or tape block last
    /// opened or closed, which is what `SIZE` counts.
    written: i64,
}

impl OutputFiles {
    /// Does `op`. A file is added to `artifacts` as it closes.
    pub(crate) fn apply(
        &mut self,
        op: &FileOp,
        artifacts: &mut Vec<Artifact>,
    ) -> Result<(), FileError> {
        match op {
            FileOp::Open { name, mode } => {
                self.close(artifacts)?;
                let bytes = match mode {
                    Mode::Truncate => Vec::new(),
                    _ => written_before(name, artifacts)
                        .ok_or(FileError::Outside("OUTPUT"))?
                        .bytes
                        .clone(),
                };
                let at = if *mode == Mode::Append {
                    bytes.len()
                } else {
                    0
                };
                self.file = Some(Open {
                    name: name.clone(),
                    bytes,
                    at,
                });
                self.written = 0;
            }
            FileOp::Close => self.close(artifacts)?,
            FileOp::Size(size) => match self.size {
                Some(previous) if previous != *size => {
                    return Err(FileError::Refused(format!(
                        "[SIZE] Different size than previous: {previous}"
                    )));
                }
                _ => self.size = (*size != -1).then_some(*size),
            },
            FileOp::Seek { to, relative } => {
                if let Some(file) = &mut self.file {
                    let from = if *relative { file.at as i64 } else { 0 };
                    file.at = from
                        .checked_add(*to)
                        .and_then(|at| usize::try_from(at).ok())
                        .ok_or_else(|| FileError::Refused("File seek error (FPOS)".to_owned()))?;
                }
            }
            FileOp::OpenTape { name, flag } => {
                self.close_tape(artifacts);
                if written_before(name, artifacts).is_none() {
                    return Err(FileError::Outside("TAPOUT"));
                }
                self.tape = Some(Tape {
                    name: name.clone(),
                    block: vec![*flag],
                });
                self.written = 0;
            }
            FileOp::CloseTape => self.close_tape(artifacts),
            FileOp::EmptyTap { name } => replace_tap(name.clone(), Vec::new(), artifacts),
            FileOp::OpenHex { name } => {
                self.hex = Some((name.clone(), IntelHex::default()));
            }
            FileOp::CloseHex { start } => {
                if let Some((name, hex)) = self.hex.take() {
                    replace(name, hex.finish(*start), artifacts);
                }
            }
            FileOp::Breakpoints { name, bytes } | FileOp::Exports { name, bytes } => {
                replace(name.clone(), bytes.clone(), artifacts);
            }
            FileOp::EmptyTrDos { name, label } => {
                replace(name.clone(), crate::trdos::empty(*label), artifacts);
            }
            FileOp::Snapshot { .. }
            | FileOp::CpcSnapshot { .. }
            | FileOp::Pages { .. }
            | FileOp::Plus3Dos { .. }
            | FileOp::Amsdos { .. }
            | FileOp::Hobeta { .. }
            | FileOp::CpcTape { .. }
            | FileOp::Tap { .. }
            | FileOp::TapeMachine { .. }
            | FileOp::Nex(_)
            | FileOp::TrDos { .. }
            | FileOp::Nothing => {}
        }
        Ok(())
    }

    /// Writes a statement's `bytes`, which are for `address`, to whatever is
    /// open. With `wrap`, a slot's size, the address after a slot's last is
    /// its first.
    pub(crate) fn write_at(
        &mut self,
        address: i64,
        bytes: &[u8],
        wrap: Option<usize>,
    ) -> Result<(), FileError> {
        if let Some((_, hex)) = &mut self.hex {
            match wrap {
                Some(size) => hex.write_wrapped(address, bytes, size as i64),
                None => hex.write(address, bytes),
            }
        }
        self.write(bytes)
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), FileError> {
        self.written += bytes.len() as i64;
        if let Some(file) = &mut self.file {
            let end = file
                .at
                .checked_add(bytes.len())
                .filter(|end| *end <= MOST)
                .ok_or_else(|| FileError::Refused("the output file is too long".to_owned()))?;
            // `FPOS` past the end leaves zeros between.
            if file.bytes.len() < end {
                file.bytes.resize(end, 0);
            }
            file.bytes[file.at..end].copy_from_slice(bytes);
            file.at = end;
        }
        if let Some(tape) = &mut self.tape {
            tape.block.extend_from_slice(bytes);
            // The length, in 16 bits, counts the flag and the checksum.
            if tape.block.len() + 1 > 0xFFFF {
                return Err(FileError::Refused(
                    "Tape block exceeds maximal size".to_owned(),
                ));
            }
        }
        Ok(())
    }

    /// Closes everything, as the end of the program does.
    pub(crate) fn finish(&mut self, artifacts: &mut Vec<Artifact>) -> Result<(), FileError> {
        self.close(artifacts)?;
        self.close_tape(artifacts);
        Ok(())
    }

    fn close(&mut self, artifacts: &mut Vec<Artifact>) -> Result<(), FileError> {
        let Some(mut file) = self.file.take() else {
            return Ok(());
        };
        if let Some(size) = self.size.take() {
            if self.written > size {
                return Err(FileError::Refused(format!(
                    "File exceeds 'size' by: {}",
                    self.written - size
                )));
            }
            let padding = usize::try_from(size - self.written)
                .ok()
                .filter(|padding| *padding <= MOST)
                .ok_or_else(|| FileError::Refused("the output file is too long".to_owned()))?;
            self.file = Some(file);
            self.write(&vec![0; padding])?;
            let Some(padded) = self.file.take() else {
                return Ok(());
            };
            file = padded;
        }
        self.written = 0;
        replace(file.name, file.bytes, artifacts);
        Ok(())
    }

    fn close_tape(&mut self, artifacts: &mut [Artifact]) {
        let Some(tape) = self.tape.take() else {
            return;
        };
        self.written = 0;
        let parity = tape.block.iter().fold(0, |parity, byte| parity ^ byte);
        // `write` keeps the length in 16 bits.
        let length = (tape.block.len() + 1) as u16;
        if let Some(file) = artifacts
            .iter_mut()
            .rev()
            .find(|artifact| artifact.name == tape.name)
        {
            file.bytes.extend_from_slice(&length.to_le_bytes());
            file.bytes.extend_from_slice(&tape.block);
            file.bytes.push(parity);
        }
    }
}

/// The longest file written, which stops a stray `SIZE` or `FPOS` from
/// asking for all of memory. The largest device is 8 MiB.
const MOST: usize = 64 * 1024 * 1024;

/// Writes the file `name` afresh.
pub(crate) fn replace(name: String, bytes: Vec<u8>, artifacts: &mut Vec<Artifact>) {
    artifacts.retain(|artifact| artifact.name != name);
    artifacts.push(Artifact {
        name,
        format: ArtifactFormat::Raw,
        bytes,
    });
}

/// Writes the ZX Spectrum tape `name` afresh.
pub(crate) fn replace_tap(name: String, bytes: Vec<u8>, artifacts: &mut Vec<Artifact>) {
    artifacts.retain(|artifact| artifact.name != name);
    artifacts.push(Artifact {
        name,
        format: ArtifactFormat::Tap,
        bytes,
    });
}

/// The file `name` as the program last left it.
pub(crate) fn written_before<'a>(name: &str, artifacts: &'a [Artifact]) -> Option<&'a Artifact> {
    artifacts
        .iter()
        .rev()
        .find(|artifact| artifact.name == name)
}
