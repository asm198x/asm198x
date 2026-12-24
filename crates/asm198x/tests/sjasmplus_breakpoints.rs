//! `BPLIST` and `SETBREAKPOINT`, against the files SjASMPlus 1.24.0 wrote
//! for each program, and how many warnings it gave.

use asm198x::assemble_sjasmplus_files;
use asm198x::source::MemoryLoader;

/// A program, the breakpoint file it writes if any, and its warnings.
const BUILDS: &[(&str, Option<&str>, usize)] = &[
    (
        " device zxspectrum48\n bplist \"b.txt\"\n org $8000\n setbp\n setbreakpoint $1234\n setbp $FFFF\n",
        Some("x0=0x8000\nx0=0x1234\nx0=0xFFFF\n"),
        0,
    ),
    (
        " device zxspectrum48\n bplist \"b.txt\" unreal\n org $8000\n setbp $+1,\"a=1\"\n",
        Some(""),
        1,
    ),
    (
        " device zxspectrum48\n bplist \"b.txt\" zesarux\n org $8000\n setbp\n setbp $9000,\"a=1\"\n setbp \"b=2\"\n",
        Some(" --enable-breakpoints --set-breakpoint 1 \"PC=32768\" "),
        2,
    ),
    (
        " device zxspectrum48\n bplist \"b.txt\" mame\n org $8000\n setbp\n setbp $9000,\"a=1\"\n setbp 'b=\"2\"'\n",
        Some("bp 0x8000\nbp 0x9000,a=1\nbp 0x8000,b=\"2\"\ng\n"),
        0,
    ),
    (
        " device zxspectrum48\n bplist \"b.txt\" fuse\n org $8000\n setbp\n setbp $9000,\"a=1\"\n setbp \"b=2\"\n",
        Some("del\nbr 0x8000\nbr 0x9000 if a=1\nbr 0x8000 if b=2\n"),
        0,
    ),
    (
        " device zxspectrum48\n bplist \"b.txt\" UNREAL\n setbp 1\n",
        Some("x0=0x0001\n"),
        0,
    ),
    (
        " device zxspectrum48\n bplist \"b.txt\" foo\n setbp 1\n",
        Some("x0=0x0001\n"),
        1,
    ),
    (
        " device zxspectrum48\n bplist \"b.txt\", mame\n setbp 1\n",
        Some("x0=0x0001\n"),
        1,
    ),
    (
        " device zxspectrum48\n bplist \"b.txt\" mame junk\n setbp 1\n",
        Some("bp 0x0001\ng\n"),
        0,
    ),
    (" device zxspectrum48\n bplist \"b.txt\"\n", Some(""), 0),
    (
        " device zxspectrum48\n bplist \"b.txt\" mame\n",
        Some("g\n"),
        0,
    ),
    (
        " device zxspectrum48\n bplist \"b.txt\" fuse\n",
        Some("del\n"),
        0,
    ),
    (" setbp 1\n nop\n", None, 1),
    (" device zxspectrum48\n setbp 1\n nop\n", None, 1),
    (
        " device zxspectrum48\n setbp 5\n bplist \"b.txt\"\n",
        Some("x0=0x0005\n"),
        0,
    ),
    (
        " device zxspectrum48\n bplist \"b.txt\"\n setbp $10000\n setbp -1\n setbp -$10001\n",
        Some("x0=0x0000\nx0=0xFFFF\nx0=0xFFFF\n"),
        3,
    ),
    (
        " device zxspectrum48\n bplist \"b.txt\"\n setbp later\nlater: nop\n",
        Some("x0=0x0000\n"),
        0,
    ),
    (
        " device zxspectrum48\n bplist \"b.txt\" mame\n setbp 1,<a>\n setbp <b>\n",
        Some("bp 0x0001,a\nbp 0x0000,b\ng\n"),
        0,
    ),
    (
        " device zxspectrum48\n bplist b.txt mame\n setbp 1\n",
        Some("bp 0x0001\ng\n"),
        0,
    ),
    (
        " device zxspectrum48\n bplist <b.txt> mame\n setbp 1\n",
        Some("bp 0x0001\ng\n"),
        0,
    ),
    (
        " device zxspectrum48\n org $8000\n disp $4000\n bplist \"b.txt\"\n setbp\n ent\n",
        Some("x0=0x4000\n"),
        0,
    ),
    (
        " device zxspectrum48\n if 0\n bplist \"b.txt\"\n endif\n setbp 1\n",
        None,
        1,
    ),
    (
        " device zxspectrum48\n bplist \"b.txt\" mame\n setbp 1,\"a,b;c\"\n setbp (\"x\"+1),'d'\n setbp 5 ; why\n",
        Some("bp 0x0001,a,b;c\nbp 0x0079,d\nbp 0x0005\ng\n"),
        0,
    ),
    (
        " device zxspectrum48\n bplist \"b.txt\" Mame\n setbp 1\n",
        Some("x0=0x0001\n"),
        1,
    ),
    (
        " device zxspectrum48\n bplist \"b.txt\" fuse\nx: setbp x+2\n db 1\n setbp $+1,\"a\"\n setbreakpoint\n",
        Some("del\nbr 0x0002\nbr 0x0002 if a\nbr 0x0001\n"),
        0,
    ),
    (
        " device zxspectrum48\n bplist \"b.txt\" ; bpfile-ok\n setbp $12345 ; ok\n",
        Some("x0=0x2345\n"),
        1,
    ),
    (" setbp 1 ; bpfile-ok\n", None, 0),
];

const REFUSES: &[&str] = &[
    " bplist \"b.txt\"\n setbp 1\n",
    " device zxspectrum48\n bplist \"b.txt\"\n bplist \"c.txt\"\n setbp 1\n",
    " device zxspectrum48\n bplist \"\"\n setbp 1\n",
    " device zxspectrum48\n bplist \"b.txt\"\n setbp 1,\n setbp 2,5\n",
    " device zxspectrum48\n bplist \"b.txt\"\n setbp 1 2\n",
    " device zxspectrum48\n bplist \"b.txt\"\n setbp nope\n",
    " device zxspectrum48\n bplist \"b.txt\" mame\n setbp 1,\"\"\n setbp \"\"\n setbp \"a\" x\n",
    " device zxspectrum48\n bplist \"b.txt\" mame\n setbp 1,\"a\\\"b\"\n",
    " device zxspectrum48\n bplist \"b.txt\"\n setbp 1\n db nope\n",
    " setbp nope\n",
    " setbp 1 2\n",
];

fn file(program: &str) -> (Option<String>, usize) {
    let done = assemble_sjasmplus_files(program, "p.asm", &MemoryLoader::default())
        .unwrap_or_else(|failure| panic!("{program}: {}", failure.error.message));
    let text = done
        .artifacts
        .iter()
        .find(|artifact| artifact.name == "b.txt")
        .map(|artifact| String::from_utf8(artifact.bytes.clone()).expect("text"));
    (text, done.warnings.len())
}

#[test]
fn breakpoint_files_match_sjasmplus() {
    for (program, text, warnings) in BUILDS {
        let (found, warned) = file(program);
        assert_eq!(found.as_deref(), *text, "{program}");
        assert_eq!(warned, *warnings, "{program}");
    }
}

#[test]
fn zesarux_lists_a_hundred() {
    // Measured: the 101st is left out, with a warning.
    let program = " device zxspectrum48\n bplist \"b.txt\" zesarux\nv=0\n dup 101\n setbp v\n\
                   v=v+1\n edup\n";
    let (text, warnings) = file(program);
    let text = text.expect("a file");
    assert!(text.ends_with("--set-breakpoint 100 \"PC=99\" "));
    assert_eq!(text.matches("--set-breakpoint").count(), 100);
    assert_eq!(warnings, 1);
}

#[test]
fn what_sjasmplus_refuses_is_refused() {
    for program in REFUSES {
        assert!(
            assemble_sjasmplus_files(program, "p.asm", &MemoryLoader::default()).is_err(),
            "{program}"
        );
    }
}
