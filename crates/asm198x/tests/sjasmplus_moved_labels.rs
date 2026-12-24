//! Labels that move in the last pass, against what SjASMPlus 1.24.0 gave each
//! program with `--raw`: a line above such a label has the label's value from the
//! pass before, and a line below it the new one.

use asm198x::assemble_sjasmplus_files;
use asm198x::source::MemoryLoader;

/// A program, its bytes and the files it writes in hex, its bytes being the
/// file with no name, and its warnings by line.
type Measured = (
    &'static str,
    &'static [(&'static str, &'static str)],
    &'static [(usize, &'static str)],
);

const MOVED: &[Measured] = &[
    (
        " dw x\n if __PASS__==3\n nop\n endif\nx: dw x\n",
        &[("", "0200000300")],
        &[(
            5,
            "Label has different value in pass 3: previous value 2 not equal 3",
        )],
    ),
    (
        " dw x\n if __PASS__==3\n nop\n endif\nx:\n dw x,x+1\ny equ x\n dw y\n",
        &[("", "020000030004000300")],
        &[
            (
                5,
                "Label has different value in pass 3: previous value 2 not equal 3",
            ),
            (
                7,
                "Label has different value in pass 3: previous value 2 not equal 3",
            ),
        ],
    ),
    (
        " dw y\n if __PASS__==3\n nop\n endif\nx:\ny equ x\n dw y\n",
        &[("", "0200000300")],
        &[
            (
                5,
                "Label has different value in pass 3: previous value 2 not equal 3",
            ),
            (
                6,
                "Label has different value in pass 3: previous value 2 not equal 3",
            ),
        ],
    ),
    (
        " jp 1f\n if __PASS__==3\n nop\n endif\n1: jp 1b\n",
        &[("", "c3030000c30400")],
        &[(5, "Temporary label has different address")],
    ),
    (
        " ld hl,x\n if __PASS__==3\n nop\n endif\nx: jr x\n djnz x\n",
        &[("", "2103000018fe10fc")],
        &[(
            5,
            "Label has different value in pass 3: previous value 3 not equal 4",
        )],
    ),
    (
        " db low x\n if __PASS__==3\n nop\n endif\nx: call x\n ld a,(ix+x)\n",
        &[("", "0100cd0200dd7e02")],
        &[(
            5,
            "Label has different value in pass 3: previous value 1 not equal 2",
        )],
    ),
    (
        " dw x-y\n if __PASS__==3\n nop\n endif\nx: nop\ny: dw x-y\n",
        &[("", "ffff0000ffff")],
        &[
            (
                5,
                "Label has different value in pass 3: previous value 2 not equal 3",
            ),
            (
                6,
                "Label has different value in pass 3: previous value 3 not equal 4",
            ),
        ],
    ),
    (
        " org $8000\n dw x\n if __PASS__==3\n ds 3\n endif\nx: dw x\n db x/256\n",
        &[("", "0280000000058080")],
        &[(
            6,
            "Label has different value in pass 3: previous value 32770 not equal 32773",
        )],
    ),
    (
        " device zxspectrum48\n org $8000\n dw x\n if __PASS__==3\n nop\n endif\nx: dw x\n savebin \"o\",x,2\n",
        &[("", "0280000380"), ("o", "0380")],
        &[(
            7,
            "Label has different value in pass 3: previous value 32770 not equal 32771",
        )],
    ),
    (
        " if __PASS__==3\n nop\n endif\nx: dw x\n",
        &[("", "000100")],
        &[(
            4,
            "Label has different value in pass 3: previous value 0 not equal 1",
        )],
    ),
    (
        " dup 2,i\n db i\n edup\ni equ 7\n",
        &[("", "0001")],
        &[(
            4,
            "Label has different value in pass 3: previous value 1 not equal 7",
        )],
    ),
    (
        "i=1\n db i\ni=2\n db i\ni equ 7\n db i\n",
        &[("", "010207")],
        &[(
            5,
            "Label has different value in pass 3: previous value 2 not equal 7",
        )],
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
fn a_line_above_a_label_that_moves_keeps_its_earlier_value() {
    matches(MOVED);
}
