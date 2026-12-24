//! The TR-DOS disks SjASMPlus's `EMPTYTRD` and `SAVETRD` write and `INCTRD`
//! reads, and the Hobeta files `SAVEHOB` writes.
//!
//! `format198x-sinclair-zx-spectrum-trd` has the disk and its directory, with
//! their sources. What is here is what SjASMPlus 1.24.0 does with a file of a
//! name the disk already has, and its messages.

use format198x_sinclair_zx_spectrum_trd::{
    Disk, EditError, Geometry, SECTOR_SIZE, decode, directory, hobeta_header,
};
use lang198x_z80_asm::lower::{TrDosLookup, TrDosMode, TrDosName};

/// A file for a disk, with its values worked out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct File {
    /// The directory entry, up to where the file is.
    pub header: [u8; 14],
    /// How much of the entry is the file's name: 9 bytes, or 11 with a
    /// three-letter extension.
    pub name_length: usize,
    pub mode: TrDosMode,
    /// The memory it holds.
    pub start: u16,
    pub length: u16,
    /// The line a BASIC program starts itself at.
    pub autostart: Option<u16>,
}

/// An empty disk of 80 tracks and two sides.
pub(crate) fn empty(label: [u8; 8]) -> Vec<u8> {
    Disk::new(Geometry::Tracks80DoubleSided, label)
        .image()
        .as_bytes()
        .to_vec()
}

/// `disk` with `file`, which holds `data`, on it, and whether a file of the
/// same name was there and still is.
pub(crate) fn saved(
    disk: &[u8],
    file: &File,
    mut data: Vec<u8>,
) -> Result<(Vec<u8>, bool), String> {
    let mut disk = Disk::from(decode(disk).map_err(|_| "TRD image read error".to_owned())?);
    let name = &file.header[..file.name_length];
    let mut same: Vec<usize> = disk
        .entries()
        .enumerate()
        .filter(|(_, entry)| &entry.bytes[..file.name_length] == name)
        .map(|(index, _)| index)
        .collect();
    let last = same.pop();
    if file.mode != TrDosMode::Add {
        // Of several files with the name, only the last counts.
        for index in &same {
            disk.delete(*index).map_err(message)?;
        }
    }
    match (file.mode, last) {
        (TrDosMode::Append, Some(last)) => disk.append(last, &data).map_err(message)?,
        (TrDosMode::Append, None) => {
            return Err("TRD image does not have a specified file to add data".to_owned());
        }
        (mode, last) => {
            if let (TrDosMode::Replace, Some(last)) = (mode, last) {
                disk.delete(last).map_err(message)?;
            }
            if let Some(line) = file.autostart {
                data.extend([0x80, 0xAA]);
                data.extend(line.to_le_bytes());
            }
            disk.add(&file.header, &data).map_err(message)?;
        }
    }
    let duplicate = file.mode == TrDosMode::Add && last.is_some();
    Ok((disk.image().as_bytes().to_vec(), duplicate))
}

/// Where the file `name` is on `disk`, whose unused end may be left out.
pub(crate) fn found(disk: &[u8], name: &TrDosName) -> TrDosLookup {
    let Ok(mut entries) = directory(disk) else {
        return TrDosLookup::NotADisk;
    };
    let name = &name.bytes[..if name.long { 11 } else { 9 }];
    match entries.find(|entry| entry.bytes.starts_with(name)) {
        Some(entry) => TrDosLookup::Found {
            offset: entry.offset(),
            length: usize::from(entry.length()),
        },
        None => TrDosLookup::NotFound,
    }
}

/// The header of a Hobeta file of `length` bytes from `start`, or up to $FFFF
/// if there are not that many, and how many bytes follow it: whole sectors,
/// as far as memory goes.
pub(crate) fn hobeta(name: &[u8; 9], start: i64, length: i64) -> Result<([u8; 17], i64), String> {
    if start < 0x4000 {
        return Err("[SAVEHOB] Values less than 4000h are not allowed".to_owned());
    }
    if start > 0xFFFF {
        return Err("[SAVEHOB] Values more than FFFFh are not allowed".to_owned());
    }
    if length < 0 {
        return Err("[SAVEHOB] Negative values are not allowed".to_owned());
    }
    let most = 0x1_0000 - start;
    let length = if length == 0 || length > most {
        most
    } else {
        length
    };
    let sectors = (length + SECTOR_SIZE as i64 - 1) / SECTOR_SIZE as i64;
    let mut entry = [0; 14];
    entry[..9].copy_from_slice(name);
    // A BASIC program has its length here.
    let first = if name[8] == b'B' { length } else { start };
    entry[9..11].copy_from_slice(&(first as u16).to_le_bytes());
    entry[11..13].copy_from_slice(&(length as u16).to_le_bytes());
    entry[13] = sectors as u8;
    Ok((
        hobeta_header(&entry),
        most.min(sectors * SECTOR_SIZE as i64),
    ))
}

/// What SjASMPlus says of an error.
fn message(error: EditError) -> String {
    match error {
        EditError::DirectoryFull => "TRD image is full of files".to_owned(),
        EditError::DiskFull => "TRD image has not enough free space".to_owned(),
        EditError::FileTooLong => {
            "zx.trdimage_add_file: new sector length over 0xFF max".to_owned()
        }
        EditError::Inconsistent => "TRD inconsistent catalog data".to_owned(),
        other => format!("[SAVETRD] {other}"),
    }
}
