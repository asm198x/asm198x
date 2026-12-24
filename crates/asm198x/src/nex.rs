//! The ZX Spectrum Next programs SjASMPlus's `SAVENEX` writes.
//!
//! `format198x-specnext-zx-spectrum-next-nex` has the file's layout, with its
//! sources. What is here is SjASMPlus 1.24.0's own: what each command accepts
//! and warns of, the order they must come in, and where in memory the data is.

use format198x_specnext_zx_spectrum_next_nex::{
    BANK_LEN, BANKS, COPPER_LEN, Checksum, DOUBLE_LEN, HEADER_LEN, LARGE_LEN, LAYER2_LEN,
    LargeScreen, Nex, PALETTE_LEN, ULA_LEN, Version, bank_order, checksum,
};

/// How many bytes a page holds.
const PAGE: usize = 0x2000;
/// How many pages the Next has.
const PAGES: i64 = 224;

/// A page and an offset from its start.
pub(crate) type Place = [i64; 2];

/// One `SAVENEX` command, with its values worked out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Step {
    /// `OPEN`: the file's name, then where the program starts, the stack
    /// pointer, the entry bank and the file version, as many as are given.
    Open {
        name: String,
        values: Vec<i64>,
    },
    Core([i64; 3]),
    /// `CFG`, with 1 to 4 values.
    Config(Vec<i64>),
    /// `CFG3`, with 1, 2 or 4 values.
    Config3(Vec<i64>),
    /// `BAR`, with 2 to 5 values.
    Bar(Vec<i64>),
    Palette(Palette),
    Screen(Screen),
    Copper(Place),
    Banks(Vec<i64>),
    /// `AUTO`: the first and last banks, if given.
    Auto(Vec<i64>),
    /// `CLOSE`, and what the files it adds hold.
    Close(Vec<Vec<u8>>),
}

/// What `PALETTE` gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Palette {
    None,
    Default,
    Memory(Place),
    /// A picture's, by the picture's name and contents.
    Bmp(String, Vec<u8>),
}

/// What `SCREEN` gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Screen {
    /// Pixels in memory. A page of -1 is where the screen is shown from, or
    /// no palette.
    Memory {
        pixels: Pixels,
        data: Place,
        palette: Place,
    },
    Ula,
    HiColour,
    HiRes(i64),
    Tilemap {
        registers: [i64; 4],
        store: i64,
    },
    Bmp {
        name: String,
        data: Vec<u8>,
        save_palette: i64,
        palette_offset: i64,
    },
}

/// The kinds of pixels a screen in memory or a picture can have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pixels {
    Layer2,
    LoRes,
    Layer2x320,
    Layer2x640,
}

impl Pixels {
    fn len(self) -> usize {
        match self {
            Self::Layer2 => LAYER2_LEN,
            Self::LoRes => DOUBLE_LEN,
            Self::Layer2x320 | Self::Layer2x640 => LARGE_LEN,
        }
    }

    fn is_large(self) -> bool {
        matches!(self, Self::Layer2x320 | Self::Layer2x640)
    }
}

/// `len` bytes from `at` on, or `None` if they are not all in memory.
/// SjASMPlus reads whatever is just before its own copy of the memory for an
/// offset a little below the first page.
fn bytes_at(pages: &[Vec<u8>], [page, offset]: Place, len: usize) -> Option<Vec<u8>> {
    let start = page.checked_mul(PAGE as i64)?.checked_add(offset)?;
    let start = usize::try_from(start).ok()?;
    let end = start.checked_add(len)?;
    if end > pages.iter().map(Vec::len).sum() {
        return None;
    }
    let bytes = pages.iter().skip(start / PAGE).flatten();
    Some(bytes.skip(start % PAGE).take(len).copied().collect())
}

/// Where `bank` comes in the order banks are stored in.
fn index(bank: i64) -> Option<usize> {
    bank_order().position(|known| i64::from(known) == bank)
}

/// An 8-bit picture with 256 colours.
struct Bmp<'a> {
    data: &'a [u8],
    width: i32,
    height: i32,
}

impl<'a> Bmp<'a> {
    /// The file header, then the 40-byte `BITMAPINFOHEADER`.
    const HEADERS: usize = 54;
    const COLOURS: usize = 256;

    fn new(name: &str, data: &'a [u8]) -> Result<Self, String> {
        let word = |at| u16::from_le_bytes([data[at], data[at + 1]]);
        let long = |at| u32::from(word(at)) | u32::from(word(at + 2)) << 16;
        if data.len() < Self::HEADERS + 4 * Self::COLOURS
            || !data.starts_with(b"BM")
            || (long(14), word(26), word(28), long(30)) != (40, 1, 8, 0)
        {
            return Err(format!(
                "[SAVENEX] BMP file is not in expected format \
                 (uncompressed, 8bpp, 40B BITMAPINFOHEADER header): {name}"
            ));
        }
        Ok(Self {
            data,
            width: long(18) as i32,
            height: long(22) as i32,
        })
    }

    fn kind(&self) -> Option<Pixels> {
        match (self.width, self.height.unsigned_abs()) {
            (256, 192) => Some(Pixels::Layer2),
            (128, 96) => Some(Pixels::LoRes),
            (320, 256) => Some(Pixels::Layer2x320),
            (640, 256) => Some(Pixels::Layer2x640),
            _ => None,
        }
    }

    /// The colours, each cut to 3 bits of red, green and blue.
    fn palette(&self) -> Vec<u8> {
        let (colours, _) = self.data[Self::HEADERS..].as_chunks::<4>();
        let colours = colours.iter().take(Self::COLOURS).flat_map(|colour| {
            let [blue, green, red, _] = colour.map(|part| part >> 5);
            [red << 5 | green << 2 | blue >> 1, blue & 1]
        });
        colours.collect()
    }

    /// The pixels in the order the screen holds them, or `None` if the file
    /// ends too soon. `kind` is the picture's own.
    fn pixels(&self, kind: Pixels) -> Option<Vec<u8>> {
        let start = u32::from_le_bytes(self.data[10..14].try_into().ok()?);
        let start = usize::try_from(start).ok()?;
        let width = usize::try_from(self.width).ok()?;
        let height = self.height.unsigned_abs() as usize;
        let end = start.checked_add(width * height)?;
        // Each width is a multiple of 4, so no row has bytes after it.
        let mut rows: Vec<&[u8]> = self.data.get(start..end)?.chunks_exact(width).collect();
        // A picture is stored from the bottom up unless its height is negative.
        if self.height > 0 {
            rows.reverse();
        }
        Some(match kind {
            Pixels::Layer2 | Pixels::LoRes => rows.concat(),
            // The large screens are stored in columns.
            Pixels::Layer2x320 => (0..width)
                .flat_map(|x| rows.iter().map(move |row| row[x]))
                .collect(),
            Pixels::Layer2x640 => (0..width)
                .step_by(2)
                .flat_map(|x| rows.iter().map(move |row| row[x] << 4 | row[x + 1] & 15))
                .collect(),
        })
    }
}

/// A program between its `OPEN` and its `CLOSE`.
pub(crate) struct Session {
    pub(crate) name: String,
    nex: Nex,
    /// The header `OPEN` writes, before anything is filled in.
    opening: Vec<u8>,
    /// The file version `OPEN` asks for, or 0.
    requested: i64,
    /// The palette, once one is defined, which may be to have none.
    palette: Option<Option<Vec<u8>>>,
    has_screen: bool,
    /// Where the last bank stored or skipped comes in the order.
    last: Option<usize>,
    /// Whether what goes before the banks is settled.
    settled: bool,
}

type Warnings<'a> = &'a mut Vec<String>;

impl Session {
    /// `OPEN`. `start` is the address `END` gives.
    pub(crate) fn open(
        name: &str,
        values: &[i64],
        start: Option<u16>,
        pages: &[Vec<u8>],
        warnings: Warnings<'_>,
    ) -> Result<Self, String> {
        let given = |at: usize, other| values.get(at).copied().unwrap_or(other);
        let pc = given(0, start.map_or(0, i64::from));
        let (stack, entry, requested) = (given(1, 0xFFFE), given(2, 0), given(3, 0));
        if start.is_some_and(|start| i64::from(start) != pc) {
            warnings.push(
                "[SAVENEX] Start address was also defined by END, OPEN argument used instead"
                    .to_owned(),
            );
        }
        for value in [pc, stack] {
            if !(-0x8000..=0xFFFF).contains(&value) {
                let cut = value as u16;
                warnings.push(format!(
                    "value {value} is truncated to 16bit value: 0x{cut:04X}"
                ));
            }
        }
        let entry_bank = u8::try_from(entry).ok().filter(|bank| *bank < BANKS);
        let entry_bank = entry_bank
            .ok_or_else(|| format!("[SAVENEX] entry bank can be 0..111 value only: {entry}"))?;
        if !matches!(requested, 0 | 2 | 3) {
            return Err(format!(
                "[SAVENEX] only file version 2 (V1.2) or 3 (V1.3) can be enforced: {requested}"
            ));
        }
        let sp = stack as u16;
        warnings.extend(stack_warning(sp, entry_bank, pages).map(str::to_owned));
        let mut nex = Nex {
            version: Version::V1_2,
            sp,
            pc: pc as u16,
            core: [2, 0, 28],
            entry_bank,
            ..Nex::default()
        };
        let opening = encoded(&nex)?;
        if requested == 3 {
            nex.version = Version::V1_3;
        }
        Ok(Self {
            name: name.to_owned(),
            nex,
            opening,
            requested,
            palette: None,
            has_screen: false,
            last: None,
            settled: false,
        })
    }

    /// Any command but `OPEN` and `CLOSE`.
    pub(crate) fn apply(
        &mut self,
        step: &Step,
        pages: &[Vec<u8>],
        warnings: Warnings<'_>,
    ) -> Result<(), String> {
        match step {
            Step::Open { .. } => Err("[SAVENEX] NEX file is already open".to_owned()),
            Step::Core(values) => {
                let most = [15, 15, 255];
                if (values.iter().zip(most)).any(|(value, most)| !(0..=most).contains(value)) {
                    warnings.push(
                        "[SAVENEX] values are not within 0..15,0..15,0..255 ranges".to_owned(),
                    );
                }
                self.nex.core = values.map(|value| value as u8);
                Ok(())
            }
            Step::Config(values) => {
                self.config(values, warnings);
                Ok(())
            }
            Step::Config3(values) => self.config3(values, warnings),
            Step::Bar(values) => {
                self.bar(values, warnings);
                Ok(())
            }
            Step::Palette(palette) => self.palette(palette, pages),
            Step::Screen(screen) => self.screen(screen, pages, warnings),
            Step::Copper(place) => self.copper(*place, pages),
            Step::Banks(banks) => banks.iter().try_for_each(|&bank| {
                let index = index(bank).ok_or("[SAVENEX] expected bank number 0..111")?;
                self.bank(index, pages, false, warnings)
            }),
            Step::Auto(values) => self.auto(values, pages, warnings),
            Step::Close(files) => {
                self.settle(warnings);
                self.nex.trailing = files.concat();
                Ok(())
            }
        }
    }

    fn config(&mut self, values: &[i64], warnings: Warnings<'_>) {
        let given = |at: usize| values.get(at).copied().unwrap_or(0);
        let [border, handle, preserve, ram] = [given(0), given(1), given(2), given(3)];
        if !(0..=7).contains(&border)
            || !(0..=0xFFFE).contains(&handle)
            || !(0..=1).contains(&preserve)
            || !(0..=1).contains(&ram)
        {
            warnings
                .push("[SAVENEX] values are not within 0..7,0..65534,0/1,0/1 ranges".to_owned());
        }
        self.nex.border = (border & 7) as u8;
        self.nex.file_handle = handle as u16;
        self.nex.preserve_next_registers = preserve as u8;
        self.nex.ram_required = ram as u8;
    }

    fn config3(&mut self, values: &[i64], warnings: Warnings<'_>) -> Result<(), String> {
        self.needs_v1_3("CFG3")?;
        let given = |at: usize| values.get(at).copied().unwrap_or(0);
        let [check, preserve, buffer, len] = [given(0), given(1), given(2), given(3)];
        let fits = buffer >= 0x4000 && buffer + len <= 0x1_0000 && (1..=0x800).contains(&len);
        if !(0..=1).contains(&check)
            || !(0..=1).contains(&preserve)
            || ((buffer, len) != (0, 0) && !fits)
        {
            warnings.push(
                "[SAVENEX] crc/preserve values are not 0/1 or CLI buffer doesn't fit into \
                 $4000..$FFFF range (size can be 2048 max)"
                    .to_owned(),
            );
        }
        // `finish` works the checksum itself out.
        self.nex.extended.checksum = match check {
            0 => Checksum::None,
            _ => Checksum::Correct,
        };
        self.nex.preserve_expansion_bus = u8::from(preserve != 0);
        self.nex.extended.command_line = buffer as u16;
        self.nex.extended.command_line_len = len as u16;
        Ok(())
    }

    fn bar(&mut self, values: &[i64], warnings: Warnings<'_>) {
        let given = |at: usize, other| values.get(at).copied().unwrap_or(other);
        let others = [given(1, 0), given(2, 0), given(3, 0), given(4, 254)];
        if !(0..=1).contains(&given(0, 0)) || others.iter().any(|v| !(0..=255).contains(v)) {
            warnings.push("[SAVENEX] values are not within 0/1 or 0..255 ranges".to_owned());
        }
        let [colour, start_delay, bank_delay, y] = others.map(|value| value as u8);
        self.nex.loading_bar = given(0, 0) as u8;
        self.nex.loading_bar_colour = colour;
        self.nex.start_delay = start_delay;
        self.nex.bank_delay = bank_delay;
        self.nex.extended.loading_bar_y = y;
    }

    /// Makes the file V1.3 for `what`, unless `OPEN` asked for V1.2.
    fn needs_v1_3(&mut self, what: &str) -> Result<(), String> {
        if self.requested == 2 {
            return Err(format!(
                "[SAVENEX] V1.2 was requested with OPEN, but {what} is V1.3 feature."
            ));
        }
        self.nex.version = Version::V1_3;
        Ok(())
    }

    fn palette(&mut self, palette: &Palette, pages: &[Vec<u8>]) -> Result<(), String> {
        if self.palette.is_some() || self.has_screen {
            return Err("[SAVENEX] some palette/screen was already defined \
                        (define palette once and ahead)"
                .to_owned());
        }
        if self.last.is_some() {
            return Err("[SAVENEX] some bank was already stored (define palette ahead)".to_owned());
        }
        self.palette = Some(match palette {
            Palette::None => None,
            // Each colour's number is its value. The ninth bit, blue's
            // lowest, is set if either of blue's others is.
            Palette::Default => Some(
                (0..=255)
                    .flat_map(|i: u8| [i, u8::from(i & 3 != 0)])
                    .collect(),
            ),
            Palette::Memory([page, offset]) => {
                if !(0..PAGES).contains(page) || *offset < 0 {
                    return Err("[SAVENEX] expected syntax is \
                                MEM <palPage8kNum 0..223>,<palOffset 0+>"
                        .to_owned());
                }
                Some(palette_at(pages, [*page, *offset])?)
            }
            Palette::Bmp(name, data) => Some(Bmp::new(name, data)?.palette()),
        });
        Ok(())
    }

    fn screen(
        &mut self,
        screen: &Screen,
        pages: &[Vec<u8>],
        warnings: Warnings<'_>,
    ) -> Result<(), String> {
        if self.has_screen {
            return Err("[SAVENEX] screen for this NEX file was already stored".to_owned());
        }
        if self.last.is_some() {
            return Err("[SAVENEX] some bank was already stored (store screen ahead)".to_owned());
        }
        // Bank 5's own display memory, whose second half is a page up.
        let shown = |len| bytes_at(pages, [10, 0], len).ok_or(OUTSIDE);
        let halves = || Ok::<_, String>([shown(DOUBLE_LEN / 2)?, second_half(pages)?].concat());
        match screen {
            Screen::Memory {
                pixels,
                data,
                palette,
            } => {
                if pixels.is_large() {
                    self.needs_v1_3("320x256 or 640x256 screen")?;
                    self.nex.hires_colour = 0;
                }
                if ![data[0], palette[0]]
                    .iter()
                    .all(|page| (-1..PAGES).contains(page))
                {
                    return Err(
                        "[SAVENEX] expected syntax is ... [<Page8kNum 0..223>,<offset>\
                                [,<palPage8kNum 0..223>,<palOffset>]]"
                            .to_owned(),
                    );
                }
                let bytes = match (data, pixels) {
                    ([-1, _], Pixels::LoRes) => halves()?,
                    ([-1, _], _) => bytes_at(pages, [18, 0], pixels.len()).ok_or(OUTSIDE)?,
                    (place, _) => bytes_at(pages, *place, pixels.len()).ok_or(OUTSIDE)?,
                };
                if self.palette.is_none() {
                    self.palette = Some(match palette {
                        [-1, _] => None,
                        place => Some(palette_at(pages, *place)?),
                    });
                }
                self.show(*pixels, bytes);
            }
            Screen::Bmp {
                name,
                data,
                save_palette,
                palette_offset,
            } => {
                let bmp = Bmp::new(name, data)?;
                self.picture(name, &bmp, *save_palette, *palette_offset, warnings)?;
            }
            Screen::Ula => self.nex.screens.ula = Some(shown(ULA_LEN)?),
            Screen::HiColour => self.nex.screens.hicolour = Some(halves()?),
            Screen::HiRes(colour) => {
                if !(0..=7).contains(colour) {
                    warnings.push("[SAVENEX] value is not in 0..7 range".to_owned());
                }
                self.nex.hires_colour = ((colour & 7) << 3) as u8;
                self.nex.screens.hires = Some(halves()?);
            }
            Screen::Tilemap { registers, store } => {
                if !(0..=1).contains(store) || registers.iter().any(|r| !(0..=255).contains(r)) {
                    return Err(
                        "[SAVENEX] expected syntax is TILE <NextReg $6B>,<NextReg $6C>,\
                                <NextReg $6E>,<NextReg $6F>[,<AlsoStoreBank5 0/1 = 1>]"
                            .to_owned(),
                    );
                }
                self.needs_v1_3("tilemap screen")?;
                self.take_palette();
                self.nex.extended.screen = Some(LargeScreen::Tilemap);
                self.nex.extended.tilemap = registers.map(|register| register as u8);
            }
        }
        self.has_screen = true;
        if matches!(screen, Screen::Tilemap { store: 1, .. }) {
            // Bank 5 comes first.
            self.bank(0, pages, false, warnings)?;
        }
        Ok(())
    }

    fn picture(
        &mut self,
        name: &str,
        bmp: &Bmp<'_>,
        save_palette: i64,
        palette_offset: i64,
        warnings: Warnings<'_>,
    ) -> Result<(), String> {
        if !(0..=1).contains(&save_palette) {
            warnings.push("[SAVENEX] savePalette should be 0 or 1 (defaulting to 1)".to_owned());
        }
        if !(-1..=15).contains(&palette_offset) {
            warnings.push("[SAVENEX] paletteOffset should be in 0..15 range".to_owned());
        }
        let kind = bmp.kind().ok_or_else(|| {
            format!("[SAVENEX] BMP file is not 256x192, 128x96, 320x256 or 640x256: {name}")
        })?;
        if kind.is_large() {
            self.needs_v1_3("320x256 or 640x256 BMP")?;
            // SjASMPlus keeps the low byte of one out of range.
            self.nex.hires_colour = match palette_offset {
                -1 => 0,
                offset => offset as u8,
            };
        } else if palette_offset != -1 {
            warnings.push(
                "[SAVENEX] BMP paletteOffset is available only for new V1.3 images \
                 (320 or 640 x256)"
                    .to_owned(),
            );
        }
        if save_palette != 0 && self.palette.is_none() {
            self.palette = Some(Some(bmp.palette()));
        }
        let pixels = bmp.pixels(kind);
        let pixels = pixels.ok_or("[SAVENEX] reading BMP pixel data failed")?;
        self.show(kind, pixels);
        Ok(())
    }

    /// Stores a screen that can have a palette.
    fn show(&mut self, kind: Pixels, pixels: Vec<u8>) {
        self.take_palette();
        match kind {
            Pixels::Layer2 => self.nex.screens.layer2 = Some(pixels),
            Pixels::LoRes => self.nex.screens.lores = Some(pixels),
            Pixels::Layer2x320 => {
                self.nex.extended.screen = Some(LargeScreen::Layer2x320(pixels));
            }
            Pixels::Layer2x640 => {
                self.nex.extended.screen = Some(LargeScreen::Layer2x640(pixels));
            }
        }
    }

    /// Gives the file the palette there is, or marks it as having none.
    fn take_palette(&mut self) {
        self.nex.palette = self.palette.clone().flatten();
        self.nex.no_palette = self.nex.palette.is_none();
    }

    fn copper(&mut self, place: Place, pages: &[Vec<u8>]) -> Result<(), String> {
        if self.last.is_some() && self.requested != 2 {
            return Err("[SAVENEX] some bank was already stored (store copper ahead)".to_owned());
        }
        self.needs_v1_3("COPPER")?;
        if !(0..PAGES).contains(&place[0]) {
            return Err(
                "[SAVENEX] expected syntax is COPPER <Page8kNum 0..223>,<offset>".to_owned(),
            );
        }
        let code = bytes_at(pages, place, COPPER_LEN);
        self.nex.extended.copper =
            Some(code.ok_or("[SAVENEX] copper data address range is outside of Next memory")?);
        Ok(())
    }

    /// Settles what goes before the banks, which SjASMPlus does as it stores
    /// the first or finishes the file.
    fn settle(&mut self, warnings: Warnings<'_>) {
        if !self.settled && self.palette.is_some() && !self.has_screen {
            warnings.push(
                "[SAVENEX] some palette was defined, but without screen it is ignored.".to_owned(),
            );
        }
        self.settled = true;
    }

    /// Stores the bank at `index` in the order, unless `used` asks for only
    /// those with something in them and it is all zeros.
    fn bank(
        &mut self,
        index: usize,
        pages: &[Vec<u8>],
        used: bool,
        warnings: Warnings<'_>,
    ) -> Result<(), String> {
        let number = bank_order().nth(index);
        let number = number.ok_or("[SAVENEX] expected bank number 0..111")?;
        if self.last.is_some_and(|last| index <= last) {
            return Err(format!(
                "[SAVENEX] it's too late to save this bank \
                 (correct order: 5, 2, 0, 1, 3, 4, 6, ...): {number}"
            ));
        }
        self.settle(warnings);
        self.last = Some(index);
        let data = bytes_at(pages, [i64::from(number) * 2, 0], BANK_LEN)
            .ok_or("[SAVENEX] Next memory must contain 224 pages of 8192 bytes")?;
        if !used || data.iter().any(|&byte| byte != 0) {
            self.nex.banks.insert(number, data);
        }
        Ok(())
    }

    fn auto(
        &mut self,
        values: &[i64],
        pages: &[Vec<u8>],
        warnings: Warnings<'_>,
    ) -> Result<(), String> {
        let last = usize::from(BANKS) - 1;
        if self.last == Some(last) {
            return Err("[SAVENEX] all banks are already stored".to_owned());
        }
        let syntax = "[SAVENEX] expected syntax is AUTO [<fromBank 0..111>[,<toBank 0..111>]]";
        let given = |at: usize, other: usize| match values.get(at) {
            Some(&bank) => index(bank).ok_or(syntax),
            None => Ok(other),
        };
        let from = given(0, self.last.map_or(0, |last| last + 1))?;
        let to = given(1, last)?;
        if to < from {
            return Err("[SAVENEX] 'toBank' is less than 'fromBank'".to_owned());
        }
        (from..=to).try_for_each(|index| self.bank(index, pages, true, warnings))
    }

    /// The finished file.
    pub(crate) fn finish(mut self, warnings: Warnings<'_>) -> Result<Vec<u8>, String> {
        self.settle(warnings);
        if self.nex.ram_required == 0 && self.nex.banks.keys().any(|&bank| bank >= 48) {
            return Err(
                "[SAVENEX] 2MB bank (48..111) stored without 2MbRamReq set in CFG".to_owned(),
            );
        }
        if self.nex.version != Version::V1_3 {
            self.nex.extended.loading_bar_y = 0;
        }
        if self.nex.extended.checksum != Checksum::None {
            // SjASMPlus reads the header back before it writes the final one,
            // so its checksum is of the header as `OPEN` left it.
            let mut file = encoded(&self.nex)?;
            file[..HEADER_LEN].copy_from_slice(&self.opening[..HEADER_LEN]);
            let sum = checksum(&file).ok_or("[SAVENEX] the file has no header")?;
            self.nex.extended.checksum = Checksum::Other(sum);
            warnings.push(
                "[SAVENEX] the checksum is SjASMPlus's, which is not of the finished header: \
                 a loader that checks it will not accept this file"
                    .to_owned(),
            );
        }
        encoded(&self.nex)
    }
}

const OUTSIDE: &str = "[SAVENEX] pixel data address range is outside of Next memory";

/// The half of a Timex or LoRes screen in the page above the first.
fn second_half(pages: &[Vec<u8>]) -> Result<Vec<u8>, String> {
    Ok(bytes_at(pages, [11, 0], DOUBLE_LEN / 2).ok_or(OUTSIDE)?)
}

fn palette_at(pages: &[Vec<u8>], place: Place) -> Result<Vec<u8>, String> {
    let bytes = bytes_at(pages, place, PALETTE_LEN);
    Ok(bytes.ok_or("[SAVENEX] palette data address range is outside of Next memory")?)
}

fn encoded(nex: &Nex) -> Result<Vec<u8>, String> {
    nex.encode().map_err(|error| format!("[SAVENEX] {error}"))
}

/// What SjASMPlus says of a stack at `sp`, which loading is to leave with
/// `entry` at `$C000`.
fn stack_warning(sp: u16, entry: u8, pages: &[Vec<u8>]) -> Option<&'static str> {
    const LOOKED_AT: u16 = 10;
    if (1..0x4000 + LOOKED_AT).contains(&sp) {
        return Some("[SAVENEX] stackAddress is too close to ROM area");
    }
    let entry = usize::from(entry) * 2;
    let shown = [0, 0, 10, 11, 4, 5, entry, entry + 1];
    let overwrites = (1..=LOOKED_AT).any(|below| {
        let at = usize::from(sp.wrapping_sub(below));
        let page = pages.get(shown[at / PAGE]);
        page.is_some_and(|page| page[at % PAGE] != 0)
    });
    overwrites.then_some(
        "[SAVENEX] non-zero data are in stackAddress area, may get overwritten by NEXLOAD",
    )
}
