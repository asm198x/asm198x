//! `label+1`, `label+*` and where SjASMPlus looks for an `INCLUDE`, against
//! what SjASMPlus 1.24.0 wrote for each program.

use std::fs;
use std::path::Path;
use std::process::Command;

use asm198x::assemble_sjasmplus;

fn bytes(source: &str) -> Vec<u8> {
    assemble_sjasmplus(source)
        .unwrap_or_else(|error| panic!("{source}: {error}"))
        .bytes
}

#[test]
fn a_label_with_an_offset_is_inside_the_instruction_after_it() {
    let programs: [(&str, &[u8]); 9] = [
        ("s+1: ld a,5\n dw s\n", &[0x3E, 5, 1, 0]),
        ("s+*: ld ix,5\n dw s\n", &[0xDD, 0x21, 5, 0, 2, 0]),
        // Read before it is defined.
        (
            " dup 2\n ld (s+1),a\n edup\ns+*: jp 5\n",
            &[0x32, 8, 0, 0x32, 8, 0, 0xC3, 5, 0],
        ),
        ("s+1 equ 5\n dw s\n", &[6, 0]),
        ("s+2=5\n dw s\n", &[7, 0]),
        ("s: nop\n.l+1: ld a,5\n dw .l\n", &[0, 0x3E, 5, 2, 0]),
        (
            " module q\ns+1: ld a,5\n endmodule\n dw q.s\n",
            &[0x3E, 5, 1, 0],
        ),
        (
            " disp $8000\ns+1: ld a,1\n ent\n dw s\n",
            &[0x3E, 1, 1, 0x80],
        ),
        // `$$$` gives the start of the instruction.
        (
            " device zxspectrum48\n org $8000\ns+1: ld a,5\n dw s,$$$s\n",
            &[0x3E, 5, 1, 0x80, 0, 0x80],
        ),
    ];
    for (source, expected) in programs {
        assert_eq!(bytes(source), expected, "{source}");
    }
}

#[test]
fn a_relocation_table_has_the_labels_uses() {
    let source = " relocate_start\nt+*: ld hl,t\nu+1: ld de,u\n relocate_end\n relocate_table\n";
    assert_eq!(bytes(source), [0x21, 1, 0, 0x11, 4, 0, 1, 0, 4, 0]);
}

#[test]
fn a_label_named_after_a_condition_and_an_index_with_an_argument() {
    assert_eq!(bytes("m: ld hl,m\nz: ld a,z\n"), [0x21, 0, 0, 0x3E, 3]);
    let source = " defarray a 2,3,4,0,1\n macro m i?\n.ii=-i?\n dup i?\n db a[.ii+i?]\n.ii=.ii+1\n \
                  edup\n endm\n m 4\n";
    assert_eq!(bytes(source), [2, 3, 4, 0]);
}

/// Assembles `root` in `folder`, run from there, with `options`.
fn run(folder: &Path, options: &[&str], root: &str) -> Result<Vec<u8>, String> {
    let out = folder.join("out.bin");
    let _ = fs::remove_file(&out);
    let ran = Command::new(env!("CARGO_BIN_EXE_asm198x"))
        .current_dir(folder)
        .args(["--dialect", "sjasmplus"])
        .args(options)
        .args([root, "-o", "out.bin"])
        .output()
        .expect("asm198x runs");
    if ran.status.success() {
        Ok(fs::read(out).expect("the output"))
    } else {
        Err(String::from_utf8_lossy(&ran.stderr).into_owned())
    }
}

#[test]
fn an_include_is_looked_for_beside_the_file_then_in_i_then_where_it_runs() {
    let folder =
        std::env::temp_dir().join(format!("asm198x-include-search-{}", std::process::id()));
    for made in ["part", "one", "two"] {
        fs::create_dir_all(folder.join(made)).expect("a folder");
    }
    let write = |name: &str, text: &str| fs::write(folder.join(name), text).expect("a file");
    write("root.asm", " include \"part/a.asm\"\n");
    write("part/a.asm", " include \"y.asm\"\n incbin \"z.bin\"\n");
    write("z.bin", "Z");
    write("y.asm", " db 1\n");
    assert_eq!(run(&folder, &[], "root.asm"), Ok(vec![1, b'Z']));
    // The root in another folder than the one it runs in.
    assert_eq!(run(&folder, &[], "part/a.asm"), Ok(vec![1, b'Z']));
    write("two/y.asm", " db 2\n");
    assert_eq!(run(&folder, &["-I", "two"], "root.asm"), Ok(vec![2, b'Z']));
    write("one/y.asm", " db 3\n");
    let both = ["-I", "one", "-I", "two"];
    assert_eq!(run(&folder, &both, "root.asm"), Ok(vec![3, b'Z']));
    write("part/y.asm", " db 4\n");
    assert_eq!(run(&folder, &both, "root.asm"), Ok(vec![4, b'Z']));
    write("part/a.asm", " include \"none.asm\"\n");
    let refused = run(&folder, &both, "root.asm").expect_err("no such file");
    assert!(refused.contains("none.asm` was not found"), "{refused}");
    assert!(!refused.contains('\u{1}'), "{refused}");
    fs::remove_dir_all(&folder).expect("removed");
}
