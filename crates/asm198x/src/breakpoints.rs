//! The breakpoint files SjASMPlus's `BPLIST` writes, in the words of
//! `WriteBreakpoint` in its `sjio.cpp`, measured on 1.24.0.

use std::fmt::Write;

use lang198x_z80_asm::lower::BreakpointFormat;

/// How many breakpoints ZEsarUX has.
const ZESARUX_MOST: usize = 100;

/// The file `BPLIST` names, as the program's breakpoints fill it.
#[derive(Debug)]
pub(crate) struct Breakpoints {
    pub(crate) name: String,
    format: BreakpointFormat,
    text: String,
    /// How many `SETBREAKPOINT`s there have been, listed or not.
    count: usize,
}

impl Breakpoints {
    pub(crate) fn new(name: String, format: BreakpointFormat) -> Self {
        let text = match format {
            BreakpointFormat::Fuse => "del\n",
            _ => "",
        };
        Self {
            name,
            format,
            text: text.to_owned(),
            count: 0,
        }
    }

    /// Lists a breakpoint at `address`, or returns the warning SjASMPlus
    /// gives where it leaves one out.
    pub(crate) fn add(&mut self, address: u16, condition: Option<&str>) -> Option<&'static str> {
        self.count += 1;
        // Writing to a `String` cannot fail.
        let _ = match (self.format, condition) {
            (BreakpointFormat::Mame, None) => writeln!(self.text, "bp 0x{address:04X}"),
            (BreakpointFormat::Mame, Some(when)) => {
                writeln!(self.text, "bp 0x{address:04X},{when}")
            }
            (BreakpointFormat::Fuse, None) => writeln!(self.text, "br 0x{address:04X}"),
            (BreakpointFormat::Fuse, Some(when)) => {
                writeln!(self.text, "br 0x{address:04X} if {when}")
            }
            (BreakpointFormat::Zesarux, condition) => {
                if self.count == 1 {
                    self.text.push_str(" --enable-breakpoints ");
                }
                if self.count > ZESARUX_MOST {
                    return Some(
                        "Maximum amount of 100 breakpoints has been already reached, this one is \
                         ignored",
                    );
                }
                if condition.is_some() {
                    return Some("Conditional breakpoints not (yet) supported for Zesarux");
                }
                let count = self.count;
                write!(self.text, "--set-breakpoint {count} \"PC={address}\" ")
            }
            (_, None) => writeln!(self.text, "x0=0x{address:04X}"),
            (_, Some(_)) => {
                return Some("Conditional breakpoints not (yet) supported for Unreal");
            }
        };
        None
    }

    /// The file's name and bytes.
    pub(crate) fn finish(mut self) -> (String, Vec<u8>) {
        if self.format == BreakpointFormat::Mame {
            self.text.push_str("g\n");
        }
        (self.name, self.text.into_bytes())
    }
}
