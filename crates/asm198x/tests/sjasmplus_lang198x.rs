//! The gate SjASMPlus's path is held to: source read by Lang198x's
//! front end (`lang198x-z80-asm`) and laid out by the SjASMPlus walk.
//!
//! Every committed `sjasmplus` verdict is replayed through it, as
//! `verdict_replay.rs` replays them through the shared Z80 core, including
//! the curriculum digests when code-samples is checked out, and so is every
//! case of the SjASMPlus 1.24.0 fixtures the `sjasmplus_*` suites record,
//! whether it was refused and what it wrote, and every case of
//! `sjasmplus-savenex.json`, with each file it wrote. A build with the `lua`
//! feature also replays the Lua verdicts. Neither messages,
//! warnings nor `DISPLAY` output are compared. A case may
//! differ only if `fixtures/sjasmplus-lang198x-not-yet.tsv` names it, with
//! the step of Lang198x's SjASMPlus plan that covers it, and a named verdict
//! that matches fails the test, so the list only shrinks. It is empty, and
//! this path is the default (step 6 of
//! `docs/plans/2026-12-01-sjasmplus-lowering-and-walk.md` in
//! `lang198x/z80-asm`).
//!
//! The Gloaming, The Long Night and Shadowkeep programs are left out: those
//! courses are defunct, and the listing fixtures in `lang198x/z80-asm` leave
//! them out too.
//!
//! `ASM198X_RECORD_NOT_YET=1` rewrites the list from what differs now. The
//! difference in review shows whether it shrank.

mod support;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use asm198x::source::MemoryLoader;

use support::verdicts::{code_samples_root, corpus_path, parse_curriculum_key, sha256_hex};
use verdict_corpus::{Corpus, Outcome};

const NOT_YET: &str = "tests/fixtures/sjasmplus-lang198x-not-yet.tsv";

/// Defunct curriculum courses, which the gate does not hold the new path to.
const LEFT_OUT: [&str; 3] = ["gloaming/", "the-long-night/", "shadowkeep/"];

/// A verdict, as the list names it.
type Case = (String, String, String);

/// What the new path made of `source`: its bytes, or its error.
fn assemble(source: &str, z80n: bool) -> Result<Vec<u8>, String> {
    asm198x::assemble_sjasmplus_lang198x(source, z80n, true)
        .map(|result| result.bytes)
        .map_err(|error| error.message)
}

/// As [`assemble`], with the files a fixture recorded beside its source for
/// `INCLUDE` and `INCBIN` to read.
fn assemble_with(source: &str, z80n: bool, files: &MemoryLoader) -> Result<Vec<u8>, String> {
    asm198x::assemble_sjasmplus_lang198x_files(source, "input.asm", z80n, true, files)
        .map(|result| result.bytes)
        .map_err(|error| error.error.message)
}

/// The text and binary files recorded beside a case's source: the
/// fixture's `text_files` and `binary_files`, and the case's own `files`.
fn files(facts: &serde_json::Value, case: &serde_json::Value) -> MemoryLoader {
    let mut loader = MemoryLoader::new();
    let texts = [&facts["text_files"], &case["files"]];
    for (name, text) in texts.into_iter().filter_map(|t| t.as_object()).flatten() {
        loader = loader.text(name.clone(), text.as_str().expect("a text file").to_owned());
    }
    for (name, hex) in facts["binary_files"].as_object().into_iter().flatten() {
        let bytes = verdict_corpus::decode_hex(hex.as_str().expect("a binary file"))
            .expect("a binary file is hex");
        loader = loader.binary(name.clone(), bytes);
    }
    loader
}

/// The recorded fixtures replayed, each read for its `cases` and, in the
/// escape fixture, its `directives`.
const FIXTURES: [(&str, &str); 12] = [
    (
        "decoded-composition",
        include_str!("fixtures/sjasmplus-decoded-composition.json"),
    ),
    (
        "define-numbers",
        include_str!("fixtures/sjasmplus-define-numbers.json"),
    ),
    (
        "digit-separators",
        include_str!("fixtures/sjasmplus-digit-separators.json"),
    ),
    (
        "display-format",
        include_str!("fixtures/sjasmplus-display-format.json"),
    ),
    (
        "escape-boundaries",
        include_str!("fixtures/sjasmplus-escape-boundaries.json"),
    ),
    (
        "forward-equ",
        include_str!("fixtures/sjasmplus-forward-equ.json"),
    ),
    (
        "logical-expressions",
        include_str!("fixtures/sjasmplus-logical-expressions.json"),
    ),
    (
        "packed-single",
        include_str!("fixtures/sjasmplus-packed-single.json"),
    ),
    (
        "quoted-comments",
        include_str!("fixtures/sjasmplus-quoted-comments.json"),
    ),
    (
        "remainder",
        include_str!("fixtures/sjasmplus-remainder.json"),
    ),
    (
        "shift-widths",
        include_str!("fixtures/sjasmplus-shift-widths.json"),
    ),
    (
        "word-operators",
        include_str!("fixtures/sjasmplus-word-operators.json"),
    ),
];

/// Every fixture but packed-single was recorded with SjASMPlus 1.21.0. Each
/// case was run again on 1.24.0 on 2026-12-02 and 1,703 of 1,707 answered
/// the same; these are the four that did not, with what 1.24.0 wrote where
/// 1.21.0 refused. 1.24.0 is the authority.
const REMEASURED: [(&str, &str, &str); 4] = [
    ("define-numbers", "number_14_X", "82000000"),
    ("define-numbers", "number_16_X", "0d000000"),
    ("define-numbers", "chain_21", "07000000"),
    ("define-numbers", "chain_22", "07000000"),
];

/// What a fixture case records SjASMPlus doing: its name, source, whether
/// it ran for the Next, and its bytes, or `None` where it refused.
struct Recorded {
    name: String,
    source: String,
    z80n: bool,
    hex: Option<String>,
    /// The files it may read.
    files: MemoryLoader,
}

/// The cases of one fixture, with 1.24.0's answers in place of 1.21.0's
/// where they differ. packed-single keeps its run under `native`.
fn recorded(fixture: &str, text: &str) -> Vec<Recorded> {
    let facts: serde_json::Value = serde_json::from_str(text).expect("the fixture reads");
    let mut cases = Vec::new();
    for key in ["cases", "directives"] {
        for case in facts[key].as_array().into_iter().flatten() {
            let run = case["native"].get(0).unwrap_or(case);
            let name = ["name", "escape", "word"]
                .iter()
                .find_map(|field| case[field].as_str())
                .expect("a case is named");
            let argv = run["argv"].as_array().into_iter().flatten();
            let z80n = argv
                .filter_map(|arg| arg.as_str())
                .any(|arg| arg == "--zxnext");
            let exit = run["exit"].as_i64().expect("a case records its exit");
            let remeasured = REMEASURED
                .iter()
                .find(|(file, case, _)| *file == fixture && *case == name)
                .map(|(_, _, hex)| (*hex).to_owned());
            let hex = remeasured.or_else(|| {
                (exit == 0).then(|| {
                    case["hex"]
                        .as_str()
                        .or_else(|| case["native_hex"].as_str())
                        .expect("an accepted case records its bytes")
                        .to_ascii_lowercase()
                })
            });
            let source = case["source"].as_str().expect("a case has its source");
            cases.push(Recorded {
                name: format!("{key} {} {name}", cases.len()),
                source: source.to_owned(),
                z80n,
                hex,
                files: files(&facts, case),
            });
        }
    }
    cases
}

/// Each `sjasmplus-savenex.json` case, by name, and how the new path
/// differed from it, if it did: refused or accepted, the raw bytes, and
/// each file the case wrote, by name and bytes. SjASMPlus overwrites a
/// file saved twice, so the last image of each name is the one compared.
/// The fixture was recorded on 1.21.0; each case was run again on 1.24.0,
/// which gave the same exit and the same files for all 70.
fn nex_cases() -> Vec<(String, Option<String>)> {
    let facts: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/sjasmplus-savenex.json"))
            .expect("the fixture reads");
    let mut cases = Vec::new();
    for case in facts["cases"].as_array().into_iter().flatten() {
        let name = case["name"].as_str().expect("a case is named").to_owned();
        let source = case["source"].as_str().expect("a case has its source");
        let made = asm198x::assemble_sjasmplus_lang198x(source, false, true);
        let difference = match (case["exit"] == 0, made) {
            (false, Ok(_)) => Some("accepted what SjASMPlus refuses".to_owned()),
            (false, Err(_)) => None,
            (true, Err(error)) => Some(error.message),
            (true, Ok(result)) => {
                let mut wrote: BTreeMap<String, String> = BTreeMap::new();
                for artifact in &result.artifacts {
                    let hex: String = artifact.bytes.iter().map(|b| format!("{b:02x}")).collect();
                    wrote.insert(artifact.name.clone(), hex);
                }
                wrote.insert(
                    "raw.bin".to_owned(),
                    result.bytes.iter().map(|b| format!("{b:02x}")).collect(),
                );
                let expected: BTreeMap<String, String> = case["outputs"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|output| {
                        (
                            output["name"].as_str().expect("a named output").to_owned(),
                            output["hex"]
                                .as_str()
                                .unwrap_or_default()
                                .to_ascii_lowercase(),
                        )
                    })
                    .collect();
                let names: BTreeSet<&String> = wrote.keys().chain(expected.keys()).collect();
                names
                    .into_iter()
                    .find_map(|file| match (wrote.get(file), expected.get(file)) {
                        (Some(made), Some(native)) if made == native => None,
                        (Some(_), Some(_)) => Some(format!("`{file}` differs")),
                        (Some(_), None) => Some(format!("wrote `{file}`, which SjASMPlus did not")),
                        (None, _) => Some(format!("did not write `{file}`")),
                    })
            }
        };
        cases.push((name, difference));
    }
    cases
}

/// The listed verdicts, each with its step and reason.
fn not_yet() -> BTreeMap<Case, (String, String)> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(NOT_YET);
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .filter_map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            let [cpu, suite, case, step, reason] = fields.as_slice() else {
                return None;
            };
            Some((
                ((*cpu).to_owned(), (*suite).to_owned(), (*case).to_owned()),
                ((*step).to_owned(), (*reason).to_owned()),
            ))
        })
        .collect()
}

/// The first difference between what the new path wrote and what SjASMPlus
/// wrote.
fn bytes_differ(made: &[u8], expected: &[u8]) -> String {
    match made.iter().zip(expected).position(|(a, b)| a != b) {
        Some(at) => format!(
            "bytes differ at {at}: ${:02X}, not ${:02X}",
            made[at], expected[at]
        ),
        None => format!("{} bytes, not {}", made.len(), expected.len()),
    }
}

/// The step that will cover a difference, judged from the words of what went
/// wrong; a step already given in the list is kept over this guess.
fn step_for(reason: &str) -> &'static str {
    let lower = reason.to_ascii_lowercase();
    let words: BTreeSet<&str> = lower
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '.'))
        .collect();
    let any = |names: &[&str]| names.iter().any(|name| words.contains(name));
    if any(&["lua", "endlua"]) {
        "5 Lua"
    } else if any(&[
        "device",
        "slot",
        "page",
        "savebin",
        "savetap",
        "savenex",
        "savecpr",
        "cspectmap",
        "labelslist",
        "assert",
        "display",
        "incbin",
        "include",
        "file",
        "files",
        "output",
        "mmu",
    ]) || lower.contains("was not found")
    {
        "4 device and output"
    } else if words
        .iter()
        .any(|word| word.starts_with('.') && word.len() > 1)
        || lower.contains("not assembled yet")
        || any(&[
            "struct", "ends", "module", "align", "equ", "defl", "label", "ds", "block", "org",
            "end", "db", "dw", "dz", "dc", "dh", "dg", "byte", "word", "opt",
        ])
    {
        "3 data, symbols and layout"
    } else {
        "2 expressions and instructions"
    }
}

#[test]
fn every_sjasmplus_verdict_matches_through_lang198x() {
    let listed = not_yet();
    let mut checked = 0;
    let mut curriculum_skipped = 0;
    let mut left_out = 0;
    let mut differ: BTreeMap<Case, String> = BTreeMap::new();
    let mut corpora = vec![corpus_path("z80"), corpus_path("z80n")];
    // The Lua verdicts are kept apart, as only a build with Lua can match.
    if cfg!(feature = "lua") {
        corpora.push(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/lua/verdicts.ndjson"),
        );
    }
    for path in corpora {
        let corpus = Corpus::read(&path).expect("the corpus reads");
        for verdict in corpus.verdicts() {
            if verdict.dialect != "sjasmplus" {
                continue;
            }
            let z80n = verdict.cpu == "Z80N";
            let case = (
                verdict.cpu.clone(),
                format!("{:?}", verdict.suite),
                verdict.case.replace(['\t', '\n'], " "),
            );
            let difference = match &verdict.outcome {
                Outcome::Bytes { .. } => {
                    let expected = verdict.outcome.bytes();
                    match assemble(&verdict.source, z80n) {
                        Ok(bytes) if Some(&bytes) == expected.as_ref() => None,
                        Ok(bytes) => Some(bytes_differ(&bytes, expected.as_deref().unwrap_or(&[]))),
                        Err(message) => Some(message),
                    }
                }
                Outcome::Rejected { .. } => match assemble(&verdict.source, z80n) {
                    Ok(_) => Some("accepted what SjASMPlus refuses".to_owned()),
                    Err(_) => None,
                },
                Outcome::Digest { digest } => {
                    if LEFT_OUT
                        .iter()
                        .any(|course| verdict.case.starts_with(course))
                    {
                        left_out += 1;
                        continue;
                    }
                    let Some(source) = curriculum(&verdict.source) else {
                        curriculum_skipped += 1;
                        continue;
                    };
                    match assemble(&source, z80n) {
                        Ok(bytes) if sha256_hex(&bytes) == *digest => None,
                        Ok(_) => Some("the SHA-256 of the bytes differs".to_owned()),
                        Err(message) => Some(message),
                    }
                }
                Outcome::Divergence { .. } => continue,
            };
            checked += 1;
            if let Some(reason) = difference {
                differ.entry(case).or_insert(reason);
            }
        }
    }
    for (fixture, text) in FIXTURES {
        for case in recorded(fixture, text) {
            let key = (
                if case.z80n { "Z80N" } else { "Z80" }.to_owned(),
                format!("Fixture {fixture}"),
                case.name.replace(['\t', '\n'], " "),
            );
            let made = assemble_with(&case.source, case.z80n, &case.files);
            let difference = match (&case.hex, made) {
                (None, Ok(_)) => Some("accepted what SjASMPlus refuses".to_owned()),
                (None, Err(_)) => None,
                (Some(hex), Ok(bytes)) => {
                    let made: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
                    (made != *hex).then(|| {
                        let expected = verdict_corpus::decode_hex(hex).unwrap_or_default();
                        bytes_differ(&bytes, &expected)
                    })
                }
                (Some(_), Err(message)) => Some(message),
            };
            checked += 1;
            if let Some(reason) = difference {
                differ.entry(key).or_insert(reason);
            }
        }
    }
    for (name, difference) in nex_cases() {
        checked += 1;
        if let Some(reason) = difference {
            let key = ("Z80".to_owned(), "Fixture savenex".to_owned(), name);
            differ.entry(key).or_insert(reason);
        }
    }
    eprintln!(
        "sjasmplus verdicts and fixtures through Lang198x: {checked} checked, {} differ, \
         {curriculum_skipped} curriculum programs skipped without code-samples, \
         {left_out} left out from defunct courses",
        differ.len()
    );
    if std::env::var_os("ASM198X_RECORD_NOT_YET").is_some() {
        record(&differ, &listed);
        return;
    }
    assert!(checked > 3000, "only {checked} cases were checked");
    // Where `ASM198X_CODE_SAMPLES` names a checkout, as in CI's replay job,
    // every curriculum program must be reached: a missing checkout, or a
    // source that does not match its key, would otherwise pass unchecked.
    assert!(
        std::env::var_os("ASM198X_CODE_SAMPLES").is_none() || curriculum_skipped == 0,
        "{curriculum_skipped} curriculum programs were not checked, though \
         ASM198X_CODE_SAMPLES is set"
    );
    let unnamed: Vec<_> = differ
        .iter()
        .filter(|(case, _)| !listed.contains_key(*case))
        .collect();
    // A curriculum program skipped without code-samples is neither.
    let named_now_match: BTreeSet<_> = listed
        .keys()
        .filter(|case| !differ.contains_key(*case))
        .filter(|(_, suite, _)| curriculum_skipped == 0 || suite != "Curriculum")
        .collect();
    assert!(
        unnamed.is_empty(),
        "differ from SjASMPlus through Lang198x, and are not named in {NOT_YET}: {unnamed:#?}"
    );
    assert!(
        named_now_match.is_empty(),
        "now match, so take them off {NOT_YET}: {named_now_match:#?}"
    );
}

#[test]
fn every_remeasured_case_is_in_its_fixture() {
    for (fixture, name, hex) in REMEASURED {
        let (_, text) = FIXTURES
            .iter()
            .find(|(file, _)| *file == fixture)
            .expect("the fixture is replayed");
        let cases = recorded(fixture, text);
        let case = cases
            .iter()
            .find(|case| case.name.ends_with(&format!(" {name}")))
            .unwrap_or_else(|| panic!("{fixture} has no case {name}"));
        assert_eq!(case.hex.as_deref(), Some(hex), "{fixture} {name}");
    }
}

/// Rewrites the list from `differ`, keeping each step already given.
fn record(differ: &BTreeMap<Case, String>, listed: &BTreeMap<Case, (String, String)>) {
    let mut text = String::from(
        "# SjASMPlus verdicts Lang198x's path does not match yet: cpu, suite, case,\n\
         # the plan step that covers it, and what went wrong. Written by\n\
         # ASM198X_RECORD_NOT_YET=1; it may only shrink.\n",
    );
    for (case, reason) in differ {
        let reason: String = reason
            .replace(['\t', '\n'], " ")
            .chars()
            .take(120)
            .collect();
        let step = listed
            .get(case)
            .map_or_else(|| step_for(&reason).to_owned(), |(step, _)| step.clone());
        let (cpu, suite, name) = case;
        text.push_str(&format!("{cpu}\t{suite}\t{name}\t{step}\t{reason}\n"));
    }
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(NOT_YET);
    std::fs::write(path, text).expect("the list is written");
}

/// A curriculum verdict's program, if code-samples is checked out at the
/// recorded source. SjASMPlus's curriculum programs read no other file.
fn curriculum(key: &str) -> Option<String> {
    let root = code_samples_root()?;
    let (relpath, _, source_digest) = parse_curriculum_key(key)?;
    let source = std::fs::read_to_string(root.join(relpath)).ok()?;
    (sha256_hex(source.as_bytes()) == source_digest).then_some(source)
}

/// Values at and past the edges of SjASMPlus's `check8`, `check16` and
/// `check24`, and the data lines that check them, measured on SjASMPlus
/// 1.24.0: the line, whether it is for the Z80N, the bytes SjASMPlus wrote
/// and the warnings it gave. A byte takes -256 to 255 and a word -65536 to
/// 65535 without a word; past that, the low bits are kept with a warning. A
/// word in a computed instruction, such as the Z80N's `add hl,nn`, answers
/// to the same rule. `ABYTE` warns of its offset and each value, not the
/// sums it writes, and `BLOCK` of a fill value once, however often it is
/// written.
const RANGES: &[(&str, bool, &[u8], &[&str])] = &[
    (" ld a,-256", false, &[0x3E, 0x00], &[]),
    (
        " ld a,-257",
        false,
        &[0x3E, 0xFF],
        &["value 0xFFFFFEFF is truncated to 8bit value: 0xFF"],
    ),
    (
        " ld (ix+1),300",
        false,
        &[0xDD, 0x36, 0x01, 0x2C],
        &["value 0x12C is truncated to 8bit value: 0x2C"],
    ),
    (" ld bc,-65536", false, &[0x01, 0x00, 0x00], &[]),
    (" jp -32769", false, &[0xC3, 0xFF, 0x7F], &[]),
    (
        " ld bc,65536",
        false,
        &[0x01, 0x00, 0x00],
        &["value 0x10000 is truncated to 16bit value: 0x0000"],
    ),
    (
        " jp 70000",
        false,
        &[0xC3, 0x70, 0x11],
        &["value 0x11170 is truncated to 16bit value: 0x1170"],
    ),
    (" add hl,-32769", true, &[0xED, 0x34, 0xFF, 0x7F], &[]),
    (" add hl,-65536", true, &[0xED, 0x34, 0x00, 0x00], &[]),
    (
        " add hl,65536",
        true,
        &[0xED, 0x34, 0x00, 0x00],
        &["value 0x10000 is truncated to 16bit value: 0x0000"],
    ),
    (
        " add hl,-70000",
        true,
        &[0xED, 0x34, 0x90, 0xEE],
        &["value 0xFFFEEE90 is truncated to 16bit value: 0xEE90"],
    ),
    (" push -32769", true, &[0xED, 0x8A, 0x7F, 0xFF], &[]),
    (
        " push 70000",
        true,
        &[0xED, 0x8A, 0x11, 0x70],
        &["value 0x11170 is truncated to 16bit value: 0x1170"],
    ),
    (
        " db 256,-257",
        false,
        &[0x00, 0xFF],
        &[
            "value 0x100 is truncated to 8bit value: 0x00",
            "value 0xFFFFFEFF is truncated to 8bit value: 0xFF",
        ],
    ),
    (
        " dw 65536",
        false,
        &[0x00, 0x00],
        &["value 0x10000 is truncated to 16bit value: 0x0000"],
    ),
    (
        " d24 $1000000",
        false,
        &[0x00, 0x00, 0x00],
        &["value 0x1000000 is truncated to 24bit value: 0x000000"],
    ),
    (
        " ds 2,300",
        false,
        &[0x2C, 0x2C],
        &["value 0x12C is truncated to 8bit value: 0x2C"],
    ),
    (
        " abyte 1 300",
        false,
        &[0x2D],
        &["value 0x12C is truncated to 8bit value: 0x2C"],
    ),
    (
        " abyte 300 1",
        false,
        &[0x2D],
        &["value 0x12C is truncated to 8bit value: 0x2C"],
    ),
    (" abyte 200 100", false, &[0x2C], &[]),
    (
        " block 2,1,2,3",
        false,
        &[0x01, 0x02],
        &["init data for block truncated to length: 2"],
    ),
];

#[test]
fn values_past_sjasmplus_ranges_are_cut_with_its_warning() {
    for &(line, z80n, bytes, warnings) in RANGES {
        let result = asm198x::assemble_sjasmplus_lang198x(&format!("{line}\n"), z80n, true)
            .unwrap_or_else(|error| panic!("{line}: {}", error.message));
        assert_eq!(result.bytes, bytes, "{line}");
        let given: Vec<&str> = result.warnings.iter().map(|w| w.message.as_str()).collect();
        assert_eq!(given, warnings, "{line}");
    }
}

#[test]
fn a_failed_assert_says_what_sjasmplus_says() {
    // Measured on SjASMPlus 1.24.0: the text after `ASSERT`, its space
    // included, and nothing after a comma is read.
    let error = asm198x::assemble_sjasmplus_lang198x(" assert 0, \"x\"\n", false, true)
        .expect_err("SjASMPlus refuses it");
    assert_eq!(error.message, "[ASSERT] Assertion failed:  0, \"x\"");
    assert!(asm198x::assemble_sjasmplus_lang198x(" assert 2\n", false, true).is_ok());
}

#[test]
fn an_included_file_is_read_through_the_loader_and_named_in_errors() {
    let loader = MemoryLoader::new()
        .text("data.inc", " db 2\n")
        .text("broken.inc", " db 3\n db nope\n");
    let made = asm198x::assemble_sjasmplus_lang198x_files(
        " db 1\n include \"data.inc\"\n",
        "input.asm",
        false,
        true,
        &loader,
    )
    .expect("assembles");
    assert_eq!(made.bytes, [1, 2]);
    // The error is on line 2 of `broken.inc`, not of the root.
    let refused = asm198x::assemble_sjasmplus_lang198x_files(
        " nop\n include \"broken.inc\"\n",
        "input.asm",
        false,
        true,
        &loader,
    )
    .expect_err("refused");
    let span = refused.error.span.clone().expect("a place");
    assert_eq!(refused.source_map.path(span.file), Some("broken.inc"));
    assert_eq!(span.line, 2);
    // A file the loader does not have is refused.
    assert!(
        asm198x::assemble_sjasmplus_lang198x_files(
            " include \"missing.inc\"\n",
            "input.asm",
            false,
            true,
            &loader,
        )
        .is_err()
    );
}

#[test]
fn the_runners_warnings_are_given_with_their_lines() {
    // Measured on SjASMPlus 1.24.0, each once, at the line given.
    for (source, line, message) in [
        (
            " nop\n undefine foo\n",
            2,
            "[UNDEFINE] Identifier not found: foo",
        ),
        (" opt pop\n nop\n", 1, "[OPT] no previous syntax found"),
        (
            " dup 2\n nop\n endm\n",
            3,
            "ENDM used as DUP/REPT block terminator, this is deprecated (and bugged when used \
             inside macro), change to EDUP or ENDR",
        ),
    ] {
        let result = asm198x::assemble_sjasmplus_lang198x(source, false, true)
            .unwrap_or_else(|error| panic!("{source}: {}", error.message));
        let given: Vec<(usize, &str)> = result
            .warnings
            .iter()
            .map(|w| (w.line, w.message.as_str()))
            .collect();
        assert_eq!(given, [(line, message)], "{source}");
    }
    // A condition reaching forward is warned of in the passes before the
    // last: once where the label comes later, and in passes 1 and 2 where
    // it never comes, before the last pass refuses it.
    let result =
        asm198x::assemble_sjasmplus_lang198x(" if later\n nop\n endif\nlater equ 1\n", false, true)
            .expect("it assembles");
    let given: Vec<(usize, &str)> = result
        .warnings
        .iter()
        .map(|w| (w.line, w.message.as_str()))
        .collect();
    assert_eq!(given, [(1, "forward reference of symbol: if later")]);
    assert!(asm198x::assemble_sjasmplus_lang198x(" if never\n endif\n", false, true).is_err());
    // A module left open has no line.
    let result = asm198x::assemble_sjasmplus_lang198x(" module foo\n nop\n", false, true)
        .expect("it assembles");
    let given: Vec<&str> = result.warnings.iter().map(|w| w.message.as_str()).collect();
    assert_eq!(given, ["ENDMODULE missing for module: foo"]);
}

/// The warnings `source` gives on the Lang198x path, each with its line.
fn warned_at(source: &str) -> Vec<(usize, String)> {
    asm198x::assemble_sjasmplus_lang198x(source, false, true)
        .unwrap_or_else(|error| panic!("{source}: {}", error.message))
        .warnings
        .iter()
        .map(|w| (w.line, w.message.clone()))
        .collect()
}

#[test]
fn an_org_jump_after_output_and_a_label_that_moves_are_warned_of() {
    // Measured with `--raw`: a second ORG that moves the address once bytes
    // are in the file warns of the distance.
    assert_eq!(
        warned_at(" org $8000\n nop\n org $9000\n nop\n"),
        [(
            3,
            "ORG does not pad output file to reach target address, bytes skipped: 4095".to_owned()
        )]
    );
    assert_eq!(warned_at(" org $8000\n org $9000\n nop\n"), []);
    assert_eq!(
        warned_at(" org $8000\n nop\n org $9000 ; fileorg-ok\n nop\n"),
        []
    );
    // Without `--raw`, SjASMPlus has no output file open and gives no
    // warning, so under `OPT --syntax=w` it accepts this.
    let jumps = " org $8000\n nop\n org $9000\n nop\n";
    let quiet = asm198x::assemble_sjasmplus_lang198x(jumps, false, false).expect("it assembles");
    assert!(quiet.warnings.is_empty(), "{:?}", quiet.warnings);
    let strict = format!(" opt --syntax=w\n{jumps}");
    assert!(asm198x::assemble_sjasmplus_lang198x(&strict, false, false).is_ok());
    // With `--raw` SjASMPlus refuses it. The command here always writes a raw
    // file, asked for or not, so it only warns: SpecNext Invaders has strict
    // syntax, gaps between sections and its own `SAVENEX`.
    let warned = asm198x::assemble_sjasmplus_lang198x(&strict, false, true).expect("it assembles");
    assert_eq!(
        warned.warnings[0].message,
        "ORG does not pad output file to reach target address, bytes skipped: 4095"
    );
    // Any other warning is still an error.
    assert!(
        asm198x::assemble_sjasmplus_lang198x(" opt --syntax=w\n db 256\n", false, true).is_err()
    );
    // A label whose last-pass value is not pass 2's.
    assert_eq!(
        warned_at(" if x == 0\n nop\n endif\nx:\n"),
        [
            (1, "forward reference of symbol: if x == 0".to_owned()),
            (
                4,
                "Label has different value in pass 3: previous value 0 not equal 1".to_owned()
            ),
        ]
    );
}

#[test]
fn without_a_device_addresses_run_on_past_ffff() {
    // Measured on SjASMPlus 1.24.0 with `--raw`: the address keeps
    // counting, the bytes go on in the output, and the first byte written
    // at $10000 or beyond warns, once.
    let crossed = "RAM limit exceeded 0x10000 by ORG".to_owned();
    for (source, bytes, warnings) in [
        (
            " org $fffe\n db 1,2,3,4\nx:\n dd x\n",
            &[1, 2, 3, 4, 2, 0, 1, 0][..],
            vec![(2, crossed.clone())],
        ),
        (
            " org $fffe\n nop\n nop\n nop\nx: jp x\n",
            &[0, 0, 0, 0xC3, 1, 0],
            vec![
                (4, crossed.clone()),
                (
                    5,
                    "value 0x10001 is truncated to 16bit value: 0x0001".to_owned(),
                ),
            ],
        ),
        (
            " org $ffff\n ld hl,$1234\n",
            &[0x21, 0x34, 0x12],
            vec![(2, crossed.clone())],
        ),
        (
            " org $fffe\n jr $\n jr $\n",
            &[0x18, 0xFE, 0x18, 0xFE],
            vec![(3, crossed.clone())],
        ),
    ] {
        let result = asm198x::assemble_sjasmplus_lang198x(source, false, true)
            .unwrap_or_else(|error| panic!("{source}: {}", error.message));
        assert_eq!(result.bytes, bytes, "{source}");
        let given: Vec<(usize, String)> = result
            .warnings
            .iter()
            .map(|w| (w.line, w.message.clone()))
            .collect();
        assert_eq!(given, warnings, "{source}");
    }
    // A device's memory ends at $FFFF.
    let error = asm198x::assemble_sjasmplus_lang198x(
        " device zxspectrum48\n org $fffe\n db 1,2,3,4\n",
        false,
        true,
    )
    .expect_err("SjASMPlus refuses it");
    assert_eq!(error.message, "Write outside of device memory at: 65536");
}

#[test]
fn a_temporary_label_that_moves_is_warned_of() {
    // Measured: an ordinary label's condition moves both labels.
    assert_eq!(
        warned_at(" if x == 0\n nop\n endif\n1:\nx:\n"),
        [
            (1, "forward reference of symbol: if x == 0".to_owned()),
            (4, "Temporary label has different address".to_owned()),
            (
                5,
                "Label has different value in pass 3: previous value 0 not equal 1".to_owned()
            ),
        ]
    );
}

#[test]
fn a_lone_device_is_set_before_the_last_pass_and_once_warnings_stay_once() {
    let ignored = "current device doesn't init memory in any way (RAMTOP is ignored)".to_owned();
    // Measured on SjASMPlus 1.24.0: a lone DEVICE is set before the pass,
    // so its line makes nothing and gives no warning; two make each.
    assert_eq!(warned_at(" device zxspectrumnext, $8000\n nop\n"), []);
    assert_eq!(
        warned_at(" device zxspectrum48\n device zxspectrumnext, $8000\n nop\n"),
        [(2, ignored)]
    );
    assert_eq!(
        warned_at(" DEVICE ZXSPECTRUM48, $8000\n DEVICE ZXSPECTRUM48, $9000\n nop\n"),
        [(
            2,
            "[DEVICE] this device was already opened with different RAMTOP value".to_owned()
        )]
    );
    // Each DG warning is given once an assembly.
    assert_eq!(
        warned_at(" dg \"11xx0000\"\n dg \"11xx0000\"\n dg 0000----\n"),
        [
            (1, "[DG] multiple characters used for 'ones'".to_owned()),
            (1, "[DG] character '0' in DG works as value 1".to_owned()),
        ]
    );
}

#[test]
fn opt_w_makes_each_warning_an_error_with_its_text() {
    // Measured on SjASMPlus 1.24.0.
    let refused = |source: &str| {
        asm198x::assemble_sjasmplus_lang198x(source, false, true)
            .expect_err(source)
            .message
    };
    assert_eq!(
        refused(" opt --syntax=w\n db 1.5\n"),
        "decimal part is ignored: 1.5"
    );
    // The assembler's own warnings too.
    assert_eq!(
        refused(" opt --syntax=w\n db 300\n"),
        "value 0x12C is truncated to 8bit value: 0x2C"
    );
    // An early warning is an error in the pass it is given in.
    assert_eq!(
        refused(" opt --syntax=w\n if later\n endif\nlater equ 1\n"),
        "forward reference of symbol: if later"
    );
    assert_eq!(
        refused(" opt --syntax=w\n undefine foo\n"),
        "[UNDEFINE] Identifier not found: foo"
    );
    // Not before it, not after `OPT reset`, and not where `-ok` silences it.
    for source in [
        " db 1.5\n opt --syntax=w\n",
        " opt --syntax=w\n opt reset\n db 1.5\n",
        " opt --syntax=w\n db 1.5 ; decimaln-ok\n",
        " opt --syntax=abfw\n add (hl)\n adc c\n sbc (ix+1)\n",
    ] {
        assert!(
            asm198x::assemble_sjasmplus_lang198x(source, false, true).is_ok(),
            "{source}"
        );
    }
}

#[test]
fn names_the_runner_evaluates_are_read_as_a_lines_are() {
    // Measured on SjASMPlus 1.24.0: a condition, a repeat count and a data
    // line read a module's names, a local label and a temporary label
    // reference as any line does.
    for (source, bytes) in [
        (
            " module m\nx equ 1\n if x == 1\n nop\n endif\n endmodule\n",
            &[0][..],
        ),
        ("a:\n.l equ 1\n if .l == 1\n nop\n endif\n", &[0]),
        (
            " module m\nn equ 2\n dup n\n nop\n edup\n endmodule\n",
            &[0, 0],
        ),
        (
            " macro mm\n.l equ 1\n if .l\n nop\n endif\n endm\n mm\n",
            &[0],
        ),
        ("1: nop\n if 1_b == 0\n nop\n endif\n", &[0, 0]),
        (" jr 1_f\n if 1_f == 0\n endif\n1:\n", &[0x18, 0]),
        ("1: nop\n dw 1_b+1\n", &[0, 1, 0]),
        ("1: nop\n dw 1_B\n", &[0, 0, 0]),
        (" dw 1_f\n1: nop\n", &[2, 0, 0]),
    ] {
        let result = asm198x::assemble_sjasmplus_lang198x(source, false, true)
            .unwrap_or_else(|error| panic!("{source}: {}", error.message));
        assert_eq!(result.bytes, bytes, "{source}");
    }
}
