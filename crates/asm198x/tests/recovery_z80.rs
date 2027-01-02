//! Z80 recovery as PasmoNext source: every encoding survives, and a Spectrum
//! program comes back with its own names.
use asm198x::{RecoveryOptions, assemble_pasmo, assemble_pasmonext, debug_info, recover_z80};

mod support;
use support::scratch;

fn all_code(origin: u16, bytes: &[u8]) -> RecoveryOptions {
    let mut options = RecoveryOptions::new(origin);
    options
        .code
        .push(u32::from(origin)..u32::from(origin) + bytes.len() as u32);
    options
}

fn with_sidecar(source: &str) -> (Vec<u8>, RecoveryOptions) {
    let result = assemble_pasmo(source).expect("source assembles");
    let info = debug_info(&result, "z80", "pasmonext", "program.asm");
    let mut options = all_code(result.origin.expect("origin"), &result.bytes);
    options.debug = Some(info);
    (result.bytes, options)
}

fn has_line(source: &str, wanted: &str) -> bool {
    source
        .lines()
        .any(|line| line.split_whitespace().eq(wanted.split_whitespace()))
}

/// Every form of the plain Z80 and then the Z80N, with a few operand values.
fn forms() -> Vec<(Vec<u8>, bool)> {
    let mut cases = Vec::new();
    for (set, z80n) in [(&isa::z80::SET, false), (&isa::z80::NEXT, true)] {
        for form in set.instructions.iter().flat_map(|insn| insn.forms) {
            let operands = form.len() - form.opcode.len() - form.suffix.len();
            for operand in [0, 1, 0x7f, 0x80, 0xff] {
                let mut bytes = form.opcode.to_vec();
                bytes.resize(form.opcode.len() + operands, operand);
                bytes.extend(form.suffix);
                cases.push((bytes, z80n));
            }
        }
    }
    cases
}

const PROGRAM: &str = "\
 org 32768
BORDER equ 254
SYSVAR equ 23672
start:
 di
 ld hl,interrupt
 ld ($FDFE),hl
 ld a,(SYSVAR)
 out (BORDER),a
 ei
main_loop:
 halt
 ld ix,greeting
 call print
 jr nz,main_loop
 jp start
interrupt:
 push af
 ld a,(frames)
 inc a
 ld (frames),a
 pop af
 ei
 reti
print:
.next
 ld a,(ix+0)
 or a
 ret z
 inc ix
 djnz .next
 ret
greeting: defm \"ab\",0
state:
frames: defb 7,8
";

#[test]
fn every_form_survives_recovery() {
    let cases = forms();
    assert!(cases.len() > 5 * 800, "{}", cases.len());
    // Five operand values for each form, so each one meets both origins.
    for ((bytes, z80n), origin) in cases.into_iter().zip([0x0000, 0x8000].into_iter().cycle()) {
        let source = recover_z80(&bytes, &all_code(origin, &bytes), z80n)
            .unwrap_or_else(|e| panic!("{bytes:02x?} at {origin:04x}: {e}"));
        assert_eq!(
            assemble_pasmonext(&source).expect("rebuild").bytes,
            bytes,
            "{source}"
        );
    }
}

#[test]
fn next_opcodes_are_data_unless_asked_for() {
    let bytes = [0xed, 0x30, 0xc9]; // MUL D,E on the Z80N only
    let source = recover_z80(&bytes, &all_code(0x8000, &bytes), false).expect("Z80");
    assert!(!source.contains("MUL"), "{source}");
    assert_eq!(assemble_pasmo(&source).expect("rebuild").bytes, bytes);
    let source = recover_z80(&bytes, &all_code(0x8000, &bytes), true).expect("Z80N");
    assert!(source.contains("MUL"), "{source}");
}

#[test]
fn second_encodings_of_one_instruction_keep_their_bytes() {
    // ED 6B nn nn and ED 4C also mean LD HL,(nn) and NEG. Source text can't
    // say which encoding it wants, so they have to stay bytes.
    for bytes in [
        vec![0xed, 0x6b, 0x34, 0x12],
        vec![0xed, 0x4c],
        vec![0xdd, 0xdd],
    ] {
        let source = recover_z80(&bytes, &all_code(0x8000, &bytes), false).expect("recovery");
        assert!(
            source.contains("DEFB $ED") || source.contains("DEFB $DD"),
            "{source}"
        );
        assert_eq!(assemble_pasmo(&source).expect("rebuild").bytes, bytes);
    }
}

#[test]
fn restarts_calls_and_branches_get_labels() {
    // RST $08, JR back to it, CALL $0000, and a wrapping DJNZ.
    let bytes = [
        0xcf, 0x18, 0xfd, 0xcd, 0x00, 0x00, 0x10, 0x80, 0xc3, 0x01, 0x16,
    ];
    let source = recover_z80(&bytes, &all_code(0, &bytes), false).expect("recovery");
    for line in ["RST $08", "l_0008:", "CALL l_0000", "JR l_0000", "JP $1601"] {
        assert!(has_line(&source, line), "{line} missing from:\n{source}");
    }
    assert!(source.contains("wraps the address space"), "{source}");
}

#[test]
fn a_spectrum_program_keeps_its_names() {
    let (bytes, options) = with_sidecar(PROGRAM);
    let source = recover_z80(&bytes, &options, false).expect("recovery");
    for line in [
        "start:",
        "LD HL,interrupt",
        "interrupt:",
        "LD IX,greeting",
        "LD A,(frames)",
        "LD A,(SYSVAR)",
        "OUT ($FE),A",
        "BORDER EQU $FE",
        "CALL print",
        "JR NZ,main_loop",
        "JP start",
        "DEFB $61, $62, $00",
        "DEFB $07, $08",
    ] {
        assert!(has_line(&source, line), "{line} missing from:\n{source}");
    }
    assert!(!source.contains("l_"), "{source}");
    // It is source to edit: one more instruction moves everything after it.
    let edited = source.replace("        DI\n", "        DI\n        NOP\n");
    let longer = PROGRAM.replace(" di\n", " di\n nop\n");
    assert_eq!(
        assemble_pasmo(&edited).expect("edited").bytes,
        assemble_pasmo(&longer).expect("longer").bytes
    );
}

#[test]
fn register_and_condition_names_are_respelled() {
    let (bytes, mut options) = with_sidecar(" org 32768\nplace: jp place\n");
    for name in ["a", "hl", "NZ", "c", "ld", "equ", "mod", "nul", "defined"] {
        options.debug.as_mut().expect("sidecar").symbols[0].name = name.into();
        let source = recover_z80(&bytes, &options, false).expect("recovery");
        assert!(has_line(&source, &format!("JP {name}_")), "{source}");
    }
}

#[test]
fn a_sidecar_for_the_6502_is_refused() {
    let (bytes, mut options) = with_sidecar(" org 32768\n ret\n");
    options.debug.as_mut().expect("sidecar").header.cpu = "6502".into();
    let error = recover_z80(&bytes, &options, false).expect_err("refused");
    assert!(error.message.contains("`6502` CPU"), "{error}");
}

fn cli(args: &[&str]) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_asm198x"))
        .args(args)
        .output()
        .expect("CLI")
}

#[test]
fn cli_picks_the_cpu_from_the_dialect_the_option_or_the_sidecar() {
    let tmp = scratch::dir("recovery-z80");
    let input = tmp.join("program.bin");
    let sidecar = tmp.join("program.debug198x");
    let (bytes, options) = with_sidecar(" org 32768\nstart: ld a,1\n ret\n");
    std::fs::write(&input, &bytes).expect("binary");
    std::fs::write(&sidecar, options.debug.expect("sidecar").to_ndjson()).expect("sidecar");
    let input = input.to_str().expect("path");
    let sidecar = sidecar.to_str().expect("path");
    for flags in [
        vec!["-d", "pasmonext", "--org", "0x8000"],
        vec!["--cpu", "z80", "--org", "0x8000"],
        vec!["--sidecar", sidecar],
        vec!["--sidecar", sidecar, "-d", "pasmonext"],
    ] {
        let mut args = vec!["disasm", "--recover", "--code", "0x8000:0x8003", input];
        args.extend(&flags);
        let result = cli(&args);
        let message = String::from_utf8_lossy(&result.stderr).into_owned();
        assert!(result.status.success(), "{flags:?}: {message}");
        assert!(message.contains("as PasmoNext source"), "{message}");
        let source = String::from_utf8(result.stdout).expect("source");
        assert!(source.contains("LD A,$01"), "{source}");
    }
    for flags in [
        vec!["-d", "sjasmplus"],
        vec!["-d", "acme", "--cpu", "z80"],
        vec!["-d", "acme", "--sidecar", sidecar],
    ] {
        let mut args = vec!["disasm", "--recover", input];
        args.extend(&flags);
        let result = cli(&args);
        assert!(!result.status.success(), "{flags:?}");
        assert!(result.stdout.is_empty());
    }
}

/// Assemble with the real PasmoNext 0.1.3, which its command calls `pasmo`.
fn pasmonext(source: &str, tmp: &std::path::Path) -> Vec<u8> {
    let (input, output) = (tmp.join("recovered.asm"), tmp.join("reference.bin"));
    std::fs::write(&input, source).expect("source");
    let _ = std::fs::remove_file(&output);
    let result = std::process::Command::new("pasmo")
        .arg(&input)
        .arg(&output)
        .output()
        .expect("PasmoNext required");
    assert!(
        result.status.success(),
        "{source}\n{}",
        String::from_utf8_lossy(&result.stderr)
    );
    std::fs::read(&output).expect("reference output")
}

#[test]
#[ignore = "requires PasmoNext"]
fn pasmonext_rebuilds_every_form_and_respelled_name() {
    let tmp = scratch::dir("recovery-pasmonext");
    for (bytes, z80n) in forms() {
        let source = recover_z80(&bytes, &all_code(0x8000, &bytes), z80n).expect("recovery");
        assert_eq!(pasmonext(&source, &tmp), bytes, "{source}");
    }
    let (bytes, mut options) = with_sidecar(" org 32768\nplace: jp place\n");
    for name in [
        "a", "nz", "ld", "equ", "mod", "nul", "message", ".x", "_x", "x",
    ] {
        options.debug.as_mut().expect("sidecar").symbols[0].name = name.into();
        let source = recover_z80(&bytes, &options, false).expect("recovery");
        assert_eq!(pasmonext(&source, &tmp), bytes, "{source}");
    }
}

fn asm_files(folder: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(folder).expect("folder").flatten() {
        let path = entry.path();
        if path.is_dir() {
            asm_files(&path, found);
        } else if path.extension().is_some_and(|e| e == "asm") {
            found.push(path);
        }
    }
}

/// Every Spectrum program in the Code198x samples, marked as code from end
/// to end. Each must rebuild in Asm198x and PasmoNext, and no statement that
/// was an instruction in the original may come back as data.
#[test]
#[ignore = "requires PasmoNext and the Code198x checkout"]
fn curriculum_programs_come_back_with_their_names() {
    let root = support::verdicts::code_samples_root().expect("Code198x checkout");
    let tmp = scratch::dir("recovery-curriculum");
    let mut sources = Vec::new();
    asm_files(
        &root.join("code-samples/sinclair-zx-spectrum/assembly"),
        &mut sources,
    );
    let mut programs = 0;
    for path in sources {
        let name = path.to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&path).expect("source");
        let loader = asm198x::source::FsLoader::new(path.parent().expect("folder"), Vec::new());
        // Fragments that a program includes don't assemble alone.
        let Ok(original) = asm198x::assemble_pasmo_files(&text, &name, &loader) else {
            continue;
        };
        let Some(origin) = original.origin.filter(|_| !original.bytes.is_empty()) else {
            continue;
        };
        let info = debug_info(&original, "z80", "pasmonext", &name);
        let mut options = all_code(origin, &original.bytes);
        options.debug = Some(info);
        let source =
            recover_z80(&original.bytes, &options, false).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(pasmonext(&source, &tmp), original.bytes, "{name}");
        let rebuilt = assemble_pasmo(&source).expect("rebuild");
        let lines: Vec<_> = source.lines().collect();
        for instruction in &original.debug.cycles {
            let at = instruction.offset;
            let line = rebuilt
                .debug
                .lines
                .iter()
                .find(|line| line.offset == at)
                .map_or("", |line| lines[line.line as usize - 1].trim());
            assert!(
                !line.is_empty() && !line.starts_with("DEFB"),
                "{name}: the instruction at offset {at} came back as `{line}`"
            );
        }
        programs += 1;
    }
    eprintln!("{programs} programs");
    assert!(programs > 0);
}
