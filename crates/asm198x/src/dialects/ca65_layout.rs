//! The ca65 placement layout as a value (#483,
//! `decisions/layouts-are-data.md`): named memory areas, the segments
//! assigned into them, and the resolution that turns both into the two
//! numbers placement runs on — a CPU base address and a file offset.
//!
//! The curriculum's fixed NROM table was compiled into the dialect; this
//! module is that table becoming data, so a project may eventually supply its
//! own (`-C`, the bounded ld65 `.cfg` reader). Resolution is ld65's: areas
//! contribute file bytes in declaration order, segments place into their area
//! in declaration order from the area's start, an `align` rounds the cursor
//! up, and a `start` pins it — never backwards.

use crate::engine::AsmError;

/// One named memory area: a span of address space, optionally contributing
/// its used or full extent to the output file.
#[derive(Debug)]
pub(crate) struct Area {
    pub(crate) name: String,
    pub(crate) start: u32,
    pub(crate) size: u32,
    /// Whether the area's bytes land in the output file. A `file = ""` area
    /// (RAM, zero page) occupies address space only.
    pub(crate) in_file: bool,
    /// `fill = yes` retains the area's entire capacity; otherwise only its
    /// packed initialized content and its preceding gaps contribute file bytes.
    pub(crate) fill_to_capacity: bool,
    /// ld65 `fillval =`: the byte the area's gaps carry, and any space a
    /// segment reserves without a value.
    pub(crate) fill: u8,
    /// ld65 `bank =`: the number ca65's `.bank` gives a label whose segment
    /// runs here. An area without one is an error for `.bank`, not 0.
    pub(crate) bank: Option<u32>,
}

/// The part of the CPU's address space a switched bank appears in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Window {
    /// Which window this is, counting windows of its size from address 0.
    pub(crate) slot: u8,
    /// The bank, as its memory area's `bank` gives it.
    pub(crate) page: u16,
    /// The address the window starts at.
    pub(crate) start: u32,
    /// How many bytes it holds.
    size: u32,
}

impl Window {
    /// Whether the CPU sees this window at `address`.
    pub(crate) fn contains(&self, address: u64) -> bool {
        address
            .checked_sub(u64::from(self.start))
            .is_some_and(|offset| offset < u64::from(self.size))
    }
}

/// One segment definition: which area holds it, and the placement attributes
/// ld65 recognises on the shapes this reader is bounded to.
#[derive(Debug)]
pub(crate) struct SegmentDef {
    pub(crate) name: String,
    /// zp/bss consume address space without initialized file content.
    pub(crate) initialized: bool,
    /// Index into [`Layout::areas`].
    pub(crate) area: usize,
    /// ld65 `start =` — pins the segment's base address inside its area.
    pub(crate) start: Option<u32>,
    /// ld65 `align =` — rounds the running cursor up before placing.
    pub(crate) align: Option<u32>,
}

/// A layout: the two declaration-ordered lists a `.cfg` states.
#[derive(Debug)]
pub(crate) struct Layout {
    pub(crate) areas: Vec<Area>,
    pub(crate) segments: Vec<SegmentDef>,
    /// Whether this layout arrived as a project's `-C` config rather than as
    /// the built-in curriculum default — the rejection message names the
    /// right authority either way.
    pub(crate) from_config: bool,
}

/// A segment after resolution: the numbers placement runs on.
#[derive(Debug)]
pub(crate) struct ResolvedSeg {
    pub(crate) name: String,
    /// CPU base address.
    pub(crate) base: u32,
    /// Offset of the segment's first byte in the output file; `None` for a
    /// segment in a RAM-only area or an uninitialized zp/bss segment.
    pub(crate) file_at: Option<usize>,
    /// Whether `base` means anything to the CPU. A file area whose address
    /// range overlaps a RAM area is paged somewhere the CPU is not looking —
    /// the iNES header, CHR in PPU space — so its segments carry file
    /// positions but no CPU-meaningful base. Derived from the ranges, not
    /// from anybody's segment names.
    pub(crate) cpu_addressable: bool,
}

/// The resolved layout: segments in declaration order (their index is the
/// debug section id, as the config order always has been), plus the image
/// shape the linker fills.
#[derive(Debug)]
pub(crate) struct ResolvedLayout {
    pub(crate) segs: Vec<ResolvedSeg>,
    pub(crate) image_size: usize,
    /// Where each file area ends in the image, in order, and its fill byte.
    fills: Vec<(usize, u8)>,
}

/// The layout's memory account (#499): each area's capacity against the
/// segments the program placed or reserved in it, in address order. `free` is
/// the total unoccupied span; `largest_free` merges the placed intervals and
/// takes the widest hole — a pinned segment (VECTORS at $FFFA) splits the free
/// space, and a routine needs one piece, not a total.
pub(crate) fn area_usage(
    layout_def: &Layout,
    layout: &ResolvedLayout,
    offsets: &std::collections::BTreeMap<String, u32>,
) -> Vec<crate::engine::AreaUsage> {
    layout_def
        .areas
        .iter()
        .enumerate()
        .map(|(i, area)| {
            let mut segments: Vec<crate::engine::SegmentUsage> = layout_def
                .segments
                .iter()
                .filter(|s| s.area == i)
                .filter_map(|s| {
                    let length = *offsets.get(&s.name)?;
                    let base = layout.seg(&s.name)?.base;
                    Some(crate::engine::SegmentUsage {
                        name: s.name.clone(),
                        base,
                        length,
                    })
                })
                .collect();
            segments.sort_by_key(|s| s.base);
            let used: u32 = segments.iter().map(|s| s.length).sum();
            let end = area.start + area.size;
            let mut largest = 0u32;
            let mut cursor = area.start;
            for s in &segments {
                largest = largest.max(s.base.saturating_sub(cursor));
                cursor = cursor.max(s.base + s.length);
            }
            largest = largest.max(end.saturating_sub(cursor));
            crate::engine::AreaUsage {
                name: area.name.clone(),
                start: area.start,
                size: area.size,
                used,
                free: area.size - used,
                largest_free: largest,
                segments,
            }
        })
        .collect()
}

impl ResolvedLayout {
    pub(crate) fn seg(&self, name: &str) -> Option<&ResolvedSeg> {
        self.segs.iter().find(|s| s.name == name)
    }

    /// The fill byte of the area that holds `position` in the image.
    pub(crate) fn fill_at(&self, position: usize) -> Option<u8> {
        let area = self.fills.iter().find(|(end, _)| position < *end);
        area.map(|&(_, fill)| fill)
    }
}

impl Layout {
    /// The curriculum's fixed NROM layout (the `dash` track's `nes.cfg`),
    /// expressed as the value it always encoded: iNES header (16) + PRG
    /// ($8000, 32K) + CHR (8K), `$00` fill, `VECTORS` pinned at $FFFA.
    pub(crate) fn nes_default() -> Layout {
        let area = |name: &str, start: u32, size: u32, in_file: bool| Area {
            name: name.to_string(),
            start,
            size,
            in_file,
            fill_to_capacity: true,
            fill: 0x00,
            bank: None,
        };
        let seg = |name: &str, area: usize, start: Option<u32>| SegmentDef {
            name: name.to_string(),
            initialized: area >= 3,
            area,
            start,
            align: None,
        };
        Layout {
            areas: vec![
                area("ZP", 0x0000, 0x0100, false),
                area("OAM", 0x0200, 0x0100, false),
                area("RAM", 0x0300, 0x0500, false),
                area("HDR", 0x0000, 0x0010, true),
                area("PRG", 0x8000, 0x8000, true),
                area("CHR", 0x0000, 0x2000, true),
            ],
            segments: vec![
                seg("ZEROPAGE", 0, None),
                seg("OAM", 1, None),
                seg("BSS", 2, None),
                seg("HEADER", 3, None),
                seg("CODE", 4, None),
                seg("VECTORS", 4, Some(0xFFFA)),
                seg("CHARS", 5, None),
            ],
            from_config: false,
        }
    }

    /// The window segment `index` is switched into, or `None` if its address
    /// belongs to it alone. A bank is switched when another bank's area
    /// covers some of the same addresses. The window is as large as the
    /// largest of them, rounded up to a power of two, since a config may
    /// give an area less than its whole bank.
    pub(crate) fn window(&self, resolved: &ResolvedLayout, index: usize) -> Option<Window> {
        let seen = |i: usize| resolved.segs[i].cpu_addressable && self.segments[i].initialized;
        let own = &self.areas[self.segments[index].area];
        let bank = own.bank.filter(|_| own.in_file && seen(index))?;
        let size = self
            .areas
            .iter()
            .filter(|other| {
                other.in_file
                    && other.bank.is_some_and(|other_bank| other_bank != bank)
                    && other.start < own.start.saturating_add(own.size)
                    && own.start < other.start.saturating_add(other.size)
            })
            .map(|other| other.size.max(own.size))
            .max()?
            .checked_next_power_of_two()?;
        let slot = own.start / size;
        Some(Window {
            slot: u8::try_from(slot).ok()?,
            page: u16::try_from(bank).ok()?,
            start: slot * size,
            size,
        })
    }

    /// Resolve every segment to its base and file position. `lengths` feeds
    /// the running cursor, so a segment with no `start` lands after whatever
    /// its area already holds; a layout whose floating segments are untouched
    /// (the default layout under today's sources) resolves identically with
    /// an empty map.
    ///
    /// # Errors
    /// A `start` behind the cursor — the area is already filled past it.
    pub(crate) fn resolve(
        &self,
        lengths: &std::collections::BTreeMap<String, u32>,
    ) -> Result<ResolvedLayout, AsmError> {
        // An area is RAM if it is kept out of the file, or holds only
        // segments that are.
        let ram: Vec<bool> = (self.areas.iter().enumerate())
            .map(|(index, area)| {
                let mut held = self.segments.iter().filter(|s| s.area == index).peekable();
                !area.in_file || (held.peek().is_some() && held.all(|s| !s.initialized))
            })
            .collect();
        let addressable: Vec<bool> = (self.areas.iter().zip(&ram))
            .map(|(a, &is_ram)| {
                is_ram
                    || !self.areas.iter().zip(&ram).any(|(o, &other_is_ram)| {
                        other_is_ram
                            && a.start < o.start.saturating_add(o.size)
                            && o.start < a.start.saturating_add(a.size)
                    })
            })
            .collect();

        let mut cursor: Vec<u32> = self.areas.iter().map(|a| a.start).collect();
        let mut file_cursor = vec![0usize; self.areas.len()];
        let mut segs = Vec::with_capacity(self.segments.len());
        for s in &self.segments {
            let a = &self.areas[s.area];
            let present = !self.from_config || lengths.contains_key(&s.name);
            let mut at = cursor[s.area];
            if let Some(align) = s.align.filter(|&al| al > 1 && present) {
                at = at.div_ceil(align) * align;
            }
            if let Some(start) = s.start {
                if present && start < at {
                    return Err(AsmError::new(
                        0,
                        format!(
                            "segment `{}` starts at ${start:04X}, but memory area `{}` \
                             is already filled to ${at:04X}",
                            s.name, a.name
                        ),
                    ));
                }
                at = start;
            }
            if present && (s.initialized || a.fill_to_capacity) {
                file_cursor[s.area] += at.saturating_sub(cursor[s.area]) as usize;
            }
            segs.push(ResolvedSeg {
                name: s.name.clone(),
                base: at,
                // Absent pinned segments retain their potential file address
                // without consuming a gap or advancing either cursor.
                file_at: (a.in_file && s.initialized).then(|| {
                    file_cursor[s.area]
                        + if present {
                            0
                        } else {
                            at.saturating_sub(cursor[s.area]) as usize
                        }
                }),
                cpu_addressable: addressable[s.area],
            });
            if present {
                let length = lengths.get(&s.name).copied().unwrap_or(0);
                cursor[s.area] = at + length;
                if s.initialized || a.fill_to_capacity {
                    file_cursor[s.area] += length as usize;
                }
            }
        }
        // CPU placement is independent of file packing. Only after all area
        // cursors are known can an unfilled area's following file offset be
        // resolved. Explicit empty segments reserve their start; absent ones
        // have not advanced the cursor.
        let mut file_base = vec![0usize; self.areas.len()];
        let mut image_size = 0usize;
        let mut fills = Vec::new();
        for (index, area) in self.areas.iter().enumerate() {
            if area.in_file {
                file_base[index] = image_size;
                image_size += if area.fill_to_capacity {
                    area.size
                } else {
                    file_cursor[index] as u32
                } as usize;
                fills.push((image_size, area.fill));
            }
        }
        for (segment, definition) in segs.iter_mut().zip(&self.segments) {
            if let Some(offset) = &mut segment.file_at {
                *offset += file_base[definition.area];
            }
        }
        Ok(ResolvedLayout {
            segs,
            image_size,
            fills,
        })
    }

    /// Check actual occupied extents before emission or the memory account.
    /// A source-selected segment reserves its start even when empty; absent
    /// custom segments do not. The default NROM vector slot remains reserved.
    /// Separate memory areas may share CPU
    /// addresses (banks); the shared placement pass checks file extents.
    pub(crate) fn validate_extents(
        &self,
        resolved: &ResolvedLayout,
        lengths: &std::collections::BTreeMap<String, u32>,
    ) -> Result<(), AsmError> {
        for (index, def) in self.segments.iter().enumerate() {
            if self.from_config && !lengths.contains_key(&def.name) {
                continue;
            }
            let segment = &resolved.segs[index];
            let length = lengths.get(&def.name).copied().unwrap_or(0);
            let end = u64::from(segment.base) + u64::from(length);
            let area = &self.areas[def.area];
            let area_end = u64::from(area.start) + u64::from(area.size);
            if u64::from(segment.base) < u64::from(area.start) || end > area_end {
                return Err(AsmError::new(
                    0,
                    format!(
                        "segment `{}` ({} bytes at ${:04X}) exceeds memory area `{}` (${:04X}..${:04X})",
                        def.name, length, segment.base, area.name, area.start, area_end
                    ),
                ));
            }
            if let Some((next_index, next)) =
                self.segments
                    .iter()
                    .enumerate()
                    .skip(index + 1)
                    .find(|(_, next)| {
                        next.area == def.area
                            && (!self.from_config || lengths.contains_key(&next.name))
                    })
                && end > u64::from(resolved.segs[next_index].base)
            {
                return Err(AsmError::new(
                    0,
                    format!(
                        "segment `{}` ({} bytes) overlaps `{}` at ${:04X} in memory area `{}`",
                        def.name, length, next.name, resolved.segs[next_index].base, area.name
                    ),
                ));
            }
        }
        Ok(())
    }
}

/// Parse a bounded ld65 `.cfg`: the `MEMORY` and `SEGMENTS` blocks, with the
/// attributes the corpus shapes use — grown by evidence, never the full ld65
/// grammar up front (`decisions/layouts-are-data.md`). Anything outside the
/// bound is refused by name, so a config leaning on unimplemented semantics
/// fails loudly instead of linking wrong.
///
/// # Errors
/// An unknown block, attribute, or value shape; a segment loading into an
/// unknown area.
pub(crate) fn from_cfg(text: &str) -> Result<Layout, AsmError> {
    // ld65 config comments run # to end of line.
    let clean: String = text
        .lines()
        .map(|l| l.split('#').next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n");

    let mut areas: Vec<Area> = Vec::new();
    let mut segments: Vec<SegmentDef> = Vec::new();

    let mut rest = clean.trim();
    while !rest.is_empty() {
        let (block, after) = rest.split_once('{').ok_or_else(|| {
            AsmError::new(0, "config: expected `NAME {` to open a block".to_string())
        })?;
        let block = block.trim();
        let (body, tail) = after
            .split_once('}')
            .ok_or_else(|| AsmError::new(0, format!("config: block `{block}` is never closed")))?;
        match block {
            "MEMORY" => {
                for entry in entries(body) {
                    let (name, attrs) = entry?;
                    let mut start = None;
                    let mut size = None;
                    // ld65 writes an area to the output unless told not to.
                    let mut in_file = true;
                    let mut fill = false;
                    let mut fillval = 0x00u8;
                    let mut bank = None;
                    for (key, value) in attrs {
                        match key.as_str() {
                            "start" => start = Some(number(&value, &name)?),
                            // ld65 refuses a second `bank` on one area.
                            "bank" if bank.is_some() => {
                                return Err(AsmError::new(
                                    0,
                                    format!(
                                        "config: attribute `bank` on `{name}` is already defined"
                                    ),
                                ));
                            }
                            "bank" => bank = Some(number(&value, &name)?),
                            "size" => size = Some(number(&value, &name)?),
                            // ro/rw affect ld65's write diagnostics, not
                            // placement; accepted so real configs parse.
                            "type" if matches!(value.as_str(), "ro" | "rw") => {}
                            "file" if value == "%O" => in_file = true,
                            "file" if value == "\"\"" => in_file = false,
                            "fill" if value == "yes" => fill = true,
                            "fill" if value == "no" => fill = false,
                            "fillval" => {
                                fillval = u8::try_from(number(&value, &name)?).map_err(|_| {
                                    AsmError::new(
                                        0,
                                        format!("config: `{name}` fillval does not fit a byte"),
                                    )
                                })?;
                            }
                            _ => {
                                return Err(AsmError::new(
                                    0,
                                    format!(
                                        "config: memory attribute `{key} = {value}` on `{name}` \
                                         is outside this bounded reader (grown from real \
                                         configs; see decisions/layouts-are-data.md)"
                                    ),
                                ));
                            }
                        }
                    }
                    let (Some(start), Some(size)) = (start, size) else {
                        return Err(AsmError::new(
                            0,
                            format!("config: memory area `{name}` needs `start` and `size`"),
                        ));
                    };
                    areas.push(Area {
                        name,
                        start,
                        size,
                        in_file,
                        fill_to_capacity: fill,
                        fill: fillval,
                        bank,
                    });
                }
            }
            "SEGMENTS" => {
                for entry in entries(body) {
                    let (name, attrs) = entry?;
                    let mut area = None;
                    let mut initialized = true;
                    let mut start = None;
                    let mut align = None;
                    for (key, value) in attrs {
                        match key.as_str() {
                            "load" => {
                                area =
                                    Some(areas.iter().position(|a| a.name == value).ok_or_else(
                                        || {
                                            AsmError::new(
                                                0,
                                                format!(
                                                    "config: segment `{name}` loads into \
                                                     `{value}`, which MEMORY does not define"
                                                ),
                                            )
                                        },
                                    )?);
                            }
                            "type" if matches!(value.as_str(), "zp" | "bss" | "ro" | "rw") => {
                                initialized = matches!(value.as_str(), "ro" | "rw");
                            }
                            "start" => start = Some(number(&value, &name)?),
                            "align" => align = Some(number(&value, &name)?),
                            _ => {
                                return Err(AsmError::new(
                                    0,
                                    format!(
                                        "config: segment attribute `{key} = {value}` on \
                                         `{name}` is outside this bounded reader"
                                    ),
                                ));
                            }
                        }
                    }
                    let Some(area) = area else {
                        return Err(AsmError::new(
                            0,
                            format!("config: segment `{name}` names no `load` area"),
                        ));
                    };
                    segments.push(SegmentDef {
                        name,
                        initialized,
                        area,
                        start,
                        align,
                    });
                }
            }
            other => {
                return Err(AsmError::new(
                    0,
                    format!(
                        "config: block `{other}` is outside this bounded reader (MEMORY and \
                         SEGMENTS are taken; see decisions/layouts-are-data.md)"
                    ),
                ));
            }
        }
        rest = tail.trim();
    }
    if segments.is_empty() {
        return Err(AsmError::new(0, "config: no SEGMENTS block".to_string()));
    }
    Ok(Layout {
        areas,
        segments,
        from_config: true,
    })
}

/// Split a block body into `NAME: attr = value, ...;` entries.
fn entries(
    body: &str,
) -> impl Iterator<Item = Result<(String, Vec<(String, String)>), AsmError>> + '_ {
    body.split(';')
        .map(str::trim)
        .filter(|e| !e.is_empty())
        .map(|entry| {
            let (name, attrs) = entry.split_once(':').ok_or_else(|| {
                AsmError::new(0, format!("config: expected `NAME: …` in `{entry}`"))
            })?;
            let attrs = attrs
                .split(',')
                .map(str::trim)
                .filter(|a| !a.is_empty())
                .map(|attr| {
                    let (k, v) = attr.split_once('=').ok_or_else(|| {
                        AsmError::new(0, format!("config: expected `key = value` in `{attr}`"))
                    })?;
                    Ok((k.trim().to_string(), v.trim().to_string()))
                })
                .collect::<Result<Vec<_>, AsmError>>()?;
            Ok((name.trim().to_string(), attrs))
        })
}

/// `$hex` or decimal, as ld65 writes them.
fn number(value: &str, owner: &str) -> Result<u32, AsmError> {
    let parsed = if let Some(hex) = value.strip_prefix('$') {
        u32::from_str_radix(hex, 16)
    } else {
        value.parse()
    };
    parsed.map_err(|_| AsmError::new(0, format!("config: `{owner}`: `{value}` is not a number")))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The default layout resolves to the exact table the dialect used to
    /// compile in — same rows, same order, same file offsets, same
    /// addressability split — with no lengths at all.
    #[test]
    fn the_default_layout_is_the_historical_table() {
        let r = Layout::nes_default()
            .resolve(&Default::default())
            .expect("resolves");
        let rows: Vec<(&str, u32, Option<usize>, bool)> = r
            .segs
            .iter()
            .map(|s| (s.name.as_str(), s.base, s.file_at, s.cpu_addressable))
            .collect();
        assert_eq!(
            rows,
            vec![
                ("ZEROPAGE", 0x0000, None, true),
                ("OAM", 0x0200, None, true),
                ("BSS", 0x0300, None, true),
                ("HEADER", 0x0000, Some(0), false),
                ("CODE", 0x8000, Some(0x10), true),
                ("VECTORS", 0xFFFA, Some(0x10 + 0x7FFA), true),
                ("CHARS", 0x0000, Some(0x10 + 0x8000), false),
            ]
        );
        assert_eq!(r.image_size, 0x10 + 0x8000 + 0x2000);
    }

    /// A floating segment lands after its area-mate's recorded length — the
    /// sequential rule real ld65 configs rely on (RODATA after CODE).
    #[test]
    fn a_floating_segment_follows_its_predecessor() {
        let mut layout = Layout::nes_default();
        layout.segments.insert(
            5,
            SegmentDef {
                name: "RODATA".to_string(),
                initialized: true,
                area: 4,
                start: None,
                align: None,
            },
        );
        let mut lengths = std::collections::BTreeMap::new();
        lengths.insert("CODE".to_string(), 0x123);
        let r = layout.resolve(&lengths).expect("resolves");
        let rodata = r.seg("RODATA").expect("placed");
        assert_eq!(rodata.base, 0x8123);
        assert_eq!(rodata.file_at, Some(0x10 + 0x123));
    }

    /// The pinned `bbbradsmith/NES-ca65-example` config (#430), verbatim,
    /// parses inside the bound and resolves the way ca65 2.18 + ld65 place
    /// it: `RODATA` floats after `CODE`, `TILES` opens the CHR area, and
    /// `VECTORS` pins at $FFFA.
    #[test]
    fn the_bradsmith_config_parses_and_places() {
        let cfg = CFG_EXAMPLE;
        let layout = from_cfg(cfg).expect("parses");
        let mut lengths = std::collections::BTreeMap::new();
        lengths.insert("CODE".to_string(), 0x0234u32);
        lengths.insert("RODATA".to_string(), 0x40);
        let r = layout.resolve(&lengths).expect("resolves");
        let rows: Vec<(&str, u32, Option<usize>)> = r
            .segs
            .iter()
            .map(|s| (s.name.as_str(), s.base, s.file_at))
            .collect();
        assert_eq!(
            rows,
            vec![
                ("ZEROPAGE", 0x0000, None),
                ("OAM", 0x0200, None),
                ("BSS", 0x0300, None),
                ("HEADER", 0x0000, Some(0)),
                ("CODE", 0x8000, Some(0x10)),
                ("RODATA", 0x8234, Some(0x10 + 0x234)),
                ("VECTORS", 0xFFFA, Some(0x10 + 0x7FFA)),
                ("TILES", 0x0000, Some(0x10 + 0x8000)),
            ]
        );
        assert_eq!(r.image_size, 0x10 + 0x8000 + 0x2000);
        assert!(r.seg("TILES").expect("TILES placed").file_at.is_some());
        assert!(
            !r.seg("TILES").expect("TILES placed").cpu_addressable,
            "CHR is PPU space"
        );
        assert!(!r.seg("HEADER").expect("HEADER placed").cpu_addressable);
        assert!(r.seg("RODATA").expect("RODATA placed").cpu_addressable);
    }

    /// A memory area's `bank`, for ca65's `.bank`, is kept; an area without
    /// one has none.
    #[test]
    fn a_bank_is_kept() {
        let layout = from_cfg(
            "MEMORY { P: start = $0, size = $10, bank = $12345; Q: start = $10, size = $10; }\n\
             SEGMENTS { A: load = P; B: load = Q; }",
        )
        .expect("reads");
        assert_eq!(layout.areas[0].bank, Some(0x12345));
        assert_eq!(layout.areas[1].bank, None);
    }

    /// The refusals hold their bound: an unknown block, a second `bank`, a
    /// `bank` that is not a number, and an unknown fill mode all fail by
    /// name.
    #[test]
    fn out_of_bound_configs_are_refused_by_name() {
        let e = from_cfg("FEATURES { }\nSEGMENTS { A: load = X; }").expect_err("no FEATURES");
        assert!(e.message.contains("FEATURES"), "{}", e.message);
        let e = from_cfg(
            "MEMORY { P: start = $0, size = $10, bank = 1, bank = 2; }\nSEGMENTS { A: load = P; }",
        )
        .expect_err("a second bank");
        assert!(
            e.message.contains("`bank` on `P` is already defined"),
            "{}",
            e.message
        );
        let e = from_cfg(
            "MEMORY { P: start = $0, size = $10, bank = $1+2; }\nSEGMENTS { A: load = P; }",
        )
        .expect_err("an expression");
        assert!(e.message.contains("is not a number"), "{}", e.message);
        let e =
            from_cfg("MEMORY { P: start = $0, size = $10, file = %O, fill = auto; }\nSEGMENTS { A: load = P; }")
                .expect_err("unknown fill mode");
        assert!(e.message.contains("fill"), "{}", e.message);
    }

    const CFG_EXAMPLE: &str = r#"MEMORY {
    ZP:     start = $00,    size = $0100, type = rw, file = "";
    OAM:    start = $0200,  size = $0100, type = rw, file = "";
    RAM:    start = $0300,  size = $0500, type = rw, file = "";
    HDR:    start = $0000,  size = $0010, type = ro, file = %O, fill = yes, fillval = $00;
    PRG:    start = $8000,  size = $8000, type = ro, file = %O, fill = yes, fillval = $00;
    CHR:    start = $0000,  size = $2000, type = ro, file = %O, fill = yes, fillval = $00;
}

SEGMENTS {
    ZEROPAGE: load = ZP,  type = zp;
    OAM:      load = OAM, type = bss, align = $100;
    BSS:      load = RAM, type = bss;
    HEADER:   load = HDR, type = ro;
    CODE:     load = PRG, type = ro,  start = $8000;
    RODATA:   load = PRG, type = ro;
    VECTORS:  load = PRG, type = ro,  start = $FFFA;
    TILES:    load = CHR, type = ro;
}
"#;

    /// A pinned start the cursor has already passed is the area-full error,
    /// named like ld65 names it.
    #[test]
    fn a_start_behind_the_cursor_is_refused() {
        let mut lengths = std::collections::BTreeMap::new();
        lengths.insert("CODE".to_string(), 0x8000 - 5);
        let e = Layout::nes_default()
            .resolve(&lengths)
            .expect_err("VECTORS start is behind CODE's end");
        assert!(e.message.contains("VECTORS"), "{}", e.message);
        assert!(e.message.contains("PRG"), "{}", e.message);
    }
}
