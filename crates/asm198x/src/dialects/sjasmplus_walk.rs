//! SjASMPlus 1.24.0 through Lang198x's Z80 front end.
//!
//! `lang198x-z80-asm`'s SjASMPlus runner reads the source a piece at a time,
//! as SjASMPlus does, and runs its defines, conditionals, macros and repeats;
//! its lowering turns each line into statements. This walk does what that
//! crate leaves to an assembler: SjASMPlus's three passes, its symbols and
//! the address, kept with [`next_pc`] so sizes have one source. The engine
//! then assembles the last pass's statements.
//!
//! It follows Lang198x's SjASMPlus plan
//! (`docs/plans/2026-12-01-sjasmplus-lowering-and-walk.md` in
//! `lang198x/z80-asm`). `LUA` blocks run in `lua.rs`. A form the front end
//! does not lower yet stops here with an error that says the gap is ours. The
//! gate in `tests/sjasmplus_lang198x.rs` names each verdict that differs, and
//! there are none. The formatter still reads source through the shared Z80
//! core.

#[cfg(feature = "lua")]
mod lua;
mod relocate;

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use format198x_amstrad_cpc_dsk::amsdos::Header;
use format198x_amstrad_cpc_dsk::plus3::{BasicHeader, FileType};
use lang198x_z80_asm::Profile;
use lang198x_z80_asm::ast::Expr as SourceExpr;
use lang198x_z80_asm::expand::WarningSwitches;
use lang198x_z80_asm::expand::sjasmplus::{
    DefinedDevices, Defines, Evaluated, GlobalDevice, Host, Names, OpenDevice, Runner, SizeMark,
    source,
};
use lang198x_z80_asm::expand::{ActiveLine, Location};
use lang198x_z80_asm::lower::{
    self, CpcTape, Cpu, FileCommand, Known, LabelSize, Mapping, NexPalette, NexPixels, NexScreen,
    NexStep, OpenMode, PastSlot, Place, Relocation, Size, TapBlock, TapHeader, TrDosMode,
    TrDosName,
};
use lang198x_z80_asm::syntax::{self, DiagnosticKind};

use relocate::{Moves, Relocated};

use format198x_sinclair_zx_spectrum_tap as tap;

use crate::breakpoints::Breakpoints;
use crate::cdt;
use crate::dialects::lwasm::timestamp::Timestamp;
use crate::engine::{
    AsmError, BinOp, DeviceMemory, DeviceSpec, Expr, OpenedDevice, Operation, Statement, Warning,
    next_pc,
};
use crate::nex;
use crate::output_files::{FileOp, Mode};
use crate::source::{LoadError, SourceLoader, SourceMap};
use crate::span::{ExpansionFrame, FileId, Span};
use crate::tape;
use crate::trdos;

/// The name the root file has in the front end's own table.
const ROOT: &str = "<source>";

/// SjASMPlus always makes three passes, and the last one's output is the
/// program: `decisions/forward-conditions-and-passes.md`.
const PASSES: u8 = 3;

/// What is said of source SjASMPlus accepts and this path does not yet.
const NOT_YET: &str = "SjASMPlus accepts it, and asm198x does not implement it yet";

/// The error a front-end problem makes. One that is this path's gap rather
/// than the source's says so, and has its own code.
fn refusal(at: Span, diagnostic: &syntax::Diagnostic) -> AsmError {
    if diagnostic.kind() != DiagnosticKind::Unsupported {
        return AsmError::at(at, diagnostic.message().to_owned());
    }
    // The front end's words end in what it has not done yet. Its limits,
    // such as how deep macros nest, say what they are themselves.
    let message = diagnostic.message();
    let gap = [" lowered yet", " supported yet"]
        .iter()
        .any(|words| message.contains(words));
    let message = if gap {
        let message = message.replace("not lowered yet", "not supported here");
        format!(
            "{}: {NOT_YET}",
            message.replace("not supported yet", "not supported here")
        )
    } else {
        message.to_owned()
    };
    AsmError::at(at, message).with_code(crate::contract::Code::UnsupportedFeature)
}

/// What a walk gives: the statements, the warnings, and what only the walk
/// knows of them.
type Walked = (Vec<Statement>, Vec<Warning>, Settled);

/// What the engine asks of a program once its statements are made, which no
/// statement says.
#[derive(Default)]
pub(crate) struct Settled {
    /// Each file and line where `OPT --syntax=w` makes a warning an error.
    pub(crate) strict: HashSet<(u32, usize)>,
    /// The page of each name defined in a `DISP address,page` block, whatever
    /// is mapped at its address.
    pub(crate) pages: HashMap<String, u16>,
    /// How far past its address each `label+1` or `label+*` is.
    pub(crate) offsets: HashMap<String, i64>,
    /// What `OUTPUT` and its like do, each with the statement it comes before.
    pub(crate) files: Vec<(usize, FileOp)>,
    /// Each file and line with an `ORG` that skips bytes only in the raw
    /// output the command always writes, not in a file the source opened.
    pub(crate) raw_gaps: HashSet<(u32, usize)>,
    /// The statements whose bytes go on from page to page in one slot.
    pub(crate) paged_on: HashSet<usize>,
    /// The `SAVENEX OPEN` statements whose stack warning is silenced.
    pub(crate) quiet_stacks: HashSet<usize>,
    /// The number and RAMTOP of the device each `DEVICE` statement opens.
    pub(crate) devices: HashMap<usize, OpenedDevice>,
}

/// The last pass's statements and warnings.
type Output = (Vec<Statement>, Vec<Warning>);

/// Whether `op` fills space from the current address on.
const fn fills(op: &Operation) -> bool {
    matches!(
        op,
        Operation::Bytes(_)
            | Operation::Words(_)
            | Operation::Sized { .. }
            | Operation::Fill { .. }
            | Operation::Align { .. }
            | Operation::AlignTo { .. }
            | Operation::Reserve(_)
            | Operation::Binary(_)
            | Operation::Instruction { .. }
            | Operation::Encoded(_)
            | Operation::ComputedInstruction(_)
    )
}

/// Statements for a single source, with no includes. `raw` is whether the
/// caller writes the file SjASMPlus's `--raw` names.
pub(crate) fn statements(
    source: &str,
    z80n: bool,
    raw: bool,
    timestamp: Option<Timestamp>,
) -> Result<Walked, AsmError> {
    // This entry assembles one file, so a file the source reads points at
    // the multi-file entry, as every dialect's single-source entry does.
    let included = RefCell::new(Vec::new());
    let binary = RefCell::new(Vec::new());
    let mut load = |name: &str| {
        included.borrow_mut().push(name.to_owned());
        None
    };
    let mut binaries = |name: &str, _| {
        binary.borrow_mut().push(name.to_owned());
        None
    };
    let mut walk = Walk::new(z80n, raw);
    walk.timestamp = timestamp;
    walk.run(&source::text(source.as_bytes()), &mut load, &mut binaries)
        .map(shown)
        .map_err(|mut error| {
            let named = |names: &RefCell<Vec<String>>, wording: &dyn Fn(&str) -> String| {
                let names = names.borrow();
                names
                    .iter()
                    .find(|name| error.message == wording(name))
                    .cloned()
            };
            let found = named(&included, &|name| format!("`{name}` was not found"))
                .map(|name| ("include", name, "includes"))
                .or_else(|| {
                    named(&binary, &|name| format!("opening file: {name}"))
                        .map(|name| ("incbin", name, "binary inclusions"))
                });
            if let Some((directive, name, what)) = found {
                error.message = format!(
                    "cannot resolve `{directive} \"{name}\"` here — the single-source API \
                     assembles one file; use the multi-file entry point (the CLI resolves \
                     {what} automatically)"
                );
            }
            error.message = source::shown(&error.message).into_owned();
            error
        })
}

/// `walked` with its warnings as text to show: one may quote a byte of the
/// source that is not UTF-8.
fn shown((statements, mut warnings, settled): Walked) -> Walked {
    for warning in &mut warnings {
        if let Cow::Owned(message) = source::shown(&warning.message) {
            warning.message = message;
        }
    }
    (statements, warnings, settled)
}

/// Statements for the program whose root `map` holds, reading the files it
/// includes or `INCBIN`s through `loader`. The runner opens an include as
/// it runs, in each pass, so a file is registered in `map` the first time
/// and found there after.
pub(crate) fn statements_multi(
    map: &mut SourceMap,
    loader: &dyn SourceLoader,
    z80n: bool,
    raw: bool,
    timestamp: Option<Timestamp>,
) -> Result<Walked, AsmError> {
    let root = source::from_bytes(source_of(map, FileId(0)))
        .map_err(|message| AsmError::new(0, message))?;
    // SjASMPlus stops at a file in an encoding it does not read.
    let unread = RefCell::new(None);
    let mut walk = Walk::new(z80n, raw);
    walk.timestamp = timestamp;
    // The name alone: the loader finds each file from the root's folder.
    if let Some(name) = map
        .path(FileId(0))
        .and_then(|path| path.rsplit(['/', '\\']).next())
        .filter(|name| !name.is_empty())
    {
        walk.root = name.to_owned();
    }
    let files = Rc::clone(&walk.files);
    let includes = Rc::clone(&walk.includes);
    let paths = Rc::clone(&walk.paths);
    paths
        .borrow_mut()
        .extend(map.path(FileId(0)).map(|path| (0, path.to_owned())));
    walk.search = vec![SEARCHED.to_owned()];
    let mut load = |path: &str| {
        let searched = path
            .strip_prefix(SEARCHED)
            .and_then(|path| path.strip_prefix('/'));
        let id = match searched {
            Some(path) => map.load(&Searching(loader), path, FileId(0), 0),
            None => map.load(loader, path, FileId(0), 0),
        }
        .ok()?;
        files.borrow_mut().insert(path.to_owned(), id);
        paths
            .borrow_mut()
            .extend(map.path(id).map(|path| (id.0, path.to_owned())));
        source::from_bytes(source_of(map, id))
            .map_err(|message| {
                unread
                    .borrow_mut()
                    .get_or_insert(format!("{path}: {message}"));
            })
            .ok()
    };
    // SjASMPlus looks for a binary beside the file that asks for it.
    let mut binaries = |name: &str, from: FileId| {
        let paths = paths.borrow();
        loader
            .load_binary(name, paths.get(&from.0).map(String::as_str))
            .ok()
    };
    let walked = walk
        .run(&root, &mut load, &mut binaries)
        .map(shown)
        .map_err(|mut error| {
            error.message = source::shown(&error.message).replace(&format!("{SEARCHED}/"), "");
            if let Some(message) = unread.take() {
                error.message = message;
            }
            error
        });
    let mut found: Vec<_> = includes
        .borrow()
        .iter()
        .map(|(&id, &at)| (id, at))
        .collect();
    found.sort_by_key(|&(id, _)| id);
    for (id, (from, line)) in found {
        super::record_include(map, loader, FileId(id), from, line);
    }
    walked
}

/// What stands, in a path the runner tries, for the folders the loader
/// searches. No file name has the character.
const SEARCHED: &str = "\u{1}";

/// A loader asked only for what is in the folders it searches, `-I`'s: the
/// file that asks is said to be where nothing is.
struct Searching<'a>(&'a dyn SourceLoader);

impl Searching<'_> {
    const FROM: Option<&'static str> = Some("\u{1}/none");
}

impl SourceLoader for Searching<'_> {
    fn load_text(&self, request: &str, _: Option<&str>) -> Result<(String, String), LoadError> {
        self.0.load_text(request, Self::FROM)
    }

    fn load_text_at(
        &self,
        request: &str,
        _: Option<&str>,
        line: u32,
    ) -> Result<(String, String), LoadError> {
        self.0.load_text_at(request, Self::FROM, line)
    }

    fn load_bytes_at(
        &self,
        request: &str,
        _: Option<&str>,
        line: u32,
    ) -> Result<(String, Vec<u8>), LoadError> {
        self.0.load_bytes_at(request, Self::FROM, line)
    }

    fn load_binary(&self, request: &str, _: Option<&str>) -> Result<Vec<u8>, LoadError> {
        self.0.load_binary(request, Self::FROM)
    }

    fn resolve_text(&self, request: &str, _: Option<&str>) -> Option<String> {
        self.0.resolve_text(request, Self::FROM)
    }
}

/// The bytes file `id` holds: as read, in a map that reads bytes.
fn source_of(map: &SourceMap, id: FileId) -> &[u8] {
    map.bytes(id)
        .unwrap_or_else(|| map.contents(id).unwrap_or_default().as_bytes())
}

/// A file the runner reads, by the path it opened it at.
type Load<'a> = &'a mut dyn FnMut(&str) -> Option<String>;

/// A binary file `INCBIN` reads, by name, and the file that asks for it.
type Binaries<'a> = &'a mut dyn FnMut(&str, FileId) -> Option<Vec<u8>>;

/// How a symbol was defined.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    /// A label or `EQU`: once a pass.
    Fixed,
    /// `DEFL` or `=`: again and again.
    Defl,
}

#[derive(Clone, Copy, Debug)]
struct Symbol {
    value: i64,
    kind: Kind,
    /// The pass that last defined it.
    pass: u8,
    /// Where it was, for the `$$` forms.
    place: Placed,
    /// How its value changes when its relocated block moves.
    moves: Moves,
}

/// Where SjASMPlus says a name was defined.
#[derive(Clone, Copy, Default, Debug)]
struct Placed {
    /// The page its value is in, which `DISP` may give.
    page: i64,
    /// Where bytes were going.
    address: i64,
    /// The page they were going to.
    physical_page: i64,
}

/// SjASMPlus's page for an address while there is no device.
const PAGE_ROM: i64 = 0x7F00;
/// SjASMPlus's page for a value that is no address in the device's 64K.
const PAGE_NONE: i64 = 0x7F80;

/// A device's memory, as `DEVICE`, `SLOT` and `PAGE` leave it.
#[cfg_attr(not(feature = "lua"), allow(dead_code))]
struct Paging {
    /// Which of the devices the program makes this is.
    number: usize,
    spec: DeviceSpec,
    /// The page in each slot.
    slots: Vec<usize>,
    /// What is in its memory, kept in the last pass if the program reads
    /// it back. The slots are those above.
    memory: Option<Box<DeviceMemory>>,
    /// The slot `PAGE` changes.
    current: usize,
    /// What `MMU` said happens to bytes past the end of each slot.
    past: Vec<PastSlot>,
    /// The slot bytes are going to, whose rule applies when they leave it.
    /// An `ORG`, `PAGE` or `MMU` sets it afresh.
    writing: usize,
}

impl Paging {
    /// `spec` as `DEVICE` starts it: page 0 in slot 0 and so on, with the
    /// last slot the one `PAGE` changes.
    fn new(spec: &DeviceSpec, number: usize) -> Self {
        Self {
            number,
            spec: spec.clone(),
            slots: crate::engine::first_pages(spec),
            memory: None,
            current: spec.slots.saturating_sub(1),
            past: vec![PastSlot::NextSlot; spec.slots],
            writing: 0,
        }
    }

    /// Notes that bytes go to `address` from here, wherever they went before.
    fn write_from(&mut self, address: i64) {
        let slot = usize::try_from(address).unwrap_or(0) / self.spec.slot_size;
        self.writing = slot.min(self.spec.slots.saturating_sub(1));
    }

    /// The `bytes` bytes at `address`, the first lowest.
    fn read_memory(&self, address: u16, bytes: u8) -> Option<i64> {
        let memory = self.memory.as_ref()?;
        let address = i64::from(address);
        let read = memory.read_mapped(&self.slots, address, i64::from(bytes));
        let value = |value, byte: &u8| value << 8 | i64::from(*byte);
        Some(read.ok()?.iter().rev().fold(0, value))
    }

    /// The page mapped at `address`.
    fn page_at(&self, address: i64) -> i64 {
        usize::try_from(address)
            .ok()
            .and_then(|address| self.slots.get(address / self.spec.slot_size))
            .and_then(|&page| i64::try_from(page).ok())
            .unwrap_or(PAGE_NONE)
    }
}

/// The warning where an `ORG` or `MODULE` stops the count of a label outside
/// the macro or file it is in.
const IN_PARENT: &str = "There are labels in parent scope being SIZEOF-tracked at this point. \
                         Stopping their count here.";

/// The bytes each label has, for `SIZEOF`, as `CLabelTable` counts them.
#[derive(Default)]
struct Sizes {
    /// The labels asked about so far, kept from pass to pass. SjASMPlus
    /// counts no other.
    asked: RefCell<HashSet<String>>,
    /// The last size found for each, kept from pass to pass.
    found: HashMap<String, i64>,
    /// How far in the line is: two for each macro, file or module.
    level: i64,
    /// The labels being counted, each with its level and where it started.
    counting: Vec<(String, i64, i64)>,
}

struct Walk {
    /// The block `RELOCATE_START` opened, and the table.
    relocated: Relocated,
    profile: Profile,
    cpu: Cpu,
    set: &'static isa::InstructionSet,
    ext: Option<&'static isa::InstructionSet>,
    pass: u8,
    /// Every name defined so far, kept from pass to pass as SjASMPlus keeps
    /// its label table.
    symbols: HashMap<String, Symbol>,
    /// Each label the last pass gave another value: the one it had, and how
    /// many statements came before the line that moved it.
    moved: HashMap<String, (i64, usize)>,
    /// How many statements came before the line being applied.
    given: usize,
    /// Whether the statements so far say where the program's bytes start.
    started: bool,
    /// What the program calls its main file, as `__FILE__` gives it.
    root: String,
    /// What `__DATE__` and `__TIME__` give, which the caller supplies.
    timestamp: Option<Timestamp>,
    /// Every label whose value a line has read, defined or not, for
    /// `IFUSED`. A pass adds to what the ones before it found.
    used: RefCell<HashSet<String>>,
    /// The address, which SjASMPlus keeps in 16 bits. With a device it can
    /// also be $10000, just past the last byte, until the next is written.
    pc: i64,
    /// The file each path the runner opened is in the source map, which
    /// the root, `ROOT`, is not: it is file 0.
    files: Rc<RefCell<HashMap<String, FileId>>>,
    /// Each file's path in the source map, by the number there.
    paths: Rc<RefCell<HashMap<u32, String>>>,
    /// The file and line that first included each file.
    includes: Rc<RefCell<HashMap<u32, (FileId, u32)>>>,
    /// How many of the runner's files `includes` has been told of.
    noted_files: usize,
    /// The warnings SjASMPlus gives before its last pass only, as its
    /// `W_EARLY` ones, from the passes so far, in order.
    early: Vec<Warning>,
    /// Whether the caller writes the file SjASMPlus's `--raw` names. With no
    /// output file open, SjASMPlus has none for an `ORG` jump to skip bytes
    /// in, and does not warn of one.
    raw: bool,
    /// What `SIZEOF` knows.
    sizes: Sizes,
    /// The device open after the line in hand.
    open: Option<OpenDevice>,
    /// The page each of its slots starts with, if `DEFDEVICE` made it.
    first_pages: Option<Vec<usize>>,
    /// The devices `DEFDEVICE` made in the first pass.
    defined: Option<DefinedDevices>,
    /// The devices made this pass that are not open, by number.
    devices: HashMap<usize, Paging>,
    /// The number and RAMTOP of the device each `DEVICE` statement opens.
    opened: HashMap<usize, OpenedDevice>,
    /// Where the program starts, as `END` says, kept from pass to pass.
    end: Option<i64>,
    /// Whether `OUTPUT` has a file open.
    file_open: bool,
    /// Whether `TAPOUT` has a tape block open.
    tape_open: bool,
    /// The file `OUTPUT` last named.
    file_name: Option<String>,
    /// The file `BPLIST` named in the pass before the last, which the last
    /// fills.
    breakpoints: Option<Breakpoints>,
    /// The file `EXPORT` lists labels in, and what is in it.
    exports: Option<(String, String)>,
    /// Whether an Intel HEX file is open.
    hex_open: bool,
    /// What this pass has done with those files, each with how many
    /// statements were made by then.
    file_ops: Vec<(usize, FileOp)>,
    /// Lines where an `ORG` skips bytes only in the raw output.
    raw_gaps: HashSet<(u32, usize)>,
    /// The last pass's statements that fill a slot `MMU` gave `n`.
    paged_on: HashSet<usize>,
    /// The last pass's `SAVENEX OPEN` statements whose stack warning is
    /// silenced.
    quiet_stacks: HashSet<usize>,
    /// The warning switches the pass before left.
    switches: WarningSwitches,
    /// The slot the operation being applied filled, with the page now there.
    filled: Option<(usize, usize)>,
    /// Whether the line being applied is one.
    raw_gap: bool,
    /// How many warnings were given for such a jump.
    uncounted: usize,
    /// How many bytes this pass has written since a file or tape block last
    /// opened or closed. Any at all is what `DidWriteOutputByte` asks.
    emitted: u64,
    /// How many lines this pass has applied.
    lines: u64,
    /// The `DUP` indices set since the last line, which the engine is given
    /// before the next.
    indices: Vec<(String, i64)>,
    /// The warnings the walk itself has given for the line being applied.
    noted: Vec<Note>,
    /// The device set, if any, which keeps the address in its 64K.
    device: Option<Paging>,
    /// The address each `DISP` block, or label placed elsewhere, that is open
    /// goes back to, which moves on with the bytes. The first is where bytes
    /// go.
    displaced: Vec<i64>,
    /// The page the open `DISP` block says it is in.
    displaced_page: Option<i64>,
    /// The page `EQU value,page` gives the label of the line being applied.
    label_page: Option<i64>,
    /// Whether the address has gone past $FFFF since it was last below,
    /// which SjASMPlus warns of once each time.
    past_limit: bool,
    /// The same of where a `DISP` block's bytes go.
    past_physical: bool,
    /// The device a pass that ran one `DEVICE` line only sets before the
    /// next begins, with the device's description from that line.
    global: Option<(GlobalDevice, Box<Operation>)>,
    /// This pass's first `DEVICE` operation.
    first_device: Option<Operation>,
    /// The warnings SjASMPlus gives once an assembly already given.
    once: HashSet<String>,
    /// Each file and line where a warning is an error, under
    /// `OPT --syntax=w`.
    strict: HashSet<(u32, usize)>,
    /// The names the last pass defined in a `DISP` block with a page.
    pages: HashMap<String, u16>,
    /// The labels the last pass put past their address, and how far.
    offsets: HashMap<String, i64>,
    /// How far past its address, or its value, the line's label is.
    label_offset: i64,
    /// Where the runner looks for an `INCLUDE` that is not beside the file
    /// that asks for it.
    search: Vec<String>,
    /// What the runner says the names in the expression it asks for next
    /// are read under.
    names: Option<Names>,
    /// The Lua interpreter, made at the first block that runs and kept from
    /// pass to pass, as SjASMPlus keeps its own.
    #[cfg(feature = "lua")]
    lua: Option<crate::dialects::sjasmplus_lua::Runtime>,
    /// Whether anything has asked what is in memory, kept from pass to pass.
    reads_memory: Cell<bool>,
    /// While a script gives a line, where the script gave it, and the most
    /// bytes the line may make.
    #[cfg(feature = "lua")]
    giving: Option<(Span, usize)>,
    /// The labels scripts have defined with `sj.insert_label`.
    #[cfg(feature = "lua")]
    inserted: std::collections::BTreeSet<String>,
}

/// A warning the walk gives about a line itself.
enum Note {
    /// One with a name, which the line's `-ok` comment may silence.
    Named(lower::Warning),
    /// One SjASMPlus gives without a name, as worded.
    Text(String),
}

impl Walk {
    /// The defines a pass starts with. SjASMPlus fixes `__DATE__` and
    /// `__TIME__` once for the whole run.
    fn predefined(&self) -> Defines {
        let mut defines = Defines::predefined(
            u32::from(self.pass),
            0,
            u32::try_from(self.early.len()).unwrap_or(u32::MAX),
        );
        if let Some(timestamp) = self.timestamp {
            defines.define("__DATE__", &format!("\"{}\"", timestamp.date()));
            defines.define("__TIME__", &format!("\"{}\"", timestamp.time()));
        }
        defines
    }

    fn new(z80n: bool, raw: bool) -> Self {
        let profile = if z80n {
            Profile::SJASMPLUS_1_24_0.with_zxnext()
        } else {
            Profile::SJASMPLUS_1_24_0
        };
        Self {
            relocated: Relocated::default(),
            profile,
            cpu: if z80n { Cpu::Z80N } else { Cpu::Z80 },
            set: &isa::z80::SET,
            ext: Some(&isa::z80::NEXT),
            pass: 1,
            root: ROOT.to_owned(),
            timestamp: None,
            symbols: HashMap::new(),
            used: RefCell::default(),
            moved: HashMap::new(),
            given: 0,
            started: false,
            pc: 0,
            files: Rc::default(),
            paths: Rc::default(),
            includes: Rc::default(),
            noted_files: 1,
            early: Vec::new(),
            raw,
            sizes: Sizes::default(),
            open: None,
            devices: HashMap::new(),
            opened: HashMap::new(),
            end: None,
            file_open: false,
            tape_open: false,
            file_name: None,
            breakpoints: None,
            exports: None,
            hex_open: false,
            file_ops: Vec::new(),
            raw_gaps: HashSet::new(),
            paged_on: HashSet::new(),
            quiet_stacks: HashSet::new(),
            switches: WarningSwitches::default(),
            filled: None,
            raw_gap: false,
            uncounted: 0,
            emitted: 0,
            lines: 0,
            indices: Vec::new(),
            noted: Vec::new(),
            device: None,
            displaced: Vec::new(),
            displaced_page: None,
            label_page: None,
            past_limit: false,
            past_physical: false,
            global: None,
            first_pages: None,
            defined: None,
            first_device: None,
            once: HashSet::new(),
            strict: HashSet::new(),
            pages: HashMap::new(),
            offsets: HashMap::new(),
            label_offset: 0,
            search: Vec::new(),
            names: None,
            #[cfg(feature = "lua")]
            lua: None,
            reads_memory: Cell::new(false),
            #[cfg(feature = "lua")]
            giving: None,
            #[cfg(feature = "lua")]
            inserted: Default::default(),
        }
    }

    /// The three passes; the last one's statements are the program.
    fn run(
        mut self,
        source: &str,
        load: Load<'_>,
        binaries: Binaries<'_>,
    ) -> Result<Walked, AsmError> {
        let mut out = (Vec::new(), Vec::new());
        for pass in 1..=PASSES {
            self.pass = pass;
            let last = pass == PASSES;
            self.pass_over(source, &mut *load, &mut *binaries, last.then_some(&mut out))?;
        }
        if let Some(breakpoints) = self.breakpoints.take() {
            let (name, bytes) = breakpoints.finish();
            let op = FileOp::Breakpoints { name, bytes };
            self.file_ops.push((out.0.len(), op));
        }
        if let Some((name, text)) = self.exports.take() {
            let bytes = text.into_bytes();
            let op = FileOp::Exports { name, bytes };
            self.file_ops.push((out.0.len(), op));
        }
        if self.hex_open {
            let start = self.end.map(|end| end as u16);
            self.file_ops
                .push((out.0.len(), FileOp::CloseHex { start }));
        }
        self.keep_moved(&mut out.0);
        #[cfg(feature = "lua")]
        self.keep_inserted(&mut out.0);
        // The early warnings were shown first, in the passes before.
        let mut warnings = std::mem::take(&mut self.early);
        warnings.append(&mut out.1);
        let settled = Settled {
            strict: std::mem::take(&mut self.strict),
            pages: std::mem::take(&mut self.pages),
            offsets: std::mem::take(&mut self.offsets),
            files: std::mem::take(&mut self.file_ops),
            raw_gaps: std::mem::take(&mut self.raw_gaps),
            paged_on: std::mem::take(&mut self.paged_on),
            quiet_stacks: std::mem::take(&mut self.quiet_stacks),
            devices: std::mem::take(&mut self.opened),
        };
        Ok((out.0, warnings, settled))
    }

    /// Gives each line above a label that moved in the last pass the value the
    /// label had before, which is what SjASMPlus had read there.
    fn keep_moved(&mut self, statements: &mut [Statement]) {
        let moved = std::mem::take(&mut self.moved);
        if moved.is_empty() {
            return;
        }
        for (index, statement) in statements.iter_mut().enumerate() {
            if let Some(op) = statement.op.take() {
                let op = crate::ast::map_syms(op, &mut |name| match moved.get(&name) {
                    Some(&(value, before)) if index < before => Expr::Num(value),
                    _ => Expr::Sym(name),
                });
                statement.op = Some(op);
            }
        }
    }

    /// Puts a label a script defined only in an earlier pass before the last
    /// pass's statements, whose names the engine looks up.
    #[cfg(feature = "lua")]
    fn keep_inserted(&mut self, statements: &mut Vec<Statement>) {
        let at = Span::in_file(FileId(0), 0, 0);
        let kept = self.inserted.iter().filter_map(|name| {
            let symbol = self.symbols.get(name)?;
            (symbol.pass != PASSES).then(|| {
                let value = Operation::Equ(Expr::Num(symbol.value));
                statement(&at, Some(name.clone()), Some(value))
            })
        });
        let before = statements.len();
        statements.splice(0..0, kept);
        for (at, _) in &mut self.file_ops {
            *at += statements.len() - before;
        }
        for places in [&mut self.paged_on, &mut self.quiet_stacks] {
            *places = std::mem::take(places)
                .into_iter()
                .map(|at| at + statements.len() - before)
                .collect();
        }
        let opened = std::mem::take(&mut self.opened);
        self.opened = opened
            .into_iter()
            .map(|(at, device)| (at + statements.len() - before, device))
            .collect();
    }

    fn last(&self) -> bool {
        self.pass == PASSES
    }

    /// One pass over `source`. `out` collects the statements on the last.
    fn pass_over(
        &mut self,
        source: &str,
        load: Load<'_>,
        binaries: Binaries<'_>,
        mut out: Option<&mut Output>,
    ) -> Result<(), AsmError> {
        self.pc = 0;
        self.filled = None;
        self.emitted = 0;
        self.file_open = false;
        self.tape_open = false;
        self.lines = 0;
        self.relocated.begin();
        self.device = None;
        self.devices.clear();
        self.sizes.level = 0;
        self.sizes.counting.clear();
        self.displaced.clear();
        self.displaced_page = None;
        self.past_limit = false;
        self.past_physical = false;
        let mut runner = Runner::new(
            &self.root,
            source,
            self.search.clone(),
            load,
            self.profile,
            self.predefined(),
        )
        .map_err(|error| AsmError::new(0, error.to_string()))?;
        self.first_device = None;
        self.once.clear();
        self.started = false;
        if let Some(devices) = self.defined.clone() {
            runner.set_defined_devices(devices);
        }
        runner.set_warning_switches(self.switches);
        // A lone `DEVICE` in the pass before sets the device before this
        // one begins, so every line is assembled for it.
        if let Some((device, op)) = self.global.take() {
            runner.set_global_device(device);
            self.first_pages = runner.first_pages().map(<[usize]>::to_vec);
            if let Operation::Device(spec) = &*op {
                let ramtop = runner.open_device().map_or(0, |open| open.ramtop);
                self.device = spec
                    .as_ref()
                    .map(|spec| self.opened_device(spec, 0, ramtop));
            }
            if let Some((statements, _)) = out.as_deref_mut() {
                let ramtop = runner.open_device().map_or(0, |open| open.ramtop);
                self.opened
                    .insert(statements.len(), self.opening(0, ramtop));
                statements.push(statement(&Span::in_file(FileId(0), 0, 0), None, Some(*op)));
            }
        }
        self.run_lines(&mut runner, binaries, &mut out)?;
        if let Some((_, at)) = self.relocated.block.take() {
            let missing = "Missing end of relocation block started here";
            return Err(AsmError::at(at, missing.to_owned()));
        }
        self.defined = Some(runner.defined_devices());
        self.switches = runner.warning_switches();
        self.global = runner
            .global_device()
            .zip(self.first_device.take().map(Box::new));
        Ok(())
    }

    /// Runs and applies lines until `runner` has no more: the end of the
    /// pass, or of a line a Lua script gave.
    fn run_lines<L>(
        &mut self,
        runner: &mut Runner<L>,
        binaries: Binaries<'_>,
        out: &mut Option<&mut Output>,
    ) -> Result<(), AsmError>
    where
        L: FnMut(&str) -> Option<String>,
    {
        let mut before = None;
        let mut counted = self.early.len();
        loop {
            // `__WARNINGS__` counts those given so far. The one for a raw
            // file is left out, as SjASMPlus gives it only with `--raw`.
            let given = out.as_deref().map_or(0, |(_, warnings)| warnings.len());
            let count = (self.early.len() + given).saturating_sub(self.uncounted);
            if self.last() && count != std::mem::replace(&mut counted, count) {
                runner.set_warning_count(u32::try_from(count).unwrap_or(u32::MAX));
            }
            let line = runner.next_line(self);
            self.open = runner.open_device();
            self.first_pages = runner.first_pages().map(<[usize]>::to_vec);
            self.note_includes(runner);
            self.check(runner)
                .map_err(|error| self.cycle(runner, error))?;
            // The runner's warnings, for what it read to reach this line,
            // come before the line's own. An early one is kept from the
            // passes before the last, any other from the last.
            let strict = runner.warnings_are_errors();
            for (at, given) in runner.take_warnings() {
                let last = self.last();
                if given.is_early() == last {
                    continue;
                }
                let span = at.map(|at| locate(runner, &self.files.borrow(), at));
                let mut warning = Warning::new(
                    span.as_ref().map_or(0, |span| span.line as usize),
                    given.message(),
                );
                let span = span.or_else(|| self.given_at());
                if let Some(span) = span {
                    warning.line = span.line as usize;
                    warning.file = span.file;
                }
                if strict {
                    self.strict.insert((warning.file.0, warning.line));
                }
                match out.as_deref_mut() {
                    Some((_, warnings)) if last => warnings.push(warning),
                    _ => self.early.push(warning),
                }
            }
            for mark in runner.take_size_marks(line.is_none()) {
                self.size_mark(mark);
            }
            // A warning a mark gives is about the line before it.
            for note in std::mem::take(&mut self.noted) {
                if let (Note::Text(text), Some((_, warnings)), Some((line, file))) =
                    (note, out.as_deref_mut(), before)
                {
                    let mut warning = Warning::new(line, text);
                    warning.file = file;
                    warnings.push(warning);
                }
            }
            let Some(line) = line else {
                return Ok(());
            };
            self.lines += 1;
            self.given = out.as_deref().map_or(0, |(statements, _)| statements.len());
            let mut at = place(runner, &self.files.borrow(), &line);
            // No file holds a line a script gave: it is where the script is.
            if at.line == 0
                && let Some(given) = self.given_at()
            {
                at = given;
            }
            before = Some((at.line as usize, at.file));
            let indices = std::mem::take(&mut self.indices);
            if let Some((statements, _)) = out.as_deref_mut() {
                statements.extend(indices.into_iter().map(|(name, value)| {
                    statement(&at, Some(name), Some(Operation::Set(Expr::Num(value))))
                }));
            }
            if self.last() && line.warnings_are_errors() {
                self.strict.insert((at.file.0, at.line as usize));
            }
            #[cfg(feature = "lua")]
            if let Some(block) = line.lua() {
                // A script may read memory in the last pass only.
                self.reads_memory.set(true);
                self.run_lua(&line, block, &at, runner, &mut *binaries, out)?;
                continue;
            }
            // The file being read, which a macro's body may not be in.
            let reading = at
                .expansion_frames
                .last()
                .map_or(at.file, |frame| frame.invoked_at.file);
            let mut binary = |name: &str| binaries(name, reading);
            // `EQU` and the like read their value, then define the label.
            let sized = lower::label_size(&line);
            let (after, before) = sized
                .into_iter()
                .partition::<Vec<_>, _>(|label| label.size == Size::None);
            before.iter().for_each(|label| self.count_label(label));
            let mut lowered = lower::line(&line, &self.profile, self.cpu, self, &mut binary)
                .map_err(|diagnostic| {
                    let span = syntax::Span::new(line.text(), diagnostic.range());
                    let mut error =
                        refusal(locate(runner, &self.files.borrow(), span), &diagnostic);
                    if let Some(span) = error.span.as_mut() {
                        span.expansion_frames = frames(runner, &self.files.borrow(), &line);
                    }
                    error
                })?;
            if lowered.scope.is_some() || lowered.definition.is_some() || lowered.message.is_some()
            {
                return Err(AsmError::at(
                    at,
                    format!("this line is not supported here: {NOT_YET}"),
                )
                .with_code(crate::contract::Code::UnsupportedFeature));
            }
            after.iter().for_each(|label| self.count_label(label));
            for item in &mut lowered.items {
                self.name_map(item.op.as_mut(), reading);
            }
            // `checkLowMemory` gives nothing in a relocated block.
            if self.relocated.block.is_some() {
                lowered
                    .warned
                    .retain(|warning| !matches!(warning, lower::Warning::LowMemory(_)));
            }
            // SjASMPlus warns of a label named as an operator when it first
            // defines it, so under the switches the first pass had by then.
            let (keywords, warned) = std::mem::take(&mut lowered.warned)
                .into_iter()
                .partition(|warning| matches!(warning, lower::Warning::OpKeyword(_)));
            lowered.warned = warned;
            let keywords: Vec<lower::Warning> = keywords;
            if self.pass == 1 {
                for keyword in keywords {
                    let message = keyword.message();
                    if self.early.iter().any(|given| given.message == message) {
                        continue;
                    }
                    let mut warning = Warning::new(at.line as usize, message);
                    warning.file = at.file;
                    if line.warnings_are_errors() {
                        self.strict.insert((at.file.0, at.line as usize));
                    }
                    self.early.push(warning);
                }
            }
            let rewinds = lowered.warned.contains(&lower::Warning::NegativeBlock);
            // A warning SjASMPlus gives once an assembly is kept the first
            // time only.
            let repeated: Vec<String> = lowered
                .warned
                .iter()
                .filter(|warning| warning.is_once())
                .map(|warning| warning.message())
                .filter(|message| !self.once.insert(message.clone()))
                .collect();
            let messages: Vec<String> = lowered
                .warnings()
                .filter(|message| !repeated.contains(message))
                .collect();
            // `ORG address,page` warns when the slot the page goes in does
            // not hold the address.
            let paged_org = matches!(
                lowered.items.last().and_then(|item| item.op.as_ref()),
                Some(Operation::DevicePage(_))
            ) && lowered
                .items
                .iter()
                .any(|item| matches!(item.op, Some(Operation::Org(_))));
            let refuse = |message| AsmError::at(at.clone(), message);
            self.check_fixed(&lowered.fixed);
            if let Some(address) = &lowered.displaces
                && self.moves(address) != Moves::No
            {
                return Err(refuse(
                    "Relocation makes one of the expressions unstable, use non-relocatable values \
                     only"
                        .to_owned(),
                ));
            }
            if let Some(Relocation::Table { subtract }) = lowered.relocation {
                let table = self.relocation_table(subtract);
                for item in &mut lowered.items {
                    item.op = Some(Operation::Words(table.clone()));
                }
            }
            let mut moving = lowered.moving.iter().copied().peekable();
            for (number, item) in lowered.items.into_iter().enumerate() {
                let moved = moving.next_if(|&(at, _)| at == number);
                if let Some(op) = &item.op {
                    match moved {
                        Some((_, moved)) => self.record_default(op, moved),
                        None => self.record_moves(op).map_err(refuse)?,
                    }
                }
                if let Some(Operation::Entry(end)) = &item.op {
                    self.end = self.read(end).ok();
                }
                let before = self.pc;
                // A program that reads memory back has each line's bytes put
                // there as it goes.
                let remembered = match (&item.op, &self.device) {
                    (
                        Some(op),
                        Some(Paging {
                            memory: Some(_),
                            slots,
                            ..
                        }),
                    ) => self
                        .bytes_of(op)
                        .map(|bytes| (self.physical(), slots.clone(), bytes)),
                    _ => None,
                };
                self.label_page = lowered.label_page;
                self.label_offset = lowered.label_offset;
                let value = match item.op.as_ref() {
                    // A negative `BLOCK` moves the address back with none of
                    // `ORG`'s warnings.
                    Some(Operation::Org(Expr::Num(address))) if rewinds => {
                        for back in &mut self.displaced {
                            *back += address - self.pc;
                        }
                        self.pc = *address;
                        None
                    }
                    op => self
                        .apply(item.label.as_deref(), op)
                        .map_err(|message| AsmError::at(at.clone(), message))?,
                };
                self.label_offset = 0;
                let rounded = lowered.wraps.contains(&number) && self.round_address();
                if let Some((address, slots, bytes)) = remembered
                    && let Some(Paging {
                        memory: Some(memory),
                        ..
                    }) = &mut self.device
                {
                    // The engine refuses bytes that do not fit.
                    let _ = memory.write_mapped(&slots, address, &bytes, self.filled.is_some());
                }
                if matches!(item.op, Some(Operation::PseudoPc(_))) {
                    self.displaced_page = lowered
                        .displaced_page
                        .or(self.displaced_page.filter(|_| !self.displaced.is_empty()));
                }
                if let Some((statements, _)) = out.as_deref_mut() {
                    // The engine reads an `EQU` or `DEFL` value where it
                    // stands, so one defined from a name further on would
                    // fail there. The walk has SjASMPlus's value, so the
                    // engine is given it.
                    let op = match (item.op, value) {
                        (Some(Operation::Equ(_)), Some(value)) => {
                            Some(Operation::Equ(Expr::Num(value)))
                        }
                        (Some(Operation::Set(_)), Some(value)) => {
                            Some(Operation::Set(Expr::Num(value)))
                        }
                        // So would an address given to a block or a structure.
                        (Some(Operation::PseudoPc(Some(_))), _) => {
                            Some(Operation::PseudoPc(Some(Expr::Num(self.pc))))
                        }
                        (op, _) => op,
                    };
                    // The engine's `ORG` moves the output, which in a `DISP`
                    // block stays where it is unless a negative `BLOCK` took
                    // it back.
                    if let (Some(Operation::Org(_)), Some(&back)) = (&op, self.displaced.first()) {
                        let displace = |to| statement(&at, None, Some(Operation::PseudoPc(to)));
                        statements.push(displace(None));
                        if rewinds {
                            let org = Operation::Org(Expr::Num(back));
                            statements.push(statement(&at, None, Some(org)));
                        }
                        statements.push(displace(Some(Expr::Num(self.pc))));
                        continue;
                    }
                    let wrapped = !self.displaced.is_empty()
                        && matches!(&op, Some(op) if !matches!(op, Operation::PseudoPc(_)))
                        && self.pc < before;
                    // SjASMPlus starts at address 0. The engine would take the
                    // first `ORG` for the bytes above it too.
                    if !self.started
                        && let Some(op) = &op
                    {
                        self.started = matches!(op, Operation::Org(_));
                        if fills(op) || matches!(op, Operation::PseudoPc(Some(_))) {
                            self.started = true;
                            let start = Operation::Org(Expr::Num(before));
                            statements.push(statement(&at, None, Some(start)));
                        }
                    }
                    let filled = self.filled.take();
                    if filled.is_some() {
                        self.paged_on.insert(statements.len());
                    }
                    if matches!(op, Some(Operation::SaveNex(_)))
                        && line.silences(&lower::Warning::NexStack)
                    {
                        self.quiet_stacks.insert(statements.len());
                    }
                    if let (Some(Operation::Device(Some(_))), Some(open)) = (&op, self.open) {
                        let device = self.opening(open.number, open.ramtop);
                        self.opened.insert(statements.len(), device);
                    }
                    statements.push(statement(&at, item.label, op));
                    // A slot filled under `MMU`'s `n` has its next page, and
                    // the address is back at its start.
                    if let Some((slot, page)) = filled {
                        let ops = self.mapped(slot, page).into_iter().chain(self.placed_at());
                        statements.extend(ops.map(|op| statement(&at, None, Some(op))));
                        continue;
                    }
                    if rounded {
                        let ops = self.placed_at().into_iter();
                        statements.extend(ops.map(|op| statement(&at, None, Some(op))));
                        continue;
                    }
                    // A `DISP` block's address goes back to 0 past $FFFF.
                    if wrapped {
                        statements.push(statement(&at, None, Some(Operation::PseudoPc(None))));
                        let to = Operation::PseudoPc(Some(Expr::Num(self.pc)));
                        statements.push(statement(&at, None, Some(to)));
                    }
                }
            }
            if std::mem::take(&mut self.raw_gap) {
                self.uncounted += 1;
                self.raw_gaps.insert((at.file.0, at.line as usize));
            }
            if paged_org
                && self.last()
                && let Some(device) = &self.device
            {
                let size = device.spec.slot_size as i64;
                let start = device.current as i64 * size;
                let end = start + size - 1;
                if !(start..=end).contains(&self.pc) {
                    self.noted.push(Note::Named(lower::Warning::OrgPage {
                        address: self.pc,
                        slot: device.current,
                        start,
                        end,
                    }));
                }
            }
            self.record_unstable();
            // The line's own label is outside its `DISP` block.
            if lowered.displaces.is_some() {
                self.relocated.leave();
                self.relocated.displace();
            }
            if let Some(relocation) = lowered.relocation {
                self.relocate(relocation, &at).map_err(refuse)?;
                if let Some(count) = self.relocation_count() {
                    for (name, value) in [("relocate_count", count), ("relocate_size", count * 2)] {
                        self.define(name, value, Kind::Defl).map_err(refuse)?;
                        if let Some((statements, _)) = out.as_deref_mut() {
                            let set = Operation::Set(Expr::Num(value));
                            statements.push(statement(&at, Some(name.to_owned()), Some(set)));
                        }
                    }
                }
            }
            if let Some(mapping) = &lowered.mapping {
                self.map_slots(mapping);
                if let Some((statements, _)) = out.as_deref_mut() {
                    let pages = (mapping.page..).zip(mapping.first..=mapping.last);
                    for (page, slot) in pages {
                        let ops = self.mapped(slot as usize, page as usize);
                        statements.extend(ops.into_iter().map(|op| statement(&at, None, Some(op))));
                    }
                    // This gives the address, which `MMU` may have moved.
                    self.started = true;
                    let ops = self.placed_at();
                    statements.extend(ops.into_iter().map(|op| statement(&at, None, Some(op))));
                }
            }
            if let Some(command) = &lowered.file {
                if matches!(command, FileCommand::Export { .. }) {
                    self.name_exports(&at);
                }
                let quiet = line.silences(&match command {
                    FileCommand::TrDos { .. } => lower::Warning::TrDosDuplicate(String::new()),
                    _ => lower::Warning::SnapshotOverwrites,
                });
                let op = self
                    .file_op(command, quiet)
                    .map_err(|message| AsmError::at(at.clone(), message))?;
                if let Some((statements, _)) = out.as_deref_mut() {
                    // A statement of its own gives the engine the line to name.
                    self.file_ops.push((statements.len(), op));
                    statements.push(statement(&at, None, None));
                }
            }
            // The walk's own warnings follow lowering's, unless the line's
            // comment silences them.
            let noted: Vec<String> = std::mem::take(&mut self.noted)
                .into_iter()
                .filter_map(|note| match note {
                    Note::Named(warning) => (!line.silences(&warning)).then(|| warning.message()),
                    Note::Text(text) => Some(text),
                })
                .collect();
            let messages = messages.into_iter().chain(noted);
            if let Some((_, warnings)) = out.as_deref_mut() {
                for message in messages {
                    let mut warning = Warning::new(at.line as usize, message);
                    warning.file = at.file;
                    warnings.push(warning);
                }
            }
        }
    }

    /// Records where each file the runner has opened was included.
    fn note_includes<L>(&mut self, runner: &Runner<L>)
    where
        L: FnMut(&str) -> Option<String>,
    {
        if self.pass != 1 {
            return;
        }
        let files = self.files.borrow();
        for file in self.noted_files..runner.file_count() {
            let Some(file) = u32::try_from(file).ok().map(syntax::FileId::new) else {
                return;
            };
            let id = runner.path(file).and_then(|path| files.get(path));
            if let (Some(&id), Some(at)) = (id, runner.included_at(file)) {
                let at = in_file(runner, &files, at);
                self.includes
                    .borrow_mut()
                    .entry(id.0)
                    .or_insert((at.file, at.line));
            }
        }
        self.noted_files = runner.file_count();
    }

    /// Gives the error for includes nested too deep the files that include
    /// each other, if some do. SjASMPlus says only that they are too deep.
    fn cycle<L>(&self, runner: &Runner<L>, mut error: AsmError) -> AsmError
    where
        L: FnMut(&str) -> Option<String>,
    {
        if !error.message.starts_with("includes nest more than") {
            return error;
        }
        let files = self.files.borrow();
        let paths = self.paths.borrow();
        // The deepest file is the last opened; each was asked for by the one
        // before.
        let mut stack = Vec::new();
        let mut file = u32::try_from(runner.file_count().saturating_sub(1)).ok();
        while let Some(number) = file {
            let number = syntax::FileId::new(number);
            let id = runner.path(number).and_then(|path| files.get(path));
            stack.push(id.copied().unwrap_or(FileId(0)));
            file = runner.included_at(number).map(|at| at.file.get());
        }
        stack.reverse();
        let again = (1..stack.len()).find(|&at| stack[..at].contains(&stack[at]));
        if let Some(again) = again {
            let names: Vec<&str> = stack[..=again]
                .iter()
                .map(|id| paths.get(&id.0).map_or("?", String::as_str))
                .collect();
            error.message = format!("include cycle: {}", names.join(" -> "));
        }
        error
    }

    /// Names a `CSPECTMAP` written with no name after the file `reading`, as
    /// SjASMPlus does, without its folder.
    fn name_map(&self, op: Option<&mut Operation>, reading: FileId) {
        if let Some(Operation::SymbolMap { name, .. }) = op
            && name.is_empty()
        {
            let paths = self.paths.borrow();
            let path = paths.get(&reading.0).map_or("input.asm", String::as_str);
            let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
            *name = format!("{file}.map");
        }
    }

    /// Where the script giving the line being run is, if one is.
    fn given_at(&self) -> Option<Span> {
        #[cfg(feature = "lua")]
        return self.giving.as_ref().map(|(at, _)| at.clone());
        #[cfg(not(feature = "lua"))]
        None
    }

    /// Stops at the runner's first problem: SjASMPlus refuses the program.
    fn check<L>(&self, runner: &Runner<L>) -> Result<(), AsmError>
    where
        L: FnMut(&str) -> Option<String>,
    {
        let Some((text, diagnostic)) = runner.diagnostics().into_iter().next() else {
            return Ok(());
        };
        let span = syntax::Span::new(text, diagnostic.range());
        Err(refusal(
            locate(runner, &self.files.borrow(), span),
            &diagnostic,
        ))
    }

    /// Applies a statement to the symbols and the address. Returns the
    /// value an `EQU` or `DEFL` gave its name.
    fn apply(
        &mut self,
        label: Option<&str>,
        op: Option<&Operation>,
    ) -> Result<Option<i64>, String> {
        match op {
            Some(Operation::Equ(value)) => {
                let moves = self.moves(value);
                let value = self.read(value)? + self.label_offset;
                self.define(label.unwrap_or_default(), value, Kind::Fixed)?;
                self.moves_as(label, moves);
                Ok(Some(value))
            }
            Some(Operation::Set(value)) => {
                // Every pass after the first has a value for the name.
                if self.pass == 1 && self.forward(value) {
                    return Err("Forward reference".to_owned());
                }
                let moves = self.moves(value);
                let value = self.read(value)? + self.label_offset;
                self.define(label.unwrap_or_default(), value, Kind::Defl)?;
                self.moves_as(label, moves);
                Ok(Some(value))
            }
            Some(Operation::Org(address)) => {
                let address = self.read(address)? & 0xFFFF;
                if self.displaced.is_empty() {
                    self.stop_every_count(IN_PARENT);
                }
                // `dirORG` warns of a jump once bytes are in an open file.
                let open = self.file_open || self.tape_open;
                if self.last() && (self.raw || open) && self.emitted > 0 && address != self.pc {
                    self.raw_gap = !open;
                    self.noted
                        .push(Note::Named(lower::Warning::FileOrg(address - self.pc)));
                }
                if self.last() && !self.displaced.is_empty() {
                    self.noted.push(Note::Named(lower::Warning::DisplacedOrg));
                }
                self.pc = address;
                self.past_limit = false;
                self.write_afresh();
                Ok(None)
            }
            // A `DISP` block, or where a structure instance's label is
            // whatever the address of the line, then back.
            Some(Operation::PseudoPc(at)) => {
                match at {
                    Some(at) => {
                        self.relocated.place(self.moves(at));
                        let at = self.read(at)?;
                        self.displaced.push(std::mem::replace(&mut self.pc, at));
                    }
                    None => {
                        if self.displaced.len() == 1 {
                            self.relocated.end_displaced()?;
                        }
                        self.relocated.leave();
                        self.pc = self.displaced.pop().unwrap_or(self.pc);
                    }
                }
                Ok(None)
            }
            Some(Operation::Device(spec)) => {
                if let Some(label) = label {
                    self.define_here(label)?;
                }
                // One made before is as it was left.
                if let Some(left) = self.device.take() {
                    self.devices.insert(left.number, left);
                }
                let (number, ramtop) = self.open.map_or((0, 0), |open| (open.number, open.ramtop));
                self.device = spec.as_ref().map(|spec| {
                    let made = self.devices.remove(&number);
                    made.unwrap_or_else(|| self.opened_device(spec, number, ramtop))
                });
                self.write_afresh();
                if self.first_device.is_none() {
                    self.first_device = op.cloned();
                }
                Ok(None)
            }
            Some(Operation::DeviceSlot(slot)) => {
                if let Some(label) = label {
                    self.define_here(label)?;
                }
                let slot = usize::try_from(self.read(slot)?).ok();
                if let (Some(device), Some(slot)) = (&mut self.device, slot)
                    && slot < device.slots.len()
                {
                    device.current = slot;
                }
                Ok(None)
            }
            Some(Operation::DevicePage(page)) => {
                if let Some(label) = label {
                    self.define_here(label)?;
                }
                let page = usize::try_from(self.read(page)?).ok();
                if let (Some(device), Some(page)) = (&mut self.device, page)
                    && page < device.spec.pages
                {
                    device.slots[device.current] = page;
                }
                self.write_afresh();
                Ok(None)
            }
            _ => {
                if let Some(label) = label {
                    self.define_here(label)?;
                }
                let Some(op) = op else {
                    return Ok(None);
                };
                let next = next_pc(op, self.pc, self.set, self.ext, 1, 0)
                    .map_err(|error| error.message)?;
                self.emitted += u64::try_from(next - self.pc).unwrap_or(0);
                let from = self.displaced.first().copied();
                let start = from.unwrap_or(self.pc);
                let back_by = self.leave_slots(start, start + next - self.pc)?;
                for back in &mut self.displaced {
                    *back += next - self.pc - back_by;
                }
                let next = if from.is_some() { next } else { next - back_by };
                let by = if self.displaced.is_empty() {
                    "ORG"
                } else {
                    "DISP"
                };
                // Without a device SjASMPlus keeps counting past $FFFF,
                // warning once as it writes the first byte there. In a
                // `DISP` block the address goes back to 0, device or not.
                if self.device.is_some() && self.displaced.is_empty() {
                    self.pc = if next == 0x1_0000 {
                        next
                    } else {
                        next & 0xFFFF
                    };
                } else {
                    if next > 0x1_0000 && !self.past_limit {
                        self.past_limit = self.displaced.is_empty();
                        if self.last() {
                            let at = self.pc.max(0x1_0000);
                            self.noted
                                .push(Note::Text(format!("RAM limit exceeded 0x{at:X} by {by}")));
                        }
                    }
                    self.pc = if next > 0x1_0000 && !self.displaced.is_empty() {
                        if self.device.is_some() {
                            self.wrap_counts(self.physical() - (next - 0x1_0000));
                        }
                        next & 0xFFFF
                    } else {
                        next
                    };
                    // Where the bytes go has a limit of its own.
                    let past = self.displaced.first().is_some_and(|&to| to > 0x1_0000);
                    if let Some(from) = from.filter(|_| past && self.device.is_none())
                        && !std::mem::replace(&mut self.past_physical, true)
                        && self.last()
                    {
                        let at = from.max(0x1_0000);
                        self.noted
                            .push(Note::Text(format!("RAM limit exceeded 0x{at:X} by ORG")));
                    }
                }
                Ok(None)
            }
        }
    }

    /// Where the next byte goes, whatever address it is assembled for.
    fn physical(&self) -> i64 {
        self.displaced.first().copied().unwrap_or(self.pc)
    }

    /// Cuts the address to 16 bits, and where a `DISP` block's bytes go, as
    /// `EmitBlock` does with nothing to write. Gives whether either changed.
    fn round_address(&mut self) -> bool {
        let physical = self.displaced.first_mut();
        let mut changed = false;
        for address in physical.into_iter().chain([&mut self.pc]) {
            changed |= *address > 0xFFFF;
            *address &= 0xFFFF;
        }
        if changed {
            self.past_limit = false;
            self.past_physical = false;
            self.write_afresh();
        }
        changed
    }

    /// Notes that bytes go on from an address set outright.
    fn write_afresh(&mut self) {
        let address = self.physical();
        if let Some(device) = &mut self.device {
            device.write_from(address);
        }
    }

    /// Applies `MMU`'s rules to bytes from `start` up to `end`, which may
    /// leave the slot they are in, as `CDevice::CheckPage` does. Gives how far
    /// back the address after them goes.
    fn leave_slots(&mut self, start: i64, mut end: i64) -> Result<i64, String> {
        let last = self.last();
        let mut back_by = 0;
        let mut wrapped_at = None;
        let Some(device) = &mut self.device else {
            return Ok(0);
        };
        if end <= start {
            return Ok(0);
        }
        let size = device.spec.slot_size as i64;
        while device.writing < device.spec.slots {
            let slot = device.writing;
            let limit = (slot as i64 + 1) * size;
            if end < limit {
                break;
            }
            match device.past[slot] {
                // The next page is mapped as soon as this one is full.
                PastSlot::NextPage => {
                    let page = device.slots[slot] + 1;
                    if page >= device.spec.pages {
                        return Err(format!(
                            "No more memory pages to map next one into slot: {slot}"
                        ));
                    }
                    device.slots[slot] = page;
                    self.filled = Some((slot, page));
                    wrapped_at.get_or_insert(limit);
                    end -= size;
                    back_by += size;
                    continue;
                }
                _ if end == limit => break,
                PastSlot::Error if last => {
                    let at = start.max(limit);
                    return Err(format!("Write outside of memory slot: {at}"));
                }
                PastSlot::Warning if last => {
                    let text = "Write outside of memory slot".to_owned();
                    self.noted.push(Note::Text(text));
                }
                _ => {}
            }
            if slot + 1 == device.spec.slots {
                break;
            }
            device.writing += 1;
        }
        if let Some(end) = wrapped_at {
            self.wrap_counts(end);
        }
        Ok(back_by)
    }

    /// Maps the pages `MMU` asks for, and moves to its address.
    fn map_slots(&mut self, mapping: &Mapping) {
        let Some(device) = &mut self.device else {
            return;
        };
        for (page, slot) in (mapping.page..).zip(mapping.first..=mapping.last) {
            let (Ok(page), Ok(slot)) = (usize::try_from(page), usize::try_from(slot)) else {
                continue;
            };
            if slot < device.slots.len() && page < device.spec.pages {
                device.slots[slot] = page;
                device.past[slot] = mapping.past;
            }
        }
        match self.displaced.first_mut() {
            Some(physical) => *physical &= 0xFFFF,
            None => self.pc &= 0xFFFF,
        }
        if let Some(address) = mapping.address {
            self.stop_every_count(IN_PARENT);
            self.pc = address;
            if self.last() && !self.displaced.is_empty() {
                self.noted.push(Note::Named(lower::Warning::DisplacedOrg));
            }
        }
        self.write_afresh();
    }

    /// The open device, for the engine to open in its turn.
    fn opening(&self, number: usize, ramtop: i64) -> OpenedDevice {
        OpenedDevice {
            number,
            ramtop,
            first: self.first_pages.clone(),
        }
    }

    /// `spec` as `DEVICE` opens it for the first time, with its memory if
    /// this pass needs it.
    fn opened_device(&self, spec: &DeviceSpec, number: usize, ramtop: i64) -> Paging {
        let mut device = Paging::new(spec, number);
        if let Some(first) = &self.first_pages {
            device.slots.clone_from(first);
        }
        if self.last() && self.reads_memory.get() {
            let memory = DeviceMemory::new(spec.clone(), self.opening(number, ramtop));
            device.memory = Some(Box::new(memory));
        }
        device
    }

    /// The bytes `op` puts in memory from the current address, if it does.
    /// An error is the engine's to report.
    fn bytes_of(&self, op: &Operation) -> Option<Vec<u8>> {
        let writes = fills(op)
            && !matches!(op, Operation::Reserve(_))
            && !matches!(op, Operation::AlignTo { fill, .. } if fill.is_empty());
        if !writes {
            return None;
        }
        let op = crate::ast::map_syms(op.clone(), &mut |name| match self.symbols.get(&name) {
            Some(symbol) => Expr::Num(symbol.value),
            None => Expr::Sym(name),
        });
        let nowhere = Span::in_file(FileId(0), 0, 0);
        crate::engine::sjasmplus_bytes(vec![
            statement(&nowhere, None, Some(Operation::Org(Expr::Num(self.pc)))),
            statement(&nowhere, None, Some(op)),
        ])
    }

    /// The statements that map `page` into `slot` in the engine and leave
    /// `PAGE` changing the slot it did.
    fn mapped(&self, slot: usize, page: usize) -> Vec<Operation> {
        let current = self.device.as_ref().map_or(0, |device| device.current);
        let number = |value: usize| Expr::Num(value as i64);
        vec![
            Operation::DeviceSlot(number(slot)),
            Operation::DevicePage(number(page)),
            Operation::DeviceSlot(number(current)),
        ]
    }

    /// The statements that put the engine where the walk is: at an address,
    /// with bytes going elsewhere in a `DISP` block.
    fn placed_at(&self) -> Vec<Operation> {
        match self.displaced.first() {
            Some(&physical) => vec![
                Operation::PseudoPc(None),
                Operation::Org(Expr::Num(physical)),
                Operation::PseudoPc(Some(Expr::Num(self.pc))),
            ],
            None => vec![Operation::Org(Expr::Num(self.pc))],
        }
    }

    /// `SETBREAKPOINT` on the last pass.
    fn set_breakpoint(&mut self, address: i64, condition: Option<&str>) {
        let Some(breakpoints) = &mut self.breakpoints else {
            self.noted
                .push(Note::Named(lower::Warning::NoBreakpointFile));
            return;
        };
        let left_out = breakpoints.add((address & 0xFFFF) as u16, condition);
        if !(0..=0xFFFF).contains(&address) {
            self.noted.push(Note::Named(lower::Warning::Truncated {
                value: address,
                bits: 16,
            }));
        }
        self.noted
            .extend(left_out.map(|text| Note::Text(text.to_owned())));
    }

    /// Names the export file after the source file the program's first
    /// `EXPORT` is in, and warns that it did.
    fn name_exports(&mut self, at: &Span) {
        if self.exports.is_some() {
            return;
        }
        let path = self.paths.borrow().get(&at.file.0).cloned();
        let path = std::path::PathBuf::from(path.as_deref().unwrap_or("source"));
        let name = path.with_extension("exp");
        let name = name.file_name().unwrap_or_default().to_string_lossy();
        let message = lower::Warning::ExportFile(name.to_string()).message();
        let mut warning = Warning::new(at.line as usize, message);
        warning.file = at.file;
        self.early.push(warning);
        self.exports = Some((name.into_owned(), String::new()));
    }

    /// `command` with its values worked out, noting what is open after it.
    /// `quiet` is whether the line silences the warning only the engine can
    /// give: a snapshot's, or a TR-DOS disk's.
    fn file_op(&mut self, command: &FileCommand, quiet: bool) -> Result<FileOp, String> {
        Ok(match command {
            FileCommand::Open { name, mode } => {
                if name.is_some() {
                    self.file_name.clone_from(name);
                }
                // With no name yet, the root's own with `.out`.
                let name = self.file_name.get_or_insert_with(|| {
                    let paths = self.paths.borrow();
                    let root = paths.get(&0).map(std::path::Path::new);
                    let stem = root.and_then(|root| root.file_stem());
                    let stem = stem.map_or("source".into(), |stem| stem.to_string_lossy());
                    format!("{stem}.out")
                });
                let mode = match mode {
                    OpenMode::Rewind => Mode::Rewind,
                    OpenMode::Append => Mode::Append,
                    _ => Mode::Truncate,
                };
                self.file_open = true;
                self.emitted = 0;
                FileOp::Open {
                    name: name.clone(),
                    mode,
                }
            }
            FileCommand::Close => {
                if std::mem::take(&mut self.file_open) {
                    self.emitted = 0;
                }
                FileOp::Close
            }
            FileCommand::Size(size) => FileOp::Size(self.read(size)?),
            FileCommand::Seek { to, relative } => FileOp::Seek {
                to: self.read(to)?,
                relative: *relative,
            },
            FileCommand::OpenTape { name, flag } => {
                self.tape_open = true;
                self.emitted = 0;
                FileOp::OpenTape {
                    name: name.clone(),
                    flag: self.read(flag)? as u8,
                }
            }
            FileCommand::CloseTape => {
                if std::mem::take(&mut self.tape_open) {
                    self.emitted = 0;
                }
                FileOp::CloseTape
            }
            FileCommand::Snapshot { name, start } => {
                let given = start.as_ref().map(|start| self.read(start)).transpose()?;
                if given.is_some_and(|start| start < 0) {
                    return Err("[SAVESNA] Negative values are not allowed".to_owned());
                }
                if given.is_some() && self.end.is_some() {
                    self.noted.push(Note::Named(lower::Warning::SnapshotStart));
                }
                let start = given.or(self.end);
                if start.is_none() && self.last() {
                    return Err("[SAVESNA] No start address defined".to_owned());
                }
                if let Some(device) = &self.device
                    && device.spec.pages * device.spec.slot_size > 0x2_0000
                {
                    let partial = lower::Warning::SnapshotPartial(name.clone());
                    self.noted.push(Note::Named(partial));
                }
                // Saving may put the start address on the program's stack.
                if let Some(memory) = self.device.as_mut().and_then(|d| d.memory.as_mut()) {
                    memory
                        .snapshot(start.unwrap_or(0) as u16)
                        .map_err(|error| error.message)?;
                }
                FileOp::Snapshot {
                    name: name.clone(),
                    start: start.unwrap_or(0) as u16,
                    quiet,
                }
            }
            FileCommand::TapeMachine { name, start } => {
                let given = start.as_ref().map(|start| self.read(start)).transpose()?;
                let start = given.or(self.end);
                if self.last() {
                    match start {
                        None => return Err("[SAVETAP] Syntax error. No parameters".to_owned()),
                        Some(..0) => {
                            return Err("[SAVETAP] Negative values are not allowed".to_owned());
                        }
                        Some(_) => {}
                    }
                }
                FileOp::TapeMachine {
                    name: name.clone(),
                    start: start.unwrap_or(0) as u16,
                }
            }
            FileCommand::CpcSnapshot { name, start } => {
                let given = start.as_ref().map(|start| self.read(start)).transpose()?;
                if given.is_some_and(|start| start < 0) {
                    return Err("[SAVECPCSNA] Negative values are not allowed".to_owned());
                }
                if given.is_some() && self.end.is_some() {
                    self.noted
                        .push(Note::Named(lower::Warning::CpcSnapshotStart));
                }
                let start = given.or(self.end);
                if start.is_none() && self.last() {
                    return Err("[SAVECPCSNA] No start address defined".to_owned());
                }
                FileOp::CpcSnapshot {
                    name: name.clone(),
                    start: start.unwrap_or(0) as u16,
                }
            }
            FileCommand::Pages {
                name,
                page,
                offset,
                length,
            } => {
                let page = self.read(page)?;
                let offset = self.read(offset)?;
                let length = self.read(length)?;
                self.pages_saved(name, page, offset, length)?
            }
            FileCommand::Plus3Dos {
                name,
                start,
                length,
                file_type,
                param1,
                param2,
            } => {
                let start = self.read(start)?;
                let length = self.read(length)?;
                let given = |value: &Option<Expr>, or| {
                    value.as_ref().map_or(Ok(or), |value| self.read(value))
                };
                let fields = [given(file_type, 3)?, given(param1, -1)?, given(param2, -1)?];
                match plus3_saved(name, start, length, fields) {
                    Ok(op) => op,
                    // A value may not be known yet.
                    Err(_) if !self.last() => FileOp::Nothing,
                    Err(message) => return Err(message),
                }
            }
            FileCommand::Amsdos {
                name,
                start,
                length,
                entry,
                file_type,
            } => {
                let start = self.read(start)?;
                let length = self.read(length)?;
                let given = |value: &Option<Expr>, or| {
                    value.as_ref().map_or(Ok(or), |value| self.read(value))
                };
                let (entry, file_type) = (given(entry, 0)?, given(file_type, 2)?);
                self.amsdos_saved(name, start, length, entry, file_type)?
            }
            FileCommand::Hobeta {
                name,
                header,
                start,
                length,
            } => {
                let start = self.read(start)?;
                let length = length.as_ref().map_or(Ok(0), |length| self.read(length))?;
                if !self.last() {
                    return Ok(FileOp::Nothing);
                }
                let (header, length) = trdos::hobeta(header, start, length)?;
                FileOp::Hobeta {
                    name: name.clone(),
                    header,
                    start,
                    length,
                }
            }
            FileCommand::EmptyTrDos { name, label } => FileOp::EmptyTrDos {
                name: name.clone(),
                label: *label,
            },
            FileCommand::TrDos {
                disk,
                name,
                mode,
                start,
                length,
                autostart,
                program_length,
            } => {
                // The two that may be left out are out of range if so.
                let given =
                    |value: &Option<Expr>| value.as_ref().map_or(Ok(-1), |value| self.read(value));
                let span = [given(start)?, given(length)?];
                let basic = [given(autostart)?, given(program_length)?];
                match self.trdos_file(*name, *mode, span, basic)? {
                    Some(file) => FileOp::TrDos {
                        disk: disk.clone(),
                        file,
                        quiet,
                    },
                    None => FileOp::Nothing,
                }
            }
            FileCommand::Breakpoints { name, format } => {
                if self.pass + 1 == PASSES {
                    if self.breakpoints.is_some() {
                        return Err("breakpoints file was already opened".to_owned());
                    }
                    self.breakpoints = Some(Breakpoints::new(name.clone(), *format));
                }
                FileOp::Nothing
            }
            FileCommand::Breakpoint { address, condition } => {
                if self.last() {
                    let address = self.read(address)?;
                    self.set_breakpoint(address, condition.as_deref());
                }
                FileOp::Nothing
            }
            FileCommand::OpenHex { name } => {
                if self.last() && std::mem::replace(&mut self.hex_open, true) {
                    return Err(format!(
                        "HEX output is already active, can't open for file: {name}"
                    ));
                }
                FileOp::OpenHex { name: name.clone() }
            }
            FileCommand::CloseHex { start } => {
                if !self.last() {
                    return Ok(FileOp::Nothing);
                }
                let start = start.as_ref().map_or(Ok(0), |start| self.read(start))?;
                if !(-1..=0xFFFF).contains(&start) {
                    return Err(format!("[HEXEND] Invalid address: {start}"));
                }
                if !std::mem::take(&mut self.hex_open) {
                    return Err("[HEXEND] HEX output was not active".to_owned());
                }
                FileOp::CloseHex {
                    start: u16::try_from(start).ok(),
                }
            }
            FileCommand::Export { name, value } => {
                if self.last() {
                    let value = self.read(value)? as u32;
                    if let Some((_, text)) = &mut self.exports {
                        text.push_str(&format!("{name}: EQU 0x{value:08X}\n"));
                    }
                }
                FileOp::Nothing
            }
            FileCommand::EmptyTap { name } => FileOp::EmptyTap { name: name.clone() },
            FileCommand::Tap { name, block } => match self.tap_block(block)? {
                Some(block) => FileOp::Tap {
                    name: name.clone(),
                    block,
                },
                None => FileOp::Nothing,
            },
            FileCommand::CpcTape { name, tape } => match self.cpc_tape(tape)? {
                Some(tape) => FileOp::CpcTape {
                    name: name.clone(),
                    tape,
                },
                None => FileOp::Nothing,
            },
            // SjASMPlus does nothing for a `SAVENEX` line before its last pass.
            FileCommand::Nex(_) if !self.last() => FileOp::Nothing,
            FileCommand::Nex(step) => FileOp::Nex(self.nex_step(step)?),
            _ => return Err(format!("this line is not supported here: {NOT_YET}")),
        })
    }

    /// What `SAVENEX` adds to a ZX Spectrum Next program.
    fn nex_step(&self, step: &NexStep) -> Result<nex::Step, String> {
        let value = |value: &Expr| self.read(value);
        let or = |given: &Option<Expr>, other| given.as_ref().map_or(Ok(other), value);
        let values = |given: &[Expr]| given.iter().map(value).collect::<Result<Vec<_>, _>>();
        let place = |[page, offset]: &[Expr; 2]| Ok::<_, String>([value(page)?, value(offset)?]);
        // A page of -1 is SjASMPlus's own for a place that is not given.
        let or_none = |given: &Option<[Expr; 2]>| given.as_ref().map_or(Ok([-1, 0]), place);
        Ok(match step {
            NexStep::Config(given) => nex::Step::Config(values(given)?),
            NexStep::Config3(given) => nex::Step::Config3(values(given)?),
            NexStep::Bar(given) => nex::Step::Bar(values(given)?),
            NexStep::Banks(given) => nex::Step::Banks(values(given)?),
            NexStep::Copper(at) => nex::Step::Copper(place(at)?),
            NexStep::Close(files) => {
                nex::Step::Close(files.iter().map(|file| file.data.clone()).collect())
            }
            NexStep::Palette(palette) => nex::Step::Palette(match palette {
                NexPalette::None => nex::Palette::None,
                NexPalette::Default => nex::Palette::Default,
                NexPalette::Memory(at) => nex::Palette::Memory(place(at)?),
                NexPalette::Bmp(file) => nex::Palette::Bmp(file.name.clone(), file.data.clone()),
                _ => return Err(format!("this palette is not supported here: {NOT_YET}")),
            }),
            NexStep::Screen(screen) => nex::Step::Screen(match screen {
                NexScreen::Memory {
                    pixels,
                    data,
                    palette,
                } => nex::Screen::Memory {
                    pixels: match pixels {
                        NexPixels::Layer2 => nex::Pixels::Layer2,
                        NexPixels::Layer2x320 => nex::Pixels::Layer2x320,
                        NexPixels::Layer2x640 => nex::Pixels::Layer2x640,
                        NexPixels::LoRes => nex::Pixels::LoRes,
                        _ => return Err(format!("this screen is not supported here: {NOT_YET}")),
                    },
                    data: or_none(data)?,
                    palette: or_none(palette)?,
                },
                NexScreen::Ula => nex::Screen::Ula,
                NexScreen::HiColour => nex::Screen::HiColour,
                NexScreen::HiRes(colour) => nex::Screen::HiRes(or(colour, 0)?),
                NexScreen::Tilemap {
                    registers: [map, attribute, base, tiles],
                    store,
                } => nex::Screen::Tilemap {
                    registers: [value(map)?, value(attribute)?, value(base)?, value(tiles)?],
                    store: or(store, 1)?,
                },
                NexScreen::Bmp {
                    picture,
                    save_palette,
                    palette_offset,
                } => nex::Screen::Bmp {
                    name: picture.name.clone(),
                    data: picture.data.clone(),
                    save_palette: or(save_palette, 1)?,
                    palette_offset: or(palette_offset, -1)?,
                },
                _ => return Err(format!("this screen is not supported here: {NOT_YET}")),
            }),
            _ => return Err(format!("this command is not supported here: {NOT_YET}")),
        })
    }

    /// What `SAVETAP` adds to a tape. Values are settled only on the last
    /// pass.
    fn tap_block(&mut self, block: &TapBlock) -> Result<Option<tape::Saved>, String> {
        let last = self.last();
        let mut word = |value: &Expr| {
            let value = self.read(value)?;
            match u16::try_from(value) {
                Ok(value) => Ok(value),
                Err(_) if !last => Ok(0),
                Err(_) if value < 0 => Err("[SAVETAP] Negative values are not allowed".to_owned()),
                Err(_) => Err("[SAVETAP] Values higher than FFFFh are not allowed".to_owned()),
            }
        };
        let mut given = |value: &Option<Expr>| -> Result<Option<u16>, String> {
            value.as_ref().map(&mut word).transpose()
        };
        let start = given(&Some(block.start.clone()))?.unwrap_or_default();
        let length = tape::Saved::span(start, given(&block.length)?.unwrap_or_default());
        // A header has 16 bits for the length, which 64K does not fit.
        let short = length as u16;
        let header = |kind, name: &str, param1, param2| {
            tap::Header::new(kind, &tape::header_name(name), short, param1, param2)
        };
        let mut flag = tap::DATA_FLAG;
        let header = match &block.header {
            TapHeader::Basic {
                name,
                autostart,
                program_length,
            } => {
                let line = given(autostart)?.unwrap_or(0x8000);
                if last && line >= 0x4000 && line != 0x8000 {
                    return Err(format!("[SAVETAP] Autostart LINE out of range: {line}"));
                }
                let own = given(program_length)?.unwrap_or(short);
                Some(header(tap::HeaderKind::Program, name, line, own))
            }
            TapHeader::Array {
                name,
                characters,
                variable,
            } => {
                let letter = match given(variable)?.unwrap_or_default() {
                    0 => 1,
                    letter => letter & 0x1F,
                };
                if last && !(1..=26).contains(&letter) {
                    return Err("[SAVETAP] Variable name out of range".to_owned());
                }
                let (kind, base) = if *characters {
                    (tap::HeaderKind::CharacterArray, 0xC0)
                } else {
                    (tap::HeaderKind::NumberArray, 0x80)
                };
                Some(header(kind, name, (letter | base) << 8, 0x8000))
            }
            TapHeader::Code { name, load, last } => {
                let load = given(load)?.unwrap_or(start);
                let last = given(last)?.unwrap_or(0x8000);
                Some(header(tap::HeaderKind::Code, name, load, last))
            }
            TapHeader::None { flag: byte } => {
                if let Some(byte) = given(byte)? {
                    flag = match u8::try_from(byte) {
                        Ok(byte) => byte,
                        Err(_) if !last => 0,
                        Err(_) => return Err("[SAVETAP] Invalid flag byte".to_owned()),
                    };
                }
                None
            }
            _ => return Err(format!("this line is not supported here: {NOT_YET}")),
        };
        Ok(last.then_some(tape::Saved {
            header,
            flag,
            start,
            length,
        }))
    }

    /// `SAVETRD`'s file, from where it is and how long, and a BASIC
    /// program's first line and own length; -1 is not given. Values are
    /// settled only on the last pass.
    fn trdos_file(
        &mut self,
        name: TrDosName,
        mode: TrDosMode,
        [start, length]: [i64; 2],
        [autostart, program_length]: [i64; 2],
    ) -> Result<Option<trdos::File>, String> {
        if !self.last() {
            return Ok(None);
        }
        let wrong = |what: &str| Err(format!("zx.trdimage_add_file: {what}"));
        let basic = name.bytes[8] == b'B';
        if program_length != -1 {
            if !basic {
                return wrong("length without variables is for BASIC files only.");
            }
            if !(0..=length).contains(&program_length) {
                return wrong("length without variables is not in <0..length> range.");
            }
        }
        if !(0..=0xFFFF).contains(&start) {
            return wrong("start address must be in 0000..FFFF range");
        }
        if !(1..=0xFF00).contains(&length) {
            return wrong("length must be in 0001..FF00 range");
        }
        if start + length > 0x1_0000 {
            return wrong("provided start+length will run out of device memory");
        }
        let mut line = u16::try_from(autostart).ok();
        if autostart >= 0 && (!basic || autostart > 9999) {
            self.noted.push(Note::Named(lower::Warning::TrDosAutostart));
            line = None;
        }
        // The line a program starts at goes after it, in four bytes.
        let sectors = (length + if line.is_some() { 4 } else { 0 } + 255) / 256;
        let Ok(sectors) = u8::try_from(sectors) else {
            return wrong("sector length over 0xFF max");
        };
        let mut header = [0; 14];
        header[..11].copy_from_slice(&name.bytes);
        // A BASIC program has its whole length here, and then without its
        // variables; a file with a long extension has the rest of that.
        if basic {
            header[9..11].copy_from_slice(&(length as u16).to_le_bytes());
        } else if !name.long {
            header[9..11].copy_from_slice(&(start as u16).to_le_bytes());
        }
        let recorded = if program_length == -1 {
            length
        } else {
            program_length
        };
        header[11..13].copy_from_slice(&(recorded as u16).to_le_bytes());
        header[13] = sectors;
        Ok(Some(trdos::File {
            header,
            name_length: if name.long { 11 } else { 9 },
            mode,
            start: start as u16,
            length: length as u16,
            autostart: line,
        }))
    }

    /// `SAVECDT`. Values are settled only on the last pass.
    fn cpc_tape(&mut self, tape: &CpcTape) -> Result<Option<cdt::Tape>, String> {
        let end = self.end;
        let last = self.last();
        let mut read = |value: &Expr| self.read(value);
        let span = |start: i64, length: i64, syntax: &str| {
            if start < 0 || !(1..0x1_0000).contains(&length) || start + length > 0x1_0000 {
                return Err(format!("[SAVECDT] Invalid args. SAVECDT {syntax}"));
            }
            Ok((start as u16, length as u16))
        };
        let tape = match tape {
            CpcTape::Empty => cdt::Tape::Empty,
            CpcTape::Full {
                start,
                mode,
                colours,
            } => {
                let start = match start {
                    Some(start) => Some(read(start)?),
                    None => end,
                };
                let mode = mode.as_ref().map_or(Ok(0xFF), &mut read)?;
                let mut given = [0; 17];
                for (given, colour) in given.iter_mut().zip(colours) {
                    *given = read(colour)? as u8;
                }
                let [border, inks @ ..] = given;
                let (mode, border, inks) = match (mode, mode as u8) {
                    (0xFF, _) => cdt::Tape::ROM_SCREEN,
                    (_, mode @ 0..=2) => (mode, border, inks),
                    _ if !last => return Ok(None),
                    // SjASMPlus reads past the end of a table here, and
                    // writes a program BASIC can't run.
                    _ => return Err("[SAVECDT] FULL needs a screen mode of 0, 1 or 2".to_owned()),
                };
                cdt::Tape::Full {
                    start: start.filter(|start| *start >= 0).map(|start| start as u16),
                    mode,
                    border,
                    inks,
                }
            }
            CpcTape::Basic {
                name,
                start,
                length,
            } => {
                let (start, length) = (read(start)?, read(length)?);
                if !last {
                    return Ok(None);
                }
                let (start, length) =
                    span(start, length, "BASIC <cdtname>,<name>,<start>,<length>")?;
                cdt::Tape::Basic {
                    name: name.clone(),
                    start,
                    length,
                }
            }
            CpcTape::Code {
                name,
                start,
                length,
                entry,
            } => {
                let (start, length) = (read(start)?, read(length)?);
                let entry = entry.as_ref().map(&mut read).transpose()?;
                if !last {
                    return Ok(None);
                }
                let (start, length) = span(
                    start,
                    length,
                    "CODE <cdtname>,<name>,<start>,<length>[,<customstartaddress>]",
                )?;
                cdt::Tape::Code {
                    name: name.clone(),
                    start,
                    length,
                    entry: entry
                        .filter(|entry| *entry >= 0)
                        .map_or(start, |entry| entry as u16),
                }
            }
            CpcTape::Headless {
                start,
                length,
                sync,
                format,
            } => {
                let (start, length) = (read(start)?, read(length)?);
                let sync = sync.as_ref().map_or(Ok(0x16), &mut read)?;
                let format = format.as_ref().map_or(Ok(0), &mut read)?;
                if !last {
                    return Ok(None);
                }
                let (start, length) = span(
                    start,
                    length,
                    "HEADLESS <cdtname>,<start>,<length>[,<sync>[,<format>]]",
                )?;
                if !matches!(format, 0 | 1) {
                    return Err("[SAVECDT HEADLESS] invalid format flag. \
                                Expected 0 (AMSTRAD) or 1 (SPECTRUM)."
                        .to_owned());
                }
                cdt::Tape::Headless {
                    start,
                    length,
                    sync: sync as u8,
                    spectrum: format == 1,
                }
            }
            _ => return Err(format!("this line is not supported here: {NOT_YET}")),
        };
        Ok(Some(tape))
    }

    /// `SAVEAMSDOS`. Values are settled only on the last pass.
    fn amsdos_saved(
        &mut self,
        name: &str,
        start: i64,
        length: i64,
        entry: i64,
        file_type: i64,
    ) -> Result<FileOp, String> {
        if !self.last() {
            return Ok(FileOp::Nothing);
        }
        if start < 0 || length < 1 || start.saturating_add(length) > 0x1_0000 {
            return Err("[SAVEAMSDOS] [address, size] region outside of 64ki".to_owned());
        }
        // SjASMPlus makes any negative type this one, so as to warn of it.
        let file_type = if file_type < 0 { -0x1000 } else { file_type };
        for (value, bits) in [(entry, 16), (file_type, 8)] {
            if value < 0 || value >> bits != 0 {
                let cut = lower::Warning::Truncated { value, bits };
                self.noted.push(Note::Named(cut));
            }
        }
        Ok(FileOp::Amsdos {
            name: name.to_owned(),
            header: Header {
                file_type: file_type as u8,
                load: start as u16,
                length: length as u16,
                entry: entry as u16,
                ..Header::default()
            },
        })
    }

    /// `SAVEDEV`, whose rules SjASMPlus checks on the last pass only.
    fn pages_saved(
        &mut self,
        name: &str,
        page: i64,
        offset: i64,
        length: i64,
    ) -> Result<FileOp, String> {
        let Some(device) = self.device.as_ref().filter(|_| self.last()) else {
            return Ok(FileOp::Nothing);
        };
        let (pages, size) = (device.spec.pages as i64, device.spec.slot_size as i64);
        if !(0..pages).contains(&page) {
            return Err(format!("[SAVEDEV] page number is out of range: {page}"));
        }
        let start = (page * size).saturating_add(offset);
        if !(0..pages * size).contains(&start) {
            return Err(format!(
                "[SAVEDEV] calculated start address is out of range: {start}"
            ));
        }
        if length == 0 {
            self.noted.push(Note::Named(lower::Warning::SavesNothing));
            return Ok(FileOp::Nothing);
        }
        let end = start.saturating_add(length);
        if length < 0 || end > pages * size {
            return Err(format!(
                "[SAVEDEV] invalid end address (bad length?): {end}"
            ));
        }
        Ok(FileOp::Pages {
            name: name.to_owned(),
            start: start as usize,
            length: length as usize,
        })
    }

    /// A value: a name not defined yet reads as 0 before the last pass, and
    /// is an error in it.
    fn read(&self, expr: &Expr) -> Result<i64, String> {
        let divided = Cell::new(false);
        let expr = self.zero_divisions(expr, &divided);
        let value = self.read_as_is(&expr)?;
        // `ParseExpMul` makes a division by zero 0, and its error counts
        // only on the last pass, as `Error`'s does by default.
        if divided.get() && self.last() {
            return Err("Division by zero".to_owned());
        }
        Ok(value)
    }

    /// Evaluates `expr` as it stands: a name not defined yet is 0 before the
    /// last pass.
    fn read_as_is(&self, expr: &Expr) -> Result<i64, String> {
        let missing = RefCell::new(None);
        let resolve = |name: &str| match self.symbols.get(name) {
            Some(symbol) => Some(symbol.value),
            None if !self.last() => Some(0),
            None => {
                missing.borrow_mut().get_or_insert_with(|| name.to_owned());
                None
            }
        };
        expr.eval_with(&resolve, Some(self.pc), 0)
            .map_err(|error| match missing.into_inner() {
                Some(name) => format!("Label not found: {name}"),
                None => error.message,
            })
    }

    /// `expr` with each `/` or `%` whose right side is 0 made 0, as
    /// SjASMPlus's `ParseExpMul` makes it, setting `divided` if it found
    /// one. This matters before the last pass, where a name defined
    /// further down is still 0.
    fn zero_divisions(&self, expr: &Expr, divided: &Cell<bool>) -> Expr {
        let inner = |inner: &Expr| Box::new(self.zero_divisions(inner, divided));
        match expr {
            Expr::Bin(op @ (BinOp::Div | BinOp::Mod), lhs, rhs) => {
                let rhs = inner(rhs);
                if self.read_as_is(&rhs) == Ok(0) {
                    divided.set(true);
                    return Expr::Num(0);
                }
                Expr::Bin(*op, inner(lhs), rhs)
            }
            Expr::Bin(op, lhs, rhs) => Expr::Bin(*op, inner(lhs), inner(rhs)),
            Expr::Lo(value) => Expr::Lo(inner(value)),
            Expr::Hi(value) => Expr::Hi(inner(value)),
            Expr::Bank(value) => Expr::Bank(inner(value)),
            Expr::Neg(value) => Expr::Neg(inner(value)),
            Expr::BitNot(value) => Expr::BitNot(inner(value)),
            Expr::LogNot(value) => Expr::LogNot(inner(value)),
            other => other.clone(),
        }
    }

    /// Defines the line's label at the current address, or as far past it as
    /// the label says.
    fn define_here(&mut self, name: &str) -> Result<(), String> {
        self.define(name, self.pc + self.label_offset, Kind::Fixed)?;
        if self.last() && self.label_offset != 0 {
            self.offsets.insert(name.to_owned(), self.label_offset);
        }
        Ok(())
    }

    /// Defines `name`. A label or `EQU` is defined once a pass, and nothing
    /// in the pass may define its name again. A `DEFL` name may be set again,
    /// or become a label or `EQU`.
    fn define(&mut self, name: &str, value: i64, kind: Kind) -> Result<(), String> {
        if let Some(old) = self.symbols.get(name) {
            match (old.kind, kind) {
                (Kind::Fixed, _) if old.pass == self.pass => {
                    return Err(format!("Duplicate label: {name}"));
                }
                // SjASMPlus keeps the values it has and warns where the last
                // pass gives another.
                (_, Kind::Fixed) if self.last() && old.value != value => {
                    // A `DEFL` or a repeat's index has its value line by line.
                    if old.kind == Kind::Fixed {
                        self.moved.insert(name.to_owned(), (old.value, self.given));
                    }
                    // A temporary label is named `number:n`.
                    self.noted.push(if name.contains(':') {
                        Note::Text("Temporary label has different address".to_owned())
                    } else {
                        Note::Named(lower::Warning::LabelChanged {
                            previous: old.value,
                            now: value,
                        })
                    });
                }
                _ => {}
            }
        } else if self.last() && kind == Kind::Fixed {
            // Only a line that pass 3 alone runs, as a `LUA` block gives,
            // defines a label no pass before did.
            return Err(format!("Label not found: {name}"));
        }
        let mut place = self.placed(value);
        place.page = self.label_page.unwrap_or(place.page);
        if self.last() {
            // The engine places a label above the first `ORG` where that goes.
            let early = (!self.started && (0..0x1_0000).contains(&value)).then_some(place.page);
            let page = self
                .label_page
                .or(self.displaced_page)
                .or(early)
                .filter(|_| self.device.is_some());
            match page.and_then(|page| u16::try_from(page).ok()) {
                Some(page) => self.pages.insert(name.to_owned(), page),
                None => self.pages.remove(name),
            };
        }
        self.symbols.insert(
            name.to_owned(),
            Symbol {
                value,
                kind,
                pass: self.pass,
                place,
                moves: match kind {
                    Kind::Fixed => self.relocated.labels(),
                    Kind::Defl => Moves::No,
                },
            },
        );
        Ok(())
    }

    /// Gives `name`, just defined from a value, how that value moves.
    /// SjASMPlus drops, without a word, any way but an address's.
    fn moves_as(&mut self, name: Option<&str>, moves: Moves) {
        if let Some(symbol) = name.and_then(|name| self.symbols.get_mut(name)) {
            symbol.moves = match moves {
                Moves::Otherwise => Moves::No,
                moves => moves,
            };
        }
    }

    /// Stops counts, or starts or ends a block further in, as `mark` says.
    fn size_mark(&mut self, mark: SizeMark) {
        match mark {
            SizeMark::Open => self.sizes.level += 2,
            SizeMark::Module => {
                self.stop_every_count(IN_PARENT);
                self.sizes.level += 2;
            }
            SizeMark::Close => {
                self.stop_counts(self.sizes.level, self.physical());
                self.sizes.level -= 2;
            }
            SizeMark::Local => self.stop_counts(self.sizes.level + 1, self.physical()),
            _ => self.stop_counts(self.sizes.level, self.physical()),
        }
    }

    /// Stops the counts `label` ends, and starts its own if `SIZEOF` has
    /// asked for it.
    fn count_label(&mut self, label: &LabelSize) {
        if let Size::Fixed(size) = label.size {
            self.sizes.found.insert(label.name.clone(), size);
            return;
        }
        let level = self.sizes.level + i64::from(label.local);
        let start = self.physical();
        self.stop_counts(level, start);
        if self.sizes.asked.borrow().contains(&label.name) {
            if label.size == Size::Counted {
                self.sizes.counting.push((label.name.clone(), level, start));
            } else {
                let text = "SIZEOF(...) this type of label is invalid, size is zero";
                self.noted.push(Note::Text(text.to_owned()));
            }
        }
    }

    /// Stops the counts at `level` or further in, `end` being where bytes go
    /// next. They were started in order of level, so are the last ones.
    fn stop_counts(&mut self, level: i64, end: i64) {
        while let Some((name, _, start)) = self.sizes.counting.pop_if(|(_, at, _)| level <= *at) {
            // The address may have gone past the end of the 64K.
            let size = (end - start).rem_euclid(0x1_0000);
            self.sizes.found.insert(name, size);
        }
    }

    /// Stops every count, as `ORG` and `MODULE` do, with `warning` if one
    /// was for a label further out.
    fn stop_every_count(&mut self, warning: &str) {
        let end = self.physical();
        self.stop_counts(self.sizes.level, end);
        if !self.sizes.counting.is_empty() {
            self.noted.push(Note::Text(warning.to_owned()));
            self.stop_counts(i64::MIN, end);
        }
    }

    /// Stops every count at `end`, where the address goes back, and warns.
    fn wrap_counts(&mut self, end: i64) {
        if !self.sizes.counting.is_empty() {
            let text = "SIZEOF-tracking does not work across wrap-around. Stopping count here.";
            self.noted.push(Note::Text(text.to_owned()));
            self.stop_counts(i64::MIN, end);
        }
    }

    /// Where a name defined now with `value` is, as `CLabelTable::Insert`
    /// has it.
    fn placed(&self, value: i64) -> Placed {
        let address = self.displaced.first().copied().unwrap_or(self.pc);
        let page = |at| self.device.as_ref().map_or(PAGE_ROM, |d| d.page_at(at));
        Placed {
            page: match (&self.device, self.displaced_page) {
                (Some(_), Some(page)) => page,
                _ => page(value),
            },
            address,
            physical_page: page(address),
        }
    }

    /// Whether `expr`, lowered, reads a name not defined yet.
    fn forward(&self, expr: &Expr) -> bool {
        let forward = RefCell::new(false);
        let resolve = |name: &str| {
            let value = self.symbols.get(name).map(|symbol| symbol.value);
            if value.is_none() {
                *forward.borrow_mut() = true;
            }
            Some(value.unwrap_or(0))
        };
        let _ = expr.eval_with(&resolve, Some(self.pc), 0);
        forward.into_inner()
    }

    /// An expression the runner needs, lowered.
    fn lowered(&self, expr: &SourceExpr) -> Result<Expr, String> {
        match &self.names {
            Some(names) => lower::expression_in(expr, &self.profile, self, names),
            None => lower::expression(expr, &self.profile, self),
        }
        .map_err(|diagnostic| diagnostic.message().to_owned())
    }

    /// Evaluates an expression the runner needs now.
    fn now(&self, expr: &SourceExpr) -> Result<(i64, bool), String> {
        let ir = self.lowered(expr)?;
        let forward = self.forward(&ir);
        self.read(&ir).map(|value| (value, forward))
    }
}

impl Known for Walk {
    fn trdos_file(&self, disk: &[u8], name: &TrDosName) -> lower::TrDosLookup {
        trdos::found(disk, name)
    }

    fn defined(&self, name: &str) -> bool {
        self.symbols.contains_key(name)
    }

    /// As [`read`](Self::read): a name not defined yet is 0 before the last
    /// pass, so a `DS` count may reach forward.
    fn value(&self, name: &str) -> Option<i64> {
        match self.symbols.get(name) {
            Some(symbol) => Some(symbol.value),
            None => (!self.last()).then_some(0),
        }
    }

    /// SjASMPlus notes no more labels in its last pass, so each `IFUSED`
    /// answers there as the program settled.
    fn uses(&self, name: &str) {
        if !self.last() && !self.used.borrow().contains(name) {
            self.used.borrow_mut().insert(name.to_owned());
        }
    }

    fn pc(&self) -> Option<i64> {
        Some(self.pc)
    }

    fn place(&self, place: Place<'_>) -> Option<i64> {
        let of = |name: &str| self.symbols.get(name).map(|symbol| symbol.place);
        let physical = self.displaced.first().copied();
        let mapped = |device: &Paging| device.page_at(physical.unwrap_or(self.pc));
        match place {
            Place::Relocating => self.relocated.block.as_ref().map(|_| 1),
            Place::Address => physical,
            Place::Page => self
                .device
                .as_ref()
                .map(|device| self.displaced_page.unwrap_or_else(|| mapped(device))),
            // With no device a block has no page, which SjASMPlus says is -1.
            Place::PhysicalPage => physical.map(|_| self.device.as_ref().map_or(-1, mapped)),
            Place::LabelAddress(name) => of(name).map(|place| place.address),
            Place::LabelPage(name) => {
                self.device.as_ref()?;
                of(name).map(|place| place.page)
            }
            Place::LabelPhysicalPage(name) => of(name).map(|place| place.physical_page),
            Place::LabelSize(name) => {
                self.sizes.asked.borrow_mut().insert(name.to_owned());
                self.symbols.get(name)?;
                Some(self.sizes.found.get(name).copied().unwrap_or(0))
            }
            Place::Memory { address, bytes } => {
                self.reads_memory.set(true);
                let device = self.device.as_ref()?;
                if self.last() {
                    device.read_memory(address, bytes)
                } else {
                    Some(0)
                }
            }
            _ => None,
        }
    }

    /// Lowering refuses a division by zero only on the last pass.
    fn last_pass(&self) -> bool {
        self.last()
    }

    #[cfg(feature = "lua")]
    fn most_bytes(&self) -> Option<usize> {
        self.giving.as_ref().map(|(_, most)| *most)
    }
}

impl Host for Walk {
    fn names(&mut self, names: &Names) {
        self.names = Some(names.clone());
    }

    fn evaluate(&mut self, expr: &SourceExpr) -> Result<i64, String> {
        self.now(expr).map(|(value, _)| value)
    }

    fn runs_lua(&self) -> bool {
        cfg!(feature = "lua")
    }

    fn is_used(&mut self, name: Option<&str>) -> bool {
        name.is_some_and(|name| self.used.borrow().contains(name))
    }

    /// A label with no value yet in this pass is a forward reference,
    /// which SjASMPlus warns of before its last pass.
    fn evaluate_condition(&mut self, expr: &SourceExpr) -> Result<Evaluated, String> {
        self.now(expr)
            .map(|(value, forward)| Evaluated::new(value, forward))
    }

    fn evaluate_member(&mut self, expr: &SourceExpr) -> Result<Evaluated, String> {
        let moves = self
            .lowered(expr)
            .map_or(Moves::No, |value| self.moves(&value));
        self.evaluate_condition(expr)
            .map(|value| value.with_moves(moves.into()))
    }

    fn evaluate_repeat(&mut self, expr: &SourceExpr) -> Result<Evaluated, String> {
        self.now(expr)
            .map(|(value, forward)| Evaluated::new(value, forward))
    }

    /// A `DUP` index is a `DEFL` name.
    fn set_index(&mut self, name: &str, value: i64) -> Result<(), String> {
        self.define(name, value, Kind::Defl)?;
        self.indices.push((name.to_owned(), value));
        Ok(())
    }
}

/// The files the runner opened, by path, as the source map numbers them.
type Files = HashMap<String, FileId>;

/// Where `line` was written, with the calls that ran it.
fn place<L>(runner: &Runner<L>, files: &Files, line: &ActiveLine) -> Span
where
    L: FnMut(&str) -> Option<String>,
{
    let mut span = locate(runner, files, line.span());
    span.expansion_frames = frames(runner, files, line);
    span
}

/// The macro calls and repeats running `line`, innermost first.
fn frames<L>(runner: &Runner<L>, files: &Files, line: &ActiveLine) -> Vec<ExpansionFrame>
where
    L: FnMut(&str) -> Option<String>,
{
    let at = |location| in_file(runner, files, location);
    runner
        .calls(line)
        .into_iter()
        .map(|call| ExpansionFrame::new(call.name, call.defined.map(at), at(call.at)))
        .collect()
}

fn locate<L>(runner: &Runner<L>, files: &Files, span: syntax::Span) -> Span
where
    L: FnMut(&str) -> Option<String>,
{
    runner.locate(span).map_or_else(
        || Span::in_file(FileId(0), 0, 0),
        |at| in_file(runner, files, at),
    )
}

/// A place in the file the runner read it from: the root, or an include.
fn in_file<L>(runner: &Runner<L>, files: &Files, at: Location) -> Span
where
    L: FnMut(&str) -> Option<String>,
{
    let file = runner
        .path(at.file)
        .and_then(|path| files.get(path))
        .copied()
        .unwrap_or(FileId(0));
    Span::in_file(file, at.line, at.column)
}

fn statement(at: &Span, label: Option<String>, op: Option<Operation>) -> Statement {
    Statement {
        line: at.line as usize,
        file: at.file,
        label,
        op,
        operand_span: Some(at.clone()),
        xor_mask: 0,
        // Lowering refuses the Next's instructions where they are off, and
        // the source may turn them on part way down.
        instruction_set: Some(&isa::z80::SET),
        extension_set: Some(&isa::z80::NEXT),
    }
}

/// `SAVE3DOS`, with its type and two parameters; -1 is a parameter's
/// default. The header's fields are 16 bits, so a save of all 64K states a
/// length of 0, as SjASMPlus's does.
fn plus3_saved(
    name: &str,
    start: i64,
    length: i64,
    [file_type, param1, param2]: [i64; 3],
) -> Result<FileOp, String> {
    if start < 0 || length < 1 || start.saturating_add(length) > 0x1_0000 {
        return Err("[SAVE3DOS] [address, size] region outside of 64ki".to_owned());
    }
    let (file_type, default) = match file_type {
        0 => (FileType::Program, 0x8000),
        1 => (FileType::NumericArray, -1),
        2 => (FileType::CharacterArray, -1),
        3 => (FileType::Code, start),
        _ => return Err("[SAVE3DOS] expected type 0..3".to_owned()),
    };
    let or = |given: i64, default: i64| (if given == -1 { default } else { given }) as u16;
    Ok(FileOp::Plus3Dos {
        name: name.to_owned(),
        start,
        length,
        header: BasicHeader {
            file_type,
            length: length as u16,
            param1: or(param1, default),
            param2: or(param2, length),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_is_defined_once_a_pass_and_a_defl_again_and_again() {
        let mut walk = Walk::new(false, true);
        walk.define("x", 1, Kind::Fixed).expect("first");
        assert_eq!(
            walk.define("x", 1, Kind::Fixed),
            Err("Duplicate label: x".to_owned())
        );
        walk.pass = 2;
        walk.define("x", 2, Kind::Fixed).expect("again in pass 2");
        walk.define("n", 1, Kind::Defl).expect("defl");
        walk.define("n", 2, Kind::Defl).expect("defl again");
        walk.define("n", 3, Kind::Fixed)
            .expect("a DEFL name made a label");
        assert!(walk.define("n", 3, Kind::Defl).is_err());
        assert!(walk.define("x", 3, Kind::Defl).is_err());
    }

    #[test]
    fn a_name_not_defined_yet_is_zero_until_the_last_pass() {
        let mut walk = Walk::new(false, true);
        assert_eq!(walk.read(&Expr::Sym("later".into())), Ok(0));
        assert!(walk.forward(&Expr::Sym("later".into())));
        walk.pass = PASSES;
        assert_eq!(
            walk.read(&Expr::Sym("later".into())),
            Err("Label not found: later".to_owned())
        );
    }

    #[test]
    fn a_division_by_zero_is_zero_and_refused_only_on_the_last_pass() {
        // `TOTAL EQU 12/N` above `N EQU 3` assembled `db TOTAL` as 4, and
        // `DISPLAY 1/0` was refused with "Division by zero".
        let by =
            |divisor: Expr, op: BinOp| Expr::Bin(op, Box::new(Expr::Num(12)), Box::new(divisor));
        let mut walk = Walk::new(false, true);
        for op in [BinOp::Div, BinOp::Mod] {
            assert_eq!(walk.read(&by(Expr::Sym("N".into()), op)), Ok(0));
            assert_eq!(walk.read(&Expr::Neg(Box::new(by(Expr::Num(0), op)))), Ok(0));
        }
        assert_eq!(walk.read(&by(Expr::Num(5), BinOp::Div)), Ok(2));
        assert_eq!(walk.read(&by(Expr::Num(5), BinOp::Mod)), Ok(2));
        walk.pass = PASSES;
        assert_eq!(
            walk.read(&by(Expr::Num(0), BinOp::Div)),
            Err("Division by zero".to_owned())
        );
        assert_eq!(walk.read(&by(Expr::Num(3), BinOp::Div)), Ok(4));
    }

    #[test]
    fn a_value_needed_now_reads_names_as_any_value_does() {
        let mut walk = Walk::new(false, true);
        let read = |walk: &Walk| walk.read(&Expr::Sym("later".into())).ok();
        assert_eq!(Known::value(&walk, "later"), read(&walk));
        walk.define("later", 3, Kind::Fixed).expect("defined");
        walk.pass = PASSES;
        assert_eq!(Known::value(&walk, "later"), read(&walk));
        assert_eq!(Known::value(&walk, "never"), None);
    }
}
