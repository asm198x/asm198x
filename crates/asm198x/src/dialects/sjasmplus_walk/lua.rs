//! SjASMPlus's `LUA` and `INCLUDELUA` blocks, run in the middle of a pass.
//!
//! Lang198x's runner reads a block and hands it over; the script runs here,
//! in [`Runtime`]'s sandbox, and each `sj` call acts on the walk at once. A
//! line `_pc` gives is run and applied before the script goes on, so a later
//! `_c("$")` sees the address move, as it does in SjASMPlus.
//!
//! What each call answers was measured on SjASMPlus 1.24.0. Three things
//! differ on purpose. An error stops the assembly at once, where SjASMPlus
//! goes on and refuses the program at the end. `sj.exit` is an error, where
//! SjASMPlus stops with the status it is given. `sj.shellexec` and the `zx`
//! calls, which reach outside the assembly, are refused.

use lang198x_z80_asm::expand::ActiveLine;
use lang198x_z80_asm::expand::sjasmplus::{LuaBlock, LuaPass, Runner, source};
use lang198x_z80_asm::lower::Warning as Named;
use mlua::{FromLua, FromLuaMulti, IntoLua, IntoLuaMulti, Lua, LuaString, MultiValue, Value};

use super::{Binaries, Kind, Output, Paging, Symbol, Walk, locate, statement};
use crate::dialects::sjasmplus::is_device;
use crate::dialects::sjasmplus_lua::Runtime;
use crate::engine::{AsmError, Expr, Operation, Warning, WarningKind};
use crate::span::{FileId, Span};

/// What `sj.get_page_at` gives outside a device: SjASMPlus's
/// `LABEL_PAGE_UNDEFINED`.
const PAGE_UNDEFINED: i64 = 0x7F00;

/// What it gives for an address outside the device's memory: its
/// `LABEL_PAGE_OUT_OF_BOUNDS`.
const PAGE_OUT_OF_BOUNDS: i64 = 0x7F80;

/// What a byte a script makes counts for against its host memory limit: the
/// expression that holds it until the engine writes it.
const BYTE_COST: usize = size_of::<Expr>();

/// A script being run, and all it may act on.
struct Script<'c, 'o, L> {
    walk: &'c mut Walk,
    runner: &'c mut Runner<L>,
    binaries: Binaries<'c>,
    out: &'c mut Option<&'o mut Output>,
    runtime: &'c Runtime,
    block: &'c LuaBlock,
    /// The file the script is in, and the line it opens on.
    file: FileId,
    opened: u32,
    /// The name Lua gives the script.
    name: &'c str,
    /// Whether `OPT --syntax=w` makes a warning here an error.
    strict: bool,
    /// Where the call being answered was made.
    here: Span,
    /// The first error a call gave, which refuses the program even if the
    /// script catches it.
    failure: Option<AsmError>,
}

impl Walk {
    /// Runs the block `line` hands over, written at `at`, if it runs in this
    /// pass.
    pub(super) fn run_lua<L>(
        &mut self,
        line: &ActiveLine,
        block: &LuaBlock,
        at: &Span,
        runner: &mut Runner<L>,
        binaries: Binaries<'_>,
        out: &mut Option<&mut Output>,
    ) -> Result<(), AsmError>
    where
        L: FnMut(&str) -> Option<String>,
    {
        if !block.pass().runs_in(u32::from(self.pass)) {
            return Ok(());
        }
        let runtime = match &self.lua {
            Some(runtime) => runtime.clone(),
            None => {
                let runtime = Runtime::new()
                    .map_err(|error| AsmError::at(at.clone(), format!("[LUA] {error}")))?;
                self.lua.insert(runtime).clone()
            }
        };
        let path = block.path().map(str::to_owned).or_else(|| {
            let site = runner.locate(block.site())?;
            runner.path(site.file).map(str::to_owned)
        });
        let path = path.unwrap_or_else(|| self.root.clone());
        let file = self.files.borrow().get(&path).copied().unwrap_or(at.file);
        // Blank lines before the script make its lines count from the top of
        // the file, in Lua's own messages too.
        let first = block.first_line().saturating_sub(1) as usize;
        let code = format!("{}{}", "\n".repeat(first), block.script());
        let code = source::to_bytes(&code);
        let emitted = self.emitted;
        let mut script = Script {
            walk: &mut *self,
            runner: &mut *runner,
            binaries,
            out: &mut *out,
            runtime: &runtime,
            block,
            file,
            opened: at.line,
            name: &path,
            strict: line.warnings_are_errors(),
            here: at.clone(),
            failure: None,
        };
        let result = runtime.execute(&code, &format!("@{path}"), |lua, method, args| {
            script.call(lua, &method, args)
        });
        if let Some(error) = script.failure {
            return Err(error);
        }
        result.map_err(|error| AsmError::at(at.clone(), format!("[LUA] {error}")))?;
        if block.pass() != LuaPass::AllPasses
            && !block.machine_code_acknowledged()
            && self.emitted != emitted
        {
            let end = locate(runner, &self.files.borrow(), block.end());
            let warning =
                Warning::new(end.line as usize, Named::LuaMachineCode.message()).in_file(end.file);
            self.give(warning, line.warnings_are_errors(), out);
        }
        Ok(())
    }

    /// Gives `warning` in the pass being run. SjASMPlus shows what a script
    /// gives in every pass it runs in, not only the last.
    fn give(&mut self, warning: Warning, strict: bool, out: &mut Option<&mut Output>) {
        if strict && warning.kind.is_advisory() {
            self.strict.insert((warning.file.0, warning.line));
        }
        match out.as_deref_mut() {
            Some((_, warnings)) => warnings.push(warning),
            None => self.early.push(warning),
        }
    }

    /// Defines `name` as `sj.insert_label` does: a label defined already in
    /// this pass is left alone, and nothing is said of a value that changed.
    /// Returns whether it was defined.
    fn insert_label(&mut self, name: &str, value: i64) -> bool {
        if self
            .symbols
            .get(name)
            .is_some_and(|symbol| symbol.pass == self.pass)
        {
            return false;
        }
        let pass = self.pass;
        let kind = Kind::Fixed;
        let place = self.placed(value);
        self.symbols.insert(
            name.to_owned(),
            Symbol {
                value,
                kind,
                pass,
                place,
                moves: self.relocated.labels(),
            },
        );
        self.inserted.insert(name.to_owned());
        true
    }
}

impl<L> Script<'_, '_, L>
where
    L: FnMut(&str) -> Option<String>,
{
    /// Answers the call `method`, keeping its error and ending the script,
    /// since a script that catches one is refused all the same.
    fn call(&mut self, lua: &Lua, method: &str, args: MultiValue) -> mlua::Result<MultiValue> {
        // The program is refused already, so nothing more is worth doing.
        if self.failure.is_some() {
            return Err(mlua::Error::runtime("the assembly has failed"));
        }
        let at = self.at(lua);
        self.here.clone_from(&at);
        let result = self.answer(lua, method, args, &at);
        if let Err(error) = &result {
            self.runtime.stop();
            let message = match error {
                mlua::Error::RuntimeError(message) => message.clone(),
                other => other.to_string(),
            };
            self.failure = Some(AsmError::at(at, format!("[LUA] {message}")));
        }
        result
    }

    /// Where the script is: the line making this call, or the block's own
    /// line for a call from outside the script's text.
    fn at(&self, lua: &Lua) -> Span {
        let line = (0..)
            .map_while(|level| {
                lua.inspect_stack(level, |frame| {
                    let here =
                        frame.source().source.as_deref() == Some(&*format!("@{}", self.name));
                    here.then(|| frame.current_line()).flatten()
                })
            })
            .flatten()
            .next()
            .and_then(|line| u32::try_from(line).ok());
        Span::in_file(self.file, line.unwrap_or(self.opened), 0)
    }

    fn answer(
        &mut self,
        lua: &Lua,
        method: &str,
        args: MultiValue,
        at: &Span,
    ) -> mlua::Result<MultiValue> {
        match method {
            "parse_line" => {
                self.inject(&Text::from_lua_multi(args, lua)?.0)?;
                ().into_lua_multi(lua)
            }
            "parse_code" => {
                self.inject(&format!(" {}", Text::from_lua_multi(args, lua)?.0))?;
                ().into_lua_multi(lua)
            }
            "add_byte" => {
                let value = i64::from_lua_multi(args, lua)?;
                self.inject(&format!(" db {}", value & 0xFF))?;
                ().into_lua_multi(lua)
            }
            "add_word" => {
                let value = i64::from_lua_multi(args, lua)?;
                self.inject(&format!(" dw {}", value & 0xFFFF))?;
                ().into_lua_multi(lua)
            }
            "calc" => {
                let text = Text::from_lua_multi(args, lua)?.0;
                let value = self
                    .runner
                    .calculate(self.block, &text, &mut *self.walk)
                    .map_err(mlua::Error::runtime)?;
                (value as i32).into_lua_multi(lua)
            }
            "get_label" => {
                let name = Text::from_lua_multi(args, lua)?.0;
                match self.runner.label_value(&name, &mut *self.walk) {
                    Ok(value) => value.into_lua_multi(lua),
                    Err(message) => self.fail(message, -1).into_lua_multi_with(lua),
                }
            }
            "insert_label" => {
                let (Text(name), value) = <(Text, i64)>::from_lua_multi(args, lua)?;
                match self.runner.name_label(&name) {
                    Ok(name) => {
                        let defined = self.walk.insert_label(&name, value);
                        if defined && let Some((statements, _)) = self.out.as_deref_mut() {
                            let op = Operation::Equ(Expr::Num(value));
                            statements.push(statement(at, Some(name), Some(op)));
                        }
                        defined.into_lua_multi(lua)
                    }
                    Err(message) => self.fail(message, false).into_lua_multi_with(lua),
                }
            }
            "get_define" => {
                let (name, arguments) = <(Option<Text>, Option<bool>)>::from_lua_multi(args, lua)?;
                let Some(Text(name)) = name else {
                    return Value::Nil.into_lua_multi(lua);
                };
                arguments
                    .unwrap_or(false)
                    .then(|| self.runner.argument_text(&name))
                    .flatten()
                    .or_else(|| self.runner.read_define(self.block, &name))
                    .map(Text)
                    .into_lua_multi(lua)
            }
            "insert_define" => {
                let (name, value) = <(Option<Text>, Option<Text>)>::from_lua_multi(args, lua)?;
                let Some(name) = name.as_ref().and_then(|Text(name)| define_name(name)) else {
                    return false.into_lua_multi(lua);
                };
                let new = self.runner.define_text(name).is_none();
                self.runner
                    .set_define(name, &value.map(|Text(value)| value).unwrap_or_default());
                new.into_lua_multi(lua)
            }
            "get_modules" => self.runner.module().into_lua_multi(lua),
            "current_address" => self.walk.pc.into_lua_multi(lua),
            "set_address" => {
                let value = i32::from_lua_multi(args, lua)?;
                self.inject(&format!(" ORG {value}"))?;
                ().into_lua_multi(lua)
            }
            "pass" => self.walk.pass.into_lua_multi(lua),
            // The first error ends the assembly, so a script never sees one.
            "error_count" => 0.into_lua_multi(lua),
            "warning_count" => {
                let given = self.out.as_deref().map_or(&[][..], |(_, given)| given);
                self.walk
                    .early
                    .iter()
                    .chain(given)
                    .filter(|warning| warning.kind.is_advisory())
                    .count()
                    .into_lua_multi(lua)
            }
            "get_byte" => self
                .memory(i64::from_lua_multi(args, lua)?, 1)?
                .into_lua_multi(lua),
            "get_word" => self
                .memory(i64::from_lua_multi(args, lua)?, 2)?
                .into_lua_multi(lua),
            "get_device" => self
                .walk
                .device
                .as_ref()
                .map_or("NONE", |device| &device.spec.name)
                .into_lua_multi(lua),
            "set_device" => {
                let (name, ramtop) = <(Option<Text>, Option<i64>)>::from_lua_multi(args, lua)?;
                let name = name.map_or_else(|| "NONE".to_owned(), |Text(name)| name);
                let known = name.eq_ignore_ascii_case("NONE") || is_device(&name);
                // One SjASMPlus does not know leaves no device set.
                let line = match ramtop {
                    _ if !known => " DEVICE NONE".to_owned(),
                    Some(ramtop) => format!(" DEVICE {name},{ramtop}"),
                    None => format!(" DEVICE {name}"),
                };
                self.inject(&line)?;
                known.into_lua_multi(lua)
            }
            "set_slot" => {
                let value = i64::from_lua_multi(args, lua)?;
                let Some(Paging { spec, .. }) = &self.walk.device else {
                    return self.no_device("sj.set_slot", at).into_lua_multi(lua);
                };
                let (size, slots) = (spec.slot_size as i64, spec.slots as i64);
                // An address stands for the slot that starts there.
                let slot = if value >= slots && value % size == 0 {
                    value / size
                } else {
                    value
                };
                if !(0..slots).contains(&slot) {
                    let last = slots - 1;
                    let message = format!("sj.set_slot: Slot number must be in range 0..{last}");
                    return self.fail(message, false).into_lua_multi_with(lua);
                }
                self.inject(&format!(" SLOT {slot}"))?;
                true.into_lua_multi(lua)
            }
            "set_page" => {
                let page = i64::from_lua_multi(args, lua)?;
                let Some(Paging { spec, .. }) = &self.walk.device else {
                    return self.no_device("sj.set_page", at).into_lua_multi(lua);
                };
                let last = spec.pages as i64 - 1;
                if !(0..=last).contains(&page) {
                    let message =
                        format!("[sj.set_page] Page number must be in range 0..{last}: {page}");
                    return self.fail(message, false).into_lua_multi_with(lua);
                }
                self.inject(&format!(" PAGE {page}"))?;
                true.into_lua_multi(lua)
            }
            "get_page_at" => {
                let address = Option::<i64>::from_lua_multi(args, lua)?.unwrap_or(self.walk.pc);
                let Some(Paging { spec, slots, .. }) = &self.walk.device else {
                    self.no_device("sj.get_page_at", at);
                    return PAGE_UNDEFINED.into_lua_multi(lua);
                };
                usize::try_from(address)
                    .ok()
                    .and_then(|address| slots.get(address / spec.slot_size))
                    .map_or(PAGE_OUT_OF_BOUNDS, |page| *page as i64)
                    .into_lua_multi(lua)
            }
            "file_exists" => {
                let name = Text::from_lua_multi(args, lua)?.0;
                (self.binaries)(&name, self.file)
                    .is_some()
                    .into_lua_multi(lua)
            }
            "print" => {
                let stringify: mlua::Function = lua.globals().get("tostring")?;
                let text = args
                    .into_iter()
                    .map(|value| stringify.call::<Text>(value).map(|Text(text)| text))
                    .collect::<mlua::Result<Vec<_>>>()?
                    .join("\t");
                self.warn(text, WarningKind::Note, at);
                ().into_lua_multi(lua)
            }
            "warning" => {
                let given = <(Text, Option<Text>)>::from_lua_multi(args, lua)?;
                self.warn(
                    format!("[LUA] {}", joined(given)),
                    WarningKind::Advisory,
                    at,
                );
                ().into_lua_multi(lua)
            }
            "error" => {
                let given = <(Text, Option<Text>)>::from_lua_multi(args, lua)?;
                Err(mlua::Error::runtime(joined(given)))
            }
            "exit" => Err(mlua::Error::runtime(
                "sj.exit is not supported: it would stop with part of the program written",
            )),
            "shellexec" => Err(mlua::Error::runtime(
                "sj.shellexec is disabled in the Lua sandbox",
            )),
            // An `sj` name SjASMPlus does not have reads as nil.
            _ => ().into_lua_multi(lua),
        }
    }

    /// Runs `text` as a line of source, applying all it expands to before
    /// the script goes on. What it makes counts against the script's limits.
    fn inject(&mut self, text: &str) -> mlua::Result<()> {
        let (emitted, lines) = (self.walk.emitted, self.walk.lines);
        // A call from outside the script's text has only the block's line.
        let line = self.here.line.max(self.block.first_line());
        self.runner.inject_at(self.block, line, text);
        // A macro called from here may run a script of its own.
        let giving = (
            self.here.clone(),
            self.runtime.host_bytes_left() / BYTE_COST,
        );
        let outer = self.walk.giving.replace(giving);
        let result = self
            .walk
            .run_lines(self.runner, &mut *self.binaries, self.out);
        self.walk.giving = outer;
        result.map_err(|error| mlua::Error::runtime(error.message))?;
        let bytes = self.walk.emitted.saturating_sub(emitted);
        self.runtime.charge_work(self.walk.lines - lines)?;
        self.runtime.charge_host_bytes(
            usize::try_from(bytes)
                .unwrap_or(usize::MAX)
                .saturating_mul(BYTE_COST),
        )
    }

    /// The `width` bytes at `address`, low byte first. SjASMPlus reads 0
    /// without a device, and before the last pass.
    fn memory(&mut self, address: i64, width: i64) -> mlua::Result<i64> {
        if !self.walk.last() || self.walk.device.is_none() {
            return Ok(0);
        }
        let outside = if address < 0 {
            address
        } else {
            address.max(0x1_0000)
        };
        u16::try_from(address)
            .ok()
            .filter(|_| address + width <= 0x1_0000)
            .and_then(|address| {
                let device = self.walk.device.as_ref()?;
                device.read_memory(address, width as u8)
            })
            .ok_or_else(|| {
                mlua::Error::runtime(format!("MemGetByte: Error reading address: {outside}"))
            })
    }

    /// An error SjASMPlus counts only on the last pass; the call answers
    /// `otherwise` before it.
    fn fail<T>(&self, message: String, otherwise: T) -> mlua::Result<T> {
        if self.walk.last() {
            Err(mlua::Error::runtime(message))
        } else {
            Ok(otherwise)
        }
    }

    /// The warning SjASMPlus gives, on the last pass, for a call that needs a
    /// device. The call then answers `false`.
    fn no_device(&mut self, call: &str, at: &Span) -> bool {
        if self.walk.last() {
            let text =
                format!("[LUA] {call}: only allowed in real device emulation mode (See DEVICE)");
            self.warn(text, WarningKind::Advisory, at);
        }
        false
    }

    fn warn(&mut self, text: String, kind: WarningKind, at: &Span) {
        let warning = Warning::new(at.line as usize, text)
            .in_file(at.file)
            .with_kind(kind);
        self.walk.give(warning, self.strict, self.out);
    }
}

/// The name `sj.insert_define` takes from `text`: the first word, which stops
/// at anything a name can't hold.
fn define_name(text: &str) -> Option<&str> {
    let text = text.trim_start_matches([' ', '\t']);
    if !text.starts_with(|c: char| c.is_ascii_alphabetic() || matches!(c, '_' | '.')) {
        return None;
    }
    let holds = |c: char| c.is_ascii_alphanumeric() || "_.?!#@".contains(c);
    Some(
        text.split_once(|c| !holds(c))
            .map_or(text, |(name, _)| name),
    )
}

/// Text a script gives or gets. Lua's strings are bytes, so one that is not
/// UTF-8 is read as the source is.
struct Text(String);

impl FromLua for Text {
    fn from_lua(value: Value, lua: &Lua) -> mlua::Result<Self> {
        LuaString::from_lua(value, lua).map(|text| Self(source::text(&text.as_bytes())))
    }
}

impl IntoLua for Text {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        lua.create_string(&*source::to_bytes(&self.0))?
            .into_lua(lua)
    }
}

/// `sj.error`'s and `sj.warning`'s text: the message, and the value if one
/// is given.
fn joined((Text(message), value): (Text, Option<Text>)) -> String {
    match value {
        Some(Text(value)) => format!("{message}: {value}"),
        None => message,
    }
}

/// Turns a call's answer, or its error, into Lua values.
trait Answer {
    fn into_lua_multi_with(self, lua: &Lua) -> mlua::Result<MultiValue>;
}

impl<T: IntoLuaMulti> Answer for mlua::Result<T> {
    fn into_lua_multi_with(self, lua: &Lua) -> mlua::Result<MultiValue> {
        self.and_then(|value| value.into_lua_multi(lua))
    }
}
