//! `__FILE__`, `__LINE__` and `__COUNTER__`, read by a program and by its Lua
//! scripts, against what SjASMPlus 1.24.0 gave each program with `--raw`: its
//! bytes and its warnings by line.
#![cfg(feature = "lua")]

use asm198x::assemble_sjasmplus_files;
use asm198x::source::MemoryLoader;

/// A program, its bytes and the files it writes in hex, its bytes being the
/// file with no name, and its warnings by line.
type Measured = (
    &'static str,
    &'static [(&'static str, &'static str)],
    &'static [(usize, &'static str)],
);

const NAMES: &[Measured] = &[
    (
        "\n lua allpass\n _pc(\"db \"..sj.get_define(\"__LINE__\"))\n _pc(\"db \"..sj.get_define(\"__LINE__\"))\n endlua\n db __LINE__\n",
        &[("", "050506")],
        &[],
    ),
    (
        " db __COUNTER__\n lua allpass\n _pc(\"db \"..sj.get_define(\"__COUNTER__\"))\n _pc(\"db \"..sj.get_define(\"__COUNTER__\"))\n endlua\n db __COUNTER__\n",
        &[("", "00010203")],
        &[],
    ),
    (
        " lua allpass\n x=sj.get_define(\"__COUNTER__\")\n sj.insert_define(\"A\",x)\n endlua\n db A,__COUNTER__\n",
        &[("", "0001")],
        &[],
    ),
    (
        " macro m\n lua allpass\n _pc(\"db \"..sj.get_define(\"__LINE__\"))\n endlua\n endm\n m\n m\n",
        &[("", "0404")],
        &[],
    ),
    (
        " lua allpass\n _pc(\"db __LINE__,__COUNTER__\")\n sj.parse_line(\" db __LINE__\")\n endlua\n",
        &[("", "020003")],
        &[],
    ),
    (
        " lua allpass\n _pc(\"db \"..tostring(#sj.get_define(\"__COUNTER__\",true)))\n endlua\n",
        &[("", "01")],
        &[],
    ),
    (
        " lua pass3\n _pc(\"db \"..sj.get_define(\"__COUNTER__\"))\n endlua\n",
        &[("", "00")],
        &[(
            3,
            "When lua script emits machine code bytes, use \"ALLPASS\" modifier",
        )],
    ),
    (
        " lua allpass\n _pc('db \"'..sj.get_define(\"__FILE__\")..'\"')\n _pc('db \"'..sj.get_define(\"__BASE_FILE__\")..'\"')\n endlua\n",
        &[("", "702e61736d702e61736d")],
        &[],
    ),
    (" ifdef __FILE__\n db 1\n endif\n", &[("", "01")], &[]),
    (
        " define Q \"__FILE__\"\n db Q\n",
        &[("", "5f5f46494c455f5f")],
        &[],
    ),
];

const LINES: &[Measured] = &[
    (
        "\n\n lua allpass\n _pc(\"db __LINE__\")\n _pc(\"db __LINE__\")\n sj.parse_code(\"db __LINE__\")\n sj.parse_line(\" db __LINE__\")\n endlua\n db __LINE__\n",
        &[("", "0405060709")],
        &[],
    ),
    (
        " lua allpass\n sj.parse_line(\" db __LINE__\")\n\n\n sj.parse_line(\" db __LINE__\")\n endlua\n",
        &[("", "0205")],
        &[],
    ),
    (
        " lua allpass\n function f() _pc(\"db __LINE__\") end\n f()\n\n f()\n endlua\n",
        &[("", "0202")],
        &[],
    ),
    (
        " lua allpass\n _pc(\"db \"..sj.get_define(\"__LINE__\"))\n\n\n endlua\n",
        &[("", "05")],
        &[],
    ),
    (
        " lua allpass\n for i=1,2 do\n _pc(\"db __LINE__\")\n end\n endlua\n",
        &[("", "0303")],
        &[],
    ),
    (
        " lua allpass\n _pl(\" db __LINE__\")\n\n _pl(\"x: db __LINE__\")\n endlua\n",
        &[("", "0204")],
        &[],
    ),
];

fn assemble(program: &str) -> Result<asm198x::AssemblyResult, asm198x::MultiFileError> {
    assemble_sjasmplus_files(program, "p.asm", &MemoryLoader::new())
}

fn matches(programs: &[Measured]) {
    for (program, files, warnings) in programs {
        let done = assemble(program).unwrap_or_else(|e| panic!("{program}: {}", e.error.message));
        let mut wrote: Vec<(String, String)> = done
            .artifacts
            .iter()
            .map(|a| {
                let hex = a.bytes.iter().map(|b| format!("{b:02x}")).collect();
                (a.name.clone(), hex)
            })
            .collect();
        let bytes = done.bytes.iter().map(|b| format!("{b:02x}")).collect();
        wrote.push((String::new(), bytes));
        wrote.sort();
        let expected: Vec<(String, String)> = files
            .iter()
            .map(|(name, bytes)| ((*name).to_owned(), (*bytes).to_owned()))
            .collect();
        assert_eq!(wrote, expected, "{program}");
        let given: Vec<_> = done
            .warnings
            .iter()
            .map(|w| (w.line, w.message.as_str()))
            .collect();
        assert_eq!(given, *warnings, "{program}");
    }
}

#[test]
fn names_have_sjasmpluss_values() {
    matches(NAMES);
}

#[test]
fn a_scripts_lines_are_numbered() {
    matches(LINES);
}
