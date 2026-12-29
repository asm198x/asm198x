//! `asm198x share` (#949): a Mega Drive's two programs, built one after the
//! other, with the 68000 using the Z80's labels.
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("asm198x-share-{name}-{}", std::process::id()));
        std::fs::create_dir(&path).expect("scratch");
        Self(path)
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.0.join(name), text).expect(name);
    }

    fn run(&self, line: &str) -> Output {
        Command::new(env!("CARGO_BIN_EXE_asm198x"))
            .current_dir(&self.0)
            .args(line.split_whitespace())
            .output()
            .expect("CLI")
    }

    fn ok(&self, line: &str) -> Output {
        let run = self.run(line);
        assert!(run.status.success(), "{line}: {run:?}");
        run
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const SOUND: &str = "\torg 0\nstart:\tdi\nwait:\tld a,(mailbox)\n\tor a\n\tjr z,wait\n\thalt\n\torg $1f00\nmailbox:\tdb 0\n";

#[test]
fn a_68000_program_uses_the_z80s_labels() {
    let dir = Scratch::new("both");
    dir.write("sound.asm", SOUND);
    dir.write(
        "game.s",
        "\tinclude \"sound.inc\"\n\torg $200\n\tmove.b #1,z80_mailbox\n\tlea z80_start,a0\n",
    );
    dir.ok("--dialect pasmonext --cpu z80 sound.asm -o sound.bin --debug");
    dir.ok("share --machine mega-drive --to 68000 --prefix z80_ sound.debug198x -o sound.inc");
    dir.ok("--dialect vasm game.s -o game.bin");
    assert_eq!(
        std::fs::read(dir.path().join("game.bin")).expect("image"),
        [
            0x13, 0xFC, 0x00, 0x01, 0x00, 0xA0, 0x1F, 0x00, // move.b #1,$A01F00
            0x41, 0xF9, 0x00, 0xA0, 0x00, 0x00, // lea $A00000,a0
        ]
    );
}

#[test]
fn a_mistake_writes_nothing() {
    let dir = Scratch::new("mistakes");
    dir.write("sound.asm", SOUND);
    dir.ok("--dialect pasmonext --cpu z80 sound.asm -o sound.bin --debug");
    for (line, expected) in [
        ("share --to 68000 sound.debug198x -o x", "share needs"),
        (
            "share --machine amiga500 --to 68000 sound.debug198x -o x",
            "it knows mega-drive",
        ),
        (
            "share --machine mega-drive --to 6502 sound.debug198x -o x",
            "it has 68000 and z80",
        ),
        (
            "share --machine mega-drive --to 68000 sound.asm -o x",
            "is not a debug sidecar",
        ),
        (
            "share --machine mega-drive --to 68000 sound.debug198x -o sound.debug198x",
            "refusing to overwrite",
        ),
    ] {
        let run = dir.run(line);
        assert!(!run.status.success(), "{line}");
        let message = String::from_utf8_lossy(&run.stderr);
        assert!(message.contains(expected), "{line}: {message}");
        assert!(!dir.path().join("x").exists(), "{line}");
    }
}
