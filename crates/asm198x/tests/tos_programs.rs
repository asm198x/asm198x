//! `--tos`: relocatable Atari ST programs, from the command line and the library.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use asm198x::source::MemoryLoader;

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "asm198x-tos-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).expect("scratch directory");
        Self(path)
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_asm198x"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .expect("run asm198x")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// Load a program at `base` as TOS would: join the segments, then add `base`
/// to each longword its list names.
fn load(program: &[u8], base: u32) -> Vec<u8> {
    let long = |at: usize| u32::from_be_bytes(program[at..at + 4].try_into().expect("a longword"));
    assert_eq!(program[..2], [0x60, 0x1a]);
    assert_eq!(long(14), 0, "no symbols");
    let image = (long(2) + long(6)) as usize;
    let mut memory = program[28..28 + image].to_vec();
    let mut list = program[28 + image..].iter();
    let mut at = u32::from_be_bytes(std::array::from_fn(|_| *list.next().expect("first fix-up")));
    if at == 0 {
        return memory;
    }
    loop {
        let field = &mut memory[at as usize..at as usize + 4];
        let value = u32::from_be_bytes(field.try_into().expect("a longword"));
        field.copy_from_slice(&(value + base).to_be_bytes());
        loop {
            match *list.next().expect("an ending 0") {
                0 => return memory,
                1 => at += 254,
                gap => {
                    at += u32::from(gap);
                    break;
                }
            }
        }
    }
}

#[test]
fn the_example_loads_at_any_address() {
    let source = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/atari-st/hello.s"),
    )
    .expect("the example");
    let program = asm198x::assemble_vasm_tos_files(&source, "hello.s", &MemoryLoader::new())
        .expect("assembles")
        .bytes;
    for base in [0xa304u32, 0xcc04, 0x7_0000] {
        let memory = load(&program, base);
        let at = |needle: &[u8]| {
            memory
                .windows(needle.len())
                .position(|w| w == needle)
                .expect("in memory")
        };
        let hello = base + at(b"Hello") as u32;
        let line = base + at(b"TOS found") as u32;
        let mut table = hello.to_be_bytes().to_vec();
        table.extend(line.to_be_bytes());
        table.extend([0; 4]);
        // `lea lines,a3` leads the program, and reaches the table.
        let lines = base + at(&table) as u32;
        assert_eq!(memory[..2], [0x47, 0xf9]);
        assert_eq!(memory[2..6], lines.to_be_bytes());
    }
}

#[test]
fn fix_ups_far_apart_all_move() {
    let source = "\tnop\nx:\tdc.l x\n\tds.b 252\n\tdc.l x\n\tds.b 3000\n\tdc.l x+1\n";
    let program = asm198x::assemble_vasm_tos_files(source, "far.s", &MemoryLoader::new())
        .expect("assembles")
        .bytes;
    let memory = load(&program, 0x1_0000);
    let long = |at: usize| u32::from_be_bytes(memory[at..at + 4].try_into().expect("a longword"));
    assert_eq!(
        [long(2), long(258), long(3262)],
        [0x1_0002, 0x1_0002, 0x1_0003]
    );
}

#[test]
fn an_included_file_shares_the_segments() {
    let files = MemoryLoader::new().text("data.s", "\tsection more,data\ny:\tdc.l x\n");
    let program = asm198x::assemble_vasm_tos_files(
        "\tsection c,code\nx:\tlea y,a0\n\trts\n\tinclude \"data.s\"\n",
        "main.s",
        &files,
    )
    .expect("assembles")
    .bytes;
    let memory = load(&program, 0x1000);
    assert_eq!(memory[2..6], 0x1008u32.to_be_bytes());
    assert_eq!(memory[8..12], 0x1000u32.to_be_bytes());
}

#[test]
fn without_a_name_the_program_is_a_prg() {
    let dir = Scratch::new();
    std::fs::write(dir.0.join("game.s"), "\tmoveq #0,d0\n\trts\n").expect("source");
    let output = dir.run(&["--dialect", "vasm", "--tos", "game.s"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let program = std::fs::read(dir.0.join("game.prg")).expect("game.prg");
    assert_eq!(program[..6], [0x60, 0x1a, 0, 0, 0, 4]);
}

#[test]
fn it_is_refused_with_an_amiga_program_or_another_dialect() {
    let dir = Scratch::new();
    std::fs::write(dir.0.join("game.s"), "\trts\n").expect("source");
    for (args, message) in [
        (
            &["--dialect", "vasm", "--tos", "--exe", "game.s"][..],
            "choose one",
        ),
        (&["--dialect", "acme", "--tos", "game.s"], "68000 dialect"),
    ] {
        let output = dir.run(args);
        assert!(!output.status.success());
        assert!(stderr(&output).contains(message), "{}", stderr(&output));
        assert!(!dir.0.join("game.prg").exists());
    }
}

#[test]
fn fix_ups_tos_would_miss_are_warned_about() {
    for (source, message) in [
        ("x:\tdc.l x\n", "at the start of the program"),
        ("\tnop\nx:\tdc.b 1\n\tdc.l x\n", "at an odd address"),
        (
            "\tnop\nx:\tdc.l x\n\tds.b 251\n\tdc.l x\n",
            "or any after it",
        ),
    ] {
        let result = asm198x::assemble_vasm_tos_files(source, "x.s", &MemoryLoader::new())
            .expect("assembles");
        assert!(
            result.warnings.iter().any(|w| w.message.contains(message)),
            "{message}: {:?}",
            result.warnings
        );
    }
}
