//! Source-direction differential: does asm198x accept what the reference tool does?
//!
//! The [`conformance`](tests/conformance) audit is *disassembler-anchored* — it
//! synthesises bytes, disassembles them, and checks the **encode** direction. By
//! construction it can never catch the opposite failure: **source the reference
//! assembler accepts but asm198x rejects** (an unparsed operator, a missing
//! mnemonic, an addressing-mode syntax we don't handle). Every parser gap logged
//! against this project belongs to that class, and it slips past the sweep.
//!
//! This audit closes the gap. Each [`Probe`] is a snippet of source; we assemble
//! it with **our** library entry point and, in parallel, with the **reference**
//! tool, then require: *if the reference accepts it, so must we, byte-for-byte.*
//! The reference gets an origin prefix so it loads at `$0000` (our fixed origin);
//! a probe the reference rejects is out of scope (skipped, not a failure).
//!
//! A probe carries an optional `gap: Some(issue)` marker — a **known** parser gap
//! tracked by that GitHub issue, expected to fail today. The test stays green
//! while gaps are open, but the ledger is kept honest two ways:
//!   * a probe with **no** marker that stops matching is a **regression**;
//!   * a probe **with** a marker that starts matching means the bug is fixed —
//!     the test fails asking you to delete the marker, so the list can't rot.
//!
//! `#[ignore]`d like the other cross-checks — it shells out to the reference
//! assemblers. Run:
//!
//! ```text
//! cargo test --test differential -- --ignored --nocapture
//! ```

use std::fs;
use std::path::Path;

#[path = "differential/acme_language.rs"]
mod acme_language;
mod support;

use std::process::Command;
use verdict_corpus::Suite;

fn have(bin: &str) -> bool {
    Command::new(bin).output().is_ok()
}

/// One source snippet, assembled by both sides.
struct Probe {
    /// `acme` | `pasmo` | `sjasmplus` | `lwasm` | `vasm` | `ca65-816`.
    dialect: &'static str,
    note: &'static str,
    /// Source body — no origin directive (we assemble at `$0000`; the reference
    /// gets the origin it needs prepended).
    body: &'static str,
    /// `Some(issue)` if this is a *known* parser gap tracked by that issue and
    /// expected to fail today; `None` if it must pass (a regression guard).
    gap: Option<u32>,
}

const fn ok(dialect: &'static str, note: &'static str, body: &'static str) -> Probe {
    Probe {
        dialect,
        note,
        body,
        gap: None,
    }
}
// **The ledger.** A `gap` marks a form the reference accepts and we refuse.
// The 1.0 bar's item 4 (`decisions/v1-scope.md`) is met only while there are
// none, a state to be kept rather than a milestone to be passed: the next gap
// anyone measures gets a marker, and closing it takes the marker out.
//
// Closed in order: the U4d/#26 batch (acme `!pet`/`!align`/`!zone`/`!set`,
// ca65 `.dword`/`.dbyt`/`.asciiz`, sjasmplus `byte`, lwasm
// `fill`/`zmb`/`fqb`), then #67's conditional forms, then the two that were
// never conditional syntax — `:` as a statement separator (#98) and
// forward-symbol conditions (#99) — then #205 and #128, then the ones
// ACME's older reader had (#1388).
// Unused while the ledger is empty, and kept for the next gap measured.
#[allow(dead_code)]
const fn gap(dialect: &'static str, note: &'static str, body: &'static str, issue: u32) -> Probe {
    Probe {
        dialect,
        note,
        body,
        gap: Some(issue),
    }
}

/// The reference tool for a dialect (also the PATH gate).
fn tool(dialect: &str) -> &'static str {
    match dialect {
        "acme" => "acme",
        "pasmonext" => "pasmo",
        "sjasmplus" => "sjasmplus",
        "z80n" => "sjasmplus",
        "lwasm" => "lwasm",
        "vasm" => "vasmm68k_mot",
        // vasm's default invocation, optimiser on (#969): a flat binary, and
        // the hunk executable the Amiga curriculum builds. The multi-file
        // probes (U6) use `vasm-exe` too.
        "vasm-bin" | "vasm-exe" | "vasm-tos" => "vasmm68k_mot",
        "ca65-816" => "ca65",
        // The main ca65 reader, linked flat (lang198x docs/plans/ca65-front-end.md).
        "ca65" => "ca65",
        "ca65-huc6280" => "ca65",
        // The NES assemble+link path (U5): ca65 + ld65 with the fixed nes.cfg.
        "ca65-nes" => "ca65",
        "rgbasm" => "rgbasm",
        // Banked ROMs cannot use `-x` (it forces one 32K bank), so they get
        // their own leg with the padded `rgblink` recipe.
        "rgbasm-banked" => "rgbasm",
        // The asl chips (U4): one arbiter for the family (asl + p2bin).
        "8080" | "tms9900" | "cp1610" => "asl",
        other => panic!("no reference tool for dialect `{other}`"),
    }
}

/// What the reference tool did with a probe.
enum RefResult {
    /// It assembled the probe to these bytes.
    Accepted(Vec<u8>),
    /// It refused the probe and said why: a fact about the source, recorded
    /// like any other answer so a tool update that starts rejecting a form
    /// shows up as an answer that moved rather than one that vanished.
    Rejected(String),
    /// Nothing to record: a crash, a signal, a silent failure or an I/O error
    /// says nothing about the source.
    NoVerdict,
}

/// Assemble `body` with the reference tool at origin `$0000`.
fn reference(tmp: &Path, dialect: &str, body: &str) -> RefResult {
    let rejection = std::cell::RefCell::new(None);
    match reference_bytes(tmp, dialect, body, &rejection) {
        Some(bytes) => RefResult::Accepted(bytes),
        None => match rejection.into_inner() {
            Some(diagnostic) => RefResult::Rejected(diagnostic),
            None => RefResult::NoVerdict,
        },
    }
}

/// The tool's own account of a refusal, the conformance suite's rule: a
/// non-zero exit is a rejection only when the tool said something, and a
/// signal never is. Only error lines are kept (stderr first, else stdout),
/// with the scratch path replaced, so the recorded text is stable across runs
/// and machines.
fn rejection_of(tmp: &Path, finished: &std::process::Output) -> Option<String> {
    finished.status.code()?;
    let stderr = String::from_utf8_lossy(&finished.stderr);
    let stdout = String::from_utf8_lossy(&finished.stdout);
    let text = if stderr.trim().is_empty() {
        stdout
    } else {
        stderr
    };
    let errors: Vec<&str> = text
        .lines()
        // An error line, not a summary: "Pass 1 complete (0 errors)" and a
        // timing line would make the recorded text differ run to run.
        .filter(|line| {
            line.to_ascii_lowercase().contains("error:") || line.trim_start().starts_with("ERROR")
        })
        .collect();
    let diagnostic = if errors.is_empty() {
        text.trim().to_string()
    } else {
        errors.join("\n")
    };
    let diagnostic = diagnostic.replace(tmp.to_string_lossy().as_ref(), "<scratch>");
    (!diagnostic.trim().is_empty()).then_some(diagnostic)
}

/// The reference's bytes, or `None` — with `rejection` set when the tool
/// refused the source rather than failing to run.
fn reference_bytes(
    tmp: &Path,
    dialect: &str,
    body: &str,
    rejection: &std::cell::RefCell<Option<String>>,
) -> Option<Vec<u8>> {
    let out = tmp.join("ref.out");
    let _ = fs::remove_file(&out);
    let run = |cmds: Vec<Command>| -> Option<()> {
        for mut c in cmds {
            let finished = support::run::output(c.current_dir(tmp), body).ok()?;
            if !finished.status.success() {
                *rejection.borrow_mut() = rejection_of(tmp, &finished);
                return None;
            }
        }
        Some(())
    };
    match dialect {
        "acme" => {
            let src = tmp.join("ref.a");
            fs::write(&src, format!("* = $0000\n{body}")).ok()?;
            let mut c = Command::new("acme");
            c.args(["-f", "cbm", "-o"]).arg(&out).arg(&src);
            run(vec![c])?;
            // acme `cbm` output is a 2-byte load address then the data.
            let r = fs::read(&out).ok()?;
            (r.len() >= 2).then(|| r[2..].to_vec())
        }
        "pasmonext" => {
            let src = tmp.join("ref.z80");
            fs::write(&src, body).ok()?;
            let mut c = Command::new("pasmo");
            c.arg(&src).arg(&out);
            run(vec![c])?;
            fs::read(&out).ok()
        }
        "sjasmplus" | "z80n" => {
            // Z80N opcodes are gated behind a device selection in sjasmplus.
            let src = tmp.join("ref.asm");
            let source = if dialect == "z80n" {
                format!("\tDEVICE ZXSPECTRUMNEXT\n{body}")
            } else {
                body.to_string()
            };
            fs::write(&src, source).ok()?;
            let mut c = Command::new("sjasmplus");
            c.arg("--nologo")
                .arg(format!("--raw={}", out.display()))
                .arg(&src);
            run(vec![c])?;
            fs::read(&out).ok()
        }
        "lwasm" => {
            let src = tmp.join("ref.asm");
            fs::write(&src, body).ok()?;
            let mut c = Command::new("lwasm");
            c.args(["--6809", "--raw", "-o"]).arg(&out).arg(&src);
            run(vec![c])?;
            fs::read(&out).ok()
        }
        "vasm" => {
            let src = tmp.join("ref.s");
            fs::write(&src, body).ok()?;
            let mut c = Command::new("vasmm68k_mot");
            c.args(["-Fbin", "-no-opt", "-quiet", "-o"])
                .arg(&out)
                .arg(&src);
            run(vec![c])?;
            fs::read(&out).ok()
        }
        // The default invocation, optimiser on. The hunk executable is written
        // without vasm's symbol table, which Asm198x never writes.
        "vasm-bin" | "vasm-exe" | "vasm-tos" => {
            let src = tmp.join("ref.s");
            fs::write(&src, body).ok()?;
            let mut c = Command::new("vasmm68k_mot");
            if dialect == "vasm-bin" {
                c.arg("-Fbin");
            } else if dialect == "vasm-tos" {
                c.args(["-Ftos", "-nosym"]);
            } else {
                c.args(["-Fhunkexe", "-kick1hunks", "-nosym"]);
            }
            c.args(["-quiet", "-o"]).arg(&out).arg(&src);
            run(vec![c])?;
            fs::read(&out).ok()
        }
        // rgbasm assembles to an object file that rgblink turns into a binary,
        // like ca65/ld65 below. `-x` keeps the image unpadded so the bytes are
        // the program's and not a ROM's trailing fill.
        "rgbasm" | "rgbasm-banked" => {
            let src = tmp.join("ref.asm");
            let obj = tmp.join("ref.o");
            fs::write(&src, body).ok()?;
            let _ = fs::remove_file(&obj);
            let mut a = Command::new("rgbasm");
            a.arg("-o").arg(&obj).arg(&src);
            let mut l = Command::new("rgblink");
            // `-x` keeps the image unpadded, which is what a ROM0-only program
            // should match. It also forces a single 32K bank, so a banked
            // program is linked without it and compared against the padded ROM.
            if dialect == "rgbasm" {
                l.arg("-x");
            }
            l.arg("-o").arg(&out).arg(&obj);
            run(vec![a, l])?;
            fs::read(&out).ok()
        }
        // The probe is the whole file, linked under the flat layout replay
        // uses, so the two cannot frame it differently.
        "ca65" => {
            let src = tmp.join("ref.s");
            let obj = tmp.join("ref.o");
            let cfg = tmp.join("flat6502.cfg");
            fs::write(&cfg, support::verdicts::CA65_FLAT_CFG).ok()?;
            fs::write(&src, body).ok()?;
            let _ = fs::remove_file(&obj);
            let mut a = Command::new("ca65");
            a.arg(&src).arg("-o").arg(&obj);
            let mut l = Command::new("ld65");
            l.arg("-C").arg(&cfg).arg(&obj).arg("-o").arg(&out);
            run(vec![a, l])?;
            fs::read(&out).ok()
        }
        "ca65-816" => {
            let src = tmp.join("ref.s");
            let obj = tmp.join("ref.o");
            let cfg = tmp.join("flat816.cfg");
            fs::write(
                &cfg,
                "MEMORY { MAIN: start=$0000, size=$10000, fill=no, file=%O; }\n\
                 SEGMENTS { CODE: load=MAIN, type=ro; }\n",
            )
            .ok()?;
            fs::write(&src, format!(".p816\n.segment \"CODE\"\n{body}")).ok()?;
            let _ = fs::remove_file(&obj);
            let mut a = Command::new("ca65");
            a.args(["--cpu", "65816"]).arg(&src).arg("-o").arg(&obj);
            let mut l = Command::new("ld65");
            l.arg("-C").arg(&cfg).arg(&obj).arg("-o").arg(&out);
            run(vec![a, l])?;
            fs::read(&out).ok()
        }
        _ => None,
    }
}

/// Assemble `body` with our library; `None` if we reject it.
fn ours(dialect: &str, body: &str) -> Option<Vec<u8>> {
    // Framing lives in `support::verdicts` so live arbitration and the tool-free
    // replay assemble a probe identically. Two copies drifting by one line would
    // make every replay lookup miss and leave that suite green while checking
    // nothing (#61).
    support::verdicts::assemble_probe(dialect, body)?.ok()
}

/// Which CPU's corpus a probe's verdict belongs in. `z80n` is kept apart from
/// `Z80`: the Next's extension is a different instruction set, and filing its
/// facts under the base CPU would make the corpus claim more than it knows.
fn probe_cpu(dialect: &str) -> &'static str {
    match dialect {
        "acme" => "6502",
        "pasmonext" | "sjasmplus" => "Z80",
        "z80n" => "Z80N",
        "lwasm" => "6809",
        "vasm" | "vasm-bin" | "vasm-exe" | "vasm-tos" => "68000",
        "ca65-816" => "65816",
        "ca65" => "6502",
        "rgbasm" | "rgbasm-banked" => "SM83",
        other => panic!("no corpus CPU for dialect `{other}`"),
    }
}

/// Every probe: [`PROBES`], and the ones for the whole of ACME's language.
fn probes() -> impl Iterator<Item = &'static Probe> {
    PROBES.iter().chain(acme_language::PROBES)
}

/// The probe corpus: a spread of forms each dialect handles today (regression
/// guards, `gap: None`) plus every known parser gap (`gap: Some(issue)`), so the
/// file doubles as a live ledger of the open front-end issues.
#[rustfmt::skip]
const PROBES: &[Probe] = &[
    // ---- acme / 6502 --------------------------------------------------------
    ok ("acme", "immediate + absolute",  " lda #$01\n sta $d020\n rts\n"),
    ok ("acme", "lo/hi byte < >",        " lda #<$1234\n ldx #>$1234\n"),
    ok ("acme", "indexed + indirect",    " lda ($10,x)\n sta ($10),y\n jmp ($1234)\n"),
    ok ("acme", "!byte / !word",         " !byte 1,2,3\n !word $1234\n"),
    ok ("acme", "binary literal %",      " lda #%1010\n"),
    ok ("acme", "operator % (modulo)",   " !byte 17 % 5\n"),
    ok ("acme", "modulo precedence",     " !byte 2 + 9 % 4 * 3\n"),
    ok ("acme", "modulo in a macro",     " !macro rem .a, .b { !byte .a % .b }\n+rem 17, 5\n"),
    ok ("acme", "operator &",            " lda #7&3\n"),
    ok ("acme", "operator |",            " lda #1|2\n"),
    ok ("acme", "operator ^ (power)",    " lda #5^3\n"),
    ok ("acme", "keyword XOR",           " lda #5 XOR 1\n"),
    ok ("acme", "keyword EOR",           " lda #5 EOR 1\n"),
    ok ("acme", "operator <<",           " lda #1<<3\n"),
    ok ("acme", "operator >>",           " lda #16>>2\n"),
    ok ("acme", "directive !pet",        " !pet \"hi\"\n"),
    ok ("acme", "directive !align",      " !align 255,0\n lda #1\n"),
    ok ("acme", "comparisons answer 1",  " !byte 2=2,2=3,2<>3,2<3,2>3\n"),
    ok ("acme", "prefix and infix < together", " !byte <$1234,2<3\n"),
    ok ("acme", "directive !fill",       " !fill 4\n lda #1\n"),
    ok ("acme", "!fill with a value",    " !fill 3,$ff\n lda #1\n"),
    // `!fi` is ACME's short spelling of `!fill`, not a conditional terminator.
    ok ("acme", "!fi is short for !fill", " !fi 3,$ff\n lda #1\n"),
    // Value ranges, at the corners each reference actually draws them
    // (asm198x#290). Only accepted forms are probed — the harness treats a
    // reference rejection as out of scope, which is exactly right here: the
    // refusals are asserted in each dialect's own tests, and what needs a
    // recorded fact is the *bytes* a reference produces for a value we used
    // to refuse.
    ok ("acme", "negative byte",         " !byte -1\n"),
    ok ("acme", "negative word",         " !word -1\n"),
    ok ("acme", "most negative word",    " !word -32768\n"),
    ok ("acme", "!be16 / !le16",         " !be16 $1234\n !le16 $1234\n"),
    ok ("acme", "!be24 / !le24",         " !be24 $123456\n !le24 $123456\n"),
    ok ("acme", "!be32 / !le32",         " !be32 $12345678\n !le32 $12345678\n"),
    ok ("acme", "sized takes a list",    " !be16 $1234, $5678\n"),
    ok ("acme", "sized spans signed",    " !be16 -32768\n !be16 65535\n"),
    ok ("acme", "!while tests first",    " !set i=0\n !while i<3 {\n !byte i\n !set i=i+1\n }\n"),
    ok ("acme", "!do tests after",       " !set i=5\n !do {\n !byte i\n } while i<3\n"),
    ok ("acme", "!do until inverts",     " !set i=0\n !do {\n !byte i\n !set i=i+1\n } until i=3\n"),
    ok ("acme", "loops nest",            " !set i=0\n !while i<2 {\n !set j=0\n !while j<2 {\n !byte i*10+j\n !set j=j+1\n }\n !set i=i+1\n }\n"),
    ok ("acme", "!pseudopc moves labels", " !pseudopc $2000 {\nfoo\n !byte <foo, >foo\n }\n"),
    ok ("acme", "!pseudopc keeps bytes",  " !byte $11\n !pseudopc $2000 {\n !byte $22\n }\n !byte $33\n"),
    ok ("acme", "!pseudopc restores",     " !pseudopc $2000 {\n !byte <*, >*\n }\n !byte <*, >*\n"),
    // Measured from the claimed address, not the real one.
    ok ("acme", "branch inside !pseudopc", " !pseudopc $2000 {\nl\tnop\n bne l\n }\n"),
    ok ("acme", "!addr binds a value",    " !addr foo = $c000\n lda foo\n"),
    ok ("acme", "!addr keeps zero page",  " !addr bar = $10\n lda bar\n"),
    // Without a value it is a label — the program counter, not a declaration.
    ok ("acme", "!addr with no value",    " !byte 1,2,3\n !addr foo\n !byte <foo, >foo\n"),
    ok ("acme", "!ct pet converts !text", " !ct pet\n !text \"aA[]@\"\n"),
    ok ("acme", "!ct scr converts !text", " !ct scr\n !text \"aA[]@\"\n"),
    // The pair the earlier "!raw agrees with !text" probe anticipated: with a
    // table named they no longer agree, and both halves are recorded.
    ok ("acme", "!raw ignores the table", " !ct pet\n !text \"ab\"\n !raw \"ab\"\n"),
    ok ("acme", "!ct block restores",     " !ct pet {\n !text \"a\"\n }\n !text \"a\"\n"),
    ok ("acme", "!xor masks a block",    " !xor $ff {\n !text \"ab\"\n }\n"),
    ok ("acme", "!xor masks the opcode", " !xor $ff {\n nop\n }\n"),
    ok ("acme", "!xor block restores",   " !xor $ff {\n !byte 1\n }\n !byte 1\n"),
    ok ("acme", "!xor masks combine",    " !xor $f0\n !byte 0\n !xor $0f\n !byte 0\n"),
    // The two that say what the mask is *for*: bytes the source wrote.
    ok ("acme", "!xor masks !fill",      " !xor $ff {\n !fill 2\n }\n"),
    ok ("acme", "!xor spares !skip",     " !xor $ff {\n !skip 2\n }\n"),
    ok ("acme", "directive !as / !rs",   " !as\n !rs\n lda #1\n"),
    ok ("acme", "directive !eof",        " nop\n !eof\n !!!garbage\n"),
    ok ("acme", "directive !endoffile",  " nop\n !endoffile\n lda\n"),
    ok ("acme", "directive !scrxor",     " !scrxor $80, \"ab\"\n"),
    // The pair that proves `!scrxor` is not `!xor` around `!scr`: the number
    // is neither converted nor masked.
    ok ("acme", "!scrxor spares numbers", " !scrxor $80, \"a\", 65, \"b\"\n"),
    ok ("acme", "!scrxor mask truncates", " !scrxor 511, \"a\"\n"),
    ok ("acme", "directive !skip",       " !skip 4\n lda #1\n"),
    ok ("acme", "!initmem fills !skip",  " !initmem $ff\n !skip 3\n"),
    // The one that says `!initmem` is not positional: the reservation is
    // written first and still takes the value.
    ok ("acme", "!initmem is not positional", " !skip 3\n !initmem $ff\n"),
    ok ("acme", "!initmem fills an org gap",  " !initmem $ff\n nop\n *=$0004\n nop\n"),
    ok ("acme", "backwards origins are placed by address",
        " *=$1004\n !byte $44\n *=$1000\n !byte $11\n *=$1002\n !byte $22\n"),
    ok ("acme", "a later overlapping region overwrites earlier bytes",
        " *=$1000\n !byte $11,$22\n *=$1001\n !byte $33\n"),
    ok ("acme", "initmem fills gaps between out-of-order regions",
        " !initmem $aa\n *=$1004\n !byte $44\n *=$1000\n !byte $11\n"),
    ok ("lwasm", "byte truncates up",    " fcb 256\n"),
    ok ("lwasm", "byte truncates down",  " fcb -129\n"),
    ok ("lwasm", "negative word",        " fdb -1\n"),
    ok ("lwasm", "word truncates",       " fdb 65536\n"),
    ok ("sjasmplus", "byte truncates",   " db 256\n"),
    ok ("sjasmplus", "negative word",    " dw -1\n"),
    ok ("sjasmplus", "operand truncates", " ld a,256\n"),
    ok ("pasmonext", "byte truncates",       " defb 256\n"),
    ok ("pasmonext", "negative word",        " defw -1\n"),
    ok ("pasmonext", "operand truncates",    " ld a,256\n"),
    // Fixed-point literals and the exactly-defined half of rgbasm's maths.
    // `1.0` is `$10000`, and the fraction truncates toward zero rather than
    // rounding, so `3.7` is `$3B333`.
    // sjasmplus's data directives beyond the shared Z80 set: widths, the two
    // terminator conventions, hex digit pairs and bit graphics.
    ok ("sjasmplus", "the wider data directives",
        "\tword $1234\n\tdword $12345678\n\tdd $12345678\n\tdefd $12345678\n\td24 $123456\n"),
    ok ("sjasmplus", "dz terminates and dc marks each string's last character",
        "\tdz \"ab\"\n\tdc \"ab\",3,\"cd\"\n\tdz 1,2\n"),
    ok ("sjasmplus", "hex digit pairs, with commas and without",
        "\tdh 11,22\n\thex 3344\n\tdefh 1122\n"),
    ok ("sjasmplus", "bit graphics, eight characters to a byte",
        "\tdg #-#-#-#-\n\tdefg ..##..##\n\tdg #-------#------#\n"),
    ok ("sjasmplus", "abyte adds an offset, and its two suffixed forms",
        "\tabyte 4 1,2\n\tabytec 0 \"ab\"\n\tabytez 4 1,2\n"),
    ok ("sjasmplus", "block fills, with a byte and without",
        "\tblock 3,$AA\n\tblock 2\n"),
    // The text layer: string symbols and string functions, resolved before the
    // parse. The index conventions are the part worth pinning — `STRSUB` is
    // 1-based with a length and `STRSLICE` 0-based with an end, and the two
    // searches differ in both base and miss value.
    ok ("rgbasm", "the string functions fold to text and numbers",
        "SECTION \"s\",ROM0[0]\ndb STRCAT(\"ab\",\"cd\")\n\
         db STRUPR(\"ab\"), STRLWR(\"CD\")\ndb STRSUB(\"abcd\", 2, 2)\n\
         db STRSLICE(\"abcd\", 1, 3)\ndb STRLEN(\"abc\")\n\
         db STRRPL(\"abab\",\"b\",\"X\")\n"),
    ok ("rgbasm", "the searches differ in base and in what a miss answers",
        "SECTION \"s\",ROM0[0]\n\
         db STRFIND(\"abc\",\"b\"), STRIN(\"abc\",\"b\"), STRRIN(\"abab\",\"b\")\n\
         db STRFIND(\"abc\",\"z\"), STRIN(\"abc\",\"z\")\n\
         db STRCMP(\"a\",\"b\"), STRCMP(\"b\",\"a\"), STRCMP(\"a\",\"a\")\n"),
    ok ("rgbasm", "string functions nest",
        "SECTION \"s\",ROM0[0]\ndb STRLEN(STRCAT(\"ab\",\"cd\"))\n\
         db STRUPR(STRSUB(\"abcd\", 2, 2))\n"),
    ok ("rgbasm", "EQUS substitutes text, and {} reaches inside a token",
        "SECTION \"s\",ROM0[0]\nDEF s EQUS \"$41\"\ndb s\n\
         DEF n EQUS \"4\"\ndb $1{n}\ndb \"s in a string\"\n"),
    ok ("rgbasm", "an EQUS may hold a quoted string, or a call",
        "SECTION \"s\",ROM0[0]\nDEF q EQUS \"\\\"ab\\\"\"\ndb STRLEN(q)\n\
         DEF j EQUS \"STRCAT(\\\"xy\\\",\\\"z\\\")\"\ndb j\n"),
    // `STRFMT` is printf's shape and not printf's rules: the flags come in a
    // fixed order, `#` marks the base rather than C's alternate form, and `%f`
    // reads a Q16.16 value — so a plain `1` is a very small fraction.
    ok ("rgbasm", "STRFMT's types, flags and widths",
        "SECTION \"s\",ROM0[0]\ndb STRFMT(\"%d|%u|%X|%x|%b|%o\", 42, -1, 255, 255, 5, 9)\n\
         db STRFMT(\"[%s]|100%%\", \"hi\")\n\
         db STRFMT(\"%5d|%05d|%-5d|%+d|%+06d|%06d\", 42, 42, 42, 42, 42, -42)\n\
         db STRFMT(\"%#x|%#b|%#o|%+#08x|% -6d|\", 255, 5, 9, 5, 42)\n"),
    ok ("rgbasm", "STRFMT reads %f as a fixed-point value",
        "SECTION \"s\",ROM0[0]\ndb STRFMT(\"%f|%f|%f\", 1.5, -1.5, 1)\n\
         db STRFMT(\"%.2f|%#f|%#014f\", 1.5, 1.5, 1.5)\n\
         db STRFMT(\"%.0f %.0f %.0f %.0f\", 0.5, 1.5, 2.5, -0.5)\n\
         db STRFMT(\"%.17f\", 0.1)\n"),
    // The pass folds a constants environment as it walks, so a number
    // argument may be a constant defined above the line, or an expression
    // over one.
    ok ("rgbasm", "a folded number may come from a constant above it",
        "SECTION \"s\",ROM0[0]\nDEF N EQU 7\ndb STRFMT(\"n=%d|%d\", N, N*2+1)\n\
         DEF M EQU N-5\ndb STRSUB(\"abcd\", M, 2)\n"),
    ok ("rgbasm", "fixed-point literals",
        "SECTION \"s\",ROM0[0]\ndl 3.7\ndl 1.0\ndl -1.5\ndl 0.5\ndl 0.1\ndl 0.3\n"),
    ok ("rgbasm", "digit separators in every radix and fixed-point component",
        "SECTION \"s\",ROM0[0]\ndb %1111_0000,%_10,$A_B,$_C,&1_7,&_7,2_5_5\n\
         dl 1_2.2_5,1.2_5q8\n"),
    ok ("rgbasm", "the RS offset counter and byte word long definitions",
        "SECTION \"s\",ROM0[0]\ndb _RS\nrsreset\nDEF Foo RB\nDEF Bar RB 2\nDEF Cat RW\n\
         DEF Dog RW 2\nDEF Elk RL\nDEF Fox RL 2\ndb Foo,Bar,Cat,Dog,Elk,Fox,_RS\n\
         rsset 7\nDEF Gap RB 0\nDEF Hat RB\ndb Gap,Hat,_RS\n"),
    ok ("rgbasm", "DS count relative to the live location counter",
        "SECTION \"s\",ROM0[$100]\ndb $11\nHere: ds $105-@,$aa\nEmpty: ds @-@,$bb\ndb $55\n"),
    ok ("rgbasm", "STARTOF memory regions and forward placed sections",
        "SECTION \"probe\",ROM0[0]\ndw STARTOF(OAM),STARTOF(\"later\"),STARTOF(\"pinned\")\n\
         SECTION \"later\",ROM0\ndb 1,2,3\nSECTION \"pinned\",ROM0[$200]\ndb 4\n"),
    ok ("rgbasm", "graphics literals pack two-bit pixels into tile bitplanes",
        "SECTION \"s\",ROM0[0]\ndw `0,`1,`2,`3,`01,`10,`0123,`3210\n\
         dw `00000000,`11111111,`22222222,`33333333,`01230123,`32103210\n\
         dw `0_1,`_01,`333333333,`0123+1,(`3210<<1)\n"),
    ok ("rgbasm", "operandless data reserves one element in ROM and RAM",
        "SECTION \"rom\",ROM0[0]\nStart: db\nAfterByte: dw\nAfterWord: dl\nAfterLong: db $aa\n\
         SECTION \"vars\",WRAM0\nRamStart: db\nRamByte: dw\nRamWord: dl\nRamLong:\n\
         SECTION \"addresses\",ROM0[$10]\ndw RamStart,RamByte,RamWord,RamLong\n\
         db RamByte-RamStart,RamWord-RamByte,RamLong-RamWord\n"),
    ok ("rgbasm", "floating WRAM sections use RGBLINK placement order",
        "SECTION \"Zed\",WRAM0\nZed: ds 2\nSECTION \"Alpha\",WRAM0\nAlpha: ds 2\n\
         SECTION \"Middle\",WRAM0\nMiddle: ds 2\nSECTION \"Pinned\",WRAM0[$c008]\nPinned: ds 2\n\
         SECTION \"Small\",WRAM0\nSmall: ds 1\nSECTION \"rom\",ROM0[0]\n\
         dw Zed,Alpha,Middle,Pinned,Small\n"),
    ok ("rgbasm", "DEF predicates and short-circuit logical operators",
        "SECTION \"s\",ROM0[0]\nDEF Foo EQU 7\nDEF foo EQU 9\n\
         db DEF(Foo),DEF(foo),DEF(FOO),!DEF(Missing)\n\
         db 0||0&&1,1||0&&0,!0,!7,!!7,DEF(Foo)&&Foo==7,DEF(Missing)||5\n\
         Before: db 0\ndb DEF(Before),DEF(After)\nAfter: db 0\n\
         db 1||Unknown,0&&Unknown\n\
         db DEF(__RGBDS_MAJOR__),__RGBDS_MAJOR__,__RGBDS_MINOR__,__RGBDS_PATCH__\n\
         IF !DEF(Guard)\nDEF Guard EQU 1\ndb $aa\nENDC\n\
         IF DEF(Guard)&&!DEF(Missing)\ndb $bb\nENDC\n"),
    ok ("rgbasm", "a q suffix names another precision",
        "SECTION \"s\",ROM0[0]\ndl 3.7q8\ndl 1.0q4\ndl 0.25q1\ndl 1.25q1\ndl 0.125q2\n"),
    ok ("rgbasm", "fixed multiply and divide",
        "SECTION \"s\",ROM0[0]\ndl DIV(1.0, 3.0)\ndl MUL(1.5, 1.5)\ndl FMOD(7.5, 2.0)\n"),
    // The three roundings, each over a negative as well: FLOOR goes toward
    // minus infinity, CEIL away from it, and ROUND sends a half away from zero.
    ok ("rgbasm", "fixed rounding, both signs",
        "SECTION \"s\",ROM0[0]\ndl FLOOR(3.7)\ndl FLOOR(-3.2)\ndl CEIL(3.2)\n\
         dl CEIL(-3.2)\ndl ROUND(3.5)\ndl ROUND(-3.5)\n"),
    ok ("rgbasm", "byte extraction and trailing zeros",
        "SECTION \"s\",ROM0[0]\ndb HIGH($1234), LOW($1234)\ndl TZCOUNT(8)\ndl TZCOUNT(1)\n"),
    ok ("rgbasm", "dl is 32-bit little-endian",
        "SECTION \"s\",ROM0[0]\ndl $12345678, -1\n"),
    ok ("rgbasm", "byte truncates up",   "SECTION \"s\",ROM0[0]\ndb 256\n"),
    ok ("rgbasm", "byte truncates down", "SECTION \"s\",ROM0[0]\ndb -129\n"),
    ok ("rgbasm", "negative word",       "SECTION \"s\",ROM0[0]\ndw -1\n"),
    ok ("rgbasm", "word truncates",      "SECTION \"s\",ROM0[0]\ndw 65536\n"),
    ok ("rgbasm", "operand truncates",   "SECTION \"s\",ROM0[0]\nld a,300\n"),
    // `!raw` bypasses the conversion table where `!text` honours it. Both are
    // probed so the pair stays tied: today they agree, and when `!ct` lands
    // only one of them may change.
    ok ("acme", "directive !raw",        " !raw \"ab\", 3\n"),
    ok ("acme", "!raw agrees with !text",  " !text \"ab\"\n !raw \"ab\"\n"),
    ok ("acme", "directive !hex",        " !hex 0f1e2d\n"),
    ok ("acme", "!hex is case-blind",    " !hex 0F1E2D\n"),
    // Pairing is per whitespace-separated token: `!hex 0f 1e` is two bytes and
    // `!hex 0 f` is an error, though both hold two digits.
    ok ("acme", "!hex pairs per token",  " !hex 0f 1e 2d\n"),
    ok ("acme", "directive !scr",        " !scr \"abc\"\n"),
    ok ("acme", "!scr differs from !pet"," !scr \"@[]\"\n !pet \"@[]\"\n"),
    ok ("acme", "!for counts a block",   " !for i, 1, 3 {\n lda #i\n }\n"),
    ok ("acme", "directive !zone",       " !zone main\n rts\n"),
    ok ("acme", "directive !set",        " !set n=5\n lda #n\n"),
    // U7: `!zone` scopes `.`-locals — reuse across named/bare zones, the
    // `{ … }` block form restoring the enclosing zone, a fresh scope on
    // re-entering a title, and zone-scoped constants driving `!ifdef`.
    ok ("acme", "zone scopes local reuse",
        "!zone one\n.loop   lda #1\n        bne .loop\n!zone\n.loop   lda #2\n        bne .loop\n"),
    ok ("acme", "zone block form restores the enclosing zone",
        ".out    lda #1\n!zone inner {\n.loop   lda #2\n        bne .loop\n}\n        bne .out\n"),
    ok ("acme", "zone title re-entry is a fresh scope",
        "!zone one\n.x      lda #1\n!zone two\n        lda #2\n!zone one\n.x      lda #3\n"),
    ok ("acme", "zone-scoped constant + !ifdef",
        "!zone one\n.flag = 1\n!ifdef .flag {\n        lda #1\n}\n!zone two\n!ifdef .flag {\n        lda #2\n}\n        nop\n"),
    ok ("acme", "locals cross globals within one zone",
        "first   lda #1\n        bne .later\nsecond  lda #2\n.later  rts\n"),
    // U4: an anon defined in an untaken `!if` branch does not exist — the
    // later `-` reference resolves to the live definition (the evaluation-order
    // collection; the old textual prescan failed this probe).
    ok ("acme", "anon skips untaken branch",
        "FLAG = 0\n-       lda #1\n!if FLAG {\n-       lda #2\n}\n        bne -\n"),

    // ---- pasmo / z80 --------------------------------------------------------
    ok ("pasmonext", "hex $ / binary %",     " ld a,$10\n ld b,%1010\n"),
    // Pasmo constants use unsigned word arithmetic; native replay in
    // pasmo_arithmetic.rs includes oversized EQU values wrapping to 16 bits (#634).
    ok ("pasmonext", "a 16-bit constant",     "V equ $FFFF\n ld hl,V\n"),
    ok ("pasmonext", "a negative constant",   "V equ -5\n ld a,V\n"),
    ok ("pasmonext", "defw / dw",            " defw $1234\n dw $5678\n"),
    ok ("pasmonext", "defs / ds reserve",    " ld a,1\n defs 3\n ds 2\n ld b,2\n"),
    ok ("pasmonext", "defs explicit fill and live counter", " org $8000\n defs $8004-$,$a5\n ds 3,$\n defs 2,256\n defs 2,-1\n"),
    ok ("pasmonext", "defs negative count fills 65535 bytes", " defs -1,$a5\n"),
    ok ("pasmonext", "defs positive count fills 65535 bytes", " defs 65535,$a5\n"),
    ok ("pasmonext", "defs counts normalize before layout", " org $8000\n ds -65535,$a5\nafter: defs 65536\n defs -65536\n defs 131072\n ds 65537,$3c\n dw after,$\n"),
    // #1327: PasmoNext refuses the undocumented I/O spellings SjASMPlus takes.
    ok ("pasmonext", "in f,(c) is refused", " in f,(c)\n"),
    ok ("pasmonext", "in (c) is refused", " in (c)\n"),
    ok ("pasmonext", "inf emits no opcode", " inf\n"),
    ok ("pasmonext", "out (c),0 is refused", " out (c),0\n"),
    ok ("pasmonext", "defs prior label and default fill", " org $8000\nstart: db 1\n defs $-start,7\n defs $8004-$\n"),
    ok ("pasmonext", "if taken",             " if 1\n nop\n endif\n ret\n"),
    ok ("pasmonext", "if not taken",         " if 0\n nop\n endif\n ret\n"),
    ok ("pasmonext", "if / else",            " if 0\n nop\n else\n ret\n endif\n"),
    ok ("pasmonext", "rept repeats a body",  " rept 3\n nop\n endm\n ret\n"),
    ok ("pasmonext", "ix/iy displacement",   " ld a,(ix+5)\n ld b,(iy-3)\n"),
    ok ("pasmonext", "ld (nn),hl",           " ld ($1234),hl\n"),
    ok ("pasmonext", "bit / set / im / rst", " bit 7,a\n set 0,(hl)\n im 1\n rst 38h\n"),
    ok ("pasmonext", "hex 0x prefix",        " ld a,0x10\n"),
    ok ("pasmonext", "hex h suffix",         " ld a,10h\n"),
    ok ("pasmonext", "binary b suffix",      " ld a,1010b\n"),
    ok ("pasmonext", "octal o/q suffix",     " ld a,17o\n ld b,17q\n"),
    ok ("pasmonext", "operator <<",          " ld a,1<<2\n"),
    ok ("pasmonext", "operator &",           " ld a,5 & 3\n"),
    ok ("pasmonext", "operator |",           " ld a,4 | 1\n"),
    ok ("pasmonext", "operator >>",          " ld a,16 >> 2\n"),
    ok ("pasmonext", "operator ~",           " db ~0\n dw ~~1\n"),

    ok ("pasmonext", "word bitwise DEFS fill", " org $8000\n defs 2,($ >> 8) XOR $a5\n"),
    ok ("pasmonext", "word bitwise precedence", " dw 1 OR 2 XOR 3,1 XOR 3 AND 2,1 XOR 1 = 1\n dw NOT 1+1,2*3 << 1+1,16 >> 1*2,1+2<<1\n"),
    ok ("pasmonext", "word bitwise mixed case", " dw 1 xOr 2,1 aNd 3,1 oR 2,nOt 1\n"),
    ok ("pasmonext", "word bitwise identifier boundaries", "XOR_mask equ 7\nORvalue equ 3\n dw XOR_mask XOR ORvalue\n"),
    ok ("pasmonext", "word binary bitwise unsigned intermediate", " dw (1 XOR -1) > 0,(0 OR -1) / 256,(65536 AND 65536) > 0\n"),
    ok ("pasmonext", "nested condition unsigned truth", " org 0\n if (1=1)>0\n db $a5\n else\n db $5a\n endif\n if (1!=2)>0\n db $a5\n else\n db $5a\n endif\n if (1<2)>0\n db $a5\n else\n db $5a\n endif\n if (2>1)>0\n db $a5\n else\n db $5a\n endif\n if (1<=1)>0\n db $a5\n else\n db $5a\n endif\n if (1>=1)>0\n db $a5\n else\n db $5a\n endif\n if (1&&1)>0\n db $a5\n else\n db $5a\n endif\n if (1||0)>0\n db $a5\n else\n db $5a\n endif\n if (!0)>0\n db $a5\n else\n db $5a\n endif\n if (1=2)=0\n db $a5\n else\n db $5a\n endif\n if (1&&0)=0\n db $a5\n else\n db $5a\n endif\n if (0||0)=0\n db $a5\n else\n db $5a\n endif\n if (!1)=0\n db $a5\n else\n db $5a\n endif\n if ((1=1) AND 255)=255\n db $a5\n else\n db $5a\n endif\n if (1&&1)=65535\n db $a5\n else\n db $5a\n endif\n if (1||0)=65535\n db $a5\n else\n db $5a\n endif\n if (!0)=65535\n db $a5\n else\n db $5a\n endif\n"),
    ok ("pasmonext", "word NOT unsigned intermediate", " dw (NOT 0) > 0,(NOT 0) / 256\n if (NOT 0) > 0\n db $a5\n else\n db $5a\n endif\n defs NOT 65534,$a5\n"),
    ok ("pasmonext", "word bitwise conditions", " if 1 OR 2 XOR 3\n db 0\n else\n db 1\n endif\n if 1 XOR 1 = 1\n db 2\n endif\n if NOT 1+1\n db 3\n endif\n"),

    // ---- sjasmplus / z80 ----------------------------------------------------
    ok ("sjasmplus", "hex $ / 0x / h",   " ld a,$10\n ld b,0x10\n ld c,10h\n"),
    ok ("sjasmplus", "binary 0b / %",    " ld a,0b1010\n ld b,%1010\n"),
    ok ("sjasmplus", "db / dw / defb",   " db 1,2,3\n dw $1234\n defb 4\n"),
    ok ("sjasmplus", "hex # prefix",     " ld a,#10\n"),
    ok ("sjasmplus", "operator <<",      " ld a,1<<2\n"),
    ok ("sjasmplus", "operator &",       " ld a,5 & 3\n"),
    ok ("sjasmplus", "operator ^",       " ld a,6 ^ 3\n"),
    // The lexical and operator axes the SjASMPlus profile plan lists
    // (lang198x/z80-asm docs/plans/2026-10-26-sjasmplus-profile.md). Each is
    // a fact about 1.24.0, refusals included, before a front end claims it.
    ok ("sjasmplus", "block comment inside a line", " ld a,/* x */ 5\n"),
    ok ("sjasmplus", "block comment across lines", " nop /* x\n still */ ld a,2\n"),
    ok ("sjasmplus", "block comments do not nest", " nop /* a /* b */ c */ nop\n"),
    ok ("sjasmplus", "mnemonics are all one case", " LD A,1\n ld a,2\n"),
    ok ("sjasmplus", "a mixed-case mnemonic is refused", " Ld a,2\n"),
    ok ("sjasmplus", "a mixed-case directive is refused", " Db 2\n"),
    ok ("sjasmplus", "a mixed-case org is refused", " Org 100h\n"),
    ok ("sjasmplus", "a mixed-case equ is refused", "x Equ 5\n"),
    ok ("sjasmplus", "labels are case-sensitive", "Foo equ 1\n ld a,foo\n"),
    ok ("sjasmplus", "an unknown instruction is refused", " frobnicate\n"),
    ok ("sjasmplus", "digit separator", " dw 0x1'000, 1'000\n"),
    ok ("sjasmplus", "escapes in double quotes only", " db \"a\\nb\", 'a\\nb'\n"),
    ok ("sjasmplus", "+ binds tighter than <<", " db 1<<2+1, 2<<1+1\n"),
    ok ("sjasmplus", "unsigned shift and bitwise mix", " db 16>>>2, 7&3|8\n"),
    ok ("sjasmplus", "division, % and mod", " db 7/2, 7%2, 7 mod 2\n"),
    ok ("sjasmplus", "C comparisons and logicals", " db 1+1==2, 3>2, 1<2, 2!=2, 1&&0, 1||0, !0, ~0&255\n"),
    ok ("sjasmplus", "high and low", " db high 1234h, low 1234h, high(1234h)\n"),
    ok ("sjasmplus", "square brackets address memory", " ld a,[hl]\n ld a,(hl)\n"),
    ok ("sjasmplus", "a parenthesised expression operand", " ld a,(1+2)*3\n ld hl,(5)\n"),
    ok ("sjasmplus", "fake instruction ld hl,de", " ld hl,de\n"),
    // Each of sjasmplus 1.24.0's documented fakes, grouped by family, and
    // how they meet the rest of the language (#986).
    ok ("sjasmplus", "fake shifts and rotates on register pairs", " rl bc\n rl de\n rl hl\n rr bc\n rr de\n rr hl\n sla bc\n sla de\n sla hl\n sll bc\n sll de\n sll hl\n sli bc\n sli de\n sli hl\n sra bc\n sra de\n sra hl\n srl bc\n srl de\n srl hl\n"),
    ok ("sjasmplus", "fake ld between register pairs", " ld bc,bc\n ld bc,de\n ld bc,hl\n ld bc,ix\n ld bc,iy\n ld de,bc\n ld de,de\n ld de,hl\n ld de,ix\n ld de,iy\n ld hl,bc\n ld hl,de\n ld hl,hl\n ld hl,ix\n ld hl,iy\n ld ix,bc\n ld ix,de\n ld ix,hl\n ld ix,ix\n ld ix,iy\n ld iy,bc\n ld iy,de\n ld iy,hl\n ld iy,ix\n ld iy,iy\n"),
    ok ("sjasmplus", "fake ld loads a register pair", " ld bc,(hl)\n ld bc,(ix+5)\n ld bc,(iy+5)\n ld de,(hl)\n ld de,(ix+5)\n ld de,(iy+5)\n ld hl,(ix+5)\n ld hl,(iy+5)\n"),
    ok ("sjasmplus", "fake ld stores a register pair", " ld (hl),bc\n ld (hl),de\n ld (ix+5),bc\n ld (ix+5),de\n ld (ix+5),hl\n ld (iy+5),bc\n ld (iy+5),de\n ld (iy+5),hl\n"),
    ok ("sjasmplus", "fake ldi loads a register pair", " ldi bc,(hl)\n ldi bc,(ix+5)\n ldi bc,(iy+5)\n ldi de,(hl)\n ldi de,(ix+5)\n ldi de,(iy+5)\n ldi hl,(ix+5)\n ldi hl,(iy+5)\n"),
    ok ("sjasmplus", "fake ldi stores a register pair", " ldi (hl),bc\n ldi (hl),de\n ldi (ix+5),bc\n ldi (ix+5),de\n ldi (ix+5),hl\n ldi (iy+5),bc\n ldi (iy+5),de\n ldi (iy+5),hl\n"),
    ok ("sjasmplus", "fake ldi loads and steps", " ldi a,(bc)\n ldi a,(de)\n ldi a,(hl)\n ldi b,(hl)\n ldi c,(hl)\n ldi d,(hl)\n ldi e,(hl)\n ldi h,(hl)\n ldi l,(hl)\n ldi a,(ix+5)\n ldi b,(ix+5)\n ldi c,(ix+5)\n ldi d,(ix+5)\n ldi e,(ix+5)\n ldi h,(ix+5)\n ldi l,(ix+5)\n ldi a,(iy+5)\n ldi b,(iy+5)\n ldi c,(iy+5)\n ldi d,(iy+5)\n ldi e,(iy+5)\n ldi h,(iy+5)\n ldi l,(iy+5)\n"),
    ok ("sjasmplus", "fake ldd loads and steps", " ldd a,(bc)\n ldd a,(de)\n ldd a,(hl)\n ldd b,(hl)\n ldd c,(hl)\n ldd d,(hl)\n ldd e,(hl)\n ldd h,(hl)\n ldd l,(hl)\n ldd a,(ix+5)\n ldd b,(ix+5)\n ldd c,(ix+5)\n ldd d,(ix+5)\n ldd e,(ix+5)\n ldd h,(ix+5)\n ldd l,(ix+5)\n ldd a,(iy+5)\n ldd b,(iy+5)\n ldd c,(iy+5)\n ldd d,(iy+5)\n ldd e,(iy+5)\n ldd h,(iy+5)\n ldd l,(iy+5)\n"),
    ok ("sjasmplus", "fake ldi stores and steps", " ldi (bc),a\n ldi (de),a\n ldi (hl),a\n ldi (hl),b\n ldi (hl),c\n ldi (hl),d\n ldi (hl),e\n ldi (hl),h\n ldi (hl),l\n ldi (ix+5),a\n ldi (ix+5),b\n ldi (ix+5),c\n ldi (ix+5),d\n ldi (ix+5),e\n ldi (ix+5),h\n ldi (ix+5),l\n ldi (iy+5),a\n ldi (iy+5),b\n ldi (iy+5),c\n ldi (iy+5),d\n ldi (iy+5),e\n ldi (iy+5),h\n ldi (iy+5),l\n ldi (hl),7\n ldi (ix+5),7\n ldi (iy+5),7\n"),
    ok ("sjasmplus", "fake ldd stores and steps", " ldd (bc),a\n ldd (de),a\n ldd (hl),a\n ldd (hl),b\n ldd (hl),c\n ldd (hl),d\n ldd (hl),e\n ldd (hl),h\n ldd (hl),l\n ldd (ix+5),a\n ldd (ix+5),b\n ldd (ix+5),c\n ldd (ix+5),d\n ldd (ix+5),e\n ldd (ix+5),h\n ldd (ix+5),l\n ldd (iy+5),a\n ldd (iy+5),b\n ldd (iy+5),c\n ldd (iy+5),d\n ldd (iy+5),e\n ldd (iy+5),h\n ldd (iy+5),l\n ldd (hl),7\n ldd (ix+5),7\n ldd (iy+5),7\n"),
    ok ("sjasmplus", "fake 16-bit arithmetic on de and hl", " adc de,bc\n adc de,de\n adc de,hl\n adc de,sp\n add de,bc\n add de,de\n add de,hl\n add de,sp\n sbc de,bc\n sbc de,de\n sbc de,hl\n sbc de,sp\n sub de,bc\n sub de,de\n sub de,hl\n sub de,sp\n sub hl,bc\n sub hl,de\n sub hl,hl\n sub hl,sp\n"),
    ok ("sjasmplus", "a fake index pair defaults and takes a negative displacement", " ld bc,(ix)\n ldi a,(ix)\n ld bc,(ix-3)\n ld (iy-1),de\n"),
    ok ("sjasmplus", "a fake's second displacement must stay in range", " ld bc,(ix+127)\n"),
    ok ("sjasmplus", "fakes take square brackets and upper case", " ld bc,[ix+5]\n LD HL,DE\n LDI A,(HL)\n"),
    ok ("sjasmplus", "a label binds to a fake's first instruction", "lab ld hl,de\n jr lab\n1 ld hl,de\n jr 1B\n"),
    ok ("sjasmplus", "a fake through a macro parameter and a define", "m macro r\n ld hl,r\n endm\n m de\n define R bc\n ld hl,R\n"),
    ok ("sjasmplus", "fakes between colons", " ld hl,de : ld bc,hl\n"),
    ok ("sjasmplus", "a pair the fakes do not cover is refused", " ld hl,(hl)\n"),
    ok ("sjasmplus", "index halves have four spellings", " ld b,xh : ld lx,a : ld a,HY\n ld b,ixh\n ld c,hx\n"),
    ok ("sjasmplus", "sli is sll", " sli c\n SLI b\n"),
    ok ("z80n", "fakes on the Next", " ld hl,de\n add de,bc\n"),
    ok ("sjasmplus", "dot locals and qualified references", "g1:\n.l nop\n jr .l\ng2:\n.l nop\n jr g1.l\n"),
    ok ("sjasmplus", "character arithmetic", " ld a,'a'+1\n ld b,\"a\"\n"),
    // The edges of those, measured on 1.24.0 (#986).
    ok ("sjasmplus", "a block comment opener inside a string or a line comment", " db \"/*\",1 ; /* c\n nop\n"),
    ok ("sjasmplus", "an unterminated block comment runs to the end", " nop /* unterminated\n nop\n"),
    ok ("sjasmplus", "a block comment after af'", " ex af,af' /* c */\n nop\n"),
    ok ("sjasmplus", ">>> shifts the 32-bit value with zeros", " dw -16>>2, -16>>>2, -1>>>28\n"),
    ok ("sjasmplus", "high and low bind tighter than arithmetic", " db high 1234h+1, low 1234h+1, high -1, low -2, high 12345678h, 2*high 300h, high 300h*2\n"),
    ok ("sjasmplus", "high and low are all one case", " db HIGH 1234h, LOW 1234h\n"),
    ok ("sjasmplus", "a mixed-case High is a label", " db High 1234h\n"),
    ok ("sjasmplus", "high, low and >>> in a condition", " if high 1234h == 12h\n db 1\n endif\n if -16>>>28 == 15\n db 2\n endif\n"),
    ok ("sjasmplus", "square brackets on every memory form", " ld a,[ix+5]\n jp [hl]\n ld [1234h],a\n ld a,[1234h]\n ld hl,[1234h]\n ld [1234h],hl\n ex [sp],hl\n"),
    ok ("sjasmplus", "square brackets are memory, never grouping", " ld a,[1+2]\n"),
    ok ("sjasmplus", "square brackets do not group a larger expression", " ld a,[1+2]*3\n"),
    ok ("sjasmplus", "square brackets are not data", " db [1+2]\n"),
    ok ("sjasmplus", "square brackets do not spell the port", " out [c],a\n"),
    ok ("sjasmplus", "mismatched brackets are refused", " ld a,[hl)\n"),
    ok ("sjasmplus", "a double-quoted value packs high byte first", " ld b,\"a\"\n ld hl,\"ab\"\n ld a,\"\\n\"\n db (\"a\")\n"),
    ok ("sjasmplus", "a longer string truncates to its last byte", " ld a,\"ab\"\n"),
    ok ("sjasmplus", "one character and an operator is a value in data", " db \"a\" + 1, \"bc\"\n dw \"ab\", \"a\"+1\n"),
    ok ("sjasmplus", "a longer string and an operator is refused in db", " db \"ab\"+1\n"),
    ok ("sjasmplus", "temporary numeric labels",
        " jr nc,1F\n nop\n1 nop\n jr 1B\n1: nop\n djnz 1b\n jp 12F\n call 12f\n12 nop\n"),
    // Native 1.21.0 gives 7f 7f ff f8 ff fb ff ff ff 01 00 ff ff: `~` is
    // an i64 two's-complement unary, binds before shifts/addition, composes,
    // and is truncated only when the data directive writes it (#475).
    ok ("sjasmplus", "operator ~ semantics",
        " db ~(1<<7)\n dw ~(1<<7)\n dw ~1<<2\n dw ~(1<<2)\n dw ~1+1\n dw ~~1\n dw ~0\n"),
    ok ("sjasmplus", "directive byte",   " byte 1,2\n"),
    // U8: conditional assembly + DEFINE (probe set u8-probes, sjasmplus 1.21.0).
    ok ("sjasmplus", "IF taken/untaken + ELSE",
        " IF 1\n ld a,1\n ELSE\n ld a,2\n ENDIF\n IF 0\n ld b,1\n ELSE\n ld b,2\n ENDIF\n"),
    ok ("sjasmplus", "IF comparisons + logicals",
        "V equ 5\n IF V = 5\n ld a,1\n ENDIF\n IF V == 5\n ld a,2\n ENDIF\n IF V > 3\n ld a,3\n ENDIF\n IF V != 4\n ld a,4\n ENDIF\n IF V && 0\n ld a,5\n ENDIF\n IF V || 0\n ld a,6\n ENDIF\n IF !V\n ld a,7\n ENDIF\n"),
    ok ("sjasmplus", "IF parenthesised logicals",
        "A1 equ 1\nB1 equ 0\n IF (A1 = 1) && (B1 = 0)\n ld a,1\n ENDIF\n IF !(A1 && B1)\n ld a,2\n ENDIF\n"),
    ok ("sjasmplus", "nested conditionals, lowercase",
        " if 1\n if 0\n ld a,1\n else\n ld a,2\n endif\n ifdef NOPE\n ld a,3\n endif\n endif\n"),
    ok ("sjasmplus", "nesting tracked while skipping",
        " IF 0\n IF 1\n ld a,1\n ENDIF\n ld a,2\n ENDIF\n ld a,3\n"),
    ok ("sjasmplus", "IFDEF namespace is DEFINEs only",
        " DEFINE DFLAG\nCONST equ 7\nLBL: nop\n IFDEF DFLAG\n ld a,1\n ENDIF\n IFDEF CONST\n ld a,2\n ENDIF\n IFDEF LBL\n ld a,3\n ENDIF\n IFNDEF NOPE\n ld a,4\n ENDIF\n"),
    ok ("sjasmplus", "skipped branch defines nothing",
        " IF 0\n DEFINE SKDEF\n ENDIF\n IFDEF SKDEF\n ld a,1\n ENDIF\n IFNDEF SKDEF\n ld a,2\n ENDIF\n"),
    ok ("sjasmplus", "DEFINE substitutes operands + lines",
        " DEFINE X 5\n ld a,X\n DEFINE Y ld b,2\n Y\n DEFINE N 3\n db N,N*2,\"N\"\n"),
    ok ("sjasmplus", "chained DEFINEs expand at use",
        " DEFINE A1 3\n DEFINE B1 A1+1\n db B1\n"),
    ok ("sjasmplus", "DEFINE renames a label definition",
        " DEFINE L mylab\nL: nop\n jr mylab\n"),
    ok ("sjasmplus", "equ in taken branch feeds bit/ds forms",
        " IF 1\nBITN equ 5\nPAD equ 2\n ENDIF\n bit BITN,a\n ds PAD\n ld a,1\n"),
    ok ("sjasmplus", "conditional keeps local scoping intact",
        "first:\n.l: nop\n IF 1\nsecond:\n.l: nop\n jr .l\n ENDIF\n jr .l\n"),
    ok ("sjasmplus", "label on the IF line binds",
        "lbl: IF 1\n ld a,1\n ENDIF\n jr lbl\n"),
    // #67, stage 1 (2026-08-18): ELSEIF chains and the dotted spellings are
    // adopted and arbitrated here.
    ok ("sjasmplus", "ELSEIF chain",
        "V equ 2\n IF V = 1\n ld a,1\n ELSEIF V = 2\n ld a,2\n ELSE\n ld a,3\n ENDIF\n"),
    ok ("sjasmplus", "dotted .IF/.ENDIF spelling",
        " .IF 1\n ld a,1\n .ENDIF\n"),
    ok ("sjasmplus", "dotted chain, lower case",
        " .if 0\n ld a,1\n .elseif 1\n ld a,2\n .endif\n"),
    // Re-filed out of #67 (2026-08-19): neither was conditional syntax. `:`
    // failed between plain instructions too, so it was a line-model change,
    // done as one (#98, `decisions/colon-separated-statements.md`). The
    // forward label was a resolution-order property needing the reference's
    // three passes, adopted as those (#99,
    // `decisions/forward-conditions-and-passes.md`).
    ok ("sjasmplus", "colon-inline conditional",
        " IF 1 : ld a,1 : ENDIF\n"),
    ok ("sjasmplus", "colon between plain instructions",
        " ld a,1 : ld b,2\n ld a,1:ld b,2\n"),
    ok ("sjasmplus", "a label keeps its colon",
        "lbl: ld a,1 : ld b,2\n djnz lbl\n"),
    ok ("sjasmplus", "a colon in a literal separates nothing",
        " db \":\" : db 1\n db ':' : db 2\n"),
    ok ("sjasmplus", "local and export label colons",
        "glob:\n.l: ld a,1 : ld b,2\ngl:: ld a,2 : ld b,3\n"),
    ok ("sjasmplus", "colon-inline untaken branch",
        " IF 0 : ld a,1 : ENDIF\n ld b,2\n"),
    ok ("sjasmplus", "IF on a forward label (multi-pass)",
        " IF later\n ld a,1\n ENDIF\nlater: nop\n"),
    ok ("sjasmplus", "a forward condition that changes the answer",
        " IF later = 0\n ld a,1\n ENDIF\nlater: nop\n"),
    ok ("sjasmplus", "a forward condition that never settles",
        " IF later < 2\n ld a,1\n ENDIF\nlater: nop\n"),
    // The optional leading dot, which sjasmplus takes on every directive it
    // has. The conditionals already had it (#67); this is the rest.
    ok ("sjasmplus", "dotted data and origin directives",
        " .org $10\n .db 1,2\n .defb 3\n .byte 4\n .dw $1234\n .ds 2\n"),
    ok ("sjasmplus", "dotted equ and define",
        "x .equ 5\n .define V 6\n .db x,V\n"),
    ok ("sjasmplus", "dotted macro and repetition",
        " .macro m\n .db 7\n .endm\n m\n .dup 2\n .db 8\n .edup\n"),
    ok ("sjasmplus", "dotted module",
        " .module foo\nbar: .db 1\n .endmodule\n .db foo.bar\n"),

    ok ("sjasmplus", "a backward condition needs no pass",
        "later: nop\n IF later\n ld a,1\n ENDIF\n"),

    // Modules (#93's third item, 2026-08-23). The error cases — no walk-up, a
    // dotted module name, `ENDMODULE` with nothing open — are not here: this
    // harness skips a body the reference rejects, so they live in the unit
    // tests where the rejection itself is the assertion.
    ok ("sjasmplus", "module qualifies its labels",
        " MODULE foo\nbar: db 1\n ENDMODULE\n db foo.bar\n"),
    ok ("sjasmplus", "nested modules concatenate",
        " MODULE foo\n MODULE baz\nbar: db 1\n ENDMODULE\n ENDMODULE\n db foo.baz.bar\n"),
    ok ("sjasmplus", "reference falls back to the global",
        "top: db 9\n MODULE foo\n db top\n ENDMODULE\n"),
    ok ("sjasmplus", "qualified candidate shadows the global",
        "x equ $AA\n MODULE foo\nx equ $BB\n db x\n ENDMODULE\n"),
    ok ("sjasmplus", "@ escapes the module scope",
        " MODULE foo\n@bar: db 1\n ENDMODULE\n db bar\n MODULE baz\n db @bar\n ENDMODULE\n"),
    ok ("sjasmplus", "locals qualify under modules",
        " MODULE foo\nglob:\n.loc: db 1\n ENDMODULE\n db foo.glob.loc\n"),
    ok ("sjasmplus", "forward reference inside a module",
        " MODULE foo\n db bar\nbar equ $DD\n ENDMODULE\n db g\ng equ $EE\n"),
    ok ("sjasmplus", "a module may be reopened",
        " MODULE foo\nbar: db 1\n ENDMODULE\n MODULE foo\nbaz: db 2\n ENDMODULE\n \
         db foo.bar, foo.baz\n"),
    ok ("sjasmplus", "ENDMOD closes as well as ENDMODULE",
        " MODULE foo\nbar: db 1\n ENDMOD\n db foo.bar\n"),
    ok ("sjasmplus", "lowercase module spelling",
        " module foo\nbar: db 1\n endmodule\n db foo.bar\n"),
    ok ("sjasmplus", "a macro expands into the invoking module",
        " MACRO mk\nlbl: db 1\n ENDM\n MODULE foo\n mk\n ENDMODULE\n db foo.lbl\n"),
    ok ("sjasmplus", "DEFINE is not module-scoped",
        " MODULE foo\n DEFINE V 5\n ENDMODULE\n db V\n"),

    // #128 gaps 1 and 3 (2026-08-23). The comparison operators `<`, `>` and
    // `<>` were missing because the first two collide with the byte prefixes;
    // a one-character string is a value wherever acme wants a number.
    ok ("acme", "!if relational operators",
        "!if 5 > 3 {\n lda #1\n}\n!if 3 < 5 {\n lda #2\n}\n!if 5 <> 3 {\n lda #3\n}\n"),
    ok ("acme", "!if relations that are false",
        "!if 5 < 3 {\n lda #1\n}\n!if 3 > 5 {\n lda #2\n}\n!if 5 <> 5 {\n lda #3\n}\n lda #9\n"),
    ok ("acme", "a byte prefix is not a comparison",
        "!if <$1234 > 3 {\n lda #1\n}\n lda #<$1234\n lda #>$1234\n"),
    ok ("acme", "!if on a whole left expression",
        "!if 1 + 2 > 2 {\n lda #1\n}\n"),
    ok ("acme", "a one-character string is a value",
        " !byte \"a\"\n !byte (\"a\")\n !byte \"a\", \"b\"\n !word \"a\"\n lda #\"a\"\n lda \"a\"\n"),
    ok ("acme", "a bare string condition is testable",
        "!if \"a\" {\n lda #1\n}\n"),
    // #128 gap 3: the one that changed bytes rather than rejecting source.
    // A backward label with a low address sizes to zero page; a high one, a
    // forward one, and a forced-absolute literal do not.
    ok ("acme", "backward label sizes to zero page",
        "lbl lda #5\n lda lbl\n"),
    ok ("acme", "the counter follows data too",
        " !byte 1,2,3\nlbl lda #5\n lda lbl\n"),
    ok ("acme", "a forward label stays absolute",
        " lda fwd\nfwd lda #5\n"),
    ok ("acme", "zero-page sizing follows the mode",
        "lbl lda #5\n lda lbl,x\n lda lbl,y\n"),
    ok ("acme", "a 4-digit literal is 16-bit",
        "lbl lda #5\n lda $0000\n"),

    // #126: the refusals cannot be probed here — this harness skips a body the
    // reference rejects — so what is arbitrated is the other half, that the
    // two shapes which *look* like duplicates still assemble.
    // `cnop offset,alignment` aligns up, then adds the offset; the pad is a
    // whole NOP word where one fits, with a leading $00 when it does not.
    ok ("vasm", "cnop on the boundary",  "\tcnop 0,4\n\tdc.b $99\n"),
    ok ("vasm", "cnop pads odd with 00+NOP", "\tdc.b $11\n\tcnop 0,4\n\tdc.b $99\n"),
    ok ("vasm", "cnop pads even with NOP", "\tdc.b $11,$22\n\tcnop 0,4\n\tdc.b $99\n"),
    ok ("vasm", "cnop one short takes 00", "\tdc.b $11,$22,$33\n\tcnop 0,4\n\tdc.b $99\n"),
    ok ("vasm", "cnop offset adds past the boundary", "\tdc.b $11\n\tcnop 2,4\n\tdc.b $99\n"),
    ok ("vasm", "cnop to an eight boundary", "\tdc.b $11\n\tcnop 0,8\n\tdc.b $99\n"),
    // Comparisons. vasm answers $FF for true where the 6502 family answers 1
    // (`docs/comparison-operators.md`).
    ok ("vasm", "comparisons answer $FF",
        "\tdc.b 2=2,2=3,2!=3,2==2,2<3,2>3,2<=3,2>=3\n"),
    ok ("vasm", "a comparison binds looser than arithmetic",
        "\tdc.b 1+1=2,2*2>3\n"),
    ok ("vasm", "equality binds looser than an order comparison",
        "\tdc.b 9=6<3,9==6<=3,9!=6>3,9!=6>=3,(9=6)<3\n"),
    ok ("vasm", "<> is not an operator",  "\tdc.b 2<>3\n"),
    // vasm's M68k values are signed 32-bit numbers.
    ok ("vasm", "arithmetic is signed and 32 bits wide",
        "\tdc.l $ffffffff>>4,$ffffffff/2,$80000000/32,$7fffffff+1,$ffffffff*$ffffffff\n"),
    ok ("vasm", "$ffffffff is -1 to a comparison",
        "\tdc.b $ffffffff=-1,$80000000<4,$ffffffff>0,$7fffffff>$80000000\n"),
    ok ("vasm", "a shift of 32 or more empties the value",
        "\tdc.l 1<<31,1<<32,-1<<64,$7fffffff>>32,-1>>64\n"),
    ok ("vasm", "$ffffffff fits a byte and a word",
        "\tdc.b $ffffffff,$ffffff80\n\tdc.w $ffffffff,$ffff8000\n"),
    ok ("vasm", "$ffffff7f does not fit a byte",  "\tdc.b $ffffff7f\n"),
    ok ("vasm", "a set symbol is 32 bits wide",
        "x set $ffffffff\nx set x>>4\n\tdc.l x\n"),
    ok ("vasm", "the remainder is % or //",
        "\tdc.l 13%6,13//6,-7%3,2+7%4*3,%101%3,(7)%4,$80000000//7\n"),
    ok ("vasm", "a remainder of a symbol",  "a equ 9\nb equ 4\n\tdc.b a//b,(a)%b\n"),
    ok ("vasm", "a % after a name is part of it",  "a equ 9\n\tdc.b a%4\n"),
    ok ("vasm", "a remainder by zero",  "\tdc.b 7%0\n"),
    ok ("vasm", "a remainder as a count",  "\tds.b 5%3\n\tdc.b 1\n"),
    ok ("vasm-bin", "a negative origin is the top of memory",
        "\torg -4096\n\tdc.l *\n\tjmp y\n\tnop\ny:\tjsr y\n\tlea y,a0\n"),
    ok ("vasm-bin", "code in the top half of memory",
        "\torg $80001000\n\tjmp y\n\tnop\ny:\tjsr y\n\tlea y,a0\n\tmove.l y,d0\n\tbra y\n"),
    ok ("vasm", "assert with a comparison",  "\tassert 2=2\n\tdc.b 9\n"),
    // Print-style directives emit nothing; the bytes either side are the test.
    ok ("vasm", "echo emits nothing",    "\techo \"n=\",5\n\tdc.b 1,2\n"),
    // The seven visibility words emit nothing when their name is defined —
    // the only shape that assembles in binary output. `comm`'s second operand
    // is a size, not a name, and it reserves nothing here.
    ok ("vasm", "visibility emits nothing",
        "\txdef foo\n\tpublic foo\n\tglobal foo\n\texport foo\n\tentry foo\n\tweak foo\n\
         \textrn foo\n\tcomm foo,4\n\tlocal foo\n\tidnt \"mod\"\nfoo:\tdc.b 1,2\n"),
    ok ("vasm", "a true assertion is silent",  "\tassert 1\n\tdc.b 1\n"),
    ok ("vasm", "even pads to a word",   "\tdc.b 1\n\teven\n\tdc.b 2\n"),
    ok ("vasm", "even on a word does nothing", "\tdc.b 1,2\n\teven\n\tdc.b 3\n"),
    ok ("vasm", "dcb repeats a value",   "\tdcb 3,$aa\n"),
    ok ("vasm", "dcb.w and a default 0", "\tdcb.w 2,$1234\n\tdcb.b 2\n"),
    ok ("vasm", "distinct labels assemble",
        " nop\nlbl nop\n"),
    ok ("vasm", "locals repeat under different globals",
        "a nop\n.l nop\nb nop\n.l nop\n"),

    // ---- macros (#93) -------------------------------------------------------
    // sjasmplus and pasmo have macros; the rest are still gaps — the reference
    // accepts the body and we reject it. Recording a gap puts that reference's
    // *actual* macro output in the corpus, so implementing the form has ground
    // truth to build against rather than a reading of its manual — and the
    // marker fails the suite the moment the form starts working, which is when
    // it should be deleted. Both pasmo markers came out that way.
    //
    // Every body below was verified accepted by its reference before being
    // added. A body the reference rejects is silently skipped by this harness,
    // so an unverified probe would contribute nothing while looking like
    // coverage.
    //
    // The spellings do not converge, which is why #93 insists on per-dialect
    // fidelity rather than a house macro system:
    //   MACRO name  / ENDM      sjasmplus, pasmo, rgbasm
    //   name MACRO  / ENDM      asl, lwasm, vasm, pasmo, sjasmplus — all
    //                           implemented
    //   .macro name / .endmacro ca65 (implemented)
    //   !macro name { }         acme (implemented)
    ok ("acme", "macro definition and invocation",
        "!macro nop2 {\n\tnop\n\tnop\n}\n+nop2\n"),
    ok ("acme", "macro with a parameter",
        "!macro ldav .v {\n\tlda #.v\n}\n+ldav 5\n"),
    ok ("acme", "two parameters",
        "!macro ldav .v, .w {\n\tlda #.v\n\tldx #.w\n}\n+ldav 5, 7\n"),
    ok ("acme", "the keyword is case-insensitive",
        "!MACRO nop2 {\n\tnop\n}\n+nop2\n"),
    ok ("acme", "substitution precedes evaluation",
        "!macro ldav .v {\n\tlda #.v*2\n}\n+ldav 5\n"),
    // A `.dotted` label in a body is scoped to the expansion — sjasmplus's rule
    // exactly, and the only thing the five other dialects made look universal.
    ok ("acme", "a dotted label is scoped to its expansion",
        "!macro delay {\n.spin\tdex\n\tbne .spin\n}\n+delay\n+delay\n"),
    // The two structural properties. Braces nest inside a body, and both braces
    // may share a line with code — an acme body is delimited at character
    // level, not by a line the collector can recognise on its own.
    ok ("acme", "braces nest inside a body",
        "!macro m {\n\t!if 1 {\n\t\tnop\n\t}\n\tlda #1\n}\n+m\n"),
    ok ("acme", "both braces may share a line with code",
        "!macro nop2 { nop\n\tnop }\n+nop2\n"),
    ok ("acme", "a brace inside a string closes nothing",
        "!macro m {\n\t!text \"a}b\"\n\tnop\n}\n+m\n"),
    // Arity is part of the macro's identity: two definitions of one name
    // coexist, and the call site picks by count.
    ok ("acme", "one name may carry two arities",
        "!macro ldav .v {\n\tlda #.v\n}\n!macro ldav .v, .w {\n\tlda #.v\n\tldx #.w\n}\n+ldav 5\n+ldav 5, 7\n"),
    ok ("acme", "nested macro invocation",
        "!macro outer {\n\t+inner\n}\n!macro inner {\n\tnop\n}\n+outer\n"),
    ok ("acme", "an indented invocation is still an invocation",
        "!macro ldav .v {\n\tlda #.v\n}\n\t+ldav 5\n"),
    // ACME's other number spellings, and its bank-byte prefix.
    ok ("acme", "octal, 0x and 0b literals", " !byte &17, 0x1f, 0b0101, 7 & &3\n"),
    ok ("acme", "a leading ^ is the bank byte", " !byte ^$123456, ^$123456+$010000, 2^3\n"),
    // Force Bits (`decisions/acme-zero-page.md`): a value's written width,
    // carried through symbols and expressions, chooses its addressing width.
    ok ("acme", "a symbol keeps its literal's force", "nr = $0070\n lda nr\n"),
    ok ("acme", "a force survives an expression",     " lda $0070+0\n lda %0000000001110000\n lda &0160\n"),
    ok ("acme", "a literal already that wide carries no force", " lda $1000-$0fff\n lda $0100-$00ff\n"),
    ok ("acme", "a byte operator forces 8 bits over what it covers",
        "nr = $0070\n lda <nr+$0001\n lda $0001+<nr\n"),
    ok ("acme", "a label carries no force",           "lbl nop\n lda lbl\n"),
    ok ("acme", "an 8-bit force takes the next width up", " jmp <$1234\n lda <$1234,y\n"),
    ok ("acme", "!set accumulates force",             "!set v = $0070\n!set v = $70\n lda v\n"),
    ok ("acme", "a forward 16-bit force sizes absolute", " lda fwd\nfwd = $0070\n"),
    ok ("acme", "a 16-bit force has no (zp),y form",  "nr = $0070\n lda (nr),y\n"),
    ok ("acme", "a 24-bit force has no 6502 form",    " lda $00070\n"),
    ok ("acme", "a mnemonic postfix sets the width",  " lda+2 $70\n lda+1 $0070\n jmp+2 ($70)\n"),
    ok ("acme", "a postfix the instruction lacks",    " jmp+1 $70\n"),
    ok ("acme", "a definition postfix sets the force", "s+2 = $70\n lda s\nlbl+2 nop\n lda lbl\n"),
    ok ("acme", "a postfix after a use is too late",  "s = 1\n lda s\ns+1 = 1\n"),
    ok ("pasmonext", "macro definition and invocation",
        " MACRO nop2\n nop\n nop\n ENDM\n nop2\n"),
    // pasmo wants a comma after the name before parameters, where sjasmplus
    // takes a space — the same keyword, a different grammar.
    ok ("pasmonext", "macro with a parameter",
        " MACRO ldav, val\n ld a,val\n ENDM\n ldav 5\n"),
    // ...and it takes the definition the other way round too. So does
    // sjasmplus — the claim that it does not stood here unprobed until the
    // module work measured it, which is why nothing covered the form. Both are
    // arbitrated now (#205).
    ok ("pasmonext", "macro defined name-first",
        "ldav MACRO val\n ld a,val\n ENDM\n ldav 5\n"),
    ok ("sjasmplus", "macro defined name-first",
        "ldav MACRO val\n ld a,val\n ENDM\n ldav 5\n"),
    ok ("sjasmplus", "macro defined name-first, colon",
        "ldav: MACRO val\n ld a,val\n ENDM\n ldav 5\n"),
    ok ("sjasmplus", "macro defined name-first, no params",
        "nop2 MACRO\n nop\n nop\n ENDM\n nop2\n"),
    // A macro with a loop is most of what macros are for. pasmo scopes nothing
    // by spelling: the label repeats cleanly only because `LOCAL` declares it.
    // The macro is called `delay`, not `m`: pasmo also knows the 8080 mnemonic
    // set, where `M` names `(HL)`, so a macro called `m` is never invoked — it
    // is `Unexpected 'M' used as instruction`.
    ok ("pasmonext", "LOCAL label, invoked twice",
        "delay MACRO\n LOCAL spin\nspin djnz spin\n ENDM\n delay\n delay\n"),
    ok ("pasmonext", "LOCAL label with a parameter",
        "delay MACRO v\n LOCAL spin\nspin djnz spin\n ld a,v\n ENDM\n delay 5\n delay 6\n"),
    // Substitution is textual, word-bounded and string-safe: `v` must not
    // touch `val` or the letter inside the string.
    ok ("pasmonext", "substitution respects words and strings",
        "val equ 7\n MACRO m1, v\n ld a,v\n ld hl,val\n defb \"v\"\n ld a,v*2\n ENDM\n m1 9\n"),
    ok ("pasmonext", "nested macro passes a parameter through",
        " MACRO inner, v\n ld a,v\n ENDM\n MACRO outer, v\n inner v\n inner v+1\n ENDM\n outer 3\n"),
    ok ("pasmonext", "macro invokes one defined later",
        " MACRO outer\n inner\n ENDM\n MACRO inner\n nop\n ENDM\n outer\n"),
    // pasmo checks no arity: the extra argument is dropped rather than
    // rejected. Recorded because it is surprising, and because the quiet
    // alternative — rejecting it — would emit nothing where pasmo emits code.
    // A label in front of an invocation binds at the expansion's first address.
    // Missing this rejects the line outright — the label reads as the mnemonic
    // — so it is worth a probe in both dialects and in both spellings.
    ok ("pasmonext", "label in front of an invocation",
        " MACRO m1, v\n ld a,v\n ENDM\nlbl: m1 9\n ld hl,lbl\n"),
    ok ("pasmonext", "label without a colon in front of an invocation",
        " MACRO m1, v\n ld a,v\n ENDM\nlbl m1 9\n ld hl,lbl\n"),
    ok ("pasmonext", "extra arguments are dropped",
        " MACRO m1, v\n ld a,v\n ENDM\n m1 1,2\n"),
    ok ("sjasmplus", "macro definition and invocation",
        " MACRO nop2\n nop\n nop\n ENDM\n nop2\n"),
    ok ("sjasmplus", "macro with a parameter",
        " MACRO ldav val\n ld a,val\n ENDM\n ldav 5\n"),
    // A macro with a loop is most of what macros are for, and it needs the
    // dot-local to be scoped per expansion or the second invocation collides.
    ok ("sjasmplus", "macro local label, invoked twice",
        " MACRO m\n.loc djnz .loc\n ENDM\n m\n m\n"),
    ok ("sjasmplus", "macro local label with a parameter",
        " MACRO m v\n.l djnz .l\n ld a,v\n ENDM\n m 5\n m 6\n"),
    // Composition: a macro may invoke another, and may invoke one defined
    // later in the file — the reference resolves names when it expands.
    ok ("sjasmplus", "nested macro invocation",
        " MACRO inner\n nop\n ENDM\n MACRO outer\n inner\n ENDM\n outer\n"),
    ok ("sjasmplus", "nested macro passes a parameter through",
        " MACRO inner v\n ld a,v\n ENDM\n MACRO outer w\n inner w\n ENDM\n outer 5\n"),
    ok ("sjasmplus", "label in front of an invocation",
        " MACRO m1 v\n ld a,v\n ENDM\nlbl: m1 9\n ld hl,lbl\n"),
    ok ("sjasmplus", "label without a colon in front of an invocation",
        " MACRO m1 v\n ld a,v\n ENDM\nlbl m1 9\n ld hl,lbl\n"),
    ok ("sjasmplus", "macro invokes one defined later",
        " MACRO outer\n inner\n ENDM\n MACRO inner\n nop\n ENDM\n outer\n"),
    // Repetition. The count is an expression over the environment, which is
    // why it is evaluated with the conditionals rather than expanded with the
    // macros.
    ok ("sjasmplus", "DUP repeats its body",
        " DUP 3\n nop\n EDUP\n"),
    ok ("sjasmplus", "REPT/ENDR is the same block",
        " REPT 3\n nop\n ENDR\n"),
    ok ("sjasmplus", "DUP count is an expression",
        "n equ 2\n DUP n+1\n nop\n EDUP\n"),
    ok ("sjasmplus", "DUP nests",
        " DUP 2\n DUP 2\n nop\n EDUP\n EDUP\n"),
    ok ("sjasmplus", "a macro inside DUP",
        " MACRO m\n nop\n ENDM\n DUP 2\n m\n EDUP\n"),
    // `ALIGN` here is power-of-two only, defaults to 4 with no operand, and
    // takes an optional fill byte.
    // The device model. Two pages written at one address concatenate rather
    // than colliding, because they are different memory
    // (`docs/sjasmplus-device-model.md`).
    ok ("sjasmplus", "two pages at one address concatenate",
        " DEVICE ZXSPECTRUM128\n SLOT 3\n PAGE 1\n ORG $C000\n db $11\n PAGE 2\n db $22\n"),
    ok ("sjasmplus", "a device changes no bytes",
        " DEVICE ZXSPECTRUM48\n ORG $8000\n ld a,1\n ret\n"),
    ok ("sjasmplus", "DEVICE NONE is no device",
        " DEVICE NONE\n ld a,1\n"),
    ok ("sjasmplus", "the Next has eight slots",
        " DEVICE ZXSPECTRUMNEXT\n SLOT 7\n PAGE 223\n db 1\n"),
    ok ("sjasmplus", "the CPC Plus has 32 pages",
        " DEVICE AMSTRADCPCPLUS\n SLOT 3\n PAGE 31\n db 1\n"),
    // `ASSERT` passes silently and reaches forward to labels below it.
    ok ("sjasmplus", "comparisons answer $FF",
        " db 2=2,2==2,2!=3,2<3,2>3,2<=3,2>=3\n"),
    ok ("pasmonext", "comparisons answer $FF",
        " ld a,2=2\n ld b,2!=3\n ld c,2<3\n ld d,2>3\n ld e,2<=3\n ld h,2>=3\n"),
    ok ("sjasmplus", "DISPLAY emits nothing",
        " DISPLAY \"hi \", 5\n db 1,2\n"),
    ok ("sjasmplus", "a true assertion is silent",
        " ORG 0\n ASSERT 1\n db 1\n"),
    ok ("sjasmplus", "an assertion sees a later label",
        " ORG 0\nbeg: db 1,2\nfin:\n ASSERT fin-beg\n"),
    ok ("sjasmplus", "align pads to the boundary",
        " db 1\n align 4\n db 2\n"),
    ok ("sjasmplus", "align defaults to 4",
        " db 1\n align\n db 2\n"),
    ok ("sjasmplus", "align takes a fill byte",
        " db 1\n align 4,$ff\n db 2\n"),
    ok ("sjasmplus", "align on the boundary pads nothing",
        " db 1,2,3,4\n align 4\n db 9\n"),
    ok ("sjasmplus", "align 1 pads nothing",
        " db 1\n align 1\n db 2\n"),
    ok ("sjasmplus", "DUP inside a macro",
        " MACRO m\n DUP 2\n nop\n EDUP\n ENDM\n m\n"),
    // #477: STRUCT/ENDS — sizes, member offsets, and instantiation, each
    // shape probed against 1.21.0 before landing.
    ok ("sjasmplus", "STRUCT binds size and member offsets",
        " STRUCT Pt\nx BYTE 0\ny BYTE 0\nw WORD 0\n ENDS\n db Pt, Pt.x, Pt.y, Pt.w\n"),
    ok ("sjasmplus", "STRUCT reserves via DS times count",
        " STRUCT S\na BYTE 0\nb BYTE 0\n ENDS\nbuf ds S * 3\n db 9\n"),
    ok ("sjasmplus", "STRUCT with an initial offset",
        " STRUCT P, 4\nf BYTE 0\n ENDS\n db P, P.f\n"),
    ok ("sjasmplus", "STRUCT member spellings DB DW DS and no-init",
        " STRUCT B\nactive BYTE\npAddr WORD\npSeq DW $0000\nloop DB $00\npad DS 2\n ENDS\n db B, B.active, B.pAddr, B.pSeq, B.loop, B.pad\n"),
    ok ("sjasmplus", "STRUCT embeds a structure and flattens its paths",
        " STRUCT H\nx0 BYTE 0\ny0 BYTE 0\n ENDS\n STRUCT B\nn BYTE 0\nhb H\n ENDS\n db B, B.n, B.hb, B.hb.x0, B.hb.y0\n"),
    ok ("sjasmplus", "STRUCT is referenced before its definition",
        " db Foo\n STRUCT Foo\nf BYTE 0\n ENDS\n"),
    ok ("sjasmplus", "STRUCT under a module takes its prefix",
        " MODULE m\n STRUCT S\nf BYTE 0\ng WORD 0\n ENDS\n db S, S.g\n ENDMODULE\n db m.S, m.S.g\n"),
    // sjasmplus 1.21.1 stopped anchoring locals to the structure: `.after`
    // is `glob.after`, and `S.after` is "Label not found" — recorded as the
    // reference's rejection, which we now share.
    ok ("sjasmplus", "STRUCT leaves the locals that follow it under the last label",
        "glob:\n STRUCT S\nf BYTE 0\n ENDS\n.after: db 2\n dw glob.after,.after\n"),
    ok ("sjasmplus", "a local after ENDS is not the structure's",
        "glob:\n STRUCT S\nf BYTE 0\n ENDS\n.after: db 2\n dw S.after\n"),
    ok ("sjasmplus", "STRUCT instantiation emits defaults and binds addresses",
        " STRUCT Pt\nx BYTE 5\nw WORD $1234\n ENDS\n STRUCT Box\ntl Pt\nn BYTE 9\n ENDS\np1 Pt\nb1 Box\n dw p1, p1.x, p1.w, b1.tl.w, b1.n\n"),
    ok ("sjasmplus", "STRUCT sizes fold in ASSERT",
        " STRUCT V\nf BYTE 0\ng BYTE 0\n ENDS\n ASSERT V.f == 0\n ASSERT V.g == 1\n ASSERT V == 2\n db 7\n"),
    ok ("sjasmplus", "STRUCT wide member types D24 and DWORD",
        " STRUCT U\nf D24 0\ng DWORD 0\n ENDS\n db U, U.f, U.g\n"),
    ok ("sjasmplus", "STRUCT unlabeled member reserves without a name",
        " STRUCT R\n BYTE 9\nf BYTE 0\n ENDS\n db R, R.f\n"),
    // #528: a DS count resolved across the passes, each shape probed
    // against 1.21.0 before landing.
    ok ("sjasmplus", "DS count reaches a later EQU",
        "buf DS COUNT * 2\n nop\nCOUNT EQU 3\n"),
    ok ("sjasmplus", "DS count on a moving label stops at pass three",
        " DS later+1\nlater: nop\n"),
    ok ("sjasmplus", "DS count that swings between passes",
        " DS 3-later\nlater: nop\n"),
    ok ("sjasmplus", "DS DEFS and BLOCK take a forward count and fill",
        " DS COUNT, $FF\n DEFS 2, FILL\n BLOCK 1\n nop\nCOUNT EQU 2\nFILL EQU $AA\n"),
    ok ("sjasmplus", "DS count uses the location counter",
        " DS $+2\n nop\n"),
    ok ("sjasmplus", "STRUCT member DS reaches a later EQU",
        " STRUCT Pt\nx DS N\n ENDS\n DB Pt\nN EQU 4\n"),
    ok ("sjasmplus", "DS count in a taken branch reaches forward",
        " IF 1\n DS COUNT\n ENDIF\n nop\nCOUNT EQU 2\n"),
    // #533: the accumulator left implicit on ADD/ADC/SBC, probed against
    // 1.21.0 with and without --syntax=abfw.
    ok ("sjasmplus", "ADD ADC SBC take a lone operand as A,operand",
        " add (hl)\n add b\n add 5\n adc c\n sbc (ix+1)\n add a\n sbc a\n adc 200\n add (iy-3)\n add ixh\n"),
    ok ("sjasmplus", "ADD ADC SBC lone operand under abfw",
        " opt --syntax=abfw\n add (hl)\n adc c\n sbc (ix+1)\n"),
    ok ("sjasmplus", "ADD ADC SBC two-operand forms stay 16-bit",
        " add hl,de\n adc hl,de\n sbc hl,de\n add ix,bc\n add a,(hl)\n"),
    // #548: a STRUCT instance with an initialiser list, probed against
    // 1.21.0 — values fill the members in order at each member's width, an
    // empty or missing slot keeps the default, DS members take no slot.
    ok ("sjasmplus", "STRUCT instance initialiser list",
        " STRUCT Hitbox\nx0 BYTE 0\nx1 BYTE 0\ny0 BYTE 1\ny1 BYTE 0\n ENDS\n\
         a Hitbox { $02, $0e, $00, $07 }\nb Hitbox\nc Hitbox { $11, $22 }\nd Hitbox { , $33 }\n\
         e Hitbox { }\nf Hitbox { $11, }\n Hitbox { $00, $02, $00, $06 }\n ld a,(c.x1)\n"),
    ok ("sjasmplus", "STRUCT instance initialiser list without braces",
        " STRUCT Hitbox\nx0 BYTE 0\nx1 BYTE 0\ny0 BYTE 1\ny1 BYTE 0\n ENDS\n\
         a Hitbox $2, $d, $0, $7\n Hitbox $3, $d, $0, $7\nb Hitbox $11, $22\nc Hitbox , $33\n"),
    ok ("sjasmplus", "STRUCT initialiser values take the member width",
        " STRUCT P\nw WORD 0\nb BYTE 0\nt D24 0\nq DWORD 0\n ENDS\n\
         i P { $1234, $56, $123456, $12345678 }\nj P { $1234 }\n"),
    ok ("sjasmplus", "STRUCT initialiser values are expressions and DS takes no slot",
        " STRUCT Rec\na BYTE 1\npad DS 2\nb BYTE 2\n ENDS\nn equ 3\n\
         c Rec { n+1, later*2 }\nlater equ $12\n"),
    // #551: column 0 is the label column without exception in sjasmplus,
    // probed against 1.21.0 — a mnemonic, a directive or a dotted `.end`
    // there binds a label and the rest of the line is the operation; text
    // after a `:` separator is in the operation field.
    ok ("sjasmplus", "column-0 .end is a local label, not END",
        "top\tnop\n.end\tld (top),a\n\tjr .end\n\tnop\n"),
    ok ("sjasmplus", "column-0 mnemonics and directives are labels",
        "top\tnop\nnop\tnop\nend\tnop\ndb\tnop\n\tdw nop,end,db\n"),
    ok ("sjasmplus", "a statement after a colon is in the operation field",
        "top\tnop : ld a,1 : ld b,2\nnext:\tld a,(top) : ld c,3\n"),
    // #552: a STRUCT initialiser list across lines, and a nested `{ … }`
    // group for an embedded member, probed against 1.21.0 — a line end
    // ends a value, a comma is taken only on its own line, and a group
    // fills the embedded member's slots then hands over to the next member.
    ok ("sjasmplus", "STRUCT initialiser list across lines",
        " STRUCT Hitbox\nx0 BYTE 0\nx1 BYTE 0\ny0 BYTE 1\ny1 BYTE 0\n ENDS\n\
         a Hitbox { $11, $22, ; x0, x1\n $33, $44 } ; y0, y1\n Hitbox {\n $55, ; one\n\n ; comment\n $66,\n $77\n}\n\
         b Hitbox { $11\n $22 $33,\n $44 }\nc Hitbox { $11\n , $22 }\nd Hitbox { $11,\n$22, $33, $44 }\n nop\n"),
    ok ("sjasmplus", "STRUCT initialiser nested group for an embedded member",
        " STRUCT In\np BYTE 5\nq BYTE 6\n ENDS\n STRUCT Out\nh BYTE 1\ni In\nt BYTE 9\n ENDS\n\
         a Out { $11, {$22, $33}, $44 }\nb Out { $11, $22, $33, $44 }\nc Out { $11, {$22}, $44 }\n\
         d Out { $11, {}, $44 }\ne Out { $11, {,$33}, $44 }\nf Out { {$22}, $44 }\ng Out $11, {$22, $33}, $44\n\
         h Out {\n $11,\n {$22,\n $33}\n}\n ld hl,a.i\n ld hl,a.i.q\n"),
    // #557: macros register live, so one defined inside a taken `IF` is
    // there for the invocation below the block, a macro invoking a macro
    // defined between them expands, and a labelled invocation binds the
    // label to the expansion's first byte.
    ok ("sjasmplus", "macro defined in a taken IF, invoked after it",
        " IF 1\n MACRO SHOW\n nop\n ENDM\n ENDIF\n SHOW\n MACRO OUTER\n INNER\n ENDM\n\
         \n MACRO INNER\n ld c,3\n ENDM\n OUTER\nx: SHOW\ny SHOW\n dw x,y\n"),
    // #1208: forms the old SjASMPlus layer refused or got wrong, closed by
    // Lang198x's path becoming the default.
    ok ("sjasmplus", "out (c),0 is ED 71", " out (c),0\n out (c),256\n"),
    ok ("sjasmplus", "out (c),1 is refused", " out (c),1\n"),
    ok ("sjasmplus", "flags-only input is ED 70", " in f,(c)\n in (c)\n inf\n"),
    ok ("sjasmplus", "org outside 16 bits is cut", " org $10000\n nop\n org -1\n nop\n"),
    ok ("sjasmplus", "abs and u16", " db abs -5, abs(-5), 1+abs -5\n dw u16 -1, u16(-1)\n dd abs $80000000\n"),
    ok ("sjasmplus", "an operator word with no break after it is a label", " db low-5\n"),
    ok ("sjasmplus", "a label named as an operator word", "low equ 7\n db low-5, low 7\n"),
    ok ("sjasmplus", "norel takes a primary", " db norel 5, norel(1)+1, -norel 1\n"),
    ok ("sjasmplus", "norel before a minus is a label", " db norel -5\n"),
    ok ("sjasmplus", "pair makes a word of two bytes", " dw pair(1,2), pair (1,-1), pair(300,2)\n"),
    ok ("sjasmplus", "pair needs parentheses", " dw pair 1,2\n"),
    ok ("sjasmplus", "exist asks after a label", "x: db exist x, exist(x), exist(y), exist x+1\n db exist later\nlater:\n"),
    ok ("sjasmplus", "exist alone is a label", " db exist\n"),
    ok ("sjasmplus", "a question mark before a name", "x equ 3\n db ?x, norel ?x\n"),
    ok ("sjasmplus", "a decimal part is thrown away", " db 1.5, $1.8, %1.1, 0x1.8, 1.0, 1_0.5\n ld a,1.5\n"),
    ok ("sjasmplus", "a decimal part after a suffix is refused", " db 12h.5\n"),
    ok ("sjasmplus", "a decimal part's digits are in the number's base", " db 1.5h\n"),
    // #225: nine core 6809 instructions the spec had no row for at all —
    // add/subtract-with-carry, bit test, two 16-bit compares and `cwai`. Every
    // mode each one takes, because a missing mnemonic is missing in all of
    // them, not only the immediate form the issue happened to tabulate.
    ok ("lwasm", "add and subtract with carry, every mode",
        "\tadca #$12\n\tadca <$34\n\tadca ,x\n\tadca >$5678\n\
         \tadcb #$12\n\tadcb <$34\n\tadcb ,x\n\tadcb >$5678\n\
         \tsbca #$12\n\tsbca <$34\n\tsbca ,x\n\tsbca >$5678\n\
         \tsbcb #$12\n\tsbcb <$34\n\tsbcb ,x\n\tsbcb >$5678\n"),
    ok ("lwasm", "bit test, every mode",
        "\tbita #$12\n\tbita <$34\n\tbita ,x\n\tbita >$5678\n\
         \tbitb #$12\n\tbitb <$34\n\tbitb ,x\n\tbitb >$5678\n"),
    // `cmpd` and `cmpy` are `$10`-prefixed, which the module doc already
    // claimed as uniform while the table carried neither.
    ok ("lwasm", "the two $10-prefixed compares, every mode",
        "\tcmpd #$1234\n\tcmpd <$34\n\tcmpd ,x\n\tcmpd >$5678\n\
         \tcmpy #$1234\n\tcmpy <$34\n\tcmpy ,x\n\tcmpy >$5678\n"),
    ok ("lwasm", "cwai is immediate only",
        "\tcwai #$af\n\tandcc #$fe\n\torcc #$01\n"),

    ok ("lwasm", "macro definition and invocation",
        "nop2\tmacro\n nop\n nop\n endm\n nop2\n"),
    ok ("lwasm", "macro with a positional parameter",
        "ldav\tmacro\n lda #\\1\n endm\n ldav 5\n"),
    ok ("lwasm", "two positional parameters",
        "ldav\tmacro\n lda #\\1\n ldb #\\2\n endm\n ldav 5,7\n"),
    // lwasm marks a local with a `?` or `@` **suffix** — a third spelling of
    // locals across four dialects, and one its own parser strips.
    ok ("lwasm", "a ? suffix scopes a label to its expansion",
        "delay\tmacro\nspin? deca\n bne spin?\n endm\n delay\n delay\n"),
    ok ("lwasm", "an @ suffix does the same",
        "delay\tmacro\nspin@ deca\n bne spin@\n endm\n delay\n delay\n"),
    // Arity is unchecked: the extra argument is dropped rather than rejected.
    ok ("lwasm", "extra arguments are dropped",
        "ldav\tmacro\n lda #\\1\n endm\n ldav 5,9\n"),
    ok ("vasm", "macro definition and invocation",
        "nop2\tmacro\n nop\n nop\n endm\n nop2\n"),
    ok ("vasm", "macro with a positional parameter",
        "ldav\tmacro\n move.l #\\1,d0\n endm\n ldav 5\n"),
    ok ("vasm", "two positional parameters",
        "ldav\tmacro\n move.l #\\1,d0\n move.l #\\2,d1\n endm\n ldav 5,7\n"),
    // vasm also takes the definition keyword-first, which lwasm rejects with
    // `Missing macro name`.
    // The listing and debug knobs, and the two that say something: probed
    // inert, so the same source assembles to the same bytes either way.
    // The conditional heads beyond the comparisons: blank-argument, text
    // comparison, sign, and the two else-legs — one of which is not what its
    // name suggests.
    ok ("vasm", "ifb/ifnb, ifc/ifnc, ifmi/ifpl and the else legs",
        "\tsection code,code\n\
         \tifb\n\tdc.b $11\n\telse\n\tdc.b $22\n\tendif\n\
         \tifb x\n\tdc.b $33\n\telse\n\tdc.b $44\n\tendif\n\
         \tifc \"a\",\"a\"\n\tdc.b $55\n\tendif\n\
         \tifnc \"a\",\"b\"\n\tdc.b $66\n\tendif\n\
         \tifmi -1\n\tdc.b $77\n\tendif\n\
         \tifpl 0\n\tdc.b $88\n\tendif\n\
         \tifeq 1\n\tdc.b $CC\n\telseif 0\n\tdc.b $DD\n\tendif\n"),
    ok ("vasm", "ifb answers a macro argument that was not given",
        "m\tmacro\n\tifb \\1\n\tdc.b $11\n\telse\n\tdc.b $22\n\tendif\n\tendm\n\
         \tsection code,code\n\tm\n\tm 5\n"),
    // The offset counters. `rs` and `so` turn out to be one counter under two
    // spellings, and only `fo` is separate — which the names do not suggest.
    ok ("vasm", "rs allocates names, and the counter symbols read it",
        "\tsection code,code\na\trs.b 1\nb\trs.w 1\nc\trs.l 1\n\tdc.b a,b,c,__RS\n\
         \trsset 8\nd\trs.b 1\n\tdc.b d\n\trsreset\ne\trs.b 1\n\trseven\n\
         f\trs.b 1\n\tdc.b e,f\n\tk\trs 1\nl\trs 1\n\tdc.b k,l\n"),
    ok ("vasm", "so is the same counter as rs, under another name",
        "\tsection code,code\n\tsetso 9\n\tdc.b __RS,__SO\n\
         \trsset 6\n\tdc.b __SO\n\tclrso\na\trs.b 1\n\tdc.b a\n\
         b\tso.b 2\nc\trs.b 1\n\tdc.b b,c\n"),
    ok ("vasm", "fo is its own counter and runs the other way",
        "\tsection code,code\n\tsetfo 8\nh\tfo.b 1\ni\tfo.w 1\n\tdc.b h,i,__FO\n\
         \tdc.b __RS\n\tclrfo\nj\tfo.b 1\n\tdc.b j\n"),
    ok ("vasm", "the listing and debug words emit nothing",
        "\tsection code,code\n\tlist\n\tnolist\n\tllen 80\n\tplen 60\n\tpage\n\
         \tnopage\n\tspc 2\n\tttl \"t\"\n\tsymdebug\n\tdsource \"x.s\"\n\tmsource\n\
         \tvdebug\n\tshowoffset\n\tdc.b $11\n\tdc.w $2233\n"),
    ok ("vasm", "printt and printv say something and emit nothing",
        "\tsection code,code\n\tprintt \"hello\"\n\tprintv 42\n\tdc.b $11\n"),
    ok ("vasm", "macro defined keyword-first",
        " macro nop2\n nop\n endm\n nop2\n"),
    // `\@` numbers the expansion, so `spin\@` is a fresh label each time. The
    // bodies below take the label's *address*, which is all they need.
    ok ("vasm", "the \\@ counter makes a label unique per expansion",
        "mk\tmacro\nspin\\@ nop\n move.l #spin\\@,d0\n endm\n mk\n mk\n"),
    ok ("vasm", "several \\@ names in one body stay distinct",
        "mk\tmacro\nspin\\@ nop\nother\\@ nop\n move.l #spin\\@,d0\n move.l #other\\@,d1\n endm\n mk\n mk\n"),
    ok ("vasm", "extra arguments are dropped",
        "ldav\tmacro\n move.l #\\1,d0\n endm\n ldav 5,9\n"),
    // Expression functions: the three byte extractions, which pick from a
    // 24-bit value the way the `<`/`>`/`^` prefixes do.
    // `<` is the low-byte prefix *and* less-than, told apart by position.
    // ---- ca65 / 6502, the main reader linked flat ---------------------------
    ok ("ca65", "plain 6502 code",   " lda #1\n sta $0200\n rts\n"),
    // asm198x#940: each open ca65 issue's case, measured on V2.19 under the
    // flat link. A refusal by ca65 that we accept is recorded and noted; a
    // gap names the issue the new front end (lang198x/ca65) closes.
    ok ("ca65", "unary plus", ".byte +1\n.byte 2*+3\n"),
    ok ("ca65", "unary plus after a function", ".res .left(2,{1,2})+1\n"),
    ok ("ca65", "a space before a label's colon", "finish : .byte 7\n.word finish\n"),
    ok ("ca65", "a space before a colon after a mnemonic is refused", "lda : .byte 7\n"),
    ok ("ca65", ":= defines a constant", "VALUE :=7\n.byte VALUE\n"),
    ok ("ca65", ".set rebinds a symbol", "VALUE .set 7\nVALUE .set 8\n.byte VALUE\n"),
    ok ("ca65", "a lookahead past a constructor is refused", "VALUE=2\n.byte VALUE .left(.ref(VALUE)+1,{+1})\n"),
    ok ("ca65", "a constructor before its constant is defined", ".byte .left(3,{VALUE,0}) .left(.ref(VALUE),{+1})\n"),
    ok ("ca65", "an unbalanced brace inside a captured list", "VALUE=7\n.byte .tcount({.match({1},{2})})\n"),
    ok ("ca65", ".tcount of an opening brace", ".byte .tcount({{1})\n.byte .tcount({{{1})\n"),
    ok ("ca65", ".tcount of a balanced inner list", ".byte .tcount({{1}})\n"),
    ok ("ca65", "a register token is not a data operand", ".org 2\n.ident(\"A\"):\n.byte A\n"),
    ok ("ca65", "a register token is not a name to query", ".byte .defined(A),.ref(A)\n"),
    ok ("ca65", "a register token is not a repeat counter", ".repeat 1,A\n.byte 7\n.endrepeat\n"),
    ok ("ca65", "a generated name is a repeat counter", ".repeat 1,.ident(\"A\")\n.byte 7\n.endrepeat\n"),
    ok ("ca65", "a register token is not imported", ".import A\n.byte 7\n"),
    ok ("ca65", "a generated name is imported", ".import .ident(\"A\")\n.byte 7\n"),
    ok ("ca65", "a generated register-spelt label is exported", ".org 2\n.ident(\"A\"):\n.export .ident(\"A\")\n"),
    ok ("ca65", "a macro argument keeps a function's comma", ".macro emit value\n.byte value\n.endmacro\nemit .sprintf(\"%c\",255)\n"),
    ok ("ca65", ".ifconst on an undefined cheap local", "anchor:.byte 6\n.ifconst @near\n.byte 7\n.else\n.byte 8\n.endif\n"),
    ok ("ca65", "a generated register-spelt constant", "anchor:.byte 6\n.ident(\"A\")=7\n.byte .ident(\"A\")\n"),
    ok ("ca65", ".left takes an unbraced quoted list", ".byte .left(2,\"abcd\")\n"),
    ok ("ca65", "a label on .endscope", ".scope inner\n.byte 7\ntail:.endscope\n.word inner::tail\n"),
    ok ("ca65", "a label on .endif", ".if 1\n.byte 7\ntail:.endif\n.word tail\n"),
    ok ("ca65", "a label on .endrepeat", ".repeat 1\n.byte 7\ntail:.endrepeat\n.word tail\n"),
    ok ("ca65", "a label on an untaken .else is undefined", ".if 0\n.byte 1\ntail:.else\n.byte 7\n.endif\n.word tail\n"),
    ok ("ca65", "a label spelt like a register is refused", "A: .byte 7\n"),
    ok ("ca65", "Z is not a register in 6502 mode", "Z : .byte 7\n"),
    ok ("ca65", "a generated register-spelt label", ".ident(\"A\"): .byte 7\n"),
    ok ("ca65", "a qualified label defines into a closed scope", ".scope outer\n.endscope\n.word outer::finish\nouter::finish:.byte 7\n"),
    ok ("ca65", "source after .end is not read", ".byte 7\n.end\n.if 0\n"),
    ok ("ca65", ".org needs a constant", ".org VALUE\nVALUE=$2000\n.byte 7\n"),
    ok ("ca65", ".org refuses the counter", ".org *+3\n.byte 7\n"),
    ok ("ca65", ".org stays inside 24 bits", ".org $1000000\n.byte 7\n"),
    ok ("ca65", ".sizeof a label and a later scope's label", "later: .byte 7\n.scope inner\n.word .sizeof(later)\nlater: .word 9\n.endscope\n"),
    ok ("ca65", ".ref and .const keep source order", "VALUE=2\n.byte .ref(VALUE),.const(VALUE),.ref(VALUE)\n"),
    ok ("ca65", ".left takes a constant count in a scope", ".scope inner\nVALUE=2\n.byte .left(VALUE,{\"abcd\"})\n.endscope\n"),
    ok ("ca65", "an unknown control command in an untaken branch", ".if 0\n.bogus=7\n.endif\n.byte 7\n"),

    // ca65's scopes and `.sizeof`, measured on V2.19 for the walk's step
    // 6c (docs/plans/2026-10-27-ca65-walk/plan.md). The old reader is frozen
    // (#940), so where it differs the gap names that issue.
    ok ("ca65", ".sizeof a label is its line's bytes", "a1: .byte 1,2,3\n.byte .sizeof(a1)\n"),
    ok ("ca65", ".sizeof a label alone on its line is 0", "a1:\n.byte 1,2,3\n.byte .sizeof(a1)\n"),
    ok ("ca65", ".sizeof a label counts only its own line", "a1: nop\nlda #1\n.byte .sizeof(a1)\n"),
    ok ("ca65", ".sizeof a label on .res", "a1: .res 3\n.byte .sizeof(a1)\n"),
    ok ("ca65", ".sizeof a proc is its bytes", ".proc p\n.byte 1,2\n.endproc\n.byte .sizeof(p)\n"),
    ok ("ca65", ".sizeof a proc further on is unknown", ".byte .sizeof(p)\n.proc p\n.byte 1,2\n.endproc\n"),
    ok ("ca65", ".sizeof an open proc is unknown", ".proc p\n.byte .sizeof(p)\n.endproc\n"),
    ok ("ca65", ".sizeof an open scope is unknown", ".scope s\n.byte .sizeof(s)\n.endscope\n"),
    ok ("ca65", ".sizeof nested scopes", ".scope s\n.byte 1\n.scope t\n.byte 2,3\n.endscope\n.endscope\n.byte .sizeof(s),.sizeof(s::t)\n"),
    ok ("ca65", ".sizeof a qualified label", ".scope s\nq: lda $1234\n.endscope\n.byte .sizeof(s::q)\n"),
    ok ("ca65", ".sizeof an equate is unknown", "v=5\n.byte .sizeof(v)\n"),
    ok ("ca65", ".sizeof an undefined name is unknown", ".byte .sizeof(nosuch)\n"),
    ok ("ca65", ".sizeof prefers a scope to a label", "a1: .byte 1\n.scope a1\n.byte 2,3\n.endscope\n.byte .sizeof(a1)\n"),
    ok ("ca65", "a name in a scope binds further out at the end", ".scope s\n.byte v\n.endscope\nv=3\n"),
    ok ("ca65", "a name in a scope binds to its own scope first", ".scope s\n.byte v\nv=4\n.endscope\nv=3\n"),
    ok ("ca65", "a name in a scope binds to a later definition there", "v=3\n.scope s\n.byte v\nv=4\n.endscope\n"),
    ok ("ca65", "a name read at the top and in a scope binds twice", ".byte v\n.scope s\n.byte v\nv=4\n.endscope\nv=3\n"),
    ok ("ca65", "a name binds to the innermost scope that defines it", ".scope s\n.scope t\n.byte v\n.endscope\nv=5\n.endscope\nv=3\n"),
    ok ("ca65", "a scope cannot open twice", ".scope s\nv=4\n.endscope\n.scope s\n.byte v\n.endscope\n"),
    ok ("ca65", "a qualified name finds an inner scope", ".scope s\n.scope t\nv=6\n.endscope\n.byte t::v\n.endscope\n"),
    ok ("ca65", "a qualified name from another scope", ".scope s\n.scope t\nv=6\n.endscope\n.endscope\n.scope u\n.byte s::t::v\n.endscope\n"),
    ok ("ca65", "a qualified name before its scope inside a scope", ".scope s\n.byte t::v\n.endscope\n.scope t\nv=6\n.endscope\n"),
    ok ("ca65", "a qualified name before its scope at the top", ".byte s::v\n.scope s\nv=6\n.endscope\n"),
    ok ("ca65", "a qualified name does not look further out", ".scope s\n.endscope\n.byte s::v\n"),
    ok ("ca65", ".endproc does not close a scope", ".scope s\n.endproc\n"),
    ok ("ca65", "a label on .endproc", ".proc p\n.byte 1\ntail: .endproc\n.word p::tail\n"),
    ok ("ca65", "a proc cannot open twice", ".proc p\n.endproc\n.proc p\n.endproc\n"),
    ok ("ca65", "a scope left open", ".scope s\n.byte 1\n"),
    ok ("ca65", ".endscope with no scope open", ".endscope\n"),
    ok ("ca65", "a constant further out gives its size", "v=$10\n.scope s\nlda v\n.endscope\n"),
    ok ("ca65", "a constant in the scope gives its size", ".scope s\nv=$10\nlda v\n.endscope\n"),
    ok ("ca65", "a constant at the top by ::", "v=$10\n.scope s\nlda ::v\n.endscope\n"),
    ok ("ca65", "a constant in a closed scope", ".scope s\nv=$10\n.endscope\nlda s::v\n"),
    ok ("ca65", "a constant two scopes out gives its size", "v=$10\n.scope s\n.scope t\nlda v\n.endscope\n.endscope\n"),
    ok ("ca65", "a name further on in a scope is absolute", ".scope s\nlda v\n.endscope\nv=$10\n"),
    ok ("ca65", "a constant further out in a proc", "v=$10\n.proc p\nlda v\n.endproc\n"),
    ok ("ca65", ".defined finds a name further out", "v=$10\n.scope s\n.if .defined(v)\n.byte 1\n.endif\n.endscope\n"),
    ok ("ca65", "an equate of a name further out keeps its size", "v=$10\n.scope s\nw=v+1\n.byte w\nlda w\n.endscope\n"),
    // Equates of names defined further on, which ca65 works out once the
    // names are known (step 6e of the walk plan).
    ok ("ca65", "an equate may read a name defined further on", "other=value\n.word other\nvalue=$34\n"),
    ok ("ca65", "a forward equate is absolute until its name is known", "other=value\nlda other\nvalue=$34\n"),
    ok ("ca65", "a forward equate is zero page once its name is known", "other=value\nvalue=$34\nlda other\n"),
    ok ("ca65", "a forward equate in a scope stays absolute", ".scope inner\nother=value\n.endscope\nvalue=$34\nlda inner::other\n"),
    ok ("ca65", "forward equates chain", "p=q+1\nq=r*2\nr=3\n.byte p\n"),
    ok ("ca65", "a circular equate is refused", "p=q\nq=p\n.byte p\n"),
    ok ("ca65", "an unused circular equate is refused", "p=p+1\nnop\n"),
    ok ("ca65", "an equate of a label further on", "p=l\nlda p\nl: nop\n"),
    ok ("ca65", "an equate of two labels further on", "p=l-k\nk: nop\nl: nop\n.byte p\n"),
    ok ("ca65", "a forward equate is not known to .res", "p=q\n.res p\nq=2\n"),
    ok ("ca65", "an unused equate of an undefined name is refused", "p=q\nnop\n"),
    ok ("ca65", "a forward equate's low byte", "p=q\n.byte <p\nq=$1234\n"),
    ok ("ca65", "an export of an equate of a name further on", "red=blue\nblue=2\n.export red\nnop\n"),
    // ca65 refuses a circle of equates at once, except one in a scope that
    // reads its own name while a name further out is defined, which it
    // refuses only where it is used.
    ok ("ca65", "an unused equate that reads itself over a name further out", "p=9\n.scope s\np=p+1\n.endscope\nnop\n"),
    ok ("ca65", "an equate that reads itself over a name further out, used", "p=9\n.scope s\np=p+1\n.endscope\n.byte s::p\n"),
    ok ("ca65", "an unused equate that reads itself in a scope", ".scope s\np=p+1\n.endscope\nnop\n"),
    ok ("ca65", "an unused circle of equates in a scope", "p=9\n.scope s\nq=r\nr=q\n.endscope\nnop\n"),
    ok ("ca65", "an equate that reads itself behind a false &&", "red=2\n.scope inner\nred=red-red\n.org $20\n.byte 0,(*=$20)&&red\n.endscope\n"),
    ok ("ca65", "an equate that reads itself behind a true &&", "red=2\n.scope inner\nred=red-red\n.org $20\n.byte 0,(*=$21)&&red\n.endscope\n"),
    // Imports in a scope, which hide a name further out (step 6e).
    ok ("ca65", "an import in a scope hides a name further out", "v = 1\n.scope s\n.import v\nlda v\n.endscope\n"),
    ok ("ca65", "an import in a scope after a use there", "v = 1\n.scope s\nlda v\n.import v\n.endscope\n"),
    ok ("ca65", "an import in a scope leaves the top alone", ".scope s\n.import v\n.endscope\nv = 1\n.byte v\n"),
    ok ("ca65", "an import to the zero page in a proc hides a label", "v: nop\n.proc p\n.importzp v\nlda v\n.endproc\n"),
    ok ("ca65", "an import in a scope and at the top, unused", ".import v\n.scope s\n.import v\n.endscope\n"),
    ok ("ca65", "an import in a scope read from outside", "v = 1\n.scope s\n.import v\n.endscope\n.byte s::v\n"),
    ok ("ca65", "an import in a scope and an export at the top", ".scope s\n.import v\n.byte v\n.endscope\n.export v\nv = 2\n"),
    ok ("ca65", "an export in a scope beside a name at the top", "v = 1\n.scope s\n.export v\nv = 2\n.endscope\n.byte v, s::v\n"),
    ok ("ca65", "an import to the zero page, used", ".importzp e\nlda e\n"),
    ok ("ca65", "an import defined later", ".importzp e\nlda e\ne = 3\n"),
    ok ("ca65", "an import is not defined", ".import v\n.byte .defined(v)\n.ifdef v\n.byte 1\n.endif\n.byte .referenced(v)\n"),
    ok ("ca65", "an import in a scope is not defined there", "v = 1\n.scope s\n.import v\n.byte .defined(v)\n.endscope\n"),
    // A value ca65 learns only at the link must fit its room by its
    // address size, and operands take the size ca65 studies (step 6e).
    ok ("ca65", "a label in a .byte", "lab: .byte lab\n"),
    ok ("ca65", "a label further on in a .byte", ".byte lab\nlab:\n"),
    ok ("ca65", "an equate of a label in a .byte", "k = lab\n.byte k\nlab:\n"),
    ok ("ca65", "a label plus one in a .byte", ".byte lab+1\nlab:\n"),
    ok ("ca65", "a label's bytes in a .byte", "lab: .byte <lab, >lab, ^lab, .lobyte(lab), .hibyte(lab)\n"),
    ok ("ca65", "a label masked to a byte", "lab: .byte lab & $FF\n"),
    ok ("ca65", "a label less itself in a .byte", "lab: .byte lab - lab\n.res lab-lab\n.byte lab-lab+1\n"),
    ok ("ca65", "an import in a .byte", ".import e\n.byte e\n"),
    ok ("ca65", "a label in wider data", "lab: .word lab\n.addr lab\n.dbyt lab\n.faraddr lab\n.dword lab\n.word lab, <lab\n"),
    ok ("ca65", "a label under .org in a .byte", ".org $10\nlab: .byte lab\n"),
    ok ("ca65", "a label as an immediate", "lab: lda #lab\n"),
    ok ("ca65", "a label's low byte as an immediate", "lab: lda #<lab\n"),
    ok ("ca65", "a constant further on in a .byte", ".byte k\nk = 3\n"),
    ok ("ca65", "a constant too big further on in a .byte", ".byte k\nk = $123\n"),
    ok ("ca65", "a label times one in a .byte", "lab: .byte lab*1\n"),
    ok ("ca65", "a label halved in a .byte", "lab: .byte lab/2\n"),
    ok ("ca65", "a label in brackets in a .byte", "lab: .byte (lab)\n"),
    ok ("ca65", "the address in a .byte", ".byte *\n"),
    ok ("ca65", "the address's low byte in a .byte", ".byte <*\n"),
    ok ("ca65", "a comparison of a label in a .byte", "lab: .byte lab = 3\n.byte lab && 1\n.byte !lab\n"),
    ok ("ca65", "a label's remainder in a .byte", "lab: .byte lab .mod 3\n"),
    ok ("ca65", "the larger of a label and one in a .byte", "lab: .byte .max(lab, 1)\n"),
    ok ("ca65", "a label inverted in a .byte", "lab: .byte ~lab\n"),
    ok ("ca65", "a label negated in a .byte", "lab: .byte -lab\n"),
    ok ("ca65", "a label shifted in a .byte", "lab: .byte lab >> 8\n"),
    ok ("ca65", "a label or nothing in a .byte", "lab: .byte lab | 0\n"),
    ok ("ca65", "a label's low word in a .byte", "lab: .byte .loword(lab)\n"),
    ok ("ca65", ".lobytes and .bankbytes of a label", "lab: .lobytes lab\n.bankbytes lab\n"),
    ok ("ca65", "a label masked to a byte is on the zero page", "lab: lda lab & $FF\nlda lab = 3\n"),
    ok ("ca65", "operands take the size ca65 studies", "zz2 = $12\nlab: nop\nl: nop\nr: nop\nlda 3&(r-l)\nlda r-l\nlda <lab+1\nlda zz2|1\nlda -lab\nlda r-l+$100\nlda 2*(r-l)\nlda 0+(r-l)*(r-l)\nlda $1234-$1234+r-r\n"),
    ok ("ca65", "a label's low byte plus $100 is absolute", "lab: lda <lab+$100\n"),
    // Records: `.struct`, `.union`, `.enum` and `.tag` (step 6e).
    ok ("ca65", "struct members take their storage's size", ".struct P\nf1 .byte\nf2 .word\nf3 .dword\nf4 .faraddr\nf5 .dbyt\nf6 .addr\n.endstruct\n.byte P::f1,P::f2,P::f3,P::f4,P::f5,P::f6,.sizeof(P)\n"),
    ok ("ca65", "struct members take a count", ".struct P\nf1 .byte 3\nf2 .res 2\nf3 .word 2\n.endstruct\n.byte P::f1,P::f2,P::f3,.sizeof(P),.sizeof(P::f1),.sizeof(P::f2),.sizeof(P::f3)\n"),
    ok ("ca65", "storage with no name takes room", ".struct P\n.byte\nf1 .word\n.endstruct\n.byte P::f1,.sizeof(P)\n"),
    ok ("ca65", ".org in a struct moves the next member, not the size", ".struct P\nf1 .byte\n.org 10\nf2 .byte\n.endstruct\n.byte P::f1,P::f2,.sizeof(P)\n"),
    ok ("ca65", "an unnamed struct in a struct carries on", ".struct P\nf1 .byte\n.struct\nq .word\nr .byte\n.endstruct\nf2 .byte\n.endstruct\n.byte P::f1,P::q,P::r,P::f2,.sizeof(P)\n"),
    ok ("ca65", "an unnamed union in a struct", ".struct P\nf1 .byte\n.union\nq .word\nr .byte\n.endunion\nf2 .byte\n.endstruct\n.byte P::f1,P::q,P::r,P::f2,.sizeof(P)\n"),
    ok ("ca65", "a named struct in a struct starts at zero", ".struct P\nf1 .byte\n.struct I\nq .word\n.endstruct\nf2 .byte\n.endstruct\n.byte P::f1,P::I::q,P::f2,.sizeof(P),.sizeof(P::I)\n"),
    ok ("ca65", "a member's struct has no name", ".struct P\nf1 .byte\nf2 .struct\ng1 .word\n.endstruct\nf3 .byte\n.endstruct\n.byte P::f2,P::g1,P::f3,.sizeof(P::f2)\n"),
    ok ("ca65", ".tag in a struct takes a count without a comma", ".struct Q\nf1 .word\n.endstruct\n.struct P\nt .tag Q 3\nu .tag Q\n.endstruct\n.byte P::t,P::u,.sizeof(P),.sizeof(P::t)\n"),
    ok ("ca65", ".tag in a struct with a comma", ".struct Q\nf1 .word\n.endstruct\n.struct P\nt .tag Q, 3\n.endstruct\n"),
    ok ("ca65", ".tag with no name in a struct", ".struct P\nf1 .byte\n.endstruct\n.struct Q\n.tag P\ng .byte\n.endstruct\n.byte Q::g,.sizeof(Q)\n"),
    ok ("ca65", ".tag of the struct being read", ".struct P\nf1 .byte\nt .tag P\n.endstruct\n"),
    ok ("ca65", ".tag makes room in the program", ".struct Q\nf1 .word\n.endstruct\np: .tag Q\nq: .tag Q, 2\n.byte .sizeof(p),.sizeof(q)\n"),
    ok ("ca65", ".tag of an empty struct", ".struct P\n.endstruct\n.tag P\n.byte 1\n"),
    ok ("ca65", ".tag of a proc", ".proc Q\nnop\n.endproc\n.tag Q\n"),
    ok ("ca65", ".tag of nothing", ".tag Nope\n"),
    ok ("ca65", ".tag of none", ".struct P\nf1 .word\n.endstruct\n.tag P, 0\n"),
    ok ("ca65", "a member count of zero", ".struct P\nf1 .byte 0\n.endstruct\n"),
    ok ("ca65", "a .res of zero in a struct", ".struct P\nf1 .res 0\n.endstruct\n"),
    ok ("ca65", "a member count not known yet", ".struct P\nf1 .word K\n.endstruct\nK=2\n"),
    ok ("ca65", ".org in a struct needs an address", ".struct P\n.org\n.endstruct\n"),
    ok ("ca65", "a struct's members are constants", ".struct P\nf1 .byte\n.endstruct\nlda P::f1\nlda #.sizeof(P)\n"),
    ok ("ca65", "a struct is a scope, not a value", ".struct P\nf1 .byte\n.endstruct\n.byte P\n"),
    ok ("ca65", "a struct's name is a scope", ".struct P\nf1 .byte\n.endstruct\n.struct P\nf2 .byte\n.endstruct\n"),
    ok ("ca65", "a struct with no name puts members here", ".struct\nf1 .byte\n.endstruct\n.byte f1\n"),
    ok ("ca65", "an instruction in a struct", ".struct P\nf1 .byte\nnop\n.endstruct\n"),
    ok ("ca65", "a member twice", ".struct P\nf1 .word\nf1 .byte\n.endstruct\n"),
    ok ("ca65", "a struct inside a scope", ".scope S\n.struct P\nf1 .word\nf2 .byte\n.endstruct\n.endscope\n.byte S::P::f2, .sizeof(S::P)\n"),
    ok ("ca65", "a struct read from a scope", ".struct P\nf1 .word\n.endstruct\n.scope\n.byte P::f1\n.endscope\n"),
    ok ("ca65", "a struct's members are known", ".struct P\nf1 .word\n.endstruct\n.ifconst P::f1\n.byte 1\n.endif\n.ifdef P::f1\n.byte 2\n.endif\n.byte .defined(P), .defined(P::f1)\n"),
    ok ("ca65", "a struct ended as a union", ".struct P\nf1 .byte\n.endunion\n"),
    ok ("ca65", "a struct never ended", ".struct P\nf1 .byte\n"),
    ok ("ca65", "a macro makes struct members", ".macro two\nm1 .byte\nm2 .word\n.endmacro\n.struct S\ns1 .byte\ntwo\n.endstruct\n.byte S::s1,S::m1,S::m2,.sizeof(S)\n"),
    ok ("ca65", "a union's members all start at zero", ".union U\nu1 .byte\nu2 .word\nu3 .res 5\n.endunion\n.byte U::u1,U::u2,U::u3,.sizeof(U)\n"),
    ok ("ca65", "an unnamed struct in a union", ".union U\nu1 .byte\n.struct\ns1 .byte\ns2 .word\n.endstruct\n.endunion\n.byte U::s1,U::s2,.sizeof(U)\n"),
    ok ("ca65", "an enum counts on from each value", ".enum E\ne1\ne2\ne3 = 10\ne4\ne5 = 2+3\ne6\n.endenum\n.byte E::e1,E::e2,E::e3,E::e4,E::e5,E::e6\n"),
    ok ("ca65", "an enum with no name puts members here", ".enum\ne1\ne2\n.endenum\n.byte e1,e2\n"),
    ok ("ca65", "an enum of a name defined further on", ".enum E\ne1 = later\ne2\n.endenum\n.byte E::e1,E::e2\nlater = 7\n"),
    ok ("ca65", "an enum's members take their value's size", ".enum E\ne1\n.endenum\nlda E::e1\nlda #E::e1\n.enum F\nf1 = $1234\n.endenum\nlda F::f1\n"),
    ok ("ca65", "conditionals in an enum", ".enum E\ne1\n.if 0\ne2\n.endif\ne3\n.endenum\n.byte E::e1,E::e3\n"),
    ok ("ca65", "a macro makes enum members", ".macro two\nm1\nm2\n.endmacro\n.enum E\ne1\ntwo\n.endenum\n.byte E::e1,E::m1,E::m2\n"),
    ok ("ca65", "an enum has no size", ".enum E\ne1\n.endenum\n.byte .sizeof(E)\n"),
    ok ("ca65", "storage in an enum", ".enum E\ne1\n.byte\n.endenum\n"),
    ok ("ca65", "an enum's name is a scope", ".enum E\n.endenum\n.enum E\n.endenum\n"),
    // Labels in one segment are a known distance apart (step 6e).
    ok ("ca65", "two labels in one segment are a known distance apart", "l: nop\nr: nop\n.res r-l\n.byte r-l\n"),
    ok ("ca65", "a distance may be added, taken away and multiplied", "l: nop\nr: nop\n.res r-l+l-l+r-l\n.res (r-l)*2\n.res r*2-l*2\n.res r+r-l-l\n.res -l+r\n"),
    ok ("ca65", "a distance in any other operation", "l: nop\nr: nop\n.res (r-l)/1\n.res (r-l)&3\n.res (r-l)<<1\n.res (r-l)*(r-l)\n"),
    ok ("ca65", "a distance from the address", "l: nop\nnop\n.res *-l\n"),
    ok ("ca65", "a distance below zero", "l: nop\n.res l-*\n"),
    ok ("ca65", "a distance to a label further on", "l: nop\n.res r-l\nr: nop\n"),
    ok ("ca65", "a distance in .if and .ifconst", "l: nop\nr: nop\n.if r-l\n.byte 1\n.endif\n.ifconst r-l\n.byte 2\n.endif\n.ifconst r+l\n.byte 3\n.else\n.byte 4\n.endif\n"),
    ok ("ca65", "an equate of a distance is absolute", "l: nop\nr: nop\nk = r-l\n.res k\nlda #k\nlda k\nlda r-l\nlda <(r-l)\n"),
    ok ("ca65", "a distance across .align", "l: nop\nr: nop\n.align 4\nc: nop\n.res c-r\n"),
    ok ("ca65", "a distance across another segment", "l: nop\n.segment \"RODATA\"\n.segment \"CODE\"\nr: nop\n.res r-l\n"),
    ok ("ca65", "labels in two segments", "l: nop\n.segment \"RODATA\"\no:\n.segment \"CODE\"\nr: nop\n.res o-l\n"),
    ok ("ca65", "a distance across .org and .reloc", "l: nop\n.org $2000\nnop\n.reloc\nr: nop\n.res r-l\n"),
    ok ("ca65", "a label under .org and one after .reloc", ".org $1000\nl: nop\n.reloc\nr: nop\n.res r-l\n"),
    ok ("ca65", "a label before .org and one under it", "l: nop\n.org $2000\nr: nop\n.res r-l\n"),
    ok ("ca65", "a distance in a scope of its own", ".scope\nl: nop\nr: nop\n.res r-l\n.endscope\n"),
    ok ("ca65", "a distance from a scope, by plain names", "l: nop\nr: nop\n.scope\n.res r-l\n.endscope\n"),
    ok ("ca65", "a distance from a scope, by full names", "l: nop\nr: nop\n.scope\n.res ::r-::l\n.endscope\n"),
    ok ("ca65", "a distance into a proc", ".proc p\nin: nop\n.endproc\nr: nop\n.res r-p::in\n"),
    ok ("ca65", "a masked distance", "l: nop\nr: nop\n.res r&$FF-l&$FF\n"),
    // Settings that make no bytes, checked as ca65 checks them (step 6e).
    ok ("ca65", ".setcpu of the 6502", ".setcpu \"6502\"\n.p02\nnop\n"),
    ok ("ca65", ".setcpu of a CPU ca65 does not know", ".setcpu \"nope\"\n"),
    ok ("ca65", "the switches take +, -, on and off", ".smart\n.smart +\n.autoimport -\n.list ON\n.debuginfo off\nnop\n"),
    ok ("ca65", "a switch takes nothing else", ".smart 1\n"),
    ok ("ca65", ".listbytes from 4 to 255", ".listbytes 4\n.listbytes 255\n.listbytes unlimited\nnop\n"),
    ok ("ca65", ".listbytes below 4", ".listbytes 3\n"),
    ok ("ca65", ".pagelen from 32 to 127", ".pagelen 32\n.pagelength 127\nnop\n"),
    ok ("ca65", ".pagelen above 127", ".pagelen 128\n"),
    ok ("ca65", ".fileopt by keyword or number", ".fileopt author, \"x\"\n.fopt 3, \"y\"\nnop\n"),
    ok ("ca65", ".fileopt of an unknown keyword", ".fileopt bogus, \"x\"\n"),
    ok ("ca65", ".pushcpu and .popcpu balance", ".pushcpu\n.pushcpu\n.popcpu\n.popcpu\nnop\n"),
    ok ("ca65", ".popcpu with nothing pushed", ".popcpu\nnop\n"),
    ok ("ca65", "a ninth .pushcpu", ".repeat 9\n.pushcpu\n.endrepeat\n"),
    ok ("ca65", ".condes exports its name", ".condes init, 0, 1\n.constructor more\ninit: rts\nmore: rts\n"),
    ok ("ca65", ".condes of an undefined name", ".condes init, 0\nnop\n"),
    ok ("ca65", ".condes priority above 32", ".condes init, 0, 33\ninit: rts\n"),
    ok ("ca65", ".condes type above 6", ".condes init, 7\ninit: rts\n"),
    ok ("ca65", ".dbg line and file", ".dbg line\n.dbg file, \"x.c\", 10, 0\nnop\n"),
    // `.reloc` ends what `.org` began, however many `.org`s there were.
    ok ("ca65", ".reloc with no .org", "nop\n.reloc\nnop\n"),
    ok ("ca65", ".reloc returns to the segment's addresses", ".org $10\nl: nop\n.reloc\nm: .word l, m\n"),
    ok ("ca65", ".reloc after two .orgs", ".org $10\n.org $20\nl: nop\n.reloc\nm: .word l, m\n"),
    ok ("ca65", ".org after .reloc", ".org $10\n.reloc\n.org $20\nl: .word l\n"),
    ok ("ca65", ".reloc takes nothing", ".reloc 1\n"),
    ok ("ca65", ".ifdef in a scope does not see later names", ".scope s\n.ifdef v\n.byte 1\n.endif\n.endscope\nv=1\n"),
    ok ("ca65", ".res needs a constant of its own scope", "v=2\n.scope s\n.res v\n.endscope\n"),
    ok ("ca65", ".ifconst of a name further out is false", "v=2\n.scope s\n.ifconst v\n.byte 1\n.else\n.byte 2\n.endif\n.endscope\n"),
    ok ("ca65", "a cheap local stays in its scope", "q: .byte 1\n.scope s\n@c: .byte 2\n.endscope\n.word @c\n"),
    ok ("ca65", "a cheap local after a scope follows its label", ".scope s\nq: .byte 1\n.endscope\n@c: .byte 2\n.word @c\n"),
    ok ("ca65", "a cheap local in a scope does not see the top", "q: .byte 1\n.scope s\n.word @c\n.endscope\n@c: .byte 2\n"),
    ok ("ca65", "a cheap local name in and after a scope", "q: .byte 1\n.scope s\n@c: .byte 2\n.endscope\n@c: .byte 3\n"),
    ok ("ca65", "a cheap local name in and after a proc", ".proc p\n@c: .byte 2\n.endproc\n@c: .byte 3\n.word @c\n"),
    ok ("ca65", "a label before .scope is refused", "x: .scope s\n.byte 1\n.endscope\n.word x\n"),
    ok ("ca65", "unnamed scopes", ".scope\n.endscope\n.scope\n.endscope\n.byte 1\n"),
    ok ("ca65", "an unnamed .proc is a scope", ".proc\n.byte 1\n.endscope\n.byte 2\n"),
    ok ("ca65", "an unnamed .proc is not closed by .endproc", ".proc\n.byte 1\n.endproc\n"),
    ok ("ca65", ".scope takes nothing after its name", ".scope s 5\n.endscope\n"),
    ok ("ca65", "a proc does not hold its own name", ".proc p\n.byte 1\n.endproc\n.word p::p\n"),
    ok ("ca65", "a scope's name is not a symbol", ".scope s\n.byte 1\n.endscope\n.word s\n"),
    ok ("ca65", "scope commands in capitals", ".SCOPE s\n.byte 1\n.ENDSCOPE\n.byte .SIZEOF(s)\n"),
    ok ("ca65", "an unnamed label before .scope", ": .scope s\n.byte 1\n.endscope\n.word :-\n"),
    ok ("ca65", "an unnamed label before .proc", ": .proc p\n.byte 1\n.endproc\n.word :-,p\n"),
    ok ("ca65", "an unnamed label on .endscope", ".scope s\n.byte 1\n: .endscope\n.word :-\n"),
    // ca65's segments under the flat link, measured on V2.19 for the
    // walk's step 6c.
    ok ("ca65", "a .segment line for CODE", ".segment \"CODE\"\nnop\n"),
    ok ("ca65", "going back to CODE carries on", ".code\nnop\n.segment \"CODE\"\nnop\n"),
    ok ("ca65", ".pushseg and .popseg restore the segment", "nop\n.pushseg\n.code\n.byte 1\n.popseg\n.byte 2\n"),
    ok ("ca65", ".popseg with nothing pushed", ".popseg\n"),
    ok ("ca65", "a segment the link has no area for", ".segment \"FOO\"\n.byte 1\n"),
    ok ("ca65", "segment names are case-sensitive", ".segment \"code\"\n.byte 1\n"),
    ok ("ca65", "CODE cannot be the zero page", ".segment \"CODE\": zeropage\nnop\n"),
    ok ("ca65", "CODE may say it is absolute", ".segment \"CODE\": absolute\nnop\n"),
    ok ("ca65", "ZEROPAGE has no area in a flat link", ".zeropage\nv: .res 1\n.code\nlda v\n"),
    ok ("ca65", "pushed segments nest", ".pushseg\n.pushseg\n.popseg\n.popseg\n.byte 1\n"),
    ok ("ca65", ".segment takes a string", ".segment 5\n"),
    ok ("ca65", "RODATA has no area in a flat link", ".rodata\n.byte 1\n"),
    ok ("ca65", "an empty segment needs no area", ".segment \"FOO\"\n.code\n.byte 1\n"),
    ok ("ca65", "a .pushseg left on the stack", ".pushseg\n.byte 1\n"),

    // ca65's functions of tokens and symbols, measured on V2.19 for the
    // walk's step 6d (docs/plans/2026-10-27-ca65-walk/plan.md).
    ok ("ca65", "a line's label is known on its line", ".org $10\nl: lda l\n"),
    ok ("ca65", ".defined sees its line's label", "q: .byte .defined(q),.const(q)\n"),
    ok ("ca65", ".const of a label under .org", ".org 2\nl: .byte .const(l)\n"),
    ok ("ca65", ".const of a label in a segment", "l: .byte .const(l)\n"),
    ok ("ca65", ".defined and .ref do not use a name", ".byte .defined(v),.ref(v)\nv=1\n"),
    ok ("ca65", ".defined between two .refs", "v=1\n.byte .ref(v),.defined(v),.ref(v)\n"),
    ok ("ca65", ".def and .referenced", "v=1\n.byte .def(v),.ref(v),.referenced(v)\n"),
    ok ("ca65", ".ref of a name used on the next line", ".byte .ref(v)\n.byte v\nv=1\n"),
    ok ("ca65", ".ref after a use on its own line", ".byte .ref(v),v,.ref(v)\nv=1\n"),
    ok ("ca65", ".const of a name further on", ".byte .defined(v),.const(v)\nv=1\n"),
    ok ("ca65", ".const of names, * and a later label", "v=1\n.byte .const(v),.const(v+1),.const(*),.const(w)\nw:\n"),
    ok ("ca65", ".const of a number", ".byte .const(3)\n"),
    ok ("ca65", ".const is a use", "q=1\n.byte .const(q),.ref(q)\n"),
    ok ("ca65", "a label is not a use of itself", "l: .byte .ref(l),.ref(l)\n"),
    ok ("ca65", ".if .ref is not a use", "v=1\n.if .ref(v)\n.byte 1\n.endif\n.ifref v\n.byte 2\n.endif\n"),
    ok ("ca65", ".if .const is a use", "v=1\n.if .const(v)\n.byte 1\n.endif\n.ifref v\n.byte 2\n.endif\n"),
    ok ("ca65", ".const of an undefined name", ".byte .const(nosuch)\n"),
    ok ("ca65", ".defined of an undefined name", ".byte .defined(nosuch),.ref(nosuch)\n"),
    ok ("ca65", ".const of a scoped name", ".scope s\nv=1\n.endscope\n.byte .defined(s::v),.defined(s),.ref(s::v),.const(s::v),.ref(s::v)\n"),
    ok ("ca65", ".const in a scope of a name further out", ".scope s\n.byte .const(v)\n.endscope\nv=1\n"),
    ok ("ca65", ".defined takes a name", ".byte .defined(1)\n"),
    ok ("ca65", ".strlen and .strat", ".byte .strlen(\"abc\"),.strat(\"abc\",1)\n"),
    ok ("ca65", ".strlen of made strings", ".byte .strlen(.concat(\"a\",\"bc\")),.strlen(\"\"),.strat(\"a\",0)\n"),
    ok ("ca65", ".strlen of a made byte above 127", ".byte .strlen(.sprintf(\"%c\",255)),.strat(.sprintf(\"%c\",255),0)\n"),
    ok ("ca65", ".strat's index is a use", "i=1\n.byte .strat(\"abc\",i),.ref(i)\n"),
    ok ("ca65", ".strat past the end", ".byte .strat(\"abc\",3)\n"),
    ok ("ca65", ".strlen takes a string", ".byte .strlen(1)\n"),
    ok ("ca65", ".tcount and .blank", ".byte .tcount(a b c),.tcount({a,b}),.tcount(),.blank(),.blank({}),.blank(a)\n"),
    ok ("ca65", ".tcount of a comma list", ".byte .tcount(a,b),.blank(,)\n"),
    ok ("ca65", ".tcount ends at the first )", ".byte .tcount((1))\n"),
    ok ("ca65", ".tcount of a define", ".define d 1 2\n.byte .tcount(d),.tcount({d})\n"),
    ok ("ca65", ".match of registers and names", ".byte .match(a,b),.match(1,2),.xmatch(1,1),.xmatch(1,2),.match({a b},{c d})\n"),
    ok ("ca65", ".match of mnemonics and strings", ".byte .match(lda, ldx),.xmatch(lda,ldx),.match(\"a\",\"b\"),.xmatch(\"a\",\"a\"),.match(1,)\n"),
    ok ("ca65", ".xmatch of numbers by value", ".byte .xmatch($10,16),.xmatch(%1,1),.xmatch(1,1.0)\n"),
    ok ("ca65", ".xmatch of characters and names", ".byte .xmatch('a',97),.xmatch('a','a'),.match('a',1),.xmatch(ab,AB),.xmatch(@c,@c),.match(@c,c)\n"),
    ok ("ca65", ".xmatch of control words", ".byte .xmatch(.byte,.BYTE),.xmatch(.byt,.byte),.match(.byte,.word),.xmatch(+,+),.match(+,-)\n"),
    ok ("ca65", ".xmatch of a word and its operator", ".byte .xmatch(.and,&&),.match(.and,&&),.xmatch(.bitand,&),.xmatch(x,X),.match(a,x)\n"),
    ok ("ca65", ".match in a token list is a token", ".byte .tcount({.match({1},{2})})\n"),
    ok ("ca65", ".strlen in a token list is a token", ".byte .tcount(.strlen(\"ab\"))\n"),
    ok ("ca65", ".definedmacro before and after", ".byte .definedmacro(m)\n.macro m\n.endmacro\n.byte .definedmacro(m)\n"),
    ok ("ca65", ".definedmacro is case-sensitive", ".macro m\n.endmacro\n.byte .definedmacro(M),.definedmacro(lda)\n"),
    ok ("ca65", ".ismnemonic of the 6502", ".byte .ismnemonic(lda),.ismnem(foo),.ismnemonic(LDA),.ismnemonic(bra),.ismnemonic(stz),.ismnemonic(inc)\n"),
    ok ("ca65", ".ismnemonic takes a name", ".byte .ismnemonic(1)\n"),

    // ca65's imports and exports in one program under a flat ld65 link,
    // measured on V2.19 for the walk's step 6d.2.
    ok ("ca65", "an unused import", ".import v\n.byte 7\n"),
    ok ("ca65", "a used import is unresolved", ".import v\nlda v\n"),
    ok ("ca65", "an import used as data", ".import v\n.word v\n"),
    ok ("ca65", "an import then its definition", ".import v\nv=1\n"),
    ok ("ca65", "a definition then its import", "v=1\n.import v\n"),
    ok ("ca65", "an export defined later", ".export v\nv=1\n.byte v\n"),
    ok ("ca65", "an export never defined", ".export v\n.byte 7\n"),
    ok ("ca65", "an export of a label", "v: .byte 1\n.export v\n"),
    ok ("ca65", "a zero-page export of a constant", ".exportzp v\nv=1\n"),
    ok ("ca65", "a zero-page export of a label", ".exportzp v\nv: .byte 1\n"),
    ok ("ca65", "an unused zero-page import", ".importzp v\n.byte 7\n"),
    ok ("ca65", "a global the program defines", ".global v\nv=1\n.byte v\n"),
    ok ("ca65", "an unused global", ".global v\n.byte 7\n"),
    ok ("ca65", "a used global it does not define", ".global v\n.byte <v\n"),
    ok ("ca65", "an export that defines", ".export v:=3\n.byte v\n"),
    ok ("ca65", "an export that defines with =", ".export v=3\n.byte v\n"),
    ok ("ca65", "an export list with a value", ".export v:=3, w\nw=1\n"),
    ok ("ca65", "an export of *", ".export v:=*\nnop\n.word v\n"),
    ok ("ca65", "an import takes no value", ".import v:=3\n"),
    ok ("ca65", "a global takes no value", ".global v:=3\n"),
    ok ("ca65", "a forced import", ".forceimport v\n.byte 7\n"),
    ok ("ca65", "a forced import then its definition", ".forceimport v\nv=1\n"),
    ok ("ca65", "a list of imports", ".import v, w\n.byte 7\n"),
    ok ("ca65", "a list of exports", ".export v, w\nv=1\nw=2\n.byte v,w\n"),
    ok ("ca65", "an import twice", ".import v\n.import v\n.byte 7\n"),
    ok ("ca65", "an export twice", ".export v\n.export v\nv=1\n"),
    ok ("ca65", "an import then an export", ".import v\n.export v\n"),
    ok ("ca65", "an export then an import", ".export v\n.import v\n"),
    ok ("ca65", "an import then a zero-page import", ".import v\n.importzp v\n.byte 7\n"),
    ok ("ca65", "a zero-page import twice", ".importzp v\n.importzp v\n.byte 7\n"),
    ok ("ca65", "a zero-page export then an export", ".exportzp v\n.export v\nv=1\n"),
    ok ("ca65", "a global then an import", ".global v\n.import v\n.byte 7\n"),
    ok ("ca65", "a global then an export", ".global v\n.export v\nv=1\n"),
    ok ("ca65", "an import with its address size", ".import v: zp\n.byte 7\n"),
    ok ("ca65", "an export with its address size", ".export v: zp\nv=1\n"),
    ok ("ca65", "an export with an absolute size", ".export v: absolute\nv=1\n"),
    ok ("ca65", "an export cannot be far", ".export v: far\nv=1\n"),
    ok ("ca65", "an import needs an address size", ".import v: bogus\n"),
    ok ("ca65", "an import needs a name", ".import v,\n"),
    ok ("ca65", "an import of a scoped name", ".import ::v\n"),
    ok ("ca65", "an export of a scoped name", ".scope s\nv=1\n.endscope\n.export s::v\n"),
    ok ("ca65", "an export in a scope", ".scope s\n.export v\nv=1\n.endscope\n"),
    ok ("ca65", "an export in a scope of a name further out", ".scope s\n.export v\n.endscope\nv=1\n"),
    ok ("ca65", "an export of a name in an inner scope", ".export v\n.scope s\nv=1\n.endscope\n"),
    ok ("ca65", "an import in a scope", ".scope s\n.import v\n.endscope\n.byte 7\n"),
    ok ("ca65", "an import and an inner definition", ".import v\n.scope s\nv=1\n.byte v\n.endscope\n"),
    ok ("ca65", "an export of a label in a procedure", ".proc p\nv: .byte 1\n.export v\n.endproc\n"),
    ok ("ca65", "an export of a procedure", ".export p\n.proc p\nnop\n.endproc\n"),
    ok ("ca65", "an export of a scope", ".export s\n.scope s\n.endscope\n"),
    ok ("ca65", "an export of a .set variable", "v .set 1\n.export v\n"),
    ok ("ca65", "a .set variable after its export", ".export v\nv .set 1\n"),
    ok ("ca65", "an import of a cheap local", ".import @c\n"),
    ok ("ca65", "an import of a register", ".import A\n.byte 7\n"),
    ok ("ca65", "an import is not defined", ".import v\n.byte .defined(v),.ref(v)\n"),
    ok ("ca65", "an export is a use", ".export v\nv=1\n.byte .ref(v)\n"),
    ok ("ca65", "a global is not a use", ".global v\n.byte .ref(v)\nv=1\n"),

    // ca65's messages and assertions, measured on V2.19 for the walk's
    // step 6d.3.
    ok ("ca65", ".out says its string", ".out \"hi\"\n.byte 1\n"),
    ok ("ca65", ".warning carries on", ".warning \"w\"\n.byte 1\n"),
    ok ("ca65", ".error stops", ".error \"e\"\n.byte 1\n"),
    ok ("ca65", ".fatal stops", ".fatal \"f\"\n.byte 1\n"),
    ok ("ca65", ".out takes a string", ".out 1\n"),
    ok ("ca65", ".out needs a string", ".out\n"),
    ok ("ca65", ".out takes one string", ".out \"a\",\"b\"\n"),
    ok ("ca65", ".out of a made string", ".out .concat(\"a\",\"b\")\n"),
    ok ("ca65", ".error in an untaken branch", ".if 0\n.error \"e\"\n.endif\n.byte 1\n"),
    ok ("ca65", ".warning reads past its string", ".warning \"a\", \"b\"\n.byte 1\n"),
    ok ("ca65", ".warning ignores what follows", ".warning \"a\" junk\n.byte 1\n"),
    ok ("ca65", ".out refuses what follows", ".out \"a\" junk\n.byte 1\n"),
    ok ("ca65", ".warning takes a string", ".warning 1\n"),
    ok ("ca65", ".assert that holds", ".assert 1, error, \"x\"\n.byte 1\n"),
    ok ("ca65", ".assert error that fails", ".assert 0, error, \"x\"\n.byte 1\n"),
    ok ("ca65", ".assert warning that fails", ".assert 0, warning, \"x\"\n.byte 1\n"),
    ok ("ca65", ".assert without a message", ".assert 0, error\n.byte 1\n"),
    ok ("ca65", ".assert ldwarning", ".assert 0, ldwarning, \"x\"\n.byte 1\n"),
    ok ("ca65", ".assert lderror", ".assert 0, lderror, \"x\"\n.byte 1\n"),
    ok ("ca65", ".assert's action ignores case", ".assert 1, WARNING, \"a\"\n.byte 1\n"),
    ok ("ca65", ".assert of a later label that fails", ".assert l=2, error, \"x\"\n.byte 1\nl:\n"),
    ok ("ca65", ".assert of a later label that holds", ".assert l=1, error, \"x\"\n.byte 1\nl:\n"),
    ok ("ca65", ".assert of * on its line", ".assert *=0, error\n"),
    ok ("ca65", ".assert of a nonzero value", ".assert 2, error\n"),
    ok ("ca65", ".assert needs an action it knows", ".assert 0, bogus\n"),
    ok ("ca65", ".assert needs an action", ".assert 0\n"),
    ok ("ca65", ".assert of an undefined name", ".assert v, error\n"),
    ok ("ca65", ".assert's message is a string", ".assert 0, warning, 1\n.byte 1\n"),
    ok ("ca65", ".assert refuses what follows", ".assert 0, warning, \"a\" junk\n.byte 1\n"),
    ok ("ca65", ".assert in a scope binds further out", ".scope s\n.assert v=1, error\n.endscope\nv=1\n"),

    // ca65's lexical axes in its default mode, measured on V2.19 before the
    // new front end's lexer is written (lang198x/ca65 step 3). Every
    // `.feature` is off, `.case` is on and `.linecont` is off.
    // Numbers.
    ok ("ca65", "hex, binary and decimal numbers", ".byte $ff,$Fe,%1010,255,0\n.word $ABCD,00012\n"),
    ok ("ca65", "a 0x prefix is not hex", ".byte 0x10\n"),
    ok ("ca65", "an h suffix after a leading digit is hex", ".byte 10h,0ffh,0FFH\n"),
    ok ("ca65", "underscores in a number need a feature", ".word 1_000\n"),
    ok ("ca65", "a lone $ is not the address", ".word $\n"),
    ok ("ca65", "* is the address", ".org $1000\n.word *,*+2\n"),
    // Characters and strings.
    ok ("ca65", "character constants", ".byte 'a','A',' ','\"'\n"),
    ok ("ca65", "an unterminated character constant", ".byte 'ab'\n"),
    ok ("ca65", "an empty character constant", ".byte ''\n"),
    ok ("ca65", "strings and numbers in one list", ".byte \"ab\",1,\"c\"\n"),
    ok ("ca65", "a backslash in a string is plain text", ".byte \"a\\n\"\n"),
    ok ("ca65", "a single quote inside a string", ".byte \"it's\"\n"),
    ok ("ca65", "an empty string", ".byte \"\"\n"),
    ok ("ca65", "an unterminated string", ".byte \"ab\n"),
    // Names.
    ok ("ca65", "names are case-sensitive", "Foo=1\nfoo=2\n.byte Foo,foo\n"),
    ok ("ca65", "control commands ignore case", ".BYTE 1\n.Byte 2\n.byte 3\n"),
    ok ("ca65", "mnemonics ignore case", "LDA #1\nlda #2\nLdA #3\n"),
    ok ("ca65", "underscores and digits in names", "_a1=3\nb_2=4\n.byte _a1,b_2\n"),
    ok ("ca65", "@ inside a name needs a feature", "a@b=1\n.byte a@b\n"),
    ok ("ca65", "$ inside a name needs a feature", "a$b=1\n.byte a$b\n"),
    ok ("ca65", "a leading dot is not a name", ".foo=1\n.byte 1\n"),
    ok ("ca65", "cheap locals reset at each global label",
        "g1: .byte 1\n@l: .byte 2\n.word @l\ng2: .byte 3\n@l: .byte 4\n.word @l\n"),
    ok ("ca65", "unnamed labels and their references",
        ":\n.word :-,:+,:++\n: .byte 1\n: .byte 2\n"),
    ok ("ca65", "the scope operator", ".scope s\nv=3\n.endscope\nv=4\n.byte s::v,::v\n"),
    // Comments and line ends.
    ok ("ca65", "comments after a semicolon", "; whole line\n.byte 1 ; trailing\n;\n"),
    ok ("ca65", "C comments need a feature", ".byte 1 /* x */\n"),
    ok ("ca65", "a double slash is not a comment", ".byte 1 // x\n"),
    ok ("ca65", "CRLF line endings", ".byte 1\r\n.byte 2\r\n"),
    ok ("ca65", "a backslash does not continue a line", ".byte 1, \\\n2\n"),
    ok ("ca65", "tabs between fields", "\tlda\t#1\t; c\n\t.byte\t2\n"),
    // Address sizes, which depend on a colon being adjacent.
    ok ("ca65", "z: forces zero page and a: absolute", "lda z:$12\nlda a:$12\nlda $12\n"),
    ok ("ca65", "f: is not a 6502 address size", "lda f:$12\n"),
    // Operators, spelt as symbols and as words.
    ok ("ca65", "symbol operators",
        ".byte 6&3,6|1,6^3,~0&$ff,!0,1&&2,0||1,1<>2,2>=1,7/2,7 .mod 4\n"),
    ok ("ca65", "word operators",
        ".byte 6 .and 3,6 .or 1,6 .xor 3,.not 0,1 .shl 2,8 .shr 1,6 .bitand 3,6 .bitor 1,6 .bitxor 3,.bitnot 0 & $ff\n"),
    ok ("ca65", "byte selection prefixes", ".byte <$1234,>$1234,^$123456\n"),

    // ca65's expression grammar, measured on V2.19 before the new front end's
    // parser is written (lang198x/ca65 step 4). Each probe pairs neighbouring
    // levels so that C's precedence would give a different byte.
    ok ("ca65", "* binds tighter than +", ".byte 2+3*4,2*3+4\n"),
    ok ("ca65", "& is a multiplying operator", ".byte 1+2&2,2&2+1\n"),
    ok ("ca65", "^ is a multiplying operator", ".byte 1+3^1,3^1+1\n"),
    ok ("ca65", "<< and >> are multiplying operators", ".byte 1+1<<2,8>>1+1\n"),
    ok ("ca65", "| is an adding operator", ".byte 3|1-1,1-1|2\n"),
    ok ("ca65", ".mod, .bitand, .bitxor, .shl and .shr multiply",
        ".byte 7 .mod 4*2,1+2 .bitand 2,1+3 .bitxor 1,1+1 .shl 2,8 .shr 1+1\n"),
    ok ("ca65", ".bitor adds", ".byte 3 .bitor 1-1\n"),
    ok ("ca65", "multiplying operators share one level", ".byte 2*3&1,1^3&2,4/2<<1,3&1<<1,6>>1*2\n"),
    ok ("ca65", "adding operators share one level", ".byte 2*1|1,1|2-1,5-1|2\n"),
    ok ("ca65", "comparisons sit below adding", ".byte 1+1=2,2=1+1,1+1<>2,3>1+1\n"),
    ok ("ca65", "comparisons chain left to right", ".byte 3>2>1,1<2<3,1=1=1\n"),
    ok ("ca65", "&& sits below comparisons", ".byte 1=1&&2=2,1=2&&2=2\n"),
    ok ("ca65", "|| sits below &&", ".byte 1||0&&0,0&&0||1\n"),
    ok ("ca65", ".xor shares a level with &&", ".byte 1 .xor 1 && 0,0 && 1 .xor 1\n"),
    ok ("ca65", ".and and .or are && and ||", ".byte 1 .or 0 .and 0,2 .and 3\n"),
    ok ("ca65", "! applies to the rest of the expression", ".byte !0||1,!1+1,!0&&0\n"),
    ok ("ca65", ".not applies to the rest of the expression", ".byte .not 0 .or 1\n"),
    ok ("ca65", "! inside parentheses", ".byte (!1)+1\n"),
    ok ("ca65", "unary minus and plus bind tight", ".byte -1+2,+1+1,<(-2*3)\n"),
    ok ("ca65", "~ binds tight", ".byte ~1&$ff,<~$100\n"),
    ok ("ca65", "<, > and ^ bind tighter than +",
        ".byte <$1234+1,>$1234+1,^$123456+1\n"),
    ok ("ca65", "a prefix applies to a parenthesised expression", ".byte <($12FF+1),>($12FF+1)\n"),
    ok ("ca65", "true is 1", ".byte 2&&3,2||0,5>1\n"),
    ok ("ca65", "division truncates", ".byte 7/2,9/3/2\n"),
    ok ("ca65", "subtraction is left-associative", ".byte 8-2-1\n"),
    ok ("ca65", "functions are factors", ".byte .lobyte($1234)+1,.hibyte($1234)*2\n"),
    ok ("ca65", "parentheses group", ".byte (1+1)*2,((2))\n"),

    // asm198x#940's cases in the flat readers, carried to stage 4.
    ok ("ca65-816", ".const inside a captured list stays a token", "VALUE=7\n.byte .tcount({.const(VALUE)})\n"),
    ok ("ca65-816", ".sprintf inside a captured list is one token", "VALUE=7\n.byte .tcount({.sprintf(\"%d\",.const(VALUE))})\n"),
    ok ("ca65-816", "unary plus in the flat reader", " .byte +1\n .byte 2*+3\n"),
    ok ("ca65-816", ".if in the flat reader", ".byte 6\n.if 1\n.byte \"a\"\n.endif\n.byte 7\n"),
    ok ("ca65-816", ".define in the flat reader", ".define VALUE $FF\n.byte VALUE\n"),
    ok ("ca65-816", "comparisons answer 1",
        " .byte 2=2,2=3,2<>3,2<3,2>3,2<=3,2>=3\n"),
    ok ("ca65-816", "a prefix < and an infix < in one list",
        " .byte <$1234,2<3,>$1234\n"),
    ok ("ca65-816", ".lobyte / .hibyte / .bankbyte",
        "V = $123456\n lda #.lobyte(V)\n lda #.hibyte(V)\n lda #.bankbyte(V)\n"),
    ok ("ca65-816", "a function takes an expression",
        " lda #.lobyte($1234+1)\n ldx #.hibyte($12ff+1)\n"),
    ok ("ca65-816", ".loword / .hiword",
        "V = $123456\n .word .loword(V)\n .word .hiword(V)\n .word .loword($1234)\n"),
    // The case `.hiword` exists for: bits 16-31 of a 32-bit constant. A tracked
    // divergence until the engine stopped capping every dialect's `equ` at a
    // 65816 long address (#228).
    ok ("ca65-816", ".hiword over a 32-bit constant",
        "V = $12345678\n .word .loword(V)\n .word .hiword(V)\n .word .loword($1234)\n"),
    // Two-argument functions: the comma survives the operand split because it
    // is paren-aware, so `.word .max($100, $200)` stays one value.
    // String arguments: consumed at parse time, yielding a number, so an
    // expression still evaluates to an integer.
    ok ("ca65-816", ".strlen",           " lda #.strlen(\"hello\")\n .byte .strlen(\"\")\n"),
    ok ("ca65-816", ".strat picks a character", " lda #.strat(\"abc\", 1)\n"),
    // The text layer: string functions folded before the parse. `.string`
    // stringifies its argument's *token* rather than its value, and `.ident`
    // builds a name that resolves like any other — a forward reference too.
    ok ("ca65-816", ".concat joins, and one argument is a whole call",
        " .byte .concat(\"ab\",\"cd\")\n .byte .concat(\"a\")\n"),
    ok ("ca65-816", ".string takes the token, not the value",
        "N = 7\n .byte .string(N)\n .byte .string(42)\nlbl: .byte .string(lbl)\n"),
    ok ("ca65-816", ".ident builds a name, forward references included",
        "foo = 5\n .byte .ident(\"foo\")\n .byte .ident(.concat(\"b\",\"ar\"))\nbar = 9\n"),
    // `.paramcount` counts the **call site**, not the declared parameters, and
    // `.definedmacro` is answered where it is written — a definition below the
    // line does not count, and the name is case-sensitive.
    ok ("ca65-816", ".paramcount counts the call site",
        ".macro m p1, p2\n .byte .paramcount\n.endmacro\n m 1, 2\n m 1\n m\n\
         .macro n p1, p2, p3\n .byte .paramcount\n.endmacro\n n 1, , 3\n\
         .macro i\n .byte .paramcount\n.endmacro\n\
         .macro o p1\n i\n.endmacro\n o 1\n"),
    ok ("ca65-816", ".definedmacro is answered where it is written",
        ".byte .definedmacro(d)\n.macro d\n.endmacro\n\
         .byte .definedmacro(d), .definedmacro(n), .definedmacro(D)\n\
         .macro n\n .byte .definedmacro(d)\n.endmacro\n n\n"),
    // `.const` asks whether an expression is constant *here*, so a constant
    // defined below the line is not one — which is what a pass walking in
    // source order sees anyway. `.ismnem` follows the CPU: `bra` and `phb` are
    // 65816 additions a plain 6502 does not know.
    ok ("ca65-816", ".const answers over what is known here",
        "N = 5\nL: .byte .const(5), .const(N), .const(N*2)\n\
         .byte .const(L), .const(*)\n .byte .const(M)\nM = 5\n"),
    ok ("ca65-816", ".ismnem follows the CPU",
        " .byte .ismnem(lda), .ismnemonic(lda), .ismnem(zzz), .ismnem(LDA)\n\
         .byte .ismnem(phb), .ismnem(bra), .ismnem(nop)\n"),
    // The token-list half. A token list is unevaluated source, so these answer
    // over what is *written*: `.match` asks what each token is and `.xmatch`
    // asks what it says. `a`, `x` and `y` are register tokens and `s` is not,
    // each dot-keyword and punctuation mark is its own kind, and a character
    // literal is not a number.
    ok ("ca65-816", ".tcount and .blank count what is written",
        " .byte .tcount({1, 2, 3}), .tcount({}), .tcount({abc}), .tcount({\"a,b\"})\n\
         .byte .tcount({#$12}), .tcount({pa::v}), .tcount({.byte 1})\n\
         .byte .tcount({++}), .tcount({<<}), .tcount({:+})\n\
         .byte .blank({}), .blank({x})\n"),
    ok ("ca65-816", ".match compares what a token is",
        " .byte .match({1},{2}), .match({\"a\"},{\"b\"}), .match({abc},{abd})\n\
         .byte .match({a},{b}), .match({x},{y}), .match({a},{A})\n\
         .byte .match({s},{q})\n\
         .byte .match({.byte},{.word}), .match({+},{-}), .match({'a'},{1})\n\
         .byte .match({a},{a b}), .match({},{})\n"),
    ok ("ca65-816", ".xmatch compares what a token says as well",
        " .byte .xmatch({1},{2}), .xmatch({1},{$1}), .xmatch({abc},{abd})\n\
         .byte .xmatch({lda},{LDA}), .xmatch({\"a\"},{\"b\"}), .xmatch({.byte},{.byte})\n"),
    ok ("ca65-816", ".left, .mid and .right splice tokens back as source",
        " .byte .left(1, {1, 2, 3})\n .byte .left(3, {1, 2, 3})\n\
         .byte .right(1, {1, 2, 3}), .mid(2, 1, {1, 2, 3})\n\
         .byte .left(9, {1}), .right(9, {1}), .mid(0, 9, {1})\n"),
    ok ("ca65-816", "a string function inside a list is one token by the time it counts",
        " .byte .tcount({.concat(\"a\",\"b\")}), .tcount({.strlen(\"ab\")})\n"),
    // `.sprintf` is C's shape and not all of C's rules. `%x` is signed and
    // `%X` is not, so the two disagree about a negative value; `%s` and `%c`
    // pad on the right by default and on the left with `-`, the reverse of
    // every other type; and `#` on `%x` shows its prefix even for zero.
    ok ("ca65-816", ".sprintf's eight conversions",
        " .byte .sprintf(\"%d|%i|%u|%c|%s\", 5, -5, -5, 65, \"ab\")\n\
         .byte .sprintf(\"%x|%X|%o|100%%\", -255, -255, -9)\n"),
    ok ("ca65-816", ".sprintf's flags and widths",
        " .byte .sprintf(\"%+d|% d|%6d|%-6d|%06d|%+06d\", 5, 5, -5, -5, -5, 0)\n\
         .byte .sprintf(\"%#x|%#X|%#o|%#x|%#o\", 255, 255, 9, 0, 0)\n\
         .byte .sprintf(\"%#08x|%+#08x|%#08X|%+#08X\", -255, 255, -255, 255)\n"),
    ok ("ca65-816", ".sprintf pads a string and a char the other way round",
        " .byte .sprintf(\"[%6s][%-6s][%06s][%.2s]\", \"ab\", \"ab\", \"ab\", \"abcd\")\n\
         .byte .sprintf(\"[%6c][%-6c]\", 65, 65)\n"),
    ok ("ca65-816", ".sprintf's precision is a minimum digit count",
        " .byte .sprintf(\"%.3d|%.4x|%.4X|%.4o|%.4u\", -5, -255, -255, -9, 5)\n\
         .byte .sprintf(\"[%.0d][%.0x][%08.3d][%#.4o]\", 0, 0, 5, 9)\n"),
    ok ("ca65-816", ".sprintf reads a constant defined above it",
        "N = 5\n .byte .sprintf(\"n=%d|%d\", N, N*2+1)\n\
         .byte .sprintf(\"%s\", .sprintf(\"%d\", 7))\n"),
    ok ("ca65-816", "a text fold feeds a numeric function",
        " .byte .strlen(.concat(\"ab\",\"cd\"))\n"),
    ok ("ca65-816", ".max / .min",
        " lda #.max(3, 7)\n lda #.min(3, 7)\n"),
    ok ("ca65-816", "two-argument functions take expressions",
        " lda #.max(1+1, 2*2)\n lda #.min(.max(1,5), 9)\n"),
    ok ("ca65-816", "a call survives a data list split",
        " .word .max($100, $200), $3\n"),
    // The plural extractors are directives, not functions: byte 0, byte 1 and
    // byte 2 of every value in the list, and `.faraddr` all three at once.
    ok ("ca65-816", ".lobytes and .hibytes over a list",
        " .lobytes $1234, $5678\n .hibytes $1234, $5678\n"),
    ok ("ca65-816", ".bankbytes takes byte 2, above a 24-bit value too",
        " .bankbytes $123456, $12345678\n"),
    ok ("ca65-816", ".faraddr is three bytes, little-endian",
        " .faraddr $112233, $445566\n"),
    ok ("ca65-816", "an extractor takes an expression",
        " .lobytes $12ff+1\n .hibytes $12ff+1\n"),
    ok ("ca65-816", "an extractor takes a label defined below it",
        " .lobytes L\n .faraddr L\nL: .byte $AA\n"),
    ok ("ca65-816", "an extractor masks a negative value",
        " .lobytes 0-1\n .hibytes 0-1\n .bankbytes 0-1\n"),
    ok ("ca65-816", "functions nest",
        " lda #.lobyte(.hibyte($123456))\n"),
    ok ("ca65-816", ".res reserves",     " lda #1\n .res 3\n lda #2\n"),
    ok ("ca65-816", ".res takes a fill", " lda #1\n .res 3,$ff\n"),
    ok ("ca65-816", "macro definition and invocation",
        ".macro nop2\n nop\n nop\n.endmacro\n nop2\n"),
    ok ("ca65-816", "macro with a parameter",
        ".macro ldav v\n lda #v\n.endmacro\n ldav 5\n"),
    // ca65 takes a *space* after the name, like sjasmplus — `.macro m1, v` is
    // `Unexpected trailing garbage characters` — and the short spelling too.
    ok ("ca65-816", "macro parameters are comma-separated after a space",
        ".macro m1 v, w\n lda #v\n ldx #w\n.endmacro\n m1 9, 7\n"),
    ok ("ca65-816", "the .mac short spelling",
        ".mac nop2\n nop\n nop\n.endmac\n nop2\n"),
    ok ("ca65-816", "the keyword is case-insensitive",
        ".MACRO nop2\n nop\n.ENDMACRO\n nop2\n"),
    // Substitution is textual, word-bounded, string-safe, and runs before the
    // expression is evaluated: `val` survives, the quoted `v` is a letter.
    ok ("ca65-816", "substitution respects words and strings",
        "val = 7\n.macro m1 v\n lda #v\n lda val\n.byte \"v\"\n.endmacro\n m1 9\n"),
    ok ("ca65-816", "substitution precedes evaluation",
        ".macro m1 v\n lda #v*2\n.endmacro\n m1 5\n"),
    // `.local` is the only thing that scopes a label to an expansion; a plain
    // one is global and the second expansion gets `already defined`.
    ok ("ca65-816", ".local label, invoked twice",
        ".macro delay\n.local spin\nspin: dex\n bne spin\n.endmacro\n delay\n delay\n"),
    ok ("ca65-816", ".local declares several names",
        ".macro delay\n.local spin, done\nspin: dex\ndone: bne spin\n.endmacro\n delay\n delay\n"),
    ok ("ca65-816", "nested macro passes a parameter through",
        ".macro inner v\n lda #v\n.endmacro\n.macro outer v\n inner v\n inner v+1\n.endmacro\n outer 3\n"),
    ok ("ca65-816", "macro invokes one defined later",
        ".macro outer\n inner\n.endmacro\n.macro inner\n nop\n.endmacro\n outer\n"),
    ok ("ca65-816", "label in front of an invocation",
        ".macro m1 v\n lda #v\n.endmacro\nlbl: m1 9\n lda lbl\n"),
    // A third arity posture again: too many is an error, too few is not — the
    // missing parameter substitutes empty and only complains if reached.
    ok ("ca65-816", "a parameter that is never reached may be omitted",
        ".macro m1 v, w\n lda #v\n.endmacro\n m1 9\n"),
    ok ("ca65-816", "a multi-token argument substitutes whole",
        ".macro m1 v\n lda #v\n.endmacro\n m1 5+3\n"),
    ok ("ca65-816", "a string argument survives substitution",
        ".macro m1 v\n .byte v\n.endmacro\n m1 \"hi\"\n"),

    // ---- z80n (Spectrum Next extension ISA), sjasmplus reference -------------
    ok ("z80n", "undocumented I/O is ED 70 and ED 71", " in f,(c)\n in (c)\n inf\n out (c),0\n"),
    ok ("z80n", "swapnib / mirror",      " swapnib\n mirror a\n"),
    ok ("z80n", "barrel shifts",         " bsla de,b\n bsrl de,b\n brlc de,b\n"),
    ok ("z80n", "add rr,a / add rr,nn",  " add hl,a\n add de,a\n add hl,$1234\n"),
    ok ("z80n", "nextreg n,n / n,a",     " nextreg $12,$34\n nextreg $07,a\n"),
    ok ("z80n", "test n / outinb",       " test 5\n outinb\n"),
    ok ("z80n", "block loads",           " ldix\n ldirx\n lddx\n lddrx\n ldpirx\n ldws\n"),
    ok ("z80n", "pixel ops",             " pixeldn\n pixelad\n setae\n"),
    ok ("z80n", "push nn (big-endian)",  " push $1234\n"),
    ok ("z80n", "mul d,e mnemonic",      " mul d,e\n"),

    // ---- lwasm / 6809 -------------------------------------------------------
    ok ("lwasm", "indexed modes",        " lda ,x\n lda 5,y\n lda ,-u\n lda [,s++]\n"),
    ok ("lwasm", "tfr / exg / pshs",     " tfr a,b\n exg x,y\n pshs a,b,x\n"),
    ok ("lwasm", "fcb / fdb / fcc / rmb"," fcb 1,2\n fdb $1234\n fcc \"hi\"\n rmb 4\n"),
    ok ("lwasm", "abx / mul / sex",      " abx\n mul\n sex\n"),
    ok ("lwasm", "instruction andcc",    " andcc #$fe\n"),
    ok ("lwasm", "instruction orcc",     " orcc #1\n"),
    ok ("lwasm", "instruction cmpu",     " cmpu #$1234\n"),
    ok ("lwasm", "instruction cmps",     " cmps ,y\n"),
    ok ("lwasm", "instruction swi2",     " swi2\n"),
    ok ("lwasm", "instruction swi3",     " swi3\n"),
    ok ("lwasm", "directive fill",       " fill 0,4\n"),
    ok ("lwasm", "directive zmb",        " zmb 4\n"),
    ok ("lwasm", "directive fqb",        " fqb $12345678\n"),

    // Conditionals. lwasm compares against **zero** rather than taking a
    // boolean, so each spelling is its own comparison — and both `endc` and
    // `endif` close, which is one word more than any other dialect measured.
    ok ("lwasm", "ifne taken",           " ifne 1\n nop\n endc\n rts\n"),
    ok ("lwasm", "ifne not taken",       " ifne 0\n nop\n endc\n rts\n"),
    ok ("lwasm", "ifeq",                 " ifeq 0\n nop\n endc\n rts\n"),
    ok ("lwasm", "ifgt",                 " ifgt 1\n nop\n endc\n rts\n"),
    ok ("lwasm", "ifge",                 " ifge 0\n nop\n endc\n rts\n"),
    ok ("lwasm", "iflt",                 " iflt 1\n nop\n endc\n rts\n"),
    ok ("lwasm", "ifle",                 " ifle 0\n nop\n endc\n rts\n"),
    ok ("lwasm", "else",                 " ifne 0\n nop\n else\n clra\n endc\n rts\n"),
    ok ("lwasm", "endif closes too",     " ifne 1\n nop\n endif\n rts\n"),
    ok ("lwasm", "ifdef",                "sym equ 1\n ifdef sym\n nop\n endc\n rts\n"),
    ok ("lwasm", "ifndef",               " ifndef nosuch\n nop\n endc\n rts\n"),
    ok ("lwasm", "uppercase keywords",   " IFNE 1\n NOP\n ENDC\n RTS\n"),
    ok ("lwasm", "nested conditionals",  " ifne 1\n ifne 1\n nop\n endc\n rts\n endc\n"),
    ok ("lwasm", "condition folds a constant",
        "n equ 3\n ifne n-3\n nop\n endc\n rts\n"),
    // An untaken branch defines nothing, and the definition it holds decides an
    // instruction's *size* — `equ $10` is direct and two bytes, `equ $1234` is
    // extended and three. A walk-time binding would silently pick direct.
    ok ("lwasm", "an untaken branch's equ is invisible",
        " ifne 0\nsym equ $10\n endc\nsym equ $1234\n lda sym\n"),
    ok ("lwasm", "a taken branch's equ decides the mode",
        " ifne 1\nsym equ $10\n endc\n lda sym\n"),
    // `align` states the boundary itself, not a power of two — `align 3` after
    // a byte really does put the next item at offset 3 — and takes an optional
    // fill byte. Already-aligned pads nothing.
    // lwasm has `<>` but neither `=` nor `<=`/`>=`.
    ok ("lwasm", "comparisons answer 1",  " fcb 2<>3,2<3,2>3\n"),
    ok ("lwasm", "align pads to the boundary",
        " fcb 1\n align 4\n fcb 2\n"),
    ok ("lwasm", "align to a non-power-of-two boundary",
        " fcb 1\n align 3\n fcb 2\n"),
    ok ("lwasm", "align takes a fill byte",
        " fcb 1\n align 4,$ff\n fcb 2\n"),
    ok ("lwasm", "align on the boundary pads nothing",
        " fcb 1,2,3,4\n align 4\n fcb 9\n"),
    ok ("lwasm", "setstr feeds generated source",
        " setstr BODY=\" fcb $2a\\n fcb $2b\"\n includestr \"%(BODY)\"\n"),
    ok ("lwasm", "ifstr exact prefix suffix and case forms",
        " ifstr ieq,\"AbcXYZ\",\"abcxyz\"\n fcb 1\n endc\n\
         ifstr peq,3,\"AbcXYZ\",\"Abc123\"\n fcb 2\n endc\n\
         ifstr iseq,3,\"AbcXYZ\",\"000xyz\"\n fcb 3\n endc\n"),

    // ---- rgbasm / SM83 ------------------------------------------------------
    // Conditionals: `ELIF` rather than `ELSEIF`, and `ENDC` is the **only**
    // closer — rgbds answers `ENDIF` with `Undefined macro`.
    // A banked section is addressed at $4000 whichever bank holds it and lands
    // at `bank * $4000` in the ROM, which an image position equal to an address
    // cannot express. `rgblink` pads to `(highest bank + 1) * $4000`.
    // `BANK("name")` reaches forward — the section it names may be below it.
    ok ("rgbasm-banked", "BANK reaches forward to its section",
        "SECTION \"f\",ROM0[$0]\n db BANK(\"paged\")\n db BANK(\"f\")\n\
         SECTION \"paged\",ROMX,BANK[2]\n db $22\n"),
    ok ("rgbasm-banked", "a banked section is placed by bank",
        "SECTION \"f\",ROM0[$0]\n db $00\nSECTION \"p\",ROMX,BANK[2]\nhere:\n db $22\n dw here\n"),
    ok ("rgbasm-banked", "a higher bank sizes the ROM",
        "SECTION \"f\",ROM0[$0]\n db 1\nSECTION \"z\",ROMX,BANK[5]\n db 2\n"),
    // Not `a`/`b`: rgbds 1.0.4 reserves register names, so those labels
    // are a syntax error and the probe would stop testing banks.
    ok ("rgbasm-banked", "two banks, and labels in each",
        "SECTION \"f\",ROM0[$0]\n dw inp\n dw inq\n\
         SECTION \"p\",ROMX,BANK[1]\ninp: db $11\n\
         SECTION \"q\",ROMX,BANK[3]\ninq: db $33\n"),
    // rgbds 1.0.4 refuses a register name (any case) as a label: "syntax
    // error, unexpected a". The live rejection matrix is in rgbasm_labels.rs.
    ok ("rgbasm", "a register name is not a label",
        "SECTION \"s\",ROM0[0]\na: db 1\n"),
    // Sections are placed by address, not by the order they were written.
    // Lowering a section to an `org` could only ever move forward, so this
    // failed with `cannot move origin backwards` until the engine grew a
    // section model.
    ok ("rgbasm", "comparisons are == and !=",
        "SECTION \"s\",ROM0[0]\n db 2==2,2==3,2!=3,2<3,2>3,2<=3,2>=3\n"),
    ok ("rgbasm", "EXPORT emits nothing and asks nothing",
        "SECTION \"s\",ROM0[0]\nEXPORT foo\nfoo: db 1,2\nEXPORT nope\n"),
    ok ("rgbasm", "PRINT and PRINTLN emit nothing",
        "SECTION \"s\",ROM0[0]\n PRINT \"n=\", 5\n PRINTLN \"x\"\n db 1,2\n"),
    ok ("rgbasm", "ASSERT and STATIC_ASSERT pass silently",
        "SECTION \"s\",ROM0[0]\n ASSERT 1\n STATIC_ASSERT 1, \"fine\"\n db 1\n"),
    ok ("rgbasm", "an assertion reaches forward",
        "SECTION \"s\",ROM0[0]\n ASSERT fin-beg\nbeg: db 1,2\nfin:\n"),
    ok ("rgbasm", "sections out of address order",
        "SECTION \"c\",ROM0[$0]\n db $cc\nSECTION \"b\",ROM0[$20]\n db $bb\n\
         SECTION \"a\",ROM0[$10]\n db $aa\n"),
    ok ("rgbasm", "a section gap is filled",
        "SECTION \"a\",ROM0[$0]\n db 1\nSECTION \"b\",ROM0[$4]\n db 2\n"),
    ok ("rgbasm", "labels take their own section's base",
        "SECTION \"c\",ROM0[$0]\n dw far\nSECTION \"f\",ROM0[$30]\nfar: db $99\n"),
    ok ("rgbasm", "if taken", "SECTION \"s\",ROM0[0]\nIF 1\n nop\nENDC\n ret\n"),
    ok ("rgbasm", "if not taken", "SECTION \"s\",ROM0[0]\nIF 0\n nop\nENDC\n ret\n"),
    ok ("rgbasm", "if/else", "SECTION \"s\",ROM0[0]\nIF 0\n nop\nELSE\n ret\nENDC\n"),
    ok ("rgbasm", "elif", "SECTION \"s\",ROM0[0]\nIF 0\n nop\nELIF 1\n ret\nENDC\n"),
    ok ("rgbasm", "condition folds a constant", "SECTION \"s\",ROM0[0]\nDEF N EQU 1\nIF N\n nop\nENDC\n ret\n"),
    ok ("rgbasm", "lowercase conditional", "SECTION \"s\",ROM0[0]\nif 1\n nop\nendc\n ret\n"),
    ok ("rgbasm", "nested conditionals", "SECTION \"s\",ROM0[0]\nIF 1\nIF 1\n nop\nENDC\n ret\nENDC\n"),
    ok ("rgbasm", "an untaken branch defines nothing", "SECTION \"s\",ROM0[0]\nIF 0\nDEF N EQU 1\nENDC\n ret\n"),
    // Repetition.
    ok ("rgbasm", "rept", "SECTION \"s\",ROM0[0]\nREPT 3\n nop\nENDR\n"),
    ok ("rgbasm", "rept 0", "SECTION \"s\",ROM0[0]\nREPT 0\n nop\nENDR\n ret\n"),
    ok ("rgbasm", "lowercase rept", "SECTION \"s\",ROM0[0]\nrept 3\n nop\nendr\n"),
    ok ("rgbasm", "rept count from a constant", "SECTION \"s\",ROM0[0]\nDEF N EQU 3\nREPT N\n nop\nENDR\n"),
    ok ("rgbasm", "nested rept", "SECTION \"s\",ROM0[0]\nREPT 2\nREPT 2\n nop\nENDR\n inc a\nENDR\n"),

    // rgbasm macros: `MACRO name` … `ENDM` with positional `\\1` parameters.
    // The old `name: MACRO` header is gone in rgbds 1.0 — `syntax error,
    // unexpected MACRO` — so only the keyword-first form is ours to take.
    ok ("rgbasm", "macro definition and invocation",
        "SECTION \"s\",ROM0[0]\nMACRO m\n nop\nENDM\n m\n ret\n"),
    ok ("rgbasm", "macro with a positional parameter",
        "SECTION \"s\",ROM0[0]\nMACRO ldav\n ld a,\\1\nENDM\n ldav 5\n ret\n"),
    ok ("rgbasm", "two positional parameters",
        "SECTION \"s\",ROM0[0]\nMACRO two\n ld a,\\1\n ld b,\\2\nENDM\n two 1,2\n"),
    ok ("rgbasm", "a macro invokes one defined earlier",
        "SECTION \"s\",ROM0[0]\nMACRO inner\n nop\nENDM\nMACRO outer\n inner\nENDM\n outer\n"),
    ok ("rgbasm", "a macro inside a conditional",
        "SECTION \"s\",ROM0[0]\nMACRO m\n nop\nENDM\nIF 1\n m\nENDC\n"),
    ok ("rgbasm", "a macro inside a repetition",
        "SECTION \"s\",ROM0[0]\nMACRO m\n nop\nENDM\nREPT 3\n m\nENDR\n"),

    // ---- vasm / 68000 -------------------------------------------------------
    // Conditionals: numeric forms compare against zero, `ifd`/`ifnd` test a
    // symbol (`ifdef` is *not* vasm's — `unknown mnemonic`), and `endif` and
    // `endc` both close.
    ok ("vasm", "ifne taken",      "\tifne 1\n\tnop\n\tendif\n\trts\n"),
    ok ("vasm", "ifne not taken",  "\tifne 0\n\tnop\n\tendif\n\trts\n"),
    ok ("vasm", "ifeq",            "\tifeq 0\n\tnop\n\tendif\n\trts\n"),
    ok ("vasm", "ifgt",            "\tifgt 1\n\tnop\n\tendif\n\trts\n"),
    ok ("vasm", "ifge",            "\tifge 0\n\tnop\n\tendif\n\trts\n"),
    ok ("vasm", "iflt",            "\tiflt 1\n\tnop\n\tendif\n\trts\n"),
    ok ("vasm", "ifle",            "\tifle 0\n\tnop\n\tendif\n\trts\n"),
    ok ("vasm", "plain if",        "\tif 1\n\tnop\n\tendif\n\trts\n"),
    ok ("vasm", "ifd",             "sym\tequ 1\n\tifd sym\n\tnop\n\tendif\n\trts\n"),
    ok ("vasm", "ifnd",            "\tifnd nosuch\n\tnop\n\tendif\n\trts\n"),
    ok ("vasm", "else",            "\tifne 0\n\tnop\n\telse\n\trts\n\tendif\n"),
    // `elif` is the real else-if, and it tests its argument for **truth** the
    // way `if` does — not against zero the way `ifeq` does. `elseif` is the
    // false friend beside it: vasm reads whatever follows and ignores it.
    ok ("vasm", "elif takes the first true leg",
        "\tifeq 1\n\tnop\n\telif 1\n\trts\n\telse\n\tillegal\n\tendif\n"),
    ok ("vasm", "elif chains, and falls through to else",
        "\tifeq 1\n\tnop\n\telif 0\n\tillegal\n\telif 0\n\tnop\n\telse\n\trts\n\tendif\n"),
    ok ("vasm", "elif with no else",
        "\tifeq 1\n\tnop\n\telif 1\n\trts\n\tendif\n"),
    ok ("vasm", "endc closes too", "\tifne 1\n\tnop\n\tendc\n\trts\n"),
    ok ("vasm", "uppercase",       "\tIFNE 1\n\tNOP\n\tENDIF\n"),
    ok ("vasm", "nested",          "\tifne 1\n\tifne 1\n\tnop\n\tendif\n\trts\n\tendif\n"),
    ok ("vasm", "condition folds a constant",
        "n\tequ 3\n\tifne n-3\n\tnop\n\tendif\n\trts\n"),
    ok ("vasm", "an untaken branch defines nothing",
        "\tifne 0\nsym\tequ 1\n\tendif\n\tdc.b 2\n"),

    // Repetition. `REPTN` is an **implicit** 0-based counter — no named
    // parameter — and it reads -1 outside any `rept`.
    ok ("vasm", "rept",            "\trept 3\n\tnop\n\tendr\n"),
    ok ("vasm", "rept 0",          "\trept 0\n\tnop\n\tendr\n\trts\n"),
    ok ("vasm", "rept negative is empty", "\trept -1\n\tdc.b 1\n\tendr\n\tdc.b 2\n"),
    ok ("vasm", "rept count from a constant",
        "n\tequ 3\n\trept n\n\tdc.b 1\n\tendr\n"),
    ok ("vasm", "REPTN counts from zero", "\trept 3\n\tdc.b REPTN\n\tendr\n"),
    ok ("vasm", "REPTN is the innermost loop's",
        "\trept 2\n\trept 2\n\tdc.b REPTN\n\tendr\n\tendr\n"),
    ok ("vasm", "REPTN outside a rept is -1", "\tdc.b REPTN\n"),
    ok ("vasm", "mulu has no long form on a 68000", "\tmulu.l d0,d1\n"),
    ok ("vasm", "divs has no long form on a 68000", "\tdivs.l d0,d1\n"),
    ok ("vasm", "lea has no word form", "\tlea.w (a0),a1\n"),
    ok ("vasm", "a byte can't go to an address register", "\tmove.b d0,a1\n"),
    ok ("vasm", "a bit in memory is in a byte", "\tbtst.l #1,(a0)\n"),
    ok ("vasm", "a bit in a data register is in a long", "\tbtst.b #1,d0\n"),
    ok ("vasm", ".s is a branch's size and no one else's", "\tmove.s d0,d1\n"),
    ok ("vasm", "the one size each of these has", "\tmulu.w d0,d1\n\tlea.l (a0),a1\n\tbtst.l #1,d0\n\tbtst.b #1,(a0)\n\texg.l d0,d1\n\tswap.w d0\n\ttas.b d0\n\tandi.b #1,ccr\n\tmove.l a0,usp\n"),
    ok ("vasm", "an instruction with nothing to size takes any", "\trts.b\n\tnop.s\n\tjmp.w (a0)\n\tunlk.l a0\n"),
    ok ("vasm", "opt o- and o+ switch the optimiser line by line",
        "\topt o-\n\tmove.l #1,d0\n\tmove.w 0(a0),d0\n\tbra x\n\topt o+\n\tmove.l #1,d0\n\tmove.w 0(a0),d0\nx:\tnop\n"),
    ok ("vasm", "opt takes several options and a macro's opt stays on",
        "m\tmacro\n\topt w+,o-\n\tendm\n\tm\n\tclr.l d0\n"),
    ok ("vasm", "opt ignores what it does not know",
        "\topt q+,o-\n\tclr.l d0\n"),
    ok ("vasm", "offset gives labels values and writes nothing",
        "\toffset 4\na:\tds.b 1\n\teven\nb:\tdc.l 9\nc:\n\ttext\n\tdc.w a,b,c\n\tmove.w b(a0),d0\n\tmove.w a,d1\n"),
    ok ("vasm", "offset alone carries on from the last one",
        "\toffset -4\na:\tds.w 1\n\toffset\nb:\tds.w 1\n\toffset 9\nc:\n\ttext\n\tdc.w a,b,c\n"),
    ok ("vasm", "rem comments run to erem",
        "l\trem\n\tif this isn't code\n; erem\nx\terem junk\n\tdc.b l+1\n"),
    ok ("vasm", "erem may start its line",
        "\trem\n\tendm\nerem\n\tdc.b 1\n"),
    ok ("vasm", "rem in a skipped branch is not read",
        "\tif 0\n\trem\n\tendc\n\tdc.b 1\n"),
    ok ("vasm", "a shift by one may leave the one out",
        "\tlsl d1\n\tasr.b d2\n\tror.l d3\n\troxl d4\n\tasl.l d0\n"),
    ok ("vasm", "asl of another register by an unwritten one is an add to d0",
        "\tasl.w d3\n"),
    ok ("vasm", "cmp of two postincrements is cmpm",
        "\tcmp.b (a0)+,(a1)+\n\tcmp (a3)+,(a4)+\n"),
    ok ("vasm", "equr names a register everywhere one can stand",
        "r\tequr d3\nb\tequr a2\ni\tequr d1\n\tmove.l r,(b)+\n\tmove.w 4(b,i.w),r\n\tmove.w (b,i.l),-(b)\n\tmovem.l r-d5/b,-(sp)\n\tdbra r,x\nx:\texg r,b\n"),
    ok ("vasm", "an equr name is apart from symbols",
        "x\tequ 4\nx\tequr a0\n\tmove.w #x,(x)\n\tdc.w x\n"),
    ok ("vasm", "what follows an equr name in an operand is dropped",
        "r\tequr d3\nx\tequ 4\nx\tequr a0\n\tmove.l r+4,d0\n\tmove.w x(x),d0\n\tmove.w x(x,d1.w),d0\n"),
    ok ("vasm", "equr takes a name for its register, and either case",
        "r\tequr D3\ns\tequr r\n\tmove.l S0,s\nS0\tequ 8\n"),
    ok ("vasm", "a local equr belongs to its label",
        "a:\n.r\tequr d1\n\tmove.w .r,d0\nb:\n.r\tequr d2\n\tmove.w .r,d0\n"),
    ok ("vasm", "equr does not open a scope",
        "a:\n.l:\tnop\nr\tequr d3\n\tbra .l\n"),
    ok ("vasm", "ifd does not see an equr name",
        "r\tequr d3\n\tifd r\n\tdc.b 1\n\tendc\n\tdc.b 2\n"),
    ok ("vasm", "reg names a movem list, before or after",
        "\tmovem.l l,-(sp)\nl\treg d0-d2/a1\n\tmovem.l (sp)+,l\n\tdc.w l\n"),
    ok ("vasm", "reg ranges run either way",
        "l\treg d7-d5\n\tmovem.l l,-(sp)\n"),
    ok ("vasm", "equrl is reg",
        "l\tequrl d0/d1\n\tmovem.l l,-(sp)\n"),
    ok ("vasm", "mexit closes what its macro opened",
        "m\tmacro\n\tif \\1\n\tmexit\n\tendc\n\tdc.b \\1\n\tendm\n\tm 1\n\tm 0\n\tdc.b 5\n"),
    ok ("vasm", "mexit leaves the innermost macro",
        "n\tmacro\n\tmexit\n\tdc.b 9\n\tendm\nm\tmacro\n\tn\n\tdc.b 1\n\tendm\n\tm\n"),
    ok ("vasm", "mexit keeps its label",
        "m\tmacro\nl\tmexit\n\tdc.b 1\n\tendm\n\tdc.b 7\n\tm\n\tdc.b l\n"),
    ok ("vasm", "blk is dcb",
        "\tblk.b 2,1\n\tblk 2,3\n\tblk.l 1,4\n\tblk.w 1\n"),
    ok ("vasm", "db, dw and dl are dc",
        "\tdb 1,\"ab\"\n\tdb 0\n\tdw 2,$ffff\n\tdl 3\n"),
    ok ("vasm", "comment takes the rest of its line",
        "l\tcomment this isn't source\n\tdc.b l\n"),
    ok ("vasm", "machine 68000 is what we assemble for",
        "\tmachine 68000\n\tmc68000\n\tmoveq #1,d0\n"),
    // `NARG` is likewise a symbol: the innermost macro's argument count.
    ok ("vasm", "NARG counts a macro's arguments",
        "m\tmacro\n\tdc.b NARG\n\tendm\n\tm\n\tm 1\n\tm 1,2,3\n\tm 1,\n\tm 1,2,3,4,5,6,7,8,9,10\n"),
    ok ("vasm", "NARG is the innermost macro's",
        "n\tmacro\n\tdc.b NARG\n\tendm\nm\tmacro\n\tn 1,2,3\n\tdc.b NARG\n\tendm\n\tm 7\n"),
    ok ("vasm", "NARG passed as an argument is read in the macro",
        "m\tmacro\n\tdc.b \\1\n\tendm\n\tm NARG,2\n"),
    ok ("vasm", "NARG outside a macro is -1",  "\tdc.b NARG\n"),
    ok ("vasm", "NARG is always defined",  "\tifd NARG\n\tdc.b 1\n\tendc\n"),
    ok ("vasm", "NARG in text is text",
        "m\tmacro\n\tdc.b \"NARG\",NARG\n\tendm\n\tm 1\n"),
    ok ("vasm", "a condition and a rept read NARG",
        "m\tmacro\n\tifne NARG-2\n\tdc.b 9\n\tendc\n\trept NARG\n\tdc.b REPTN,NARG\n\tendr\n\tendm\n\tm 1,2\n\tm 1\n"),
    ok ("vasm", "NARG cannot be redefined",  "NARG\tequ 5\n\tdc.b NARG\n"),
    // An instruction with no operands ignores what follows it.
    ok ("vasm-bin", "a comment after an instruction with no operands",
        "\tnop wait a frame\n\trts don't care\n\treset x,y\n\trte ???\n"),
    ok ("vasm", "a condition inside a rept reads REPTN",
        "\trept 3\n\tifne REPTN\n\tdc.b REPTN\n\tendif\n\tendr\n"),

    ok ("vasm", "moveq / move.l imm",    " moveq #1,d0\n move.l #$12345678,d0\n"),
    ok ("vasm", "old-style d(An)",       " move.w 4(a0),d0\n move.w 4(a0,d0.w),d1\n"),
    ok ("vasm", "predec / postinc",      " move.l -(a7),d0\n move.l (a0)+,d1\n"),
    ok ("vasm", "movem / dbra / trap",   " movem.l d0-d7/a0-a6,-(a7)\n dbra d0,*\n trap #0\n"),
    ok ("vasm", "unsigned condition aliases",
        " bhs.b next\n nop\nnext: blo.w done\n dbhs d0,next\n dblo.w d1,done\n shs d2\n slo.b d3\ndone: nop\n"),
    ok ("vasm", "sub/cmp An (base)",     " sub.l a0,a1\n cmp.l a0,a1\n"),
    ok ("vasm", "new-style (d,An)",      " lea (4,a0),a1\n"),
    ok ("vasm", "new-style (d,An,Xn)",   " lea (4,a0,d0.w),a1\n"),
    ok ("vasm", "move (d,An)",           " move.w (4,a0),d0\n"),
    ok ("vasm", "new-style (An,Xn)",     " lea (a0,d0.w),a1\n"),
    ok ("vasm", "new-style (d,PC)",      " move.w (6,pc),d0\n"),
    ok ("vasm", "mnemonic suba",         " suba.l a0,a1\n"),
    ok ("vasm", "mnemonic cmpa",         " cmpa.l a0,a1\n"),
    ok ("vasm", "mnemonic adda",         " adda.l a0,a1\n"),
    ok ("vasm", "eori form eor #imm",    " eor.w #5,d0\n"),
    ok ("vasm", "andi #imm,(mem)",       " and.w #$ff,(a0)\n"),
    ok ("vasm", "ori #imm,(mem)",        " or.w #1,(a0)\n"),
    ok ("vasm", "abs size suffix .w",    " move.w $1234.w,d0\n"),
    ok ("vasm", "abs size suffix .l",    " move.l $12345678.l,d0\n"),
    ok ("vasm", "abs .l forces long",    " move.w $1234.l,d0\n"),

    // ---- the smaller words (#274) -------------------------------------------
    // `dc.x` keeps to numbers a double holds exactly: for the rest, vasm writes
    // what its own C compiler's widest type gives.
    ok ("vasm-bin", "odd pads an even address, and its label comes first",
        "\tdc.b 1,2\nl:\todd\n\tdc.b 3\n\todd\n\tdc.b l\n\tnop\n"),
    ok ("vasm-bin", "if1 is true, if2 is false and ifp1 is if1",
        "\tif1\n\tdc.b 1\n\telse\n\tdc.b 2\n\tendc\n\tif2\n\tdc.b 3\n\telse\n\tdc.b 4\n\tendc\n\tifp1 nonsense\n\tdc.b 5\n\tendc\n"),
    ok ("vasm-bin", "ifmacrod knows the macros above it",
        "\tifmacrod m\n\tdc.b 1\n\tendc\nm\tmacro\n\tendm\n\tifmacrod m\n\tdc.b 2\n\tendc\n\tifmacrond M\n\tdc.b 3\n\tendc\n\tifmacrod nop\n\tdc.b 4\n\tendc\n"),
    ok ("vasm-bin", "ifmacrod without a name is refused",
        "\tifmacrod\n\tdc.b 1\n\tendc\n"),
    ok ("vasm-exe", "near and far change no operand",
        "\tsection c,code\n\tnear a4,-2\n\tmove.w x,d0\n\tfar\n\tmove.w x,d1\n\tnear\n\tlea x,a0\n\trts\n\tsection d,bss\nx:\tds.w 1\n"),
    ok ("vasm-bin", "near with a data register is refused",
        "\tnear d4\n"),
    ok ("vasm-bin", "near with the stack pointer is refused",
        "\tnear sp\n"),
    ok ("vasm-bin", "near with an equr name for a data register is refused",
        "r\tequr d1\n\tnear r\n"),
    ok ("vasm-bin", "module has no effect",
        "a:\n.x:\tdc.b 1\nm:\tmodule name\n\tdc.b 2,.x,m\n"),
    ok ("vasm-bin", "inline gives local labels a scope of their own",
        "a:\n.x:\tdc.b 1\n\tinline\n.x:\tdc.b 2\n\tdc.b .x\nb:\tdc.b 3\n.x:\tdc.b 4\n\tdc.b .x\n\teinline\n\tdc.b .x\n"),
    ok ("vasm-bin", "inline blocks nest",
        "a:\n.x:\tdc.b 1\n\tinline\n.x:\tdc.b 2\n\tinline\n.x:\tdc.b 3,.x\n\teinline\n\tdc.b .x\n\teinline\n\tdc.b .x\n"),
    ok ("vasm-bin", "a local label outside an inline block is unknown in it",
        "a:\n.x:\tdc.b 1\n\tinline\n\tdc.b .x\n\teinline\n"),
    ok ("vasm-bin", "einline without inline is refused",
        "\teinline\n"),
    ok ("vasm-bin", "cargs names stack arguments from 4",
        "\tcargs a.w,b.l,c.b,d\n\tmove.l b(sp),d0\n\tdc.b a,b,c,d\n"),
    ok ("vasm-bin", "cargs from another offset, which may be defined below",
        "\tcargs #F+2,a.L,b.W\n\tdc.b a,b\nF\tequ 6\n"),
    ok ("vasm-bin", "cargs names may be local",
        "f:\tnop\n\tcargs .a.w,.b.l\n\tdc.b .a,.b\ng:\tnop\n\tcargs #8,.a\n\tdc.b .a\n"),
    ok ("vasm-bin", "conditionals see a cargs name",
        "\tcargs a.l,b\n\tifd b\n\tif b=8\n\tdcb.b a,1\n\tendc\n\tendc\n"),
    ok ("vasm-bin", "set may change a cargs name",
        "\tcargs a,b\n\tdc.b b\nb\tset 9\n\tdc.b b\n"),
    ok ("vasm-bin", "cargs over an equ is refused",
        "a\tequ 1\n\tcargs a\n"),
    ok ("vasm-bin", "a label over a cargs name is refused",
        "\tcargs a\na:\tnop\n"),
    ok ("vasm-bin", "cargs with an unknown size is refused",
        "\tcargs a.x\n"),
    ok ("vasm-bin", "cargs without a name is refused",
        "\tcargs #4\n"),
    ok ("vasm-bin", "cargs stops at what it can't read",
        "\tcargs a.ww,b.l\n\tdc.b a\n"),
    ok ("vasm-exe", "popsection goes back to the section pushsection was in",
        "\tsection c,code\n\tmove.l x,d0\n\tpushsection\n\tsection d,data\nx:\tdc.l 1\n\tpopsection\n\trts\n"),
    ok ("vasm-exe", "pushed sections nest",
        "\tsection a,code\n\tdc.b 1\n\tpushsection\n\tsection b,data\n\tdc.b 2\n\tpushsection\n\tsection c,data\n\tdc.b 3\n\tpopsection\n\tdc.b 4\n\tpopsection\n\tdc.b 5\n"),
    ok ("vasm-tos", "popsection in an Atari ST program",
        "\tnop\n\tpushsection\n\tsection d,data\nx:\tdc.l x\n\tpopsection\n\trts\n"),
    ok ("vasm-bin", "popsection carries on from an offset section",
        "\toffset 4\nx:\tds.b 1\n\tpushsection\n\toffset 10\ny:\tds.b 1\n\tpopsection\nz:\tds.b 1\n\tsection c,code\n\tdc.b x,y,z\n"),
    ok ("vasm-bin", "pushsection before any section is refused",
        "\tpushsection\n"),
    ok ("vasm-bin", "popsection with nothing pushed is refused",
        "\tnop\n\tpopsection\n"),
    ok ("vasm-bin", "rorg fills up to a distance into the section",
        "\tdc.b 1\nl:\trorg 4\n\tdc.b l\n\trorg 2\n\tdc.b 3\n"),
    ok ("vasm-bin", "rorg counts from an org",
        "\torg $100\n\tdc.b 1\n\trorg 4\nl:\tdc.w l\n"),
    ok ("vasm-bin", "rorg fills with a byte, a word, three bytes and a long",
        "\tdc.b 1\n\trorg 4,$aa\n\tdc.b 1\n\trorg 10,$1234\n\tdc.b 1\n\trorg 20,$123456\n\tdc.b 1\n\trorg 31,$12345678\n\tdc.b 1\n"),
    ok ("vasm-bin", "rorg in an offset section moves its labels",
        "\toffset 4\n\trorg 20\nx:\tds.b 1\n\tsection c,code\n\tdc.b x\n"),
    ok ("vasm-exe", "rorg to a relocatable address is refused",
        "\tsection c,code\nl:\tnop\n\trorg l+8\n"),
    ok ("vasm-bin", "dc.s, dc.d and dc.x write decimal numbers",
        "\tdc.s 1,1.5,-2.25,1.,1e3,1.e+3,0.1\n\tdc.d 1,1.5,0.1,-1e-3\n\tdc.x 1,1.5,-0.15625,0\n"),
    ok ("vasm-bin", "a hexadecimal, binary or octal number is the bits themselves",
        "\tdc.s $3f800000,%101,@17,-$1\n\tdc.d $3ff0000000000000,$3f800000\n\tdc.x $3fff00008000000000000000\n"),
    ok ("vasm-bin", "arithmetic on decimal numbers",
        "\tdc.s 1/4,1.5-2.5-1,8/2/2,2+3*4,-2*-3,(1.5+2)*2,-(-3)\n\tdc.s $10+1,$10+1.5,1+$10,7-$3,2*($10/$3)\n"),
    ok ("vasm-bin", "the edges of single precision",
        "\tdc.s 1e39,-1e39,1e-45,1e-46,1e-40,16777217,-0\n"),
    ok ("vasm-bin", "an integer symbol in dc.s is bits until arithmetic",
        "a\tequ 3\nb\tset 5\n\tdc.s a,a+1,a*1.5,b,c,REPTN+0.5\nb\tset 6\n\tdc.s b\nc\tequ 7\n"),
    ok ("vasm-bin", "fequ names a decimal number",
        "\tdc.s a,a*2,b\na\tfequ 1.5\nb:\tfequ.x c+1\nc\tfequ 2\n\tdc.d a\n"),
    ok ("vasm-bin", "fequ names may be local",
        "f:\tnop\n.a\tfequ 1.5\n\tdc.s .a\ng:\tnop\n.a\tfequ 2\n\tdc.s .a\n"),
    ok ("vasm-bin", "ds.s, ds.d and ds.x reserve 4, 8 and 12 bytes",
        "\tds.s 1\n\tds.d 1\n\tds.x 2\n\tdc.b 1\n"),
    ok ("vasm-bin", "quoted text in dc.s is bits",
        "\tdc.s 'a',\"abcd\"\n\tdc.d 'a'+1\n"),
    ok ("vasm-bin", "trailing garbage after a decimal number is dropped",
        "\tdc.s 1e,1e3x,1.5.5,1_000.5\n"),
    ok ("vasm-bin", "redefining a fequ name is refused",
        "a\tfequ 1.5\na\tfequ 2\n"),
    ok ("vasm-bin", "dividing a decimal number by zero is refused",
        "\tdc.s 1/0\n"),
    ok ("vasm-bin", "a local label is not a decimal number",
        "\tdc.s .5\n"),
    // ---- vasm's default optimisations (#969) --------------------------------
    // `vasm-bin` is `vasmm68k_mot -Fbin` and `vasm-exe` the hunk executable,
    // both with vasm's optimiser on. Code before any `section` is in vasm's
    // implicit `org 0` section in a flat binary, so its labels are absolute;
    // in a hunk executable, and after a `section`, they are relocatable.
    // #969's table.
    ok ("vasm-bin", "abs.l that fits 16 bits is abs.w", "\tmove.w d0,$0100\n"),
    ok ("vasm-bin", "move.l 4,a6 reads ExecBase as abs.w", "\tmove.l 4,a6\n"),
    ok ("vasm-bin", "$ffff8000 sign-extends to abs.w", "\tmove.w $ffff8000,d0\n"),
    ok ("vasm-bin", "an equ address is abs.w", "X equ $100\n\tmove.w d0,X\n"),
    ok ("vasm-bin", "lea of a small address", "\tlea $100,a0\n"),
    ok ("vasm-bin", "bra to the next instruction is deleted", "\tbra l\nl:\tnop\n"),
    ok ("vasm-bin", "bra.s to the next instruction becomes lea (a6),a6", "\tbra.s l\nl:\tnop\n"),
    ok ("vasm-bin", "jmp to a label in the org section is abs.w", "\tjmp l\nl:\tnop\n"),
    ok ("vasm-bin", "bra over one instruction is short", "\tbra l\n\tnop\nl:\tnop\n"),
    ok ("vasm-bin", "a custom-chip address stays abs.l", "\tmove.w d0,$dff180\n"),
    // Absolute addresses, at the edges of 16 bits.
    ok ("vasm-bin", "abs.w holds -32768..32767",
        "\tmove.w d0,$7fff\n\tmove.w d0,$8000\n\tmove.w d0,$ffff8000\n\tmove.w d0,$ffff7fff\n\tmove.w d0,$ffff\n\tmove.w d0,-1\n"),
    ok ("vasm-bin", "a written size is kept", "\tmove.w d0,$100.l\n\tmove.w d0,$100.w\n"),
    ok ("vasm-bin", "both operands of a move", "\tmove.w $100,$200\n"),
    ok ("vasm-bin", "an absolute past abs.w is PC-relative in the org section",
        "\tlea $8000,a0\n\tlea $8002,a1\n"),
    ok ("vasm-bin", "a forward equ address", "\tmove.w d0,A\n\tlea A,a0\nA equ $100\n"),
    ok ("vasm-bin", "labels in the org section are absolute immediates",
        "\tmove.l #l,d0\n\tadd.l #l,d1\n\tcmp.l #0,d2\nl:\tnop\n"),
    ok ("vasm-bin", "a label before any section is in the org section",
        "start:\n\tsection c,code\n\tnop\n\tlea start,a0\n"),
    ok ("vasm-exe", "a label before any section opens a hunk of its own",
        "start:\n\tsection c,code\n\tnop\n\tlea start,a0\n"),
    // Relocatable against absolute in a hunk executable.
    ok ("vasm-exe", "absolute addresses shorten in a hunk too",
        "\tsection c,code\n\tmove.l 4,a6\n\tmove.w d0,$dff180\n\tlea $100,a0\n\trts\n"),
    ok ("vasm-exe", "a label is PC-relative as a source and abs.l as a destination",
        "\tsection c,code\n\tmove.w d0,v\n\tmove.w v,d1\n\tlea v,a0\n\trts\nv:\tdc.w 0\n"),
    ok ("vasm-exe", "a label in another section stays abs.l",
        "\tsection c,code\n\tlea d,a0\n\tmove.w d,d0\n\tsection dd,data\nd:\tdc.w 1\n"),
    ok ("vasm-exe", "an immediate holding a label is not optimised",
        "\tsection c,code\n\tadd.l #v,d0\n\tmove.l #v,d1\n\tcmp.l #v,d2\nv:\tnop\n"),
    // The immediate forms relocate their immediate too, and list the
    // destination's relocation ahead of it, as `move` does.
    ok ("vasm-exe", "an immediate form relocates its immediate and its absolute destination",
        "\tsection c,code\n\tcmpi.l #b,v\n\taddi.l #b,v\n\tsubi.l #b,v\n\tandi.l #b,v\n\tori.l #b,v\n\teori.l #b,v\n\trts\n\tsection d,bss\nv:\tds.l 1\nb:\tds.l 1\n"),
    ok ("vasm-exe", "an immediate form written as cmp, add and and relocates its immediate",
        "\tsection c,code\n\tcmp.l #b,v\n\tcmp.l #b,d0\n\tmove.l #b,v\n\tadd.l #b,v\n\tand.l #b,v\n\trts\n\tsection d,bss\nv:\tds.l 1\nb:\tds.l 1\n"),
    ok ("vasm-exe", "an immediate form relocates its immediate into a register or register-indirect destination",
        "\tsection c,code\n\tcmpi.l #b,d0\n\taddi.l #b,(a0)\n\tsubi.l #b,4(a1)\n\tori.l #b,(a2)+\n\trts\n\tsection d,bss\nb:\tds.l 1\n"),
    ok ("vasm-exe", "an immediate and a destination in different hunks",
        "\tsection c,code\ns:\tcmpi.l #s,v\n\taddi.l #b,l\n\trts\nl:\tdc.l 0\n\tsection d,bss\nv:\tds.l 1\nb:\tds.l 1\n"),
    // A hunk executable relocates only longwords, so vasm refuses a label in
    // any narrower field, and a PC-relative one that reaches another hunk.
    // These record vasm's refusals; replay checks that we refuse them too.
    ok ("vasm-exe", "a label in a word immediate is refused",
        "\tsection c,code\n\tcmp.w #b,v\n\trts\n\tsection d,bss\nv:\tds.l 1\nb:\tds.l 1\n"),
    ok ("vasm-exe", "a label in a word immediate to a register is refused",
        "\tsection c,code\n\tmove.w #b,d0\n\trts\n\tsection d,bss\nb:\tds.l 1\n"),
    ok ("vasm-exe", "a label in a byte immediate is refused",
        "\tsection c,code\n\taddi.b #b,d0\n\trts\n\tsection d,bss\nb:\tds.l 1\n"),
    ok ("vasm-exe", "a label of this hunk in a word immediate is refused",
        "\tsection c,code\ns:\tmove.w #s,d0\n\trts\n"),
    ok ("vasm-exe", "a label in an immediate to ccr is refused",
        "\tsection c,code\n\tori #b,ccr\n\trts\n\tsection d,bss\nb:\tds.l 1\n"),
    ok ("vasm-exe", "a label in link's displacement is refused",
        "\tsection c,code\n\tlink a6,#b\n\trts\n\tsection d,bss\nb:\tds.l 1\n"),
    ok ("vasm-exe", "a label as a bit number is refused",
        "\tsection c,code\n\tbtst #b,d0\n\trts\n\tsection d,bss\nb:\tds.l 1\n"),
    ok ("vasm-exe", "a label in a quick immediate is refused",
        "\tsection c,code\n\taddq.l #b,d0\n\trts\n\tsection d,bss\nb:\tds.l 1\n"),
    ok ("vasm-exe", "a label in moveq is refused",
        "\tsection c,code\n\tmoveq #b,d0\n\trts\n\tsection d,bss\nb:\tds.l 1\n"),
    ok ("vasm-exe", "a label as a trap vector is refused",
        "\tsection c,code\n\ttrap #b\n\trts\n\tsection d,bss\nb:\tds.l 1\n"),
    ok ("vasm-exe", "a label as an abs.w address is refused",
        "\tsection c,code\n\tmove.w b.w,d0\n\trts\n\tsection d,bss\nb:\tds.l 1\n"),
    ok ("vasm-exe", "a label as an address-register displacement is refused",
        "\tsection c,code\n\tmove.w b(a0),d0\n\trts\n\tsection d,bss\nb:\tds.l 1\n"),
    ok ("vasm-exe", "a label as an indexed displacement is refused",
        "\tsection c,code\n\tmove.w b(a0,d0.w),d1\n\trts\n\tsection d,bss\nb:\tds.l 1\n"),
    ok ("vasm-exe", "a label as a movep displacement is refused",
        "\tsection c,code\n\tmovep.w b(a0),d0\n\trts\n\tsection d,bss\nb:\tds.l 1\n"),
    ok ("vasm-exe", "a PC-relative operand in another hunk is refused",
        "\tsection c,code\n\tlea b(pc),a0\n\trts\n\tsection d,bss\nb:\tds.l 1\n"),
    ok ("vasm-exe", "an indexed PC-relative operand in another hunk is refused",
        "\tsection c,code\n\tmove.w b(pc,d0.w),d1\n\trts\n\tsection d,bss\nb:\tds.l 1\n"),
    ok ("vasm-exe", "a branch to another hunk is refused",
        "\tsection c,code\n\tbra b\n\tsection d,code\nb:\trts\n"),
    ok ("vasm-exe", "a dbra to another hunk is refused",
        "\tsection c,code\n\tdbra d0,b\n\tsection d,code\nb:\trts\n"),
    ok ("vasm-exe", "an equ of a forward label is relocatable",
        "\tsection c,code\nX equ v\n\tlea X,a0\n\tmove.l #X,d0\nv:\tnop\n"),
    // Quoted text: bytes in a `dc.b`, a number of up to four characters elsewhere.
    ok ("vasm-bin", "quoted text in either quote",
        "\tdc.b 'Hello',0\n\tdc.b \"Hello\",0\n"),
    ok ("vasm-bin", "a doubled quote stands for one",
        "\tdc.b 'it''s',0,''''\n\tdc.b \"say \"\"hi\"\"\",0\n\tcmp.b #'''',d0\n"),
    ok ("vasm-bin", "a quote inside the other kind",
        "\tdc.b 'say \"hi\"',0\n\tdc.b \"it's\",0\n\tcmp.b #\"'\",d0\n"),
    ok ("vasm-bin", "a backslash in quoted text is a backslash",
        "\tdc.b 'a\\n',0\n\tdc.b 'a\\',0\n\tdc.b \"a\\n\",0\n"),
    ok ("vasm-bin", "commas and semicolons in quoted text",
        "\tdc.b 'a,b;c',0 ; it's a comment\n"),
    ok ("vasm-bin", "empty quoted text",
        "\tdc.b '',1,\"\"\n\tdc.b 2\n\tdc.w ''\n\tdc.l ''\n"),
    ok ("vasm-bin", "quoted text of up to four characters is a number",
        "\tdc.w 'AB',\"AB\",'A'\n\tdc.l 'ABCD',\"ABC\",'AB'+1\n"),
    ok ("vasm-bin", "quoted numbers in operands",
        "\tmove.l #'ABCD',d0\n\tmove.w #\"AB\",d1\n\tcmp.l #'A''B',d2\n\tmove.w 'AB'(a0),d3\n"),
    ok ("vasm-bin", "quoted numbers in expressions",
        "X equ 'AB'\n\tdc.w X+1\n\tdc.l 'AB'<<16\n\tif 'a;'='a;'\n\tnop\n\tendc\n\tdcb.w 2,'AB'\n"),
    ok ("vasm-bin", "one quoted character begins an expression in a dc.b",
        "\tdc.b 'A'+1,-'A',1+'A','A','BC'\n"),
    ok ("vasm-bin", "quoted text too wide for its word is refused",
        "\tdc.w 'ABC'\n"),
    ok ("vasm-bin", "quoted text in a macro",
        "m macro\n\tdc.b \\1,0\n\tdc.b '\\2',0\n\tendm\n\tm 'a,b',cd\n"),
    ok ("vasm-bin", "data at the edges of its size", "\tdc.b 255,-128\n\tdc.w 65535,-32768\n"),
    ok ("vasm-bin", "a byte over 255 is refused", "\tdc.b 256\n"),
    ok ("vasm-bin", "a byte under -128 is refused", "\tdc.b -129\n"),
    ok ("vasm-bin", "a word over 65535 is refused", "\tdc.w x\nx\tequ 65536\n"),
    ok ("vasm-bin", "a word under -32768 is refused", "\tdc.w -32769\n"),
    // ---- Atari ST programs --------------------------------------------------
    // `vasm-tos` is `vasmm68k_mot -Ftos`, a relocatable program of one text,
    // one data and one bss segment.
    ok ("vasm-tos", "text, data and bss sizes, and a relocation into each",
        "\tsection c,code\nx:\tmove.l #x,d0\n\tlea y,a0\n\tlea b,a1\n\trts\n\tsection d,data\ny:\tdc.l x,y,b\n\tsection e,bss\nb:\tds.b 101\n"),
    ok ("vasm-tos", "a program with nothing to relocate",
        "\tsection c,code\n\tmoveq #0,d0\n\trts\n"),
    ok ("vasm-tos", "an empty program",
        ""),
    ok ("vasm-tos", "code before any section is text",
        "x:\tmove.l #x,d0\n\trts\n"),
    ok ("vasm-tos", "sections of a kind join, in the order of their source",
        "\tsection a,code\n\tnop\n\tdc.b 1\n\tsection b,bss\nw:\tds.b 3\n\tsection c,code\n\tnop\nx:\trts\n\tsection d,data\nz:\tdc.b 3\n\tsection a,code\n\tdc.l x,z,w\n"),
    ok ("vasm-tos", "data written before the code still follows it",
        "\tsection d,data\ny:\tdc.w 7\n\tsection c,code\n\tlea y,a0\n\trts\n"),
    ok ("vasm-tos", "text, cseg, data, dseg and bss",
        "\ttext\n\tnop\n\tdata\n\tdc.w 1\n\tcseg\n\trts\n\tdseg\n\tdc.w 2\n\tbss\n\tds.w 1\n"),
    ok ("vasm-tos", "an untyped section is named by its type",
        "\tsection text\n\tnop\n\tsection Data\n\tdc.w 1\n\tsection bss\n\tds.w 1\n"),
    ok ("vasm-tos", "an untyped section of any other name is refused",
        "\tsection main\n\tnop\n"),
    ok ("vasm-tos", "Amiga memory types are ignored",
        "\tsection c,code_c\n\tlea y,a0\n\tsection d,data_f\ny:\tdc.w 7\n"),
    ok ("vasm-tos", "odd segments are padded to even",
        "\tsection c,code\n\tdc.b 1\n\tsection d,data\ny:\tdc.b 2\n\teven\n\tdc.l y\n\tdc.b 3\n\tsection b,bss\n\tds.b 1\n"),
    ok ("vasm-tos", "alignment counts from the start of the segment",
        "\tsection c,code\n\trts\n\tsection d,data\n\tdc.b 1\n\tcnop 0,8\ny:\tdc.l y\n"),
    ok ("vasm-tos", "a gap of 254 between relocations is one byte",
        "\tnop\nx:\tdc.l x\n\tds.b 250\n\tdc.l x\n"),
    ok ("vasm-tos", "a gap of 256 between relocations takes a skip",
        "\tnop\nx:\tdc.l x\n\tds.b 252\n\tdc.l x\n"),
    ok ("vasm-tos", "a gap of 510 between relocations takes two skips",
        "\tnop\nx:\tdc.l x\n\tds.b 506\n\tdc.l x\n"),
    ok ("vasm-tos", "a relocation at the start of the text is lost",
        "x:\tdc.l x\n\trts\n"),
    ok ("vasm-tos", "a relocation at an odd address",
        "\tnop\nx:\tdc.b 1\n\tdc.l x\n"),
    ok ("vasm-tos", "a relocation 255 bytes after another",
        "\tnop\nx:\tdc.l x\n\tds.b 251\n\tdc.l x\n"),
    ok ("vasm-tos", "PC-relative operands and branches reach another segment",
        "\tsection c,code\n\tnop\nx:\tnop\n\tlea y(pc),a0\n\tmove.w y(pc,d0.w),d1\n\tbsr y\n\tdbra d0,y\n\tbeq.s y\n\tsection d,data\nz:\tdc.w 9\ny:\tdc.w 1\nw:\tdc.w 2\n"),
    ok ("vasm-tos", "a label in another segment is not optimised to PC-relative",
        "\tsection c,code\n\tnop\nx:\tnop\n\tjmp y\n\tlea y,a0\n\tlea x,a1\n\tsection d,data\nz:\tdc.w 9\ny:\tdc.w 1\nw:\tdc.w 2\n"),
    ok ("vasm-tos", "a distance to another segment",
        "\tsection c,code\n\tnop\nx:\tnop\n\tdc.b y-x,0\n\tdc.w y-x,y+2-x\n\tdc.l y-*\n\tmove.w #y-x,d0\n\tlea y-x(a0),a1\n\tsection d,data\nz:\tdc.w 9\ny:\tdc.w 1\nw:\tdc.w 2\n"),
    ok ("vasm-tos", "a distance from another segment is refused",
        "\tsection c,code\n\tnop\nx:\tnop\n\tdc.w x-y\n\tsection d,data\nz:\tdc.w 9\ny:\tdc.w 1\nw:\tdc.w 2\n"),
    ok ("vasm-tos", "a distance plus a number is refused",
        "\tsection c,code\n\tnop\nx:\tnop\n\tdc.w y-x+2\n\tsection d,data\nz:\tdc.w 9\ny:\tdc.w 1\nw:\tdc.w 2\n"),
    ok ("vasm-tos", "a distance as an equ is refused",
        "\tsection c,code\n\tnop\nx:\tnop\nn\tequ y-x\n\tdc.w n\n\tsection d,data\nz:\tdc.w 9\ny:\tdc.w 1\nw:\tdc.w 2\n"),
    ok ("vasm-tos", "a distance too far for a byte is refused",
        "\tsection c,code\n\tnop\nx:\tnop\n\tdc.b y+200-x\n\tsection d,data\nz:\tdc.w 9\ny:\tdc.w 1\nw:\tdc.w 2\n"),
    ok ("vasm-tos", "a distance as a moveq operand is refused",
        "\tsection c,code\n\tnop\nx:\tnop\n\tmoveq #y-x,d0\n\tsection d,data\nz:\tdc.w 9\ny:\tdc.w 1\nw:\tdc.w 2\n"),
    ok ("vasm-tos", "a distance as a ds count is refused",
        "\tsection c,code\n\tnop\nx:\tnop\n\tds.b y-x\n\tsection d,data\nz:\tdc.w 9\ny:\tdc.w 1\nw:\tdc.w 2\n"),
    ok ("vasm-tos", "a dcb.l of a distance is relocated",
        "\tsection c,code\n\tnop\nx:\tnop\n\tdcb.l 2,y-x\n\tsection d,data\nz:\tdc.w 9\ny:\tdc.w 1\nw:\tdc.w 2\n"),
    ok ("vasm-tos", "a PC-relative operand of a distance",
        "\tsection c,code\n\tnop\nx:\tnop\n\tnop\n\tlea y-x(pc),a0\n\tmovem.l y-x(pc),d0-d1\n\tbra y-x\n\tsection d,data\nz:\tdc.w 9\ny:\tdc.w 1\nw:\tdc.w 2\n"),
    ok ("vasm-tos", "a short branch to the next segment",
        "\tsection c,code\n\tnop\nx:\tnop\n\tbra.s y\n\tsection d,data\ny:\tdc.w 1\n"),
    ok ("vasm-tos", "a relocated * is in the last section to read one",
        "\tsection c,code\n\tnop\n\tdc.l *\n\tsection d,data\n\tdc.w 2\n\tdc.l *\n"),
    ok ("vasm-tos", "a word holding a label is refused",
        "\tsection c,code\nx:\tmove.w #x,d0\n"),
    ok ("vasm-tos", "org is refused",
        "\torg $1000\n\trts\n"),
    ok ("vasm-tos", "data in a bss is counted and dropped",
        "\tsection b,bss\n\tdc.w 7\nb:\tdc.l b\n"),
    ok ("vasm-exe", "a relocated * is in the last hunk to read one",
        "\tsection c,code\n\tnop\n\tdc.l *\n\tsection d,data\n\tdc.w 2\n\tdc.l *\n"),
    ok ("vasm-exe", "a dcb.l of a distance between hunks is relocated",
        "\tsection c,code\n\tnop\nx:\tnop\n\tdcb.l 2,y-x\n\tsection d,data\n\tdc.w 9\ny:\tdc.w 1\n"),
    ok ("vasm-exe", "a bss hunk lists no relocations",
        "\tsection b,bss\nb:\tdc.l b\n"),
    ok ("vasm-exe", "text, cseg and dseg name hunks",
        "\ttext\n\tnop\n\tdseg\n\tdc.w 1\n\tcseg\n\trts\n"),
    ok ("vasm-exe", "movea.l of a label is lea, then PC-relative",
        "\tsection c,code\n\tmovea.l #l,a0\n\tmove.l #l,a1\nl:\tnop\n"),
    // Labelled conditionals, `org` in a section, the 64 and 96-bit sizes and
    // the remaining directive words.
    ok ("vasm-bin", "a label in front of each conditional",
        "\tnop\na:\tif 1\nb\tifd a\n\tdc.b b\n\telse\n\tdc.b 9\n\tendc\ne:\tendc\n\tdc.b a,e\n"),
    ok ("vasm-bin", "a label on the else that ends a taken branch is defined",
        "\tif 1\n\tnop\nl:\telse\n\tdc.b 9\n\tendc\n\tifd l\n\tdc.b 1\n\tendc\n\tifnd l\n\tdc.b 2\n\tendc\n"),
    ok ("vasm-bin", "a label on the else that ends a skipped branch is not defined",
        "\tif 0\n\tnop\nl:\telse\n\tdc.b 9\n\tendc\n\tifd l\n\tdc.b 1\n\tendc\n"),
    ok ("vasm-bin", "a label with no space after its colon", "a:nop\nb:if 1\n\tdc.b a,b\n\tendc\n"),
    ok ("vasm-bin", "a label in front of rept and endr",
        "a:\trept 2\n\tnop\n\tendr\n\tdc.b a\n\trept 1\n\tnop\nb:\tendr\n\tdc.b b\n"),
    ok ("vasm-bin", "a label on an endr is defined on each pass", "\trept 2\n\tnop\nb:\tendr\n"),
    ok ("vasm-exe", "a label in front of a conditional opens the code section",
        "l:\tif 1\n\tsection d,data\n\tdc.l l\n\tendc\n"),
    ok ("vasm-bin", "two org sections",
        "\torg $100\n\tdc.b 1\na:\tdc.w a\n\torg $108\nb:\tdc.w a,b\n\tbra a\n"),
    ok ("vasm-bin", "org sections are written by address",
        "\torg $100\n\tdc.w 1\n\torg $80\n\tdc.w 2\n"),
    ok ("vasm-bin", "org sections that overlap are refused",
        "\torg $100\n\tdc.w 1,2\n\torg $102\n\tdc.w 1\n"),
    ok ("vasm-bin", "org after code", "\tdc.b 1\n\torg $10\na:\tdc.w a\n"),
    ok ("vasm-bin", "org after an alignment", "\talign 2\n\torg $10\na:\tdc.w a\n"),
    ok ("vasm-bin", "org in a section gives addresses and not a place",
        "\tsection c,code\n\tdc.w 1\ns:\tnop\n\torg $100\na:\tdc.w a,2\n\tdc.l a\n\tdc.l s\n\tlea a,a0\n\tbsr a\n\tbsr s\n\tjmp a\n\tjmp s\n"),
    ok ("vasm-exe", "org in a section gives addresses and not a place",
        "\tsection c,code\n\tdc.w 1\ns:\tnop\n\torg $100\na:\tdc.w a,2\n\tdc.l a\n\tdc.l s\n\tlea a,a0\n\tbsr a\n\tbsr s\n\tjmp a\n\tjmp s\n"),
    ok ("vasm-tos", "org in a section gives addresses and not a place",
        "\tsection c,code\n\tdc.w 1\ns:\tnop\n\torg $100\na:\tdc.w a,2\n\tdc.l a\n\tdc.l s\n\tlea a,a0\n\tbsr a\n\tbsr s\n\tjmp a\n\tjmp s\n"),
    ok ("vasm-exe", "a section ends an org in it",
        "\tsection c,code\n\tdc.w 1\n\torg $100\na:\tdc.w a,2\n\tsection d,data\nb:\tdc.l a\n\tdc.l b\n\tsection c,code\nc:\tdc.l c\n"),
    ok ("vasm-exe", "another org starts again from its address",
        "\tsection c,code\n\tdc.b 1\n\torg $100\na:\tdc.b 3\n\torg $200\nb:\tdc.w a,b\nc:\tdc.l *\n"),
    ok ("vasm-exe", "org with no section is a hunk of its own",
        "\torg $100\na:\tdc.w 1\n\tsection d,data\nb:\tdc.l a,b\n"),
    ok ("vasm-exe", "two orgs are two hunks",
        "\torg $100\n\tdc.b 1\na:\tdc.w a\n\torg $108\nb:\tdc.w a,b\n\tbra a\n"),
    ok ("vasm-exe", "org after code with no section is in it", "\tdc.b 1\n\torg $10\na:\tdc.w a\n"),
    ok ("vasm-exe", "a label on an org is in the section around it",
        "\tsection x,code\n\tnop\na:\torg $100\nb:\tdc.w b\n\tdc.l a\n"),
    ok ("vasm-bin", "a label on an org with no section is at its address",
        "a\torg $100\n\tdc.w a\n"),
    ok ("vasm-bin", "org *+n reserves space",
        "\tdc.b 1,2\n\torg *+4\n\tdc.b 3\n\torg * +1\n\tdc.b 4\n"),
    ok ("vasm-bin", "org * is refused", "\tdc.b 1\n\torg *\n"),
    ok ("vasm-bin", "org of a label is refused", "\torg $100\na:\tnop\n\torg a+4\n"),
    ok ("vasm-bin", "org of a name given below is refused",
        "\tsection x,code\n\torg z\n\tnop\nz\tequ $40\n"),
    ok ("vasm-exe", "alignment in an org counts from its address",
        "\tsection x,code\n\tdc.b 1\n\torg $101\n\teven\na:\tdc.b 2\n\talign 2\nb:\tdc.b 3\n\torg $203\nc:\tnop\n\tdc.w a,b,c\n\tcnop 0,4\nd:\tdc.w d\n"),
    ok ("vasm-exe", "pushsection leaves an org open",
        "\tsection x,code\n\torg $100\na:\tnop\n\tpushsection\n\tsection y,data\n\tdc.w 9\n\tpopsection\n\tdc.w 1\n"),
    ok ("vasm-exe", "distances across the edge of an org are numbers",
        "\tsection x,code\nc:\tnop\n\torg $100\nq:\tdc.w 1\nr:\tdc.w 1\n\tdc.l c-q\n\tdc.l c-q+2\n\tdc.l r-q\n\tdc.l c+(r-q)\n\tdc.l q-c\n\tdc.l *-c\n\tdc.l c-*\n"),
    ok ("vasm-exe", "branches and PC-relative operands across an org",
        "\tsection x,code\n\tnop\n\torg $100\nq:\tbra q\n\tbra c\n\tbra.s c\n\tlea c(pc),a0\n\tlea q(pc),a0\n\tlea c,a0\n\tlea q,a0\n\tmove.l c,d0\n\tmove.l #c,d0\n\tjsr c\nc:\tjsr q\n\tsection x,code\nd:\tjsr q\n\tjsr c\n\tbsr c\n\tbsr d\n"),
    ok ("vasm-exe", "a branch from an org hunk to another",
        "\torg $100\nq:\tnop\n\tbsr z\n\tlea z(pc),a0\n\tbra.w z\n\tlea z,a0\n\tsection y,code\nz:\tnop\n\tbsr q\n"),
    ok ("vasm-exe", "rorg in an org",
        "\tsection x,code\nc:\tnop\n\torg $100\nq:\tdc.b 1\n\trorg $108\nr:\tdc.w r\n\tsection x,code\n\trorg $20\n\tdc.b 7\n"),
    ok ("vasm-exe", "an address in a bss at an org",
        "\tsection b,bss\n\torg $70000\na:\tds.b 4\nb:\tds.b 4\n\tsection c,code\n\tlea a,a0\n\tlea b,a1\n\tmove.l #b,d0\n"),
    ok ("vasm-bin", "a decimal immediate is in single precision",
        "\tmove.l #1.5,d0\n\tadd.l #-1.5,d1\n\tcmp.l #0.0,d0\n\tsub.l #1e5,a0\n\tand.l #1/2.0,d0\n\teor.l #$10*1.5,d0\n\tmove.l #1.5,-(sp)\n\taddi.l #0.25+0.5,(a0)+\n"),
    ok ("vasm-exe", "a decimal immediate beside an operand that is optimised",
        "\tsection a,code\n\tmove.l #1.5,x\n\tmove.l #1.5,0(a0)\n\tadd.l #1.5,x\n\tcmp.l #1.5,0(a0)\nx:\tdc.l 0\n"),
    ok ("vasm-bin", "names for decimal numbers in longwords",
        "a\tequ 1.5\n\tmove.l #a,d0\n\tmove.l #a*2,d0\n\tmove.l #b,d0\n\tdc.l a,a*2,3,b/2\nb\tfequ 2.5\n"),
    ok ("vasm-bin", "dc.l of a decimal number", "\tdc.l 1.5,65536*0.5,-1e3,1.0/3\n"),
    ok ("vasm-bin", "a decimal immediate in a word is refused", "\tmove.w #1.5,d0\n"),
    ok ("vasm-bin", "a decimal immediate with no size is refused", "\tmove #1.5,d0\n"),
    ok ("vasm-bin", "moveq of a decimal number is refused", "\tmoveq #1.5,d0\n"),
    ok ("vasm-bin", "dc.w of a decimal number is refused", "\tdc.w 1.5\n"),
    ok ("vasm-bin", "dc.q of integers",
        "\tdc.q 1,-1,$123456789abcdef0,$ffffffffffffffff,-$8000000000000000\n\tdc.q 1<<40,-1>>4,$ffffffff,\t0,3*-5,$1234567890/3,7//4\n\tdc.q 1==1,2<1,2&&0,0||3,$f0^$ff,$f0|15,'abcd'\n"),
    ok ("vasm-bin", "dc.q of names",
        "a\tequ $ffffffff\nb\tequ $123456789a\nc\tset 5\n\tdc.q a,b,c,a+1,b*2\n"),
    ok ("vasm-bin", "dc.q of decimal numbers", "a\tfequ 1.5\n\tdc.q 1.5,a,a*2,1e10\n"),
    ok ("vasm-bin", "dc.q of a number too big is refused", "\tdc.q $10000000000000000\n"),
    ok ("vasm-exe", "dc.q of a label is refused", "\tsection a,code\nx:\tdc.q x\n"),
    ok ("vasm-bin", "dc.p",
        "\tdc.p 1,-1.5,1e10,0.1,123.456,1e300,1e-300,1e100,0.01,7.7e22,999999,0,-0.0\n"),
    ok ("vasm-bin", "space for the longer sizes",
        "\tds.q 2\n\tdc.b 1\n\tds.p 1\n\tdcb.q 1\n\tdcb.d 1\n\tdcb.x 1\n\tdcb.p 1\n\tdcb.s 2,5\n\tblk.q 1\n\tdc.b 2\n"),
    ok ("vasm-bin", "dcb.q with a value is refused", "\tdcb.q 2,1\n"),
    ok ("vasm-bin", "offsets for the longer sizes",
        "\trsreset\na\trs.q 1\nb\trs.s 1\nc\trs.d 1\nd\trs.x 1\ne\trs.b 1\n\tclrso\nf\tso.q 1\ng\tso.b 1\n\tclrfo\nh\tfo.q 1\ni\tfo.x 1\n\tdc.b a,b,c,d,e,f,g,h,i\n"),
    ok ("vasm-bin", "near.w and far.w do nothing", "\tnear.w a2\n\tnop\n\tnear.l\n\tnear code\n"),
    ok ("vasm-bin", "near and initnear",
        "_LinkerDB:\tdc.w 1\n\tnear a2\n\tinitnear\n\tnear a5\n\tinitnear\n\tfar\n\tnear\n\tinitnear\n\tnear code\n\tinitnear\n\tsdreg a3\n\tinitnear\n"),
    ok ("vasm-exe", "initnear is relocated",
        "\tsection a,code\n\tnear a4\n\tnop\nx:\tinitnear\n\tsection b,data\n_LinkerDB:\tdc.l x\n"),
    ok ("vasm-bin", "a label on an initnear is before its alignment",
        "_LinkerDB:\tdc.b 1\n\tnear a4\nx:\tinitnear\n\tdc.b x\n"),
    ok ("vasm-bin", "initnear after far is refused",
        "_LinkerDB:\tdc.w 1\n\tnear a4\n\tfar\n\tinitnear\n"),
    ok ("vasm-bin", "initnear after near.w is refused",
        "_LinkerDB:\tdc.w 1\n\tnear a4\n\tnear.w a2\n\tinitnear\n"),
    ok ("vasm-bin", "initnear with no _LinkerDB is refused", "\tnear a4\n\tinitnear\n"),
    ok ("vasm-bin", "sdreg of a data register is refused", "\tsdreg d0\n"),
    ok ("vasm-exe", "basereg counts displacements from its label",
        "\tsection a,code\n\tbasereg x,a4\n\tmove.w x(a4),d0\n\tmove.w y(a4),d0\n\tmove.w (y+2,a4),d0\n\tmove.w y(a4,d0.w),d0\n\tmove.w 2(a5),d0\n\tendb a4\n\tsection b,data\nx:\tdc.w 1\ny:\tdc.w 2\n"),
    ok ("vasm-exe", "basereg leaves numbers and distances alone",
        "n\tequ 6\np\tequ y+2\n\tsection a,code\n\tbasereg x,a4\n\tmove.w 4(a4),d0\n\tmove.w n(a4),d0\n\tmove.w m(a4),d0\n\tmove.w y-x(a4),d0\n\tmove.w p(a4),d0\n\tsection b,data\nx:\tdc.w 1\ny:\tdc.w 2\nm\tequ 8\n"),
    ok ("vasm-bin", "basereg of fixed addresses, and of *",
        "\torg $100\nx:\tdc.w 1\n\tbasereg x,a4\n\tbasereg *,a3\ny:\tdc.w 2\n\tmove.w y(a4),d0\n\tmove.w y(a3),d0\n\tmove.w x-y(a3),d0\n"),
    ok ("vasm-bin", "basereg twice on one register is refused",
        "x:\tdc.w 1\n\tbasereg x,a4\n\tbasereg x,a4\n"),
    ok ("vasm-bin", "basereg after endb",
        "x:\tdc.w 1\ny:\tdc.w 1\n\tbasereg x,a4\n\tendb a4\n\tbasereg y,a4\n\tmove.w y(a4),d0\n\tendb a4\n\tendb a4\n"),
    ok ("vasm-bin", "basereg of a data register is refused", "x:\tdc.w 1\n\tbasereg x,d0\n"),
    ok ("vasm-bin", "basereg of a7 is refused", "x:\tdc.w 1\n\tbasereg x,a7\n"),
    ok ("vasm-bin", "basereg takes an equr name",
        "b\tequr a2\nx:\tdc.w 1\ny:\tdc.w 1\n\tbasereg x,b\n\tmove.w y(b),d0\n\tendb b\n"),
    ok ("vasm-bin", "requests to Devpac's linker do nothing",
        "\tnop\n\tload $40000\n\tjumpptr $4\n\tjumperr $8\n\tauto x\\y\\z\n\tmask2\n\tdebug 5\n\trts\n"),
    ok ("vasm-bin", "load with no address is refused", "\tload\n"),
    ok ("vasm-bin", "endm with no macro is refused", "\tnop\n\tendm\n"),
    ok ("vasm-bin", "line_a and line_f",
        "\tline_a 5\n\tdc.b 1\n\tlinef $fff\nq:\tlinea x\n\tline_f 0\n\tdc.b q\nx\tequ 5\n"),
    ok ("vasm-bin", "line_a over 4095 is refused", "\tline_a 4096\n"),
    ok ("vasm-exe", "dr measures from each item",
        "\tsection a,code\na:\tnop\n\tdr.w a,b,b+2\n\tdr.l a,b\n\tdr b\n\tdr.b a,b\n\teven\nb:\tnop\n"),
    ok ("vasm-exe", "dr of a label in another hunk is refused",
        "\tsection a,code\n\tdr.w b\n\tsection c,data\nb:\tnop\n"),
    ok ("vasm-tos", "dr of a label in another segment",
        "\tsection a,code\n\tdr.w b\n\tsection c,data\nb:\tnop\n"),
    ok ("vasm-bin", "dr of a number in a section is refused", "\tsection a,code\n\tdr.w 4\n"),
    ok ("vasm-bin", "dr out of range is refused", "\tdr.b a\n\tds.b 300\na:\n"),
    ok ("vasm-bin", "dx reserves space",
        "\tdc.b 1\n\tdx.w 2\n\tdc.b 2\n\tdx.q 1\n\tdx 1\n\tdc.b 3\n"),
    ok ("vasm-exe", "a hunk leaves out the dx it ends with",
        "\tsection a,data\n\tdc.b 1\n\tds.b 20\n\tdx.b 9\n\tsection b,code\n\tnop\n\tdx.b 1\n\tsection c,data\nx:\tdc.l x\n\tdx.b 7\n\teven\n"),
    ok ("vasm-exe", "dx with data after it is written",
        "\tsection a,data\n\tdc.b 1\n\tdx.b 9\n\tds.b 20\n\tsection b,data\n\tdx.b 7\n\tdc.b 1\n\tsection c,data\n\tdc.b 3\n\tdx.b 7\n\tds.b 3\n\tdx.b 7\n\tds.b 3\n\tdx.b 2\n"),
    ok ("vasm-exe", "a hunk with only dx is written", "\tsection a,data\n\tdx.b 9\n"),
    ok ("vasm-exe", "a cnop after dx",
        "\tsection a,data\n\tdc.b 1\n\tdx.b 7\n\tcnop 0,4\n\tsection b,data\n\tdc.b 1\n\tdx.b 7\n\tcnop 2,4\n"),
    ok ("vasm-tos", "a label from an address register is small data",
        "\tsection a,text\n\tmove.w x(a4),d0\n\tmove.w y+2(a5),d0\n\tlea z(a4),a0\n\tsection b,data\nx:\tdc.w 1\ny:\tdc.b 2\n\tsection c,bss\nz:\tds.w 1\n"),
    ok ("vasm-tos", "small data out of reach is refused",
        "\tsection a,text\n\tmove.w x(a4),d0\n\tsection b,data\n\tds.b 70000\nx:\tdc.w 1\n"),
    ok ("vasm-tos", "small data with an index is refused",
        "\tsection a,text\n\tmove.w x(a4,d0.w),d0\n\tsection b,data\nx:\tdc.w 1\n"),
    ok ("vasm-tos", "a second offset block moves the first",
        "\toffset 0\na:\tds.b 3\n\toffset 10\nc:\tds.b 5\n\toffset 20\nd:\tds.b 7\n\toffset\ne:\tds.b 1\n\ttext\n\tdc.b a,c,d,e\n\tmove.w c(a0),d0\n"),
    ok ("vasm-exe", "a number before (pc) is the displacement",
        "\tsection a,code\n\tjmp 2(pc,d0.w)\n\tlea 4(pc),a0\n\tmove.w -2(pc),d0\nn\tequ 6\n\tlea n(pc),a0\n\tnop\nt:\tlea t+2(pc),a0\n\tbra.w 4\n"),
    ok ("vasm-bin", "a number before (pc) is an address at an org",
        "\torg $100\n\tjmp $102(pc,d0.w)\n\tlea $104(pc),a0\n"),
    ok ("vasm-exe", "cnop after an odd address in an org block",
        "\tsection a,code\n\tdc.b 1\n\torg $201\n\tcnop 2,8\n"),
    ok ("vasm-tos", "a branch from an org block to another segment",
        "\tsection b,data\n\tnop\nl3:\tnop\n\tsection a,code\n\tnop\n\torg $100\n\tbra l3\n"),
    ok ("vasm-tos", "a branch from an org block in the data to the text",
        "\tnop\nl3:\tnop\n\tsection b,data\n\tnop\n\torg $100\n\tbra l3\n\tbsr l3+2\n"),
    ok ("vasm-tos", "an operand is sized with the moved offset label",
        "\toffset\no5:\tds.b 3\no6:\tds.b 1\n\ttext\n\tmove.w o5(a0),d0\n\tnop\n\toffset 20\nq:\tds.b 1\n"),
    ok ("vasm-tos", "an operand is sized with an offset label moved to zero",
        "\toffset 20\no5:\tds.b 3\n\ttext\n\tmove.w o5(a0),d0\n\toffset 0\no6:\tds.b 3\n\ttext\n\tmove.w o6(a0),d0\n"),
    // Branches: sized from the word form, then from their own last size.
    ok ("vasm-bin", "a forward branch 126 bytes away is short",
        "\tbra l\n\tds.b 126\nl:\tnop\n"),
    ok ("vasm-bin", "a forward branch 128 bytes away is a word",
        "\tbra l\n\tds.b 128\nl:\tnop\n"),
    ok ("vasm-bin", "a backward branch to -128 is short",
        "l:\tnop\n\tds.b 124\n\tbra l\n"),
    ok ("vasm-bin", "a backward branch to -130 is a word",
        "l:\tnop\n\tds.b 126\n\tbra l\n"),
    ok ("vasm-bin", "bcc sizes like bra", "\tbeq l\n\tds.b 126\nl:\tnop\n\tbne l\n"),
    ok ("vasm-bin", "bcc to the next instruction is deleted", "\tbeq l\nl:\tnop\n"),
    ok ("vasm-bin", "bsr to the next instruction is a word", "\tbsr l\nl:\tnop\n"),
    ok ("vasm-bin", "a written bra.w is kept", "\tbra.w l\nl:\tnop\n\tbra.w l\n"),
    ok ("vasm-bin", "a written bra.s is kept", "\tbra.s l\n\tnop\nl:\tnop\n"),
    ok ("vasm-bin", "a branch shrinks once another brings it in range",
        "\tbra l\n\tbeq m\n\tds.b 122\nm:\tnop\nl:\tnop\n"),
    ok ("vasm-exe", "branches in a hunk", "\tsection c,code\n\tbra l\n\tbne l\nl:\tbra l\n"),
    // jmp and jsr to a label in their own section.
    ok ("vasm-exe", "jmp to a near label is bra.s", "\tsection c,code\n\tjmp l\n\tnop\nl:\tnop\n"),
    ok ("vasm-exe", "jsr to a near label is bsr.s", "\tsection c,code\n\tjsr l\n\trts\nl:\trts\n"),
    ok ("vasm-exe", "jmp to the next instruction is deleted", "\tsection c,code\n\tjmp l\nl:\tnop\n"),
    ok ("vasm-exe", "jsr to the next instruction is bsr.w", "\tsection c,code\n\tjsr l\nl:\tnop\n"),
    ok ("vasm-exe", "a backward jmp to -128 is bra.s",
        "\tsection c,code\nl:\tnop\n\tds.b 124\n\tjmp l\n"),
    ok ("vasm-exe", "a backward jmp to -130 is bra.w",
        "\tsection c,code\nl:\tnop\n\tds.b 126\n\tjmp l\n"),
    ok ("vasm-exe", "a forward jmp 124 bytes away is bra.s",
        "\tsection c,code\n\tjmp l\n\tds.b 124\nl:\tnop\n"),
    ok ("vasm-exe", "a forward jmp 126 bytes away is bra.w",
        "\tsection c,code\n\tjmp l\n\tds.b 126\nl:\tnop\n"),
    ok ("vasm-exe", "jmp to another section stays a jmp",
        "\tsection c,code\n\tjmp e\n\tjsr e\n\tsection d,code\ne:\tnop\n"),
    ok ("vasm-exe", "a written jmp size or (pc) is kept",
        "\tsection c,code\n\tjmp l.l\n\tjmp l(pc)\n\tjmp (a0)\nl:\tnop\n"),
    // Instructions.
    ok ("vasm-bin", "move.l #x,Dn is moveq in -128..127",
        "\tmove.l #127,d0\n\tmove.l #-128,d1\n\tmove.l #128,d2\n\tmove.l #-129,d3\n\tmove.l #$ffffffff,d4\n\tmove.w #1,d5\n\tmove.l #1,(a0)\n"),
    ok ("vasm-bin", "move.l of an even byte is moveq and add",
        "\tmove.l #200,d0\n\tmove.l #254,d1\n\tmove.l #255,d2\n\tmove.l #256,d3\n\tmove.l #-130,d4\n\tmove.l #-256,d5\n\tmove.l #-258,d6\n\tmove.l #201,d7\n"),
    ok ("vasm-bin", "move.l of a high word is moveq and swap",
        "\tmove.l #$10000,d0\n\tmove.l #$7f0000,d1\n\tmove.l #$800000,d2\n\tmove.l #$ff80ffff,d3\n\tmove.l #$fffeffff,d4\n\tmove.l #$ffff0000,d5\n\tmove.l #$12340000,d6\n"),
    ok ("vasm-bin", "moves into an address register",
        "\tmove.l #0,a0\n\tmovea.w #0,a1\n\tmove.l #$1234,a2\n\tmove.l #$8000,a3\n\tmovea.l #-1,a4\n\tmove.w #5,a5\n"),
    ok ("vasm-bin", "movem of address registers becomes move",
        "\tmovem.l (a0)+,a1\n\tmovem.l (a0)+,a1/a2\n\tmovem.l (a1)+,a1/a2\n\tmovem.w (a0),a3\n\tmovem.l d0,-(a7)\n\tmovem.l (a0)+,d1\n\tmovem.l 4(a0),a1/a2\n\tmovem.l (a0)+,a1-a3\n\tmovem.l (a1)+,a1\n"),
    ok ("vasm-bin", "clr.l Dn is moveq #0", "\tclr.l d3\n\tclr.w d3\n\tclr.l (a0)\n"),
    ok ("vasm-bin", "and of every bit at its size is tst",
        "\tandi.b #$ff,d0\n\tandi.b #-1,d0\n\tand.w #$ffff,d1\n\tandi.l #$ffffffff,(a0)\n\tandi.l #-1,d2\n\tand.w #0,d3\n\tandi.w #$ff,d4\n"),
    ok ("vasm-bin", "or, ori and eori of zero are tst",
        "\tor.w #0,d0\n\tori.b #0,(a0)\n\teori.l #0,d1\n\teor.w #0,d2\n\tori #0,ccr\n"),
    ok ("vasm-bin", "eori of every bit is not",
        "\teori.b #$ff,d0\n\teori.w #-1,d1\n\teori.l #$ffffffff,d2\n\teori.b #-1,(a0)\n\teor.w #$ffff,d3\n\teori.w #$fffe,d4\n"),
    ok ("vasm-bin", "add and sub of an immediate",
        "\tadd.w #1,d0\n\tadd.l #8,(a0)\n\tsub.b #8,d1\n\tadd.w #9,d2\n\tadd.w #0,d3\n\taddi.w #1,d4\n\tsubi.l #3,(a1)\n"),
    ok ("vasm-bin", "adda and suba of an immediate",
        "\tadda.w #0,a0\n\tsuba.l #0,a1\n\tadda.w #-3,a2\n\tsuba.w #-5,a3\n\tadda.l #$7fff,a4\n\tadda.l #$8000,a5\n\tsuba.w #$8000,a6\n\tadd.w #4,a0\n\tsub.l #8,a1\n"),
    ok ("vasm-bin", "lea of a register's own address",
        "\tlea (a0),a0\n\tlea 0(a1),a1\n\tlea 4(a2),a2\n\tlea -8(a3),a3\n\tlea 9(a4),a4\n\tlea 4(a2),a3\n\tlea 0,a5\n"),
    ok ("vasm-bin", "lea past 16 bits is movea and adda",
        "\tlea 70000(a0),a1\n\tlea 70000(a0),a0\n\tlea -40000(a2),a3\n"),
    ok ("vasm-bin", "cmp of zero is tst except into An",
        "\tcmp.w #0,d0\n\tcmpi.b #0,(a0)\n\tcmp.l #0,a1\n\tcmpa.w #0,a2\n\tcmp.l #5,a3\n\tcmpa.l #$12345,a4\n"),
    ok ("vasm-bin", "asl #1 is add",
        "\tasl.w #1,d0\n\tasl.l #1,d1\n\tasl.b #2,d2\n\tlsl.w #1,d3\n\tasl.w d1,d4\n\tasl (a0)\n"),
    ok ("vasm-bin", "a zero displacement is dropped",
        "\tmove.w 0(a0),d0\n\tmove.w (0,a1),d1\n\tmove.w d0,0(a2,d1.w)\n\tmovep.w 0(a0),d0\n"),
    ok ("vasm-bin", "forward equ immediates are optimised",
        "\tadd.l #N,d0\n\tmove.l #N,d1\n\tlea N(a0),a0\nN equ 4\n"),
    // `*` in data: each `dc` item's own address, and one for all of a `dcb`.
    ok ("vasm-bin", "dc reads * at each item and dcb at its start",
        "\tnop\n\tdc.l *\n\tdc.w *,*\n\tdcb.w 2,*\n\tdc.b *-1,*\n"),
    ok ("vasm-exe", "dc.l * is relocated", "\tsection c,code\n\tnop\n\tdc.l *\n"),
    // Every copy of a `dcb.l` of a label is relocated, last copy first.
    ok ("vasm-exe", "each copy of a dcb.l of a label is relocated",
        "\tsection c,code\n\tnop\n\tdcb.l 3,b\n\tdc.l b,v,b\n\tdcb.l 1,s\ns:\trts\n\tsection d,bss\nv:\tds.l 1\nb:\tds.l 1\n"),
    ok ("vasm-exe", "dc.w of a label is refused", "\tsection c,code\ns:\tdc.w s\n"),
    ok ("vasm-exe", "dc.b of a label is refused", "\tsection c,code\ns:\tdc.b s\n"),
    ok ("vasm-exe", "dcb.w of a label is refused", "\tsection c,code\ns:\tdcb.w 2,s\n"),
    // The difference of two labels in one hunk is a number, and fits anywhere.
    ok ("vasm-exe", "a label difference in a word field is not relocated",
        "\tsection c,code\ns:\tmove.w #e-s,d0\n\tdc.w e-s\n\tdc.b e-s,0\ne:\trts\n"),

    // ---- ca65-816 / 65816 ---------------------------------------------------
    ok ("ca65-816", "imm / dp / long",   " lda #$12\n lda $12\n lda $123456\n"),
    ok ("ca65-816", "[dp] / [dp],y / ,s"," lda [$12]\n lda [$12],y\n lda $12,s\n"),
    ok ("ca65-816", "jml / jsl / rep",   " jml $123456\n jsl $123456\n rep #$30\n"),
    ok ("ca65-816", "mvn / pei / bank ^", " mvn $01,$02\n pei ($12)\n lda #^$123456\n"),
    ok ("ca65-816", "operator &",        " lda #7&3\n"),
    ok ("ca65-816", "operator |",        " lda #1|2\n"),
    ok ("ca65-816", "operator <<",       " lda #1<<3\n"),
    ok ("ca65-816", "operator ^ (xor)",  " lda #5^1\n"),
    ok ("ca65-816", "instruction rtl",   " rtl\n"),
    ok ("ca65-816", "directive .dword",  " .dword $12345678\n"),
    ok ("ca65-816", "directive .dbyt",   " .dbyt $1234\n"),
    ok ("ca65-816", "directive .asciiz", " .asciiz \"hi\"\n"),
];

#[test]
#[ignore = "needs pasmo and sjasmplus; run with --ignored"]
fn word_bitwise_spellings_stay_dialect_specific() {
    assert!(
        have("pasmo") && have("sjasmplus"),
        "both reference tools are required"
    );
    let tmp = support::scratch::dir("word-bitwise-rejections");
    let mut recorder = support::verdicts::Recorder::new();
    for (dialect, source) in [
        ("pasmonext", " dw 1 ^ 2\n"),
        ("pasmonext", " dw 1 EOR 2\n"),
        ("sjasmplus", " dw 1 xOr 2\n"),
        ("sjasmplus", " dw nOt 1\n"),
        ("sjasmplus", " dw 1 sHl 2\n"),
    ] {
        let src = tmp.join("ref.asm");
        let out = tmp.join("ref.bin");
        fs::write(&src, source).expect("write probe");
        let reference_tool = tool(dialect);
        let mut command = Command::new(reference_tool);
        if dialect == "pasmonext" {
            command.arg("--bin").arg(&src).arg(&out);
        } else {
            command
                .arg("--nologo")
                .arg(format!("--raw={}", out.display()))
                .arg(&src);
        }
        let result = support::run::output(&mut command, source).expect("run reference");
        assert!(!result.status.success(), "{dialect} accepted {source}");
        assert!(
            ours(dialect, source).is_none(),
            "we accepted {dialect}: {source}"
        );
        recorder.record(
            support::verdicts::CaseRef {
                suite: Suite::Probe,
                cpu: "Z80",
                tool: reference_tool,
                dialect,
                case: "bitwise operator dialect rejection".to_owned(),
                source,
            },
            verdict_corpus::Outcome::Rejected {
                diagnostic: String::from_utf8_lossy(&result.stderr)
                    .lines()
                    .filter(|line| line.contains("ERROR") || line.contains("error:"))
                    .collect::<Vec<_>>()
                    .join("\n")
                    .replace(tmp.to_string_lossy().as_ref(), "<scratch>"),
            },
        );
    }
    recorder.flush().expect("record reference rejections");
}

#[test]
#[ignore = "needs the reference assemblers; run with --ignored"]
fn source_matches_reference() {
    let tmp = support::scratch::dir("differential");

    let mut regressions: Vec<String> = Vec::new();
    let mut fixed: Vec<String> = Vec::new();
    let mut checked = 0usize;
    let mut skipped_tools: Vec<&str> = Vec::new();
    // Probes the reference now refuses while we still accept them: reported,
    // not failed, so a tool update's behaviour change reaches review through
    // the growth diff instead of stopping growth before it opens one.
    let mut now_rejected: Vec<String> = Vec::new();
    let mut recorder = support::verdicts::Recorder::new();

    for p in probes() {
        let bin = tool(p.dialect);
        if !have(bin) {
            if !skipped_tools.contains(&bin) {
                skipped_tools.push(bin);
            }
            continue;
        }
        // Reference is the arbiter. A rejection is out of scope for the "we
        // must accept it too" check, but it is still an answer: it is
        // recorded, so growth shows a form moving from bytes to rejected
        // instead of silently pruning the old verdict.
        let reference = match reference(&tmp, p.dialect, p.body) {
            RefResult::Accepted(bytes) => bytes,
            RefResult::Rejected(diagnostic) => {
                recorder.record(
                    support::verdicts::CaseRef {
                        suite: Suite::Probe,
                        cpu: probe_cpu(p.dialect),
                        tool: bin,
                        dialect: p.dialect,
                        case: p.note.to_string(),
                        source: p.body,
                    },
                    verdict_corpus::Outcome::Rejected { diagnostic },
                );
                if ours(p.dialect, p.body).is_some() {
                    now_rejected.push(format!("[{}] {}", p.dialect, p.note));
                }
                continue;
            }
            RefResult::NoVerdict => continue,
        };
        checked += 1;
        recorder.record(
            support::verdicts::CaseRef {
                suite: Suite::Probe,
                cpu: probe_cpu(p.dialect),
                tool: bin,
                dialect: p.dialect,
                case: p.note.to_string(),
                source: p.body,
            },
            match p.gap {
                // A tracked gap is a divergence, not a plain fact: the
                // reference accepts and we knowingly do not match. The issue
                // number is the join id, so the recorded half and the `gap(..)`
                // marker in this file stay tied to each other.
                Some(issue) => verdict_corpus::Outcome::Divergence {
                    divergence: format!("issue-{issue}"),
                    hex: verdict_corpus::encode_hex(&reference),
                },
                None => verdict_corpus::Outcome::Bytes {
                    hex: verdict_corpus::encode_hex(&reference),
                },
            },
        );
        let mine = ours(p.dialect, p.body);
        let matches = mine.as_deref() == Some(reference.as_slice());
        match p.gap {
            None if !matches => regressions.push(format!(
                "[{}] {}: reference accepts, we {}",
                p.dialect,
                p.note,
                match &mine {
                    Some(b) => format!("emit {b:02X?} vs ref {reference:02X?}"),
                    None => "reject it".into(),
                }
            )),
            Some(issue) if matches => fixed.push(format!("[{}] {} (#{issue})", p.dialect, p.note)),
            _ => {}
        }
    }

    let recorded = recorder.flush().expect("write the verdict corpus");
    for bin in &skipped_tools {
        eprintln!("SKIP: `{bin}` not on PATH");
    }
    eprintln!("recorded {recorded} new verdict(s)");
    for case in &now_rejected {
        eprintln!("NOTE: the reference now rejects, and we still accept: {case}");
    }
    eprintln!(
        "differential: {checked} reference-accepted snippets checked, \
         {} known gaps still open",
        probes().filter(|p| p.gap.is_some()).count()
    );

    assert!(
        regressions.is_empty(),
        "{} regression(s) — source the reference accepts that we no longer do:\n  {}",
        regressions.len(),
        regressions.join("\n  ")
    );
    assert!(
        fixed.is_empty(),
        "{} known gap(s) now pass — delete their `gap(...)` marker so the ledger stays honest:\n  {}",
        fixed.len(),
        fixed.join("\n  ")
    );
    assert!(
        checked > 0,
        "no snippets checked — no reference tools present?"
    );
}

// ===========================================================================
// U2/U3 — multi-file z80-family probes: the include and incbin mechanisms
// against the real tools. Each probe gets its own SUBDIRECTORY so stale files
// from other probes (or earlier runs) can never leak into resolution.
// ===========================================================================

/// One multi-file fixture: a root file plus its includes and binary assets,
/// assembled by both sides from a per-probe directory.
struct MultiProbe {
    /// `sjasmplus` | `pasmo` | `acme` | `ca65-816` | `ca65-huc6280` |
    /// `rgbasm` | `lwasm` — selects the reference tool and our entry point.
    dialect: &'static str,
    note: &'static str,
    /// `(file name, contents)`; the first entry is the root.
    files: &'static [(&'static str, &'static str)],
    /// `(file name, bytes)` — binary assets for the incbin probes (U3).
    binaries: &'static [(&'static str, &'static [u8])],
}

/// The 8-byte incbin probe asset (`10..17`), matching the U3 probe runs.
const ASSET: &[u8] = &[0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17];

const MULTI_PROBES: &[MultiProbe] = &[
    MultiProbe {
        dialect: "sjasmplus",
        binaries: &[],
        note: "two-file include + equ feeding bit/rst/ds (KTD1)",
        files: &[
            (
                "main.asm",
                "        org $8000\n        include \"defs.inc\"\n        bit BITNUM,a\n        rst RSTVEC\n        ds PAD\n        ld a,1\n",
            ),
            ("defs.inc", "BITNUM equ 5\nRSTVEC equ $18\nPAD equ 3\n"),
        ],
    },
    MultiProbe {
        dialect: "sjasmplus",
        binaries: &[],
        note: "three-deep nested include, code at every level",
        files: &[
            (
                "main.asm",
                "        org $8000\n        ld a,1\n        include \"a.inc\"\n        ld e,5\n",
            ),
            (
                "a.inc",
                "        ld b,2\n        include \"b.inc\"\n        ld d,4\n",
            ),
            ("b.inc", "        ld c,3\n"),
        ],
    },
    MultiProbe {
        dialect: "sjasmplus",
        binaries: &[],
        note: "locals scope across the include boundary, both directions",
        files: &[
            (
                "main.asm",
                "        org $8000\nstart:\n.here:  nop\n        include \"loc.inc\"\n        jr .after\n.after: nop\n",
            ),
            (
                "loc.inc",
                ".inloc: nop\n        jr .inloc\n        jr .here\n",
            ),
        ],
    },
    MultiProbe {
        dialect: "sjasmplus",
        binaries: &[],
        note: "same file included twice is processed twice",
        files: &[
            (
                "main.asm",
                "        org $8000\n        include \"body.inc\"\n        include \"body.inc\"\n",
            ),
            ("body.inc", "        nop\n"),
        ],
    },
    MultiProbe {
        dialect: "sjasmplus",
        binaries: &[],
        note: "global defined inside the include rescopes the includer's locals",
        files: &[
            (
                "main.asm",
                "        org $8000\nstart:  nop\n        include \"glob.inc\"\n.tail:  nop\n        jr .tail\n",
            ),
            ("glob.inc", "mid:    nop\n"),
        ],
    },
    // --- U3: incbin ---
    MultiProbe {
        dialect: "sjasmplus",
        binaries: &[("data.bin", ASSET)],
        note: "plain incbin inserts the whole asset between code (U3)",
        files: &[(
            "main.asm",
            "        org $8000\n        db $aa\n        incbin \"data.bin\"\n        db $bb\n",
        )],
    },
    MultiProbe {
        dialect: "sjasmplus",
        binaries: &[("data.bin", ASSET)],
        note: "incbin offset form skips into the asset (U3)",
        files: &[(
            "main.asm",
            "        org $8000\n        incbin \"data.bin\",2\n",
        )],
    },
    MultiProbe {
        dialect: "sjasmplus",
        binaries: &[("data.bin", ASSET)],
        note: "incbin offset+length form, args as equ-constant expressions (U3)",
        files: &[(
            "main.asm",
            "OFF equ 2\n        org $8000\n        incbin \"data.bin\",OFF,3\n",
        )],
    },
    MultiProbe {
        dialect: "sjasmplus",
        binaries: &[("data.bin", ASSET)],
        note: "incbin negative offset/length count from the end (U3)",
        files: &[(
            "main.asm",
            "        org $8000\n        incbin \"data.bin\",-4,2\n        incbin \"data.bin\",2,-3\n",
        )],
    },
    MultiProbe {
        dialect: "sjasmplus",
        binaries: &[("sprite.bin", ASSET)],
        note: "incbin inside an include resolves via the include machinery (U3)",
        files: &[
            (
                "main.asm",
                "        org $8000\n        include \"art.inc\"\n        db $bb\n",
            ),
            ("art.inc", "        incbin \"sprite.bin\",0,4\n"),
        ],
    },
    MultiProbe {
        dialect: "pasmonext",
        binaries: &[("data.bin", ASSET)],
        note: "pasmo's plain incbin inserts the whole asset (U3)",
        files: &[(
            "main.asm",
            "        org $8000\n        db $aa\n        incbin \"data.bin\"\n        db $bb\n",
        )],
    },
    // --- U8: conditional-guarded includes (KTD1) ---
    MultiProbe {
        dialect: "sjasmplus",
        binaries: &[],
        note: "untaken guarded include never loads — the target does not exist (U8, KTD1)",
        files: &[(
            "main.asm",
            "        org $8000\n        IF 0\n        include \"missing.inc\"\n        ENDIF\n        ld a,1\n",
        )],
    },
    MultiProbe {
        dialect: "sjasmplus",
        binaries: &[],
        note: "taken guarded include loads; its equ feeds a later form; DEFINEs thread both ways (U8)",
        files: &[
            (
                "main.asm",
                "        org $8000\n        DEFINE WANT\n        IF 1\n        include \"guard.inc\"\n        ENDIF\n        bit BITN,a\n        IFDEF FROMINC\n        ld b,1\n        ENDIF\n",
            ),
            (
                "guard.inc",
                "        IFDEF WANT\n        ld a,9\n        ENDIF\nBITN equ 5\n        DEFINE FROMINC\n",
            ),
        ],
    },
    MultiProbe {
        dialect: "sjasmplus",
        binaries: &[],
        note: "conditional wholly inside an include, condition from the includer's equ (U8)",
        files: &[
            (
                "main.asm",
                "        org $8000\nMODE equ 2\nstart:\n        include \"body.inc\"\n",
            ),
            (
                "body.inc",
                "        IF MODE = 2\n.here:  nop\n        jr .here\n        ELSE\n        ld a,0\n        ENDIF\n",
            ),
        ],
    },
    // --- U4: acme (`!src`/`!bin`) ---
    MultiProbe {
        dialect: "acme",
        binaries: &[],
        note: "nested !src, code at every level, include-defined symbol feeds zp/abs (U4)",
        files: &[
            (
                "main.a",
                "* = $1000\n        lda #1\n        !src \"a.a\"\n        lda ptr\n        sta addr\n",
            ),
            (
                "a.a",
                "        lda #2\n        !src \"b.a\"\n        lda #4\n",
            ),
            ("b.a", "        lda #3\nptr = $10\naddr = $0400\n"),
        ],
    },
    MultiProbe {
        dialect: "acme",
        binaries: &[("data.bin", ASSET)],
        note: "!bin size+skip window, empty size slot, and the zero-pad posture (U4)",
        files: &[(
            "main.a",
            "* = $1000\n!byte $aa\n!bin \"data.bin\", 3, 2\n!bin \"data.bin\", , 6\n!bin \"data.bin\", 12\n!byte $bb\n",
        )],
    },
    MultiProbe {
        dialect: "acme",
        binaries: &[],
        note: "anonymous labels resolve across the !src boundary, both directions (U4)",
        files: &[
            (
                "main.a",
                "* = $1000\n-       lda #1\n        jmp +\n        !src \"part.a\"\n        bne -\n",
            ),
            ("part.a", "+       lda #2\n        beq -\n"),
        ],
    },
    MultiProbe {
        dialect: "acme",
        binaries: &[],
        note: "conditional-guarded !src: untaken never loads (target absent), taken splices (U4)",
        files: &[
            (
                "main.a",
                "* = $1000\nDEMO = 1\n!ifdef NOPE {\n        !src \"missing.a\"\n}\n!ifdef DEMO {\n        !src \"demo.a\"\n}\n        lda #3\n",
            ),
            ("demo.a", "        lda #2\n"),
        ],
    },
    MultiProbe {
        dialect: "acme",
        binaries: &[],
        note: "label on an include-defined macro call survives for forward low/high-byte references",
        files: &[
            (
                "main.a",
                "* = $1234\n        lda #<handler\n        ldx #>handler\n        !src \"defs.a\"\nhandler +body\n",
            ),
            ("defs.a", "!macro body {\n        nop\n}\n"),
        ],
    },
    MultiProbe {
        dialect: "acme",
        binaries: &[],
        note: "standalone anonymous label survives capture inside an include-defined macro",
        files: &[
            ("main.a", "* = $1234\n!src \"defs.a\"\n+spin 2\n"),
            (
                "defs.a",
                "!macro spin .count {\n!for .i, .count {\n\t-\n        nop\n        bne -\n}\n}\n",
            ),
        ],
    },
    MultiProbe {
        dialect: "acme",
        binaries: &[],
        note: "repeated nested include-defined calls freshly scope indented dotted labels",
        files: &[
            ("main.a", "* = $1234\n!src \"defs.a\"\n+outer 2\n"),
            (
                "defs.a",
                "!macro inner {\n\t.again\n        nop\n        bne .again\n}\n!macro outer .count {\n!for .i, .count {\n        +inner\n}\n}\n",
            ),
        ],
    },
    MultiProbe {
        dialect: "acme",
        binaries: &[("data.bin", ASSET)],
        note: "labels on the !src and !bin lines bind at the include point / payload (U4)",
        files: &[
            (
                "main.a",
                "* = $1000\nhere    !src \"body.a\"\nart     !bin \"data.bin\", 2\n        !word here\n        !word art\n",
            ),
            ("body.a", "        lda #7\n"),
        ],
    },
    // --- U7: acme `!zone` × `!src` (zone state threads through includes) ---
    MultiProbe {
        dialect: "acme",
        binaries: &[],
        note: "zone state threads through !src: the include inherits the \
               includer's zone, and a !zone inside it persists after return (U7)",
        files: &[
            (
                "main.a",
                "* = $1000\n!zone one\n.x      lda #1\n        !src \"part.a\"\n        bne .y\n",
            ),
            ("part.a", "        beq .x\n!zone inc\n.y      lda #2\n"),
        ],
    },
    MultiProbe {
        dialect: "acme",
        binaries: &[],
        note: "a .local defined inside an include (no zone switch) is visible \
               to the includer after return — same zone (U7)",
        files: &[
            (
                "main.a",
                "* = $1000\n!zone one\n        lda #1\n        !src \"mid.a\"\n        bne .mid\n",
            ),
            ("mid.a", ".mid    lda #2\n"),
        ],
    },
    // --- U4: the ca65-flat family (`.include`/`.incbin`, 65816 + HuC6280) ---
    MultiProbe {
        dialect: "ca65-816",
        binaries: &[],
        note: "nested .include via a subdirectory; the ancestor-chain resolution; \
               .a16 + a symbol defined inside flow out to the includer (U4)",
        files: &[
            (
                "main.s",
                " lda #$11\n .include \"sub/mid.s\"\n lda #$34\n lda ptr\n",
            ),
            // From sub/mid.s, `shared.s` lives in the ROOT's directory — ca65
            // resolves it by walking the include chain's directories
            // (probe-pinned); so must we.
            ("sub/mid.s", " lda #$22\n .include \"shared.s\"\n"),
            ("shared.s", ".a16\nptr = $10\n lda #$12\n"),
        ],
    },
    MultiProbe {
        dialect: "ca65-816",
        binaries: &[("data.bin", ASSET)],
        note: ".incbin windows: plain, offset, offset+size, offset at EOF, \
               and ca65's negative-size-reads-to-EOF sentinel (U4)",
        files: &[(
            "main.s",
            " .byte $aa\n .incbin \"data.bin\"\n .incbin \"data.bin\", 2\n \
             .incbin \"data.bin\", 2, 3\n .incbin \"data.bin\", 8\n \
             .incbin \"data.bin\", 2, -2\n .byte $bb\n",
        )],
    },
    MultiProbe {
        dialect: "ca65-816",
        binaries: &[("data.bin", ASSET)],
        note: "labels on the .include/.incbin lines bind at the include point / payload (U4)",
        files: &[
            (
                "main.s",
                "here: .include \"body.s\"\nart: .incbin \"data.bin\", 2, 2\n \
                 .word here\n .word art\n",
            ),
            ("body.s", " lda #$07\n"),
        ],
    },
    MultiProbe {
        dialect: "ca65-nes",
        binaries: &[],
        note: "ca65 data and structure directives with no probe until now: \
               .dbyt is big-endian where .word is little, .dword is 32-bit \
               little, .asciiz appends the terminator, and .if/.repeat/.macro \
               (with .local) fold before layout",
        files: &[(
            "main.s",
            ".segment \"HEADER\"\n .byte \"NES\", $1A, 2, 1\n\
             .segment \"CODE\"\n\
             reset: .word $1234\n .dbyt $1234\n .dword $12345678\n\
             .asciiz \"hi\"\n\
             .if 1\n lda #1\n .else\n lda #2\n .endif\n\
             .if 0\n lda #3\n .endif\n\
             .repeat 3\n nop\n .endrepeat\n\
             .macro twice arg\n .local spin\nspin: lda #arg\n bne spin\n .endmacro\n\
             twice 7\n twice 8\n\
             .segment \"VECTORS\"\n .word 0, reset, 0\n",
        )],
    },
    MultiProbe {
        dialect: "ca65-huc6280",
        binaries: &[],
        note: "HuC6280 leg: the same data and macro surface as the NES leg, \
               reached through the flat ca65 path — .org, .word, .dbyt, \
               .dword, .asciiz, .res and a .macro",
        files: &[(
            "main.s",
            " .org $2000\n lda #$11\n .word $1234\n .dbyt $1234\n\
             .dword $12345678\n .asciiz \"hi\"\n .res 3\n .res 2,$ff\n\
             .macro ld2 a1, a2\n lda #a1\n ldx #a2\n .endmacro\n ld2 1,2\n",
        )],
    },
    MultiProbe {
        dialect: "ca65-huc6280",
        binaries: &[],
        note: "nested .include with HuC6280 extension ops; an include-defined \
               symbol feeds later zp selection (U4)",
        files: &[
            (
                "main.s",
                " lda #$11\n .include \"a.s\"\n lda ptr\n rmb0 $10\n",
            ),
            ("a.s", " sax\n .include \"b.s\"\n"),
            ("b.s", "ptr = $10\n tii $1000, $2000, $0010\n"),
        ],
    },
    MultiProbe {
        dialect: "ca65-huc6280",
        binaries: &[("data.bin", ASSET)],
        note: ".incbin offset/size and the negative-size sentinel on the HuC6280 leg (U4)",
        files: &[(
            "main.s",
            " .byte $aa\n .incbin \"data.bin\", 2, 3\n .incbin \"data.bin\", 6, -9\n .byte $bb\n",
        )],
    },
    // --- U4: rgbasm (`INCLUDE`/`INCBIN`, SM83) — assembled + linked, the
    // reference bytes compared as a prefix (rgblink zero-pads the ROM bank).
    MultiProbe {
        dialect: "rgbasm",
        binaries: &[],
        note: "nested INCLUDE; DEF constants defined inside feed the includer's \
               later bit/rst/ds (U4)",
        files: &[
            (
                "main.asm",
                "SECTION \"c\", ROM0[$0]\n ld a, 1\n INCLUDE \"a.inc\"\n bit BITNUM, a\n \
                 rst RSTVEC\n ds PAD\n ld b, 2\n",
            ),
            ("a.inc", "DEF BITNUM EQU 5\n INCLUDE \"b.inc\"\n ld d, 4\n"),
            ("b.inc", "DEF RSTVEC EQU $18\nDEF PAD EQU 3\n ld c, 3\n"),
        ],
    },
    MultiProbe {
        dialect: "rgbasm",
        binaries: &[("data.bin", ASSET)],
        note: "INCBIN windows: plain, offset, offset+length, offset at EOF, \
               length 0, and DEF-expression arguments (U4)",
        files: &[(
            "main.asm",
            "SECTION \"c\", ROM0[$0]\nDEF OFF EQU 2\n db $aa\n INCBIN \"data.bin\"\n \
             INCBIN \"data.bin\", 2\n INCBIN \"data.bin\", OFF, OFF+1\n \
             INCBIN \"data.bin\", 8\n INCBIN \"data.bin\", 0, 0\n db $bb\n",
        )],
    },
    MultiProbe {
        dialect: "rgbasm",
        binaries: &[],
        note: "locals scope across the INCLUDE boundary; a global inside \
               rescopes the includer's later locals (U4)",
        files: &[
            (
                "main.asm",
                "SECTION \"c\", ROM0[$0]\nstart:\n.here:\n nop\n INCLUDE \"loc.inc\"\n \
                 jr .here\n INCLUDE \"glob.inc\"\n.tail:\n nop\n jr .tail\n",
            ),
            ("loc.inc", ".inloc:\n nop\n jr .inloc\n"),
            ("glob.inc", "mid:\n nop\n"),
        ],
    },
    MultiProbe {
        dialect: "rgbasm",
        binaries: &[("data.bin", ASSET)],
        note: "labels on the INCLUDE and INCBIN lines bind at the include \
               point / payload start (U4)",
        files: &[
            (
                "main.asm",
                "SECTION \"c\", ROM0[$0]\nhere: INCLUDE \"body.inc\"\n\
                 art: INCBIN \"data.bin\", 2, 2\n dw here\n dw art\n",
            ),
            ("body.inc", " ld a, 7\n"),
        ],
    },
    // --- U4: lwasm (`include`/`use`/`includebin`, 6809) ---
    MultiProbe {
        dialect: "lwasm",
        binaries: &[],
        note: "nested include in both spellings (quoted include, bare use); an \
               equ defined inside feeds the includer's direct/extended choice (U4)",
        files: &[
            (
                "main.asm",
                "        lda #1\n        include \"a.inc\"\n        lda ptr\n        lda #5\n",
            ),
            (
                "a.inc",
                "        lda #2\n        use b.inc\n        lda #4\n",
            ),
            ("b.inc", "ptr     equ $20\n        lda #3\n"),
        ],
    },
    MultiProbe {
        dialect: "lwasm",
        binaries: &[("data.bin", ASSET)],
        note: "includebin windows: plain (quoted + bare), offset, offset+length, \
               offset at EOF, length 0, and the negative-offset-from-EOF forms (U4)",
        files: &[(
            "main.asm",
            "        fcb $aa\n        includebin \"data.bin\"\n        includebin data.bin,2\n\
             \x20       includebin \"data.bin\",2,3\n        includebin \"data.bin\",8\n\
             \x20       includebin \"data.bin\",2,0\n        includebin \"data.bin\",-4,2\n\
             \x20       includebin \"data.bin\",-2\n        fcb $bb\n",
        )],
    },
    MultiProbe {
        dialect: "lwasm",
        binaries: &[("data.bin", ASSET)],
        note: "labels on the include and includebin lines bind at the include \
               point / payload start (U4)",
        files: &[
            (
                "main.asm",
                "        org $1000\nhere    include \"body.inc\"\nart     includebin \"data.bin\",2,2\n\
                 \x20       fdb here\n        fdb art\n",
            ),
            ("body.inc", "        lda #7\n"),
        ],
    },
    // --- U5: the ca65-NES assemble+link path (`.include`/`.incbin` through
    // the Item::Native pipeline; ca65 + ld65 with the curriculum's fixed
    // nes.cfg, byte-comparing the whole .nes ROM). ---
    MultiProbe {
        dialect: "ca65-nes",
        binaries: &[],
        note: "NES program split across includes: PRG code + CHARS data in \
               separate files; zp symbol + include-defined constant thread \
               both directions; a .segment switch inside the include \
               persists (U5)",
        files: &[
            (
                "main.s",
                ".segment \"HEADER\"\n .byte \"NES\", $1A, 2, 1\n\
                 .segment \"ZEROPAGE\"\npos: .res 1\n\
                 .segment \"CODE\"\nreset: lda #SPEED\n .include \"prg.s\"\n .byte $77\n\
                 .segment \"VECTORS\"\n .word 0, reset, 0\n",
            ),
            (
                "prg.s",
                "SPEED = 3\n sta pos\nloop: jmp loop\n .include \"chars.s\"\n",
            ),
            ("chars.s", ".segment \"CHARS\"\n .byte $AA, $BB\n"),
        ],
    },
    MultiProbe {
        dialect: "ca65-nes",
        binaries: &[("tiles.chr", ASSET)],
        note: ".incbin of CHR data inside a CHARS-segment include: plain, \
               offset+size, and the negative-size sentinel, under the NES \
               link (U5)",
        files: &[
            (
                "main.s",
                ".segment \"CODE\"\nreset: lda #$01\n .include \"art.s\"\n\
                 .segment \"VECTORS\"\n .word 0, reset, 0\n",
            ),
            (
                "art.s",
                ".segment \"CHARS\"\n .incbin \"tiles.chr\"\n \
                 .incbin \"tiles.chr\", 2, 3\n .incbin \"tiles.chr\", 6, -9\n",
            ),
        ],
    },
    MultiProbe {
        dialect: "ca65-nes",
        binaries: &[],
        note: "`.defined` is positional: 0 above the definition and 1 below, \
               in a condition and in an operand alike, and `.def` is the same \
               function by a shorter name",
        files: &[(
            "main.s",
            ".segment \"HEADER\"\n .byte \"NES\", $1A, 2, 1\n\
             .segment \"CODE\"\n\
             reset: lda #.defined(LATER)\n\
             .if .defined(LATER)\n lda #$11\n .else\n lda #$22\n .endif\n\
             LATER = 7\n\
             lda #.defined(LATER)\n lda #.def(LATER)\n\
             .if .defined(LATER)\n lda #$33\n .else\n lda #$44\n .endif\n\
             .if .defined(NEVER)\n lda #$55\n .endif\n\
             .segment \"VECTORS\"\n .word 0, reset, 0\n",
        )],
    },
    MultiProbe {
        dialect: "ca65-nes",
        binaries: &[],
        note: "ca65 segment shorthands and the .pushseg/.popseg stack: \
               `.code`/`.zeropage`/`.bss` place as their spelled-out \
               segments, and a push/pop pair restores the segment the \
               reservation interrupted (U5)",
        files: &[(
            "main.s",
            ".segment \"HEADER\"\n .byte \"NES\", $1A, 2, 1\n\
             .zeropage\npos: .res 1\n\
             .bss\nbuf: .res 4\n\
             .code\nreset: lda pos\n\
             .pushseg\n.zeropage\ntmp: .res 1\n.popseg\n\
             sta buf\n stx tmp\n\
             .segment \"VECTORS\"\n .word 0, reset, 0\n",
        )],
    },
    MultiProbe {
        dialect: "ca65-nes",
        binaries: &[],
        note: "the visibility words emit nothing in the shapes that assemble: \
               `.export`/`.exportzp` over a name defined below, `.import` over \
               a name nothing defines or reads, `.global` either way, and \
               `.export k := 7` defining as it exports",
        files: &[(
            "main.s",
            ".segment \"HEADER\"\n .byte \"NES\", $1A, 2, 1\n\
             .segment \"ZEROPAGE\"\npos: .res 1\n\
             .segment \"CODE\"\n\
             .export reset, later\n .exportzp pos\n\
             .import nothing_reads_this\n .global reset\n .global never_defined\n\
             .export k := 7\n .autoimport +\n\
             reset: lda #k\nlater: sta pos\n\
             .segment \"VECTORS\"\n .word 0, reset, 0\n",
        )],
    },
    MultiProbe {
        dialect: "ca65-nes",
        binaries: &[],
        note: "`.out`, `.warning` and a passing or warning `.assert` emit \
               nothing: the bytes are the same with them present as without, \
               and both still assemble (an address-dependent assertion ca65 \
               defers to ld65, which we answer at the fused link)",
        files: &[(
            "main.s",
            ".segment \"HEADER\"\n .byte \"NES\", $1A, 2, 1\n\
             .segment \"CODE\"\n\
             .out \"building\"\n\
             .warning \"soft\", 5\n\
             reset: nop\n\
             .assert 1, error, \"never fires\"\n\
             .assert later = $8001, error, \"moved\"\n\
             .assert 0, warning, \"soft, assembles anyway\"\n\
             later: lda #$07\n\
             .segment \"VECTORS\"\n .word 0, reset, 0\n",
        )],
    },
    MultiProbe {
        dialect: "ca65-nes",
        binaries: &[],
        note: "anonymous and cheap labels resolve across the .include \
               boundary in evaluation order on the NES path (U5)",
        files: &[
            (
                "main.s",
                ".segment \"CODE\"\nreset: ldx #0\n: inx\n jmp :+\n\
                 .include \"part.s\"\n bne :-\n@tail: jmp @tail\n\
                 .segment \"VECTORS\"\n .word 0, reset, 0\n",
            ),
            ("part.s", ": nop\n@in: jmp @in\nmid: nop\n"),
        ],
    },
    // --- U4: the asl chips (`include`/`binclude`, asl + p2bin) — probed on
    // the 8080 (the family's debut chip), spot-checked on the TMS9900, and
    // the CP1610 for the decle-accounting case.
    MultiProbe {
        dialect: "8080",
        binaries: &[],
        note: "asl nested include, both spellings incl. the .inc extension \
               default; equ defined inside feeds rst selection + a later \
               immediate (U4; `ds` itself is out of probe scope — asl leaves \
               a gap p2bin fills with $FF, ours emits zeros, pre-existing)",
        files: &[
            (
                "main.asm",
                "\tcpu 8080\n\torg 0\n\tmvi a,1\n\tinclude \"a.inc\"\n\trst RSTVEC\n\tmvi c,PAD\n\tmvi e,5\n",
            ),
            (
                "a.inc",
                "RSTVEC equ 3\n\tmvi b,2\n\tinclude sub\n\tmvi d,4\n",
            ),
            ("sub.inc", "PAD equ 3\n\tmvi c,3\n"),
        ],
    },
    MultiProbe {
        dialect: "8080",
        binaries: &[("data.bin", ASSET)],
        note: "asl binclude windows: plain, offset, equ-fed offset+length, \
               offset at EOF, length 0, and the bare-name spelling (U4)",
        files: &[(
            "main.asm",
            "OFF equ 2\n\tcpu 8080\n\torg 0\n\tdb 0aah\n\tbinclude \"data.bin\"\n\tbinclude \"data.bin\",2\n\tbinclude data.bin,OFF,3\n\tbinclude \"data.bin\",8\n\tbinclude \"data.bin\",0,0\n\tdb 0bbh\n",
        )],
    },
    MultiProbe {
        dialect: "8080",
        binaries: &[("data.bin", ASSET)],
        note: "asl labels on the include and binclude lines bind at the \
               include point / payload start (U4)",
        files: &[
            (
                "main.asm",
                "\tcpu 8080\n\torg 0\nhere:\tinclude \"body.inc\"\nart:\tbinclude \"data.bin\",2,2\n\tlxi h,here\n\tlxi h,art\n",
            ),
            ("body.inc", "\tmvi a,7\n"),
        ],
    },
    MultiProbe {
        dialect: "tms9900",
        binaries: &[("data.bin", ASSET)],
        note: "asl family uniformity spot-check: nested include via a \
               subdirectory beats a root decoy (requester-dir resolution), \
               equ feeds the includer, binclude window (U4)",
        files: &[
            (
                "main.asm",
                "\tcpu TMS9900\n\torg 0\n\tinclude \"sub/mid.inc\"\n\tli r1,K\n\tbinclude \"data.bin\",2,3\n\tbyte 0bbh\n",
            ),
            ("sub/mid.inc", "\tinclude \"shared.inc\"\n"),
            ("sub/shared.inc", "K equ 42h\n\tbyte 11h\n"),
            // The decoy: if either side anchored at the root/cwd instead of
            // the requesting file's directory, the bytes would diverge.
            ("shared.inc", "K equ 99h\n\tbyte 99h\n"),
        ],
    },
    MultiProbe {
        dialect: "8080",
        binaries: &[],
        note: "asl 8080 `dw` — 16-bit little-endian data beside the `db` the \
               binclude probes already cover (`ds` stays out of probe scope: \
               asl leaves a gap p2bin fills with $FF where we emit zeros)",
        files: &[(
            "main.asm",
            "\tcpu 8080\n\torg 0\n\tdb 0aah\n\tdw 1234h\n\tdw 1,2\n\tdb 0bbh\n",
        )],
    },
    // #227: asl's CP-1600 `byte` takes a 16-bit operand and emits its two
    // bytes low-first, one byte per decle — so `byte x'1234'` is `0034 0012`
    // and `byte 1` is `0001 0000`. Probed by reading the listing's location
    // counter, which advances 2 per operand whatever the value.
    //
    // `binclude` differs, and that difference is asl's rather than ours: it
    // advances one decle per byte while p2bin lays the bytes down packed. Both
    // are probed here together so neither can be "fixed" into the other.
    MultiProbe {
        dialect: "cp1610",
        binaries: &[],
        note: "cp1610 byte accounting: each operand is two decles, low byte \
               then high, a `word` beside it is one decle, and a string or \
               character operand anywhere in the list silences the whole \
               statement — the numeric operands beside it do not survive \
               (#227)",
        files: &[(
            "main.asm",
            "\tcpu CP-1600\n\torg x'0000'\n\tbyte 1,2,3\n\tword x'1234'\n\
             \tbyte 4\n\tbyte x'1234'\n\tbyte x'FF'\n\tbyte x'100'\n\tbyte 0\n\
             \tbyte \"AB\"\n\tbyte 'A'\n\tbyte \"AB\",1\n\tbyte 1,'A'\n\
             \tword x'FFFF'\n",
        )],
    },
    MultiProbe {
        dialect: "cp1610",
        binaries: &[("odd3.bin", &[0x10, 0x11, 0x12]), ("data.bin", ASSET)],
        note: "cp1610 include + equ across the boundary, and binclude decle \
               accounting: an odd byte count and a byte-window, each one \
               decle per byte with the zero tail (U4)",
        files: &[
            (
                "main.asm",
                "\tcpu CP-1600\n\torg x'0000'\n\tinclude \"defs.inc\"\n\tmvii K,r0\n\tbinclude \"odd3.bin\"\nafter:\tword after\n\tbinclude \"data.bin\",2,3\n",
            ),
            // `x'AAAA'` rather than `0AAAAH`: strict CP-1600 asl takes its own
            // hex form and nothing else, and the `relaxed on` that used to buy
            // the Intel spelling is refused now (#214).
            ("defs.inc", "K equ 5\n\tword x'AAAA'\n"),
        ],
    },
    // --- U6: the vasm (68000) multipass path ---
    MultiProbe {
        dialect: "vasm",
        binaries: &[],
        note: "vasm two-file include + equ feeding the optimizer's \
               addq/lea/moveq selections (U6, KTD1)",
        files: &[
            (
                "main.s",
                "\tinclude \"defs.inc\"\n\tadd.l #N,d0\n\tadd.l #BIG,a0\n\tmoveq #N,d1\n\trts\n",
            ),
            ("defs.inc", "N equ 5\nBIG equ $1234\n"),
        ],
    },
    MultiProbe {
        dialect: "vasm",
        binaries: &[],
        note: "vasm three-deep nested include, code at every level; nested \
               resolution anchors at the root's directory — the sub/ decoy \
               would diverge if either side searched the requester's dir (U6)",
        files: &[
            (
                "main.s",
                "\tmoveq #1,d0\n\tinclude \"sub/mid.inc\"\n\tmoveq #5,d4\n",
            ),
            (
                "sub/mid.inc",
                "\tmoveq #2,d1\n\tinclude \"leaf.inc\"\n\tmoveq #4,d3\n",
            ),
            // Root-anchored resolution (probe-pinned): this copy wins…
            ("leaf.inc", "\tmoveq #3,d2\n"),
            // …over the requester-directory decoy.
            ("sub/leaf.inc", "\tmoveq #9,d2\n"),
        ],
    },
    MultiProbe {
        dialect: "vasm",
        binaries: &[],
        note: "vasm locals scope across the include boundary, both directions \
               (U6)",
        files: &[
            (
                "main.s",
                "start:\tnop\n\tinclude \"loc.inc\"\n.tail:\tnop\n\tbra.s .tail\n\tbra.s .here\n",
            ),
            ("loc.inc", ".here:\tnop\n\tbra.s .here\n"),
        ],
    },
    MultiProbe {
        dialect: "vasm",
        binaries: &[("data.bin", ASSET)],
        note: "vasm incbin windows: plain between data, offset, equ-fed \
               offset+length, offset at EOF, length 0 = rest of file, and \
               silent over-length truncation (U6)",
        files: &[(
            "main.s",
            "OFF equ 2\n\tdc.b $aa\n\tincbin \"data.bin\"\n\tincbin \"data.bin\",2\n\tincbin \"data.bin\",OFF,3\n\tincbin \"data.bin\",8\n\tincbin \"data.bin\",0,0\n\tincbin \"data.bin\",6,4\n\tdc.b $bb\n",
        )],
    },
    MultiProbe {
        dialect: "vasm",
        binaries: &[("sprite.bin", ASSET)],
        note: "vasm incbin inside an include resolves via the include \
               machinery, with labels on both directive lines (U6)",
        files: &[
            (
                "main.s",
                "here:\tinclude \"art.inc\"\n\tdc.w here\n\tdc.w art\n",
            ),
            ("art.inc", "art:\tincbin \"sprite.bin\",0,4\n"),
        ],
    },
    MultiProbe {
        dialect: "vasm-exe",
        binaries: &[("data.bin", ASSET)],
        note: "vasm hunk executable: a section switch inside an include \
               persists into the includer, and an incbin lands in that \
               section (U6; label-less so vasm emits no HUNK_SYMBOL)",
        files: &[
            (
                "main.s",
                "\tsection one,code\n\tmoveq #1,d0\n\tinclude \"sw.inc\"\n\tdc.b $02\n\tincbin \"data.bin\",2,3\n",
            ),
            ("sw.inc", "\tsection two,data\n\tdc.b $01\n"),
        ],
    },
    MultiProbe {
        dialect: "vasm-exe",
        binaries: &[],
        note: "vasm `align` states an exponent, not a boundary: `align 2` is \
               a four-byte boundary, zero-filled, and folds an equ constant. \
               Already-aligned pads nothing, and the even-pad an instruction \
               takes anyway is subsumed by a wider one",
        files: &[(
            "main.s",
            "N equ 2\n\tsection code,code\n\tdc.b 1\n\talign 0\n\tdc.b 2\n\
             \talign 1\n\tdc.b 3\n\talign N\n\tdc.b 4\n\talign 3\n\
             \tmoveq #1,d0\n\tdc.b 5,6,7,8\n\talign 2\n\tdc.b 9\n",
        )],
    },
    MultiProbe {
        dialect: "ca65-nes",
        binaries: &[],
        note: "the nine conditional heads beyond .if/.ifdef/.ifndef: \
               .ifblank asks whether anything follows it, .ifconst whether \
               the expression is a constant (a label is not, a same-segment \
               difference above the line is, a forward one is not), and the \
               .ifpNN family which CPU this is",
        files: &[(
            "main.s",
            ".segment \"HEADER\"\n .byte \"NES\", $1A, 2, 1\n\
             .code\nV = 5\n\
             .ifblank\n .byte $11\n .else\n .byte $22\n .endif\n\
             .ifblank x\n .byte $11\n .else\n .byte $22\n .endif\n\
             .ifnblank\n .byte $11\n .else\n .byte $22\n .endif\n\
             .ifconst 1+1\n .byte $33\n .endif\n\
             .ifconst V*2\n .byte $34\n .endif\n\
             .ifnconst 1\n .byte $ee\n .else\n .byte $35\n .endif\n\
             LA:\nLB:\n .ifconst LB-LA\n .byte $36\n .else\n .byte $ee\n .endif\n\
             .ifconst LA\n .byte $ee\n .else\n .byte $37\n .endif\n\
             .ifconst LA*2\n .byte $ee\n .else\n .byte $38\n .endif\n\
             .ifconst LC-LA\n .byte $ee\n .else\n .byte $39\n .endif\n\
             LC:\n .ifp02\n .byte $44\n .endif\n\
             .ifp816\n .byte $ee\n .else\n .byte $45\n .endif\n\
             .ifpc02\n .byte $ee\n .else\n .byte $46\n .endif\n\
             .ifpsc02\n .byte $ee\n .else\n .byte $47\n .endif\n\
             .ifp4510\n .byte $ee\n .else\n .byte $48\n .endif\n\
             .segment \"VECTORS\"\n .word 0, LA, 0\n",
        )],
    },
    // `.proc`/`.scope`: what NES source is actually written in. The rules here
    // are ca65 V2.18's own, probed: `.proc name` defines `name` and opens a
    // scope, `.scope` opens one and defines nothing, a name inside is reached
    // from outside as `scope::name`, lookup walks outward, `::name` is the top
    // level from anywhere, and cheap locals belong to the scope they are in.
    MultiProbe {
        dialect: "ca65-nes",
        binaries: &[],
        note: "scopes: .proc defines its name and opens one, .scope only opens \
               one, names inside are reached as scope::name, lookup walks \
               outward, :: is the top level, and @cheap locals do not collide",
        files: &[(
            "main.s",
            ".segment \"HEADER\"\n .byte \"NES\", $1A, 2, 1\n\
             .code\n\
             v = $11\n\
             .proc one\n\
             v = $22\n\
             inner: nop\n\
             @l: nop\n\
             bne @l\n\
             .byte v, ::v\n\
             .endproc\n\
             .proc two\n\
             inner: nop\n\
             @l: nop\n\
             bne @l\n\
             .byte one::v\n\
             .endproc\n\
             .scope outer\n\
             w = $33\n\
             .scope nested\n\
             .byte w\n\
             deep: nop\n\
             .endscope\n\
             .word nested::deep\n\
             .endscope\n\
             after: nop\n\
             .word one, two, one::inner, two::inner, outer::nested::deep, after\n\
             .byte outer::w\n\
             .segment \"VECTORS\"\n .word 0, one, 0\n",
        )],
    },
    // The words that address the listing and the object file rather than the
    // program: present or absent, the bytes are the same.
    MultiProbe {
        dialect: "ca65-nes",
        binaries: &[],
        note: "listing and object-metadata words emit nothing: .list, \
               .listbytes, .pagelen(gth), .debuginfo, .dbg, .fileopt/.fopt",
        files: &[(
            "main.s",
            ".segment \"HEADER\"\n .byte \"NES\", $1A, 2, 1\n\
             .code\n\
             .debuginfo on\n .fileopt comment, \"probe\"\n .fopt author, \"probe\"\n\
             .list on\n .byte $11\n .list off\n .byte $22\n\
             .listbytes 4\n .pagelen 60\n .pagelength 60\n .dbg line\n\
             .byte $33\n\
             .segment \"VECTORS\"\n .word 0, 0, 0\n",
        )],
    },
    // The record types: a compile-time layout, its names scoped under the
    // record, and `.tag` allocating one instance's worth of space.
    MultiProbe {
        dialect: "ca65-nes",
        binaries: &[],
        note: "records: .struct field offsets and .sizeof, .res and counted \
               fields, .union laying every member at zero, .enum counting on \
               from an explicit value, a record nested in a record allocating \
               its size, and .tag reserving an instance",
        files: &[(
            "main.s",
            ".segment \"HEADER\"\n .byte \"NES\", $1A, 2, 1\n\
             .code\n\
             .struct Point\npx .byte\npy .byte\npw .word\n.endstruct\n\
             .struct Buf\nblen .byte 3\nbdata .res 8\nbw .word 2\n.endstruct\n\
             .union U\nua .byte\nub .word\n.endunion\n\
             .enum Colours\nred\ngreen\nblue = 10\nwhite\n.endenum\n\
             .struct Outer\noa .byte\n.struct Inner\nia .word\n.endstruct\n\
             ob .byte\noi .tag Point\n.endstruct\n\
             .byte Point::px, Point::py, Point::pw, .sizeof(Point)\n\
             .byte Buf::blen, Buf::bdata, Buf::bw, .sizeof(Buf)\n\
             .byte U::ua, U::ub, .sizeof(U)\n\
             .byte Colours::red, Colours::green, Colours::blue, Colours::white\n\
             .byte Outer::oa, Outer::ob, Outer::oi, .sizeof(Outer)\n\
             .byte .sizeof(Outer::Inner), .sizeof(Outer::oi)\n\
             p: .tag Point\n\
             q: .tag Point\n\
             .word p, q, p + Point::pw\n\
             .segment \"VECTORS\"\n .word 0, 0, 0\n",
        )],
    },
    // The processor words a NES header opens with. Naming the processor this
    // leg already assembles changes nothing at all.
    MultiProbe {
        dialect: "ca65-nes",
        binaries: &[],
        note: ".setcpu \"6502\", .p02, .smart and the .pushcpu/.popcpu pair \
               emit nothing when the processor named is the one being assembled",
        files: &[(
            "main.s",
            ".segment \"HEADER\"\n .byte \"NES\", $1A, 2, 1\n\
             .setcpu \"6502\"\n .smart on\n\
             .code\n .p02\n lda #1\n .pushcpu\n .setcpu \"6502\"\n ldx #2\n\
             .popcpu\n ldy #3\n .smart off\n rts\n\
             .segment \"VECTORS\"\n .word 0, 0, 0\n",
        )],
    },
    // `.ref`/`.referenced` and the two conditional heads over them: has this
    // name been *used* above the line, which is a different question from
    // `.defined` and answered from a different record.
    MultiProbe {
        dialect: "ca65-nes",
        binaries: &[],
        note: ".ref/.referenced answer whether a name was used above the line, \
               .ifref/.ifnref branch on it, and a use inside a dead branch \
               does not count",
        files: &[(
            "main.s",
            ".segment \"HEADER\"\n .byte \"NES\", $1A, 2, 1\n\
             .code\n\
             L: nop\n .byte .ref(L)\n .word L\n .byte .ref(L), .referenced(L)\n\
             .ifref L\n .byte $11\n .else\n .byte $22\n .endif\n\
             .ifnref ZZ\n .byte $33\n .else\n .byte $44\n .endif\n\
             .if 0\n .word M\n .endif\n\
             M: nop\n .byte .ref(M)\n\
             .word M\n .byte .ref(M)\n\
             .segment \"VECTORS\"\n .word 0, 0, 0\n",
        )],
    },
    // `.org` names an address without moving the output, `.reloc` gives it
    // back, and `.end` stops the assembler reading.
    MultiProbe {
        dialect: "ca65-nes",
        binaries: &[],
        note: ".org moves the address and not the bytes, .reloc returns to the \
               segment's own addressing, and .end stops the read",
        files: &[(
            "main.s",
            ".segment \"HEADER\"\n .byte \"NES\", $1A, 2, 1\n\
             .code\n .byte $11\n\
             .org $2000\n\
             L: .byte $22\n .word L\n .word *\n\
             .org $3000\n N: .byte $44\n .word N\n\
             .reloc\n\
             M: .byte $33\n .word M\n\
             .segment \"VECTORS\"\n .word 0, 0, 0\n\
             .end\n\
             this line is never read and would not parse\n",
        )],
    },
    MultiProbe {
        dialect: "ca65-nes",
        binaries: &[],
        note: "ca65 `.align` pads within the segment, not to an absolute \
               address — `.align 3` in CODE (based at $8000, not a multiple \
               of 3) lands at segment offset 3. The boundary need not be a \
               power of two, takes an optional fill, and a label on the \
               directive line binds *before* the pad",
        files: &[(
            "main.s",
            ".segment \"HEADER\"\n .byte \"NES\", $1A, 2, 1\n\
             .code\nreset: .byte 1\n\
             here: .align 3\n .byte 2\n\
             .align 4, $ff\n .byte 3\n\
             .byte 4,5,6,7\n .align 4\n .byte 8\n\
             .segment \"VECTORS\"\n .word here, reset, 0\n",
        )],
    },
    MultiProbe {
        dialect: "vasm-exe",
        binaries: &[],
        note: "the longword a code hunk is padded out to: two bytes short \
               takes a NOP, one or three short take zeros (there is no room \
               for a whole instruction word), and the choice is made from the \
               length as it stands",
        files: &[(
            "main.s",
            "\tsection code,code\n\tdc.b $aa\n\
             \tsection two,code\n\tdc.b $aa,$bb\n\
             \tsection three,code\n\tdc.b $aa,$bb,$cc\n\
             \tsection four,code\n\tdc.b $aa,$bb,$cc,$dd\n\
             \tsection d,data\n\tdc.b $aa,$bb\n",
        )],
    },
    MultiProbe {
        dialect: "vasm-exe",
        binaries: &[],
        note: "vasm section shorthands: each opens a section of its own kind, \
               and the `_c`/`_f` suffix carries the memory flag into the \
               hunk header",
        files: &[(
            "main.s",
            "\tcode\n\tmoveq #1,d0\n\tdata\n\tdc.w $1234\n\tbss\n\tds.w 4\n\
             \tcode_c\n\tmoveq #2,d0\n\tdata_f\n\tdc.w $5678\n",
        )],
    },
];

/// The `ca65-nes` probes the walk does not link as ld65 does yet, by how
/// each note starts, with what each needs (the walk's plan, step 6e).
const WALK_NOT_YET: &[&str] = &[];

#[test]
#[ignore = "needs sjasmplus + pasmo + acme + ca65/ld65 + rgbasm/rgblink + lwasm; run with --ignored"]
fn multi_file_source_matches_reference() {
    let base = support::scratch::dir("differential-multi");
    let mut failures: Vec<String> = Vec::new();
    let mut checked = 0usize;
    for (i, p) in MULTI_PROBES.iter().enumerate() {
        if !have(tool(p.dialect)) {
            eprintln!("SKIP: `{}` not on PATH", tool(p.dialect));
            continue;
        }
        // The rgbasm arm links with rgblink (RGBDS ships them together).
        if tool(p.dialect) == "rgbasm" && !have("rgblink") {
            eprintln!("SKIP: `rgblink` not on PATH");
            continue;
        }
        // The asl arms convert the `.p` object with p2bin (shipped together).
        if tool(p.dialect) == "asl" && !have("p2bin") {
            eprintln!("SKIP: `p2bin` not on PATH");
            continue;
        }
        // A per-probe subdirectory, wiped before use, so resolution can never
        // pick up a stale file from another probe.
        let dir = base.join(format!("probe-{i}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("probe dir");
        for (name, contents) in p.files {
            let path = dir.join(name);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("fixture parent dir");
            }
            fs::write(path, contents).expect("write fixture");
        }
        for (name, bytes) in p.binaries {
            fs::write(dir.join(name), bytes).expect("write binary fixture");
        }
        let (root, _) = p.files[0];
        let out = dir.join("ref.bin");
        // A dialect's reference run is one or more commands (the ca65-flat
        // family assembles then links), all from the probe dir.
        let commands: Vec<Command> = match p.dialect {
            "sjasmplus" => {
                let mut c = Command::new("sjasmplus");
                c.arg("--nologo")
                    .arg(format!("--raw={}", out.display()))
                    .arg(root);
                vec![c]
            }
            "pasmonext" => {
                let mut c = Command::new("pasmo");
                c.arg(root).arg(&out);
                vec![c]
            }
            // rgbasm assembles to an object; rgblink emits the ROM (the same
            // recipe as the SM83 conformance sweep).
            "rgbasm" => {
                let obj = dir.join("ref.o");
                let mut a = Command::new("rgbasm");
                a.arg("-o").arg(&obj).arg(root);
                let mut l = Command::new("rgblink");
                l.arg("-o").arg(&out).arg(&obj);
                vec![a, l]
            }
            "lwasm" => {
                let mut c = Command::new("lwasm");
                c.args(["--6809", "--raw", "-o"]).arg(&out).arg(root);
                vec![c]
            }
            // vasm runs from the probe dir, so its cwd-anchored resolution and
            // our root-input anchor agree (the cwd *is* the root's directory;
            // the nested-decoy probe proves neither side searches the
            // requester's). Flat = `-Fbin` (optimizer on, our entry's match);
            // exe = `-Fhunkexe -kick1hunks`, the curriculum recipe.
            "vasm" => {
                let mut c = Command::new("vasmm68k_mot");
                c.args(["-Fbin", "-quiet", "-o"]).arg(&out).arg(root);
                vec![c]
            }
            "vasm-exe" => {
                let mut c = Command::new("vasmm68k_mot");
                c.args(["-Fhunkexe", "-kick1hunks", "-quiet", "-o"])
                    .arg(&out)
                    .arg(root);
                vec![c]
            }
            // acme runs from the probe dir, so its cwd-anchored `!src`/`!bin`
            // resolution and our requesting-file-first order agree (the probe
            // fixtures are flat by design; the order divergence is documented
            // in the acme skin).
            "acme" => {
                let mut c = Command::new("acme");
                c.args(["-f", "plain", "-o"]).arg(&out).arg(root);
                vec![c]
            }
            // The NES path: ca65 + ld65 with the curriculum's fixed nes.cfg
            // (the recipe the ca65 curriculum leg uses), emitting a .nes ROM
            // that is byte-compared whole.
            "ca65-nes" => {
                let cfg = dir.join("nes.cfg");
                fs::write(
                    &cfg,
                    "MEMORY {\n\
                     \x20   ZP:     start = $00,    size = $100,   type = rw, file = \"\";\n\
                     \x20   OAM:    start = $0200,  size = $100,   type = rw, file = \"\";\n\
                     \x20   RAM:    start = $0300,  size = $500,   type = rw, file = \"\";\n\
                     \x20   HEADER: start = $0,     size = $10,    type = ro, file = %O, fill = yes;\n\
                     \x20   PRG:    start = $8000,  size = $8000,  type = ro, file = %O, fill = yes;\n\
                     \x20   CHR:    start = $0,     size = $2000,  type = ro, file = %O, fill = yes;\n\
                     }\n\
                     SEGMENTS {\n\
                     \x20   ZEROPAGE: load = ZP,     type = zp;\n\
                     \x20   OAM:      load = OAM,    type = bss;\n\
                     \x20   BSS:      load = RAM,    type = bss;\n\
                     \x20   HEADER:   load = HEADER, type = ro;\n\
                     \x20   CODE:     load = PRG,    type = ro,  start = $8000;\n\
                     \x20   VECTORS:  load = PRG,    type = ro,  start = $FFFA;\n\
                     \x20   CHARS:    load = CHR,    type = ro;\n\
                     }\n",
                )
                .expect("write nes.cfg");
                let obj = dir.join("ref.o");
                let mut a = Command::new("ca65");
                a.arg(root).arg("-o").arg(&obj);
                let mut l = Command::new("ld65");
                l.arg("-C").arg(&cfg).arg(&obj).arg("-o").arg(&out);
                vec![a, l]
            }
            // The ca65-flat family: assemble with the target CPU, link flat
            // at $0000 (the same recipe as the single-file ca65-816 arm).
            "ca65-816" | "ca65-huc6280" => {
                let cfg = dir.join("flat.cfg");
                fs::write(
                    &cfg,
                    "MEMORY { MAIN: start=$0000, size=$10000, fill=no, file=%O; }\n\
                     SEGMENTS { CODE: load=MAIN, type=ro; }\n",
                )
                .expect("write linker cfg");
                let cpu = if p.dialect == "ca65-816" {
                    "65816"
                } else {
                    "huc6280"
                };
                let obj = dir.join("ref.o");
                let mut a = Command::new("ca65");
                a.args(["--cpu", cpu]).arg(root).arg("-o").arg(&obj);
                let mut l = Command::new("ld65");
                l.arg("-C").arg(&cfg).arg(&obj).arg("-o").arg(&out);
                vec![a, l]
            }
            // The asl chips: assemble to a `.p` object, convert with p2bin
            // (the same recipe as the conformance sweeps). The root carries
            // its own `cpu`/`org` header, which our dialects ignore/share.
            "8080" | "tms9900" | "cp1610" => {
                let obj = dir.join("ref.p");
                let mut a = Command::new("asl");
                a.arg("-q").arg(root).arg("-o").arg(&obj);
                let mut b = Command::new("p2bin");
                b.arg(&obj).arg(&out);
                vec![a, b]
            }
            other => panic!("no multi-file runner for dialect `{other}`"),
        };
        let mut reference_failed = None;
        for mut c in commands {
            let run =
                support::run::output(c.current_dir(&dir), &dir.join(root).display().to_string())
                    .expect("run the reference tool");
            if !run.status.success() {
                reference_failed = Some(String::from_utf8_lossy(&run.stderr).into_owned());
                break;
            }
        }
        if let Some(stderr) = reference_failed {
            failures.push(format!(
                "{}: {} rejected the fixture: {stderr}",
                p.note, p.dialect
            ));
            continue;
        }
        let reference = fs::read(&out).expect("reference bytes");

        let root_path = dir.join(root);
        let source = fs::read_to_string(&root_path).expect("read root");
        let loader = asm198x::source::FsLoader::new(&dir, Vec::new());
        let entry = match p.dialect {
            "sjasmplus" => asm198x::assemble_sjasmplus_files,
            "pasmonext" => asm198x::assemble_pasmo_files,
            "acme" => asm198x::assemble_acme_files,
            "ca65-816" => asm198x::assemble_ca65_816_files,
            "ca65-huc6280" => asm198x::assemble_ca65_huc6280_files,
            "ca65-nes" => asm198x::assemble_ca65_files,
            "rgbasm" => asm198x::assemble_rgbasm_files,
            "lwasm" => asm198x::assemble_lwasm_files,
            "vasm" => asm198x::assemble_vasm_warned_files,
            "vasm-exe" => asm198x::assemble_vasm_exe_files,
            "8080" => asm198x::assemble_i8080_files,
            "tms9900" => asm198x::assemble_tms9900_files,
            "cp1610" => asm198x::assemble_cp1610_files,
            other => panic!("no multi-file entry for dialect `{other}`"),
        };
        // rgblink zero-pads the ROM to the bank size (probe-pinned), so the
        // rgbasm arm compares our bytes as the reference's prefix and requires
        // the remainder to be all padding; every other arm is exact.
        let matches = |ours: &[u8]| {
            if p.dialect == "rgbasm" {
                reference.len() >= ours.len()
                    && reference[..ours.len()] == *ours
                    && reference[ours.len()..].iter().all(|b| *b == 0)
            } else {
                reference == ours
            }
        };
        checked += 1;
        match entry(&source, &root_path.to_string_lossy(), &loader) {
            Ok(r) if matches(&r.bytes) => {}
            Ok(r) => failures.push(format!(
                "{}: bytes diverge — ours {:02X?} vs ref {:02X?}",
                p.note,
                r.bytes,
                &reference[..reference.len().min(64)]
            )),
            Err(e) => failures.push(format!("{}: we reject it: {}", p.note, e.error)),
        }
        // The ca65 walk over Lang198x's front end must link the same ROM
        // (docs/plans/2026-10-27-ca65-walk/plan.md, step 6d.4), except for
        // the probes it does not reach yet, named by how their note starts.
        if p.dialect == "ca65-nes" && !WALK_NOT_YET.iter().any(|start| p.note.starts_with(start)) {
            match asm198x::assemble_ca65_nes_lang198x_files(
                &source,
                &root_path.to_string_lossy(),
                &loader,
            ) {
                Ok(r) if matches(&r.bytes) => {}
                Ok(r) => failures.push(format!(
                    "{} (the walk): bytes diverge — ours {:02X?} vs ref {:02X?}",
                    p.note,
                    &r.bytes[..r.bytes.len().min(64)],
                    &reference[..reference.len().min(64)]
                )),
                Err(e) => {
                    failures.push(format!("{} (the walk): we reject it: {}", p.note, e.error))
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} multi-file probe failure(s):\n  {}",
        failures.len(),
        failures.join("\n  ")
    );
    assert!(
        checked > 0,
        "no probes checked — no reference tools present?"
    );
}

/// `fmt` must read what `asm` reads.
///
/// # The underlying problem, not the symptom
///
/// #130 records that five of six dialects refuse to format a file they will
/// assemble. That is worth fixing on its own — someone who can assemble a macro
/// will expect to format one, and "the formatter supports a subset of the
/// assembler" is a hard thing to explain. But the reason it went unnoticed
/// matters more: **nothing asserted the two paths agree**, and each refusal was
/// pinned by a test asserting the refusal, which locks the divergence in rather
/// than flagging it.
///
/// This is the missing assertion. Every probe body already carries the property
/// that makes it a fair test — it was verified accepted by its own reference
/// before being added — so a body this crate assembles is one it has no excuse
/// for refusing to lay out.
///
/// # Accepting is not enough
///
/// The first version of this test asked only whether the formatter *refused*,
/// and that let a worse defect through: `fmt` rendered a repetition block's
/// head and silently dropped its body and closer, so the source came back
/// shorter and still formatted cleanly. `fmt` is documented as safe to run
/// over source you have not read, so "did not refuse" is the weaker half of
/// the property. The formatted text must also **assemble to the same bytes**,
/// which is what catches a formatter that loses a line rather than one that
/// balks at it.
///
/// # The ledger
///
/// Known divergences are listed with the dialect and the reason. A listed one
/// that starts formatting fails the test, exactly as the `gap(...)` markers
/// above do: a ledger nobody has to update is a ledger that stops being true.
#[test]
fn the_formatter_reads_what_the_assembler_reads() {
    let mut refused: Vec<String> = Vec::new();
    let mut lost: Vec<String> = Vec::new();
    let mut checked = 0;

    for probe in probes() {
        // Only bodies we actually assemble. A probe we reject is #93's problem
        // or a recorded gap, and not evidence about the formatter.
        let Some(Ok(before)) = support::verdicts::assemble_probe(probe.dialect, probe.body) else {
            continue;
        };
        let Some(outcome) = support::verdicts::format_probe(probe.dialect, probe.body) else {
            continue;
        };
        checked += 1;
        let formatted = match outcome {
            Ok(text) => text,
            Err(why) => {
                refused.push(format!("{} — {}: {why}", probe.dialect, probe.note));
                continue;
            }
        };
        // The layout changed; the program must not have.
        match support::verdicts::assemble_probe(probe.dialect, &formatted) {
            Some(Ok(after)) if after == before => {}
            Some(Ok(_)) => lost.push(format!(
                "{} — {}: formatted source assembles to different bytes",
                probe.dialect, probe.note
            )),
            Some(Err(why)) => lost.push(format!(
                "{} — {}: formatted source will not assemble: {why}",
                probe.dialect, probe.note
            )),
            None => {}
        }
    }

    let unexpected_loss: Vec<&String> = lost
        .iter()
        .filter(|l| {
            !FORMATTER_ROUND_TRIP_GAPS
                .iter()
                .any(|(d, note)| l.starts_with(&format!("{d} — {note}:")))
        })
        .collect();
    assert!(
        unexpected_loss.is_empty(),
        "{} source(s) survive formatting with a different program:\n  {}",
        unexpected_loss.len(),
        unexpected_loss
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join("\n  ")
    );
    let healed: Vec<&(&str, &str)> = FORMATTER_ROUND_TRIP_GAPS
        .iter()
        .filter(|(d, note)| {
            !lost
                .iter()
                .any(|l| l.starts_with(&format!("{d} — {note}:")))
        })
        .collect();
    assert!(
        healed.is_empty(),
        "{} listed round-trip gap(s) now round-trip — delete their row:\n  {}",
        healed.len(),
        healed
            .iter()
            .map(|(d, note)| format!("{d}: {note}"))
            .collect::<Vec<_>>()
            .join("\n  ")
    );

    eprintln!("checked {checked} assembling probe(s) against the formatter");
    assert!(
        checked > 0,
        "no probe assembled — the framing has drifted and this checks nothing"
    );

    // A divergence is expected only if the dialect **and the reason** are on
    // the ledger. Keying on the dialect alone would swallow an unrelated
    // formatter failure in a dialect that already has a row, which is the
    // shape of blindness this test exists to end.
    let expected = |r: &str| {
        FORMATTER_GAPS
            .iter()
            .any(|(d, reason)| r.starts_with(&format!("{d} — ")) && r.contains(reason))
    };
    let unexpected: Vec<&String> = refused.iter().filter(|r| !expected(r)).collect();
    assert!(
        unexpected.is_empty(),
        "{} source(s) assemble and will not format, and are not on the ledger:\n  {}",
        unexpected.len(),
        unexpected
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join("\n  ")
    );

    let fixed: Vec<&(&str, &str)> = FORMATTER_GAPS
        .iter()
        .filter(|(d, reason)| {
            !refused
                .iter()
                .any(|r| r.starts_with(&format!("{d} — ")) && r.contains(reason))
        })
        .collect();
    assert!(
        fixed.is_empty(),
        "{} listed formatter gap(s) now format — delete their row so the ledger stays honest:\n  {}",
        fixed.len(),
        fixed
            .iter()
            .map(|(d, n)| format!("{d}: {n}"))
            .collect::<Vec<_>>()
            .join("\n  ")
    );
}

/// Sources this crate assembles and will not format (#130).
///
/// A dialect with no row here formats everything it assembles: *any* source of
/// its that assembles and will not format is reported.
///
/// Each row was `(dialect, the reason its formatter gives)`, both halves
/// matched so that a listed dialect failing for a *different* reason was still
/// reported. Every row was a macro: each dialect's formatter was written before
/// its macros were, and a definition reached a walk that could only read code.
/// Deleting a row is how a fix is recorded, and the test fails if a row
/// outlives the problem.
///
/// ACME's rows are for its formatter, which still reads source with the older
/// parser that the assembler has left. They go when it moves to
/// `lang198x-acme` too.
const FORMATTER_GAPS: &[(&str, &str)] = &[
    // vasm never reads a `rem` in a branch it skips, so this one needs no
    // `erem`. The formatter does not work out conditions, so it takes the rest
    // of the file for a comment, and refuses it. Keyed on the probe's note, so
    // any other unclosed block still fails.
    ("vasm", "rem in a skipped branch is not read"),
    ("acme", "expected `else {` after conditional"),
    ("acme", "conditional needs `{`"),
    ("acme", "after the loop's `{`"),
    ("acme", "after the `!for` block's `{`"),
    ("acme", "unterminated `!zone` block"),
    ("acme", "garbage data at end of statement"),
];

/// Sources this crate assembles, and formats, and then cannot assemble.
///
/// **Empty.** A weaker failure than a refusal and a worse one: the formatter
/// accepts the file, so nothing looks wrong until the result is built. With no
/// rows, any source whose program changes under `fmt` is reported.
///
/// Its two rows were both [#186] — ca65 makes a label with a colon and we
/// required column 0, so indenting a macro body, which is correct ca65 layout,
/// moved the label somewhere our own parser would not read it. Keyed by dialect
/// and probe note; a row that starts round-tripping fails the test, as on
/// [`FORMATTER_GAPS`].
///
/// [#186]: https://github.com/asm198x/asm198x/issues/186
const FORMATTER_ROUND_TRIP_GAPS: &[(&str, &str)] = &[];
