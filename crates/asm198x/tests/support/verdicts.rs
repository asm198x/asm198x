//! Recording and replaying reference verdicts (#61, U4).
//!
//! Two halves of one contract, deliberately in one file so neither can drift
//! from the other:
//!
//! - **Recording** happens in live mode, where the reference assemblers exist.
//!   Each arbitration that already ran appends what the reference did.
//! - **Replay** happens everywhere, with no tools at all. It assembles the
//!   *recorded source text* with our own assembler and checks the bytes against
//!   what the reference produced.
//!
//! Replay is the guarantee, restated without the tools: *given this exact
//! source, the real assembler produced these exact bytes, and so do we.*
//!
//! # Why recording is idempotent
//!
//! Live mode records on every run. Each verdict replaces the corpus's answer
//! for its case and the file is rewritten in canonical order, so re-running a
//! live suite that learned nothing new leaves the corpus byte-identical, and a
//! run against a new tool version shows exactly the answers that moved.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::PathBuf;

use verdict_corpus::{Arbiter, Corpus, Outcome, Suite, Verdict, encode_hex};

use super::tool_identity;

/// Where the committed corpus lives, one NDJSON file per CPU.
pub fn corpus_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("verdicts")
}

/// A CPU's corpus file. The label is lower-cased and made path-safe, so `SC/MP`
/// does not become a directory.
pub fn corpus_path(cpu: &str) -> PathBuf {
    let slug: String = cpu
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    corpus_root().join(format!("{slug}.ndjson"))
}

/// Collects verdicts during a live run and writes them once at the end.
///
/// Buffered rather than written per case: a sweep produces thousands of
/// verdicts, and reopening the file for each would dominate the run.
#[derive(Default)]
pub struct Recorder {
    pending: BTreeMap<String, Vec<Verdict>>,
}

/// Which case a verdict is about: the arbiter, the source, and the labels
/// that name it.
///
/// Grouped rather than passed loose because `tool` and `dialect` are different
/// things that happen to share a spelling today: the tool is the executable
/// whose identity signs the fact, the dialect is the syntax the source is
/// written in. They diverge as soon as the sweep records 68000, where the tool
/// is `vasmm68k_mot` and the dialect is `vasm`.
pub struct CaseRef<'a> {
    /// Which suite is recording.
    pub suite: Suite,
    /// The CPU, and so which corpus file this lands in.
    pub cpu: &'a str,
    /// The executable to identify — what signs the verdict.
    pub tool: &'a str,
    /// The syntax the source is written in.
    pub dialect: &'a str,
    /// The case's label. With the suite, tool and source, it names the case.
    pub case: String,
    /// The exact text the arbiter was given.
    pub source: &'a str,
}

impl Recorder {
    /// A recorder with nothing pending.
    pub fn new() -> Self {
        Self::default()
    }

    /// Record what the arbiter did with this case.
    ///
    /// Silently does nothing if the tool cannot be identified: a verdict that
    /// cannot say which version answered could never be told apart from one
    /// growth should prune. U3's identity test makes that case loud.
    pub fn record(&mut self, case: CaseRef<'_>, outcome: Outcome) {
        let Some(id) = tool_identity::identify(case.tool) else {
            return;
        };
        self.pending
            .entry(case.cpu.to_string())
            .or_default()
            .push(Verdict {
                suite: case.suite,
                cpu: case.cpu.to_string(),
                dialect: case.dialect.to_string(),
                case: case.case,
                source: case.source.to_string(),
                arbiter: Arbiter {
                    tool: id.tool,
                    identity: id.identity,
                },
                outcome,
            });
    }

    /// The common case: the reference assembled to these bytes.
    pub fn record_bytes(&mut self, case: CaseRef<'_>, bytes: &[u8]) {
        let hex = encode_hex(bytes);
        self.record(case, Outcome::Bytes { hex });
    }

    /// Write the recorded verdicts into the per-CPU corpus files, each replacing
    /// the corpus's answer for its case. Returns how many were new or changed.
    ///
    /// Under `cargo xtask grow` (which sets [`verdict_corpus::MANIFEST_ENV`]),
    /// also notes what was recorded, so growth prunes only what this run
    /// actually reached.
    pub fn flush(self) -> std::io::Result<usize> {
        let manifest = std::env::var_os(verdict_corpus::MANIFEST_ENV).map(PathBuf::from);
        let mut changed = 0;
        for (cpu, verdicts) in self.pending {
            let path = corpus_path(&cpu);
            if let Some(manifest) = &manifest {
                let file = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                verdict_corpus::append_manifest(
                    manifest,
                    &verdict_corpus::Recorded::of(&file, &verdicts),
                )?;
            }
            changed += verdict_corpus::merge(&path, verdicts)?;
        }
        Ok(changed)
    }
}

/// Assemble a **form-audit** case with our own assembler.
///
/// Its source is a complete listing our disassembler wrote, so it needs no
/// framing. `asl` serves nine CPUs, so the dialect alone cannot pick the
/// assembler — the pair does.
///
/// `None` for a case this replay cannot drive, which must read as "not
/// replayable" rather than as a pass, or the corpus could grow facts nothing
/// ever checks.
pub fn assemble_form(cpu: &str, dialect: &str, source: &str) -> Option<Result<Vec<u8>, String>> {
    let result = match (dialect, cpu) {
        ("acme", _) => asm198x::assemble_acme(source),
        ("ca65", "6502") => ca65_flat(source),
        ("pasmonext", "Z80") => asm198x::assemble_pasmo(source),
        ("pasmonext", "Z80N") => asm198x::assemble_pasmonext(source),
        ("sjasmplus", "Z80") => asm198x::assemble_sjasmplus(source),
        ("sjasmplus", "Z80N") => asm198x::assemble_sjasmplus_next(source),
        ("ca65", "65816") => asm198x::assemble_ca65_816(source),
        ("ca65", "huc6280") => asm198x::assemble_ca65_huc6280(source),
        ("rgbasm", _) => asm198x::assemble_rgbasm(source),
        ("lwasm", _) => asm198x::assemble_lwasm(source),
        // Recorded from `vasmm68k_mot -Fbin -no-opt`, so checked with our
        // optimiser off too: the audit is about literal encodings (#110).
        ("vasm", _) => asm198x::assemble_vasm_no_opt(source),
        ("asl", "8080") => asm198x::assemble_i8080(source),
        ("asl", "6800") => asm198x::assemble_m6800(source),
        ("asl", "1802") => asm198x::assemble_1802(source),
        ("asl", "8048") => asm198x::assemble_8048(source),
        ("asl", "8039") => asm198x::assemble_8039(source),
        ("asl", "SC/MP") => asm198x::assemble_scmp(source),
        ("asl", "F8") => asm198x::assemble_f8(source),
        ("asl", "2650") => asm198x::assemble_2650(source),
        ("asl", "TMS7000") => asm198x::assemble_tms7000(source),
        // Sweep CPUs: no per-form audit, so these appear only as sweep chunks.
        ("asl", "PDP-11") => asm198x::assemble_pdp11(source),
        ("asl", "TMS9900") => asm198x::assemble_tms9900(source),
        ("asl", "CP1610") => asm198x::assemble_cp1610(source),
        ("asl", "Z8000") => asm198x::assemble_z8000(source),
        ("asl", "Z8001") => asm198x::assemble_z8001(source),
        _ => return None,
    };
    Some(ours(result))
}

/// The flat ld65 layout a 6502 form or fuzz case links under: one `CODE`
/// segment from address 0, unpadded, as the live suite gives `ld65`.
pub const CA65_FLAT_CFG: &str = "MEMORY { MAIN: start=$0000, size=$10000, fill=no, file=%O; }\n\
                                 SEGMENTS { CODE: load=MAIN, type=ro; }\n";

/// A ca65 listing through the main ca65 reader under [`CA65_FLAT_CFG`].
fn ca65_flat(source: &str) -> Result<asm198x::AssemblyResult, asm198x::AsmError> {
    asm198x::assemble_ca65_files_with_config(
        source,
        "form.s",
        &asm198x::source::MemoryLoader::new(),
        CA65_FLAT_CFG,
    )
    .map_err(|failure| failure.error)
}

/// Assemble a **differential probe** with our own assembler.
///
/// A probe is a bare snippet, so each dialect frames it the way that dialect
/// requires — ACME insists on an origin before any code, for instance. Live
/// arbitration and replay both come through here, so the framing cannot differ
/// between recording a fact and checking it. Two copies of this, drifting by
/// one line, would make every replay lookup miss and leave the suite green
/// while checking nothing.
pub fn assemble_probe(dialect: &str, body: &str) -> Option<Result<Vec<u8>, String>> {
    let result = match dialect {
        // ACME requires `*=` before code or data, and the reference is given
        // the same $0000 origin.
        "acme" => asm198x::assemble_acme(&format!("* = $0000\n{body}")),
        "pasmonext" => asm198x::assemble_pasmo(body),
        "sjasmplus" => asm198x::assemble_sjasmplus(body),
        "z80n" => asm198x::assemble_sjasmplus_next(body),
        "lwasm" => asm198x::assemble_lwasm(body),
        // `vasm` probes are recorded from `vasmm68k_mot -Fbin -no-opt`;
        // `vasm-bin` and `vasm-exe` from its default, optimising invocation.
        "vasm" => asm198x::assemble_vasm_no_opt(body),
        "vasm-bin" => asm198x::assemble_vasm(body),
        "vasm-exe" => asm198x::assemble_vasm_exe(body),
        "vasm-tos" => {
            let files = asm198x::source::MemoryLoader::new();
            asm198x::assemble_vasm_tos_files(body, "main.s", &files).map_err(|e| e.error)
        }
        "ca65" => ca65_flat(body),
        "ca65-816" => asm198x::assemble_ca65_816(body),
        "rgbasm" | "rgbasm-banked" => asm198x::assemble_rgbasm(body),
        _ => return None,
    };
    Some(ours(result))
}

/// Format a probe body, with the **same framing** `assemble_probe` gives it.
///
/// The framing has to match or the invariant that uses this compares two
/// different sources: acme's probes are assembled with a `* = $0000` prepended,
/// and a formatter handed the bare body would fail for want of an origin rather
/// than for the reason under test.
///
/// **A dialect missing from this list is not checked at all.** `rgbasm` was
/// absent while its text layer landed, so eight probes assembled and would not
/// format and nothing said so. Adding a dialect's formatter here is part of
/// building it, not a later tidy.
pub fn format_probe(dialect: &str, body: &str) -> Option<Result<String, String>> {
    let result = match dialect {
        "acme" => asm198x::format_acme(&format!("* = $0000\n{body}")),
        "pasmonext" => asm198x::format_pasmo(body),
        "sjasmplus" => asm198x::format_sjasmplus(body),
        "z80n" => asm198x::format_sjasmplus_next(body),
        "lwasm" => asm198x::format_lwasm(body),
        "vasm" | "vasm-bin" | "vasm-exe" | "vasm-tos" => asm198x::format_vasm(body),
        "ca65-816" => asm198x::format_ca65_816(body),
        "rgbasm" => asm198x::format_rgbasm(body),
        _ => return None,
    };
    Some(result.map_err(|e| e.to_string()))
}

/// Shared tail: bytes, or why we would not produce any.
fn ours(result: Result<asm198x::AssemblyResult, asm198x::AsmError>) -> Result<Vec<u8>, String> {
    result
        .map(|r| r.bytes)
        .map_err(|e| format!("we rejected the source: {e}"))
}

/// Lower-case hex, which is how every content digest in the corpus (curriculum
/// keys and outcomes) is written.
///
/// sha2 0.11 returns a `hybrid_array::Array` rather than a `GenericArray`, and
/// that type implements no `LowerHex`, so `format!("{:x}", …)` no longer
/// compiles. `verdict_corpus::encode_hex` is the wrong replacement: it emits
/// **upper**-case, for the byte payloads a verdict carries. Swapping the case
/// of a recorded digest would change every curriculum key, so the case is part
/// of the format rather than a detail.
fn hex_lower(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        })
}

/// SHA-256 of some bytes, lower-case hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(bytes);
    hex_lower(h.finalize().as_slice())
}

/// The Code198x checkout the curriculum suite reads from.
///
/// Re-exported from `verdict_corpus` so recording, replay and the parity
/// figures all resolve the checkout the same way.
pub fn code_samples_root() -> Option<PathBuf> {
    verdict_corpus::curriculum::root()
}

/// The key for a curriculum verdict.
///
/// Curriculum source belongs to Code198x, so it is **not** copied into this
/// repo — which means a curriculum verdict cannot key on the source text the
/// way every other suite does. It keys on an identity instead: the path, the
/// build variant, and a digest of the file's contents.
///
/// The content digest is the load-bearing part. Key on the path alone and an
/// edited curriculum file would silently be checked against the reference bytes
/// for its *previous* contents — a green suite asserting something that stopped
/// being true. With the digest in the key, changed source simply has no
/// recorded fact yet, which is a coverage gap rather than a false pass.
///
/// The variant is in the key because one file can be built more than one way:
/// the Amiga path builds each unit both as a hunk executable and as a flat
/// binary. Without it, those two would key identically with different outcomes
/// and read as a conflict.
pub fn curriculum_key(relpath: &str, variant: &str, source: &str) -> String {
    format!("{relpath}#{variant}@{}", sha256_hex(source.as_bytes()))
}

/// Describe a sweep-chunk mismatch by the instruction that moved.
///
/// R6 asks for "chunk + first-differing offset mapped to a case". The chunk is
/// a generated instruction list — no labels, no forward references — so
/// assembling a prefix of its source yields a prefix of its bytes, and a
/// binary search over prefix lengths finds the line the offset lands in.
///
/// Falls back to naming the offset alone if a prefix will not assemble: a
/// worse message is still better than the whole byte vector.
fn localise_chunk(
    cpu: &str,
    dialect: &str,
    case: &str,
    source: &str,
    ours: &[u8],
    reference: &[u8],
) -> String {
    use std::fmt::Write as _;
    let mut out = format!("{cpu} [{dialect}] {case}: ");
    let Some(at) = ours.iter().zip(reference).position(|(a, b)| a != b) else {
        let _ = write!(
            out,
            "same bytes for {} of {} — we produced {} byte(s), the reference {}",
            ours.len().min(reference.len()),
            ours.len().max(reference.len()),
            ours.len(),
            reference.len()
        );
        return out;
    };
    let _ = write!(out, "first difference at byte {at}");
    if let Some((line_no, text)) = locate_line(cpu, dialect, source, at) {
        let _ = write!(out, ", line {line_no}: `{text}`");
    }
    let window = |b: &[u8]| {
        let lo = at.saturating_sub(4);
        let hi = (at + 4).min(b.len());
        b[lo..hi]
            .iter()
            .map(|x| format!("{x:02X}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let _ = write!(
        out,
        "\n  ours      {}\n  reference {}",
        window(ours),
        window(reference)
    );
    out
}

/// The 1-based source line whose bytes contain `offset`, and its text.
fn locate_line(cpu: &str, dialect: &str, source: &str, offset: usize) -> Option<(usize, String)> {
    let lines: Vec<&str> = source.lines().collect();
    let len_upto = |n: usize| -> Option<usize> {
        let text = lines[..n].join("\n");
        assemble_form(cpu, dialect, &text)?.ok().map(|b| b.len())
    };
    // The smallest prefix whose bytes reach past the offset ends on the line
    // that owns it.
    let (mut lo, mut hi) = (0usize, lines.len());
    while lo < hi {
        let mid = usize::midpoint(lo, hi);
        if len_upto(mid)? > offset {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    (lo > 0 && lo <= lines.len()).then(|| (lo, lines[lo - 1].trim().to_string()))
}

/// Take a curriculum key apart again: (path, variant, source digest).
pub fn parse_curriculum_key(key: &str) -> Option<(&str, &str, &str)> {
    let (path, rest) = key.split_once('#')?;
    let (variant, digest) = rest.split_once('@')?;
    Some((path, variant, digest))
}

/// Assemble a curriculum file the way its variant is built.
pub fn assemble_curriculum(variant: &str, source: &str) -> Option<Result<Vec<u8>, String>> {
    let result = match variant {
        "acme" => asm198x::assemble_acme(source),
        "ca65-nes" => asm198x::assemble_ca65(source),
        "pasmonext" => asm198x::assemble_pasmonext(source),
        "sjasmplus" => asm198x::assemble_sjasmplus(source),
        "vasm-exe" => asm198x::assemble_vasm_exe(source),
        "vasm-bin" => asm198x::assemble_vasm(source),
        _ => return None,
    };
    Some(ours(result))
}

/// What a replay pass found.
#[derive(Debug, Default)]
pub struct ReplayReport {
    /// Facts checked against our assembler.
    pub checked: usize,
    /// Facts checked, per suite. A whole suite that stops being replayed —
    /// because its outcome shape changed, or its source moved — would otherwise
    /// hide behind the other suites' totals, which is exactly how the
    /// curriculum leg was silently skipped while it was being written.
    pub by_suite: BTreeMap<String, usize>,
    /// Facts whose CPU has no replay assembler wired up.
    pub unreplayable: usize,
    /// Cases where our bytes and the reference's disagree, or we rejected
    /// source the reference accepted.
    pub failures: Vec<String>,
    /// Pattern sources replayed, by path in the Code198x checkout.
    pub patterns_reached: std::collections::BTreeSet<String>,
    /// Pattern verdicts that could not be replayed, and why: no checkout, a
    /// source that has gone, or an include closure that has changed since
    /// recording.
    pub patterns_unreached: Vec<String>,
    /// Mutant verdicts we are known to get wrong, and still do.
    pub mutant_gaps_open: usize,
    /// The known-gap entries a verdict reached, as `(cpu, dialect, case)`. An
    /// entry no verdict reaches is stale: see [`stale_mutant_gaps`].
    pub mutant_gaps_reached: std::collections::BTreeSet<(String, String, String)>,
}

/// Mutant verdicts asm198x is known to get wrong, keyed `(cpu, dialect, case)`,
/// with the issue that tracks each. The dialect is part of the key because two
/// reference tools can record into one CPU's corpus (PasmoNext and SjASMPlus
/// both arbitrate the Z80), and the same mutated line can be a gap in one.
pub type MutantGaps = BTreeMap<(String, String, String), u32>;

/// The committed list of known mutant gaps.
pub fn mutant_gaps_path() -> PathBuf {
    corpus_root().join("mutant-gaps.tsv")
}

/// Read the known mutant gaps: one `cpu<TAB>dialect<TAB>issue<TAB>case` per
/// line, `#` for comments. A line that does not parse is an error, not a
/// skipped line, so a typo cannot quietly drop a gap from the list.
pub fn read_mutant_gaps(text: &str) -> Result<MutantGaps, String> {
    let mut gaps = MutantGaps::new();
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.splitn(4, '\t');
        let (Some(cpu), Some(dialect), Some(issue), Some(case)) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            return Err(format!(
                "mutant-gaps.tsv line {}: expected cpu, dialect, issue and case",
                n + 1
            ));
        };
        let issue = issue
            .trim_start_matches('#')
            .parse()
            .map_err(|_| format!("mutant-gaps.tsv line {}: bad issue `{issue}`", n + 1))?;
        if gaps
            .insert(
                (cpu.to_string(), dialect.to_string(), case.to_string()),
                issue,
            )
            .is_some()
        {
            return Err(format!("mutant-gaps.tsv line {}: listed twice", n + 1));
        }
    }
    Ok(gaps)
}

/// The committed known gaps, or an empty list when the file is absent.
pub fn committed_mutant_gaps() -> Result<MutantGaps, String> {
    match std::fs::read_to_string(mutant_gaps_path()) {
        Ok(text) => read_mutant_gaps(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(MutantGaps::new()),
        Err(e) => Err(format!("mutant-gaps.tsv: {e}")),
    }
}

/// Known-gap entries no replayed verdict reached: the verdict was dropped or
/// renamed, so the entry tracks nothing and must go.
pub fn stale_mutant_gaps(gaps: &MutantGaps, report: &ReplayReport) -> Vec<String> {
    gaps.iter()
        .filter(|(key, _)| !report.mutant_gaps_reached.contains(*key))
        .map(|((cpu, dialect, case), issue)| format!("{cpu} {dialect} #{issue} `{case}`"))
        .collect()
}

/// Replay every committed verdict for `cpu`, against the committed known
/// mutant gaps.
pub fn replay_cpu(cpu: &str, gaps: &MutantGaps, report: &mut ReplayReport) {
    let path = corpus_path(cpu);
    match Corpus::read(&path) {
        Ok(corpus) => replay_corpus_with(cpu, &corpus, gaps, report),
        Err(e) => report.failures.push(format!("{cpu}: {e}")),
    }
}

/// Replay a corpus that is already in hand, so the rules can be tested against
/// a constructed one rather than only against what happens to be committed.
pub fn replay_corpus(cpu: &str, corpus: &Corpus, report: &mut ReplayReport) {
    replay_corpus_with(cpu, corpus, &MutantGaps::new(), report);
}

/// [`replay_corpus`], with the mutant gaps known for this corpus.
pub fn replay_corpus_with(
    cpu: &str,
    corpus: &Corpus,
    gaps: &MutantGaps,
    report: &mut ReplayReport,
) {
    for verdict in corpus.verdicts() {
        let outcome = &verdict.outcome;
        let key = verdict.key();
        {
            {
                // Curriculum first: its outcome is a digest, not bytes, so the
                // byte guard below would skip every one of them.
                if verdict.suite == Suite::Curriculum {
                    replay_curriculum(cpu, verdict, &key.source, outcome, report);
                    continue;
                }
                if verdict.suite == Suite::Pattern {
                    replay_pattern(cpu, &key.source, outcome, report);
                    continue;
                }
                // A mutant's reference may have refused it, which the byte
                // guard below would skip; refusing it too is the point.
                if verdict.suite == Suite::Mutant {
                    replay_mutant(verdict, &key.source, gaps, report);
                    continue;
                }
                let Some(reference) = outcome.bytes() else {
                    // A recorded rejection says the reference refused source we
                    // never claim to accept. Pairing that against our own
                    // behaviour is a separate question from byte identity.
                    continue;
                };
                let ours = match verdict.suite {
                    // A fuzz case's source is a full listing, like a form's —
                    // the difference is how it was generated, not how it is
                    // assembled.
                    // A fuzz case and a sweep chunk are both full listings,
                    // like a form's. What differs between the three suites is
                    // how the case was generated, never how it is checked.
                    Suite::Form | Suite::Fuzz | Suite::SweepChunk => {
                        assemble_form(&verdict.cpu, &verdict.dialect, &key.source)
                    }
                    Suite::Probe => assemble_probe(&verdict.dialect, &key.source),
                    // Handled above: digests rather than bytes, or a mutant.
                    Suite::Curriculum | Suite::Pattern | Suite::Mutant => None,
                };
                let Some(ours) = ours else {
                    report.unreplayable += 1;
                    continue;
                };
                report.checked += 1;
                *report
                    .by_suite
                    .entry(format!("{:?}", verdict.suite))
                    .or_default() += 1;

                // A divergence is a *tracked* difference: the reference accepts
                // and we knowingly do not match. Agreement is therefore the
                // failure — the gap closed and its marker is now a lie.
                if let Outcome::Divergence { divergence, .. } = outcome {
                    if ours.as_deref() == Ok(reference.as_slice()) {
                        report.failures.push(format!(
                            "{cpu}: tracked divergence `{divergence}` now matches the \
                             reference — delete its marker so the ledger stays honest\n{}",
                            key.source
                        ));
                    }
                    continue;
                }

                match ours {
                    Ok(bytes) if bytes == reference => {}
                    // A sweep chunk is thousands of instructions, so the two
                    // byte vectors are not a finding a reader can act on: the
                    // largest here would print about 147,000 characters and
                    // still not say which instruction moved.
                    Ok(bytes) if verdict.suite == Suite::SweepChunk => {
                        report.failures.push(localise_chunk(
                            cpu,
                            &verdict.dialect,
                            &verdict.case,
                            &key.source,
                            &bytes,
                            &reference,
                        ));
                    }
                    Ok(bytes) => report.failures.push(format!(
                        "{cpu} [{}]: ours {:02X?} vs reference {:02X?} for source:\n{}",
                        verdict.dialect, bytes, reference, key.source
                    )),
                    Err(e) => report.failures.push(format!(
                        "{cpu} [{}]: {e}\nreference produced {reference:02X?} for source:\n{}",
                        verdict.dialect, key.source
                    )),
                }
            }
        }
    }
}

/// Every CPU with a committed corpus file.
pub fn recorded_cpus() -> Vec<String> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(corpus_root()) else {
        return found;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "ndjson")
            && let Ok(corpus) = Corpus::read(&path)
            && let Some(first) = corpus.verdicts().next()
        {
            found.push(first.cpu.clone());
        }
    }
    found.sort();
    found.dedup();
    found
}

/// Replay one curriculum verdict.
///
/// Unlike every other suite, this needs the *source* — it was never copied into
/// this repo — but still needs no reference assembler. A file that is absent, or
/// whose contents have changed since the fact was recorded, is not a failure:
/// there is simply no recorded fact for what is on disk now. That is a coverage
/// gap, counted as unreplayable, never a silent pass.
/// Replay one mutant: refused by the reference means refused by us, and
/// accepted means accepted with the same bytes. A case listed as a known gap
/// must still be wrong; one that has started agreeing fails, asking for its
/// entry to go, so the list only ever names open gaps.
fn replay_mutant(verdict: &Verdict, source: &str, gaps: &MutantGaps, report: &mut ReplayReport) {
    let cpu = &verdict.cpu;
    // A mutant of a probe is assembled the way its probe was.
    let Some(ours) = assemble_form(cpu, &verdict.dialect, source)
        .or_else(|| assemble_probe(&verdict.dialect, source))
    else {
        report.unreplayable += 1;
        return;
    };
    report.checked += 1;
    *report.by_suite.entry("Mutant".to_string()).or_default() += 1;
    let agrees = match (&verdict.outcome, &ours) {
        (Outcome::Rejected { .. }, Err(_)) => true,
        (Outcome::Rejected { .. }, Ok(_)) | (_, Err(_)) => false,
        (outcome, Ok(bytes)) => outcome.bytes().as_deref() == Some(bytes.as_slice()),
    };
    let key = (cpu.clone(), verdict.dialect.clone(), verdict.case.clone());
    match (gaps.get(&key), agrees) {
        (None, true) => {}
        (Some(_), false) => {
            report.mutant_gaps_open += 1;
            report.mutant_gaps_reached.insert(key);
        }
        (Some(issue), true) => {
            report.mutant_gaps_reached.insert(key);
            report.failures.push(format!(
                "{cpu} {}: `{}` is listed as gap #{issue} but now agrees with the \
                 reference; delete its line from mutant-gaps.tsv",
                verdict.dialect, verdict.case
            ));
        }
        (None, false) => {
            let what = match (&verdict.outcome, &ours) {
                (Outcome::Rejected { diagnostic }, Ok(bytes)) => format!(
                    "the reference refuses it ({diagnostic}), but we assemble {}",
                    encode_hex(bytes)
                ),
                (_, Err(e)) => format!("the reference accepts it, but we refuse it: {e}"),
                (outcome, Ok(bytes)) => format!(
                    "the reference assembles {:02X?}, we assemble {bytes:02X?}",
                    outcome.bytes().unwrap_or_default()
                ),
            };
            report.failures.push(format!(
                "{cpu} {}: mutant `{}`: {what}\n{source}",
                verdict.dialect, verdict.case
            ));
        }
    }
}

fn replay_curriculum(
    cpu: &str,
    verdict: &Verdict,
    key: &str,
    outcome: &Outcome,
    report: &mut ReplayReport,
) {
    let Outcome::Digest { digest } = outcome else {
        report.failures.push(format!(
            "{cpu}: curriculum verdict `{}` is not a digest",
            verdict.case
        ));
        return;
    };
    let (Some(root), Some((relpath, variant, source_digest))) =
        (code_samples_root(), parse_curriculum_key(key))
    else {
        report.unreplayable += 1;
        return;
    };
    let Ok(source) = std::fs::read_to_string(root.join(relpath)) else {
        report.unreplayable += 1;
        return;
    };
    if sha256_hex(source.as_bytes()) != source_digest {
        // The curriculum moved on. The recorded fact is about different source.
        report.unreplayable += 1;
        return;
    }
    let Some(ours) = assemble_curriculum(variant, &source) else {
        report.unreplayable += 1;
        return;
    };
    report.checked += 1;
    *report.by_suite.entry("Curriculum".to_string()).or_default() += 1;
    match ours {
        Ok(bytes) if &sha256_hex(&bytes) == digest => {}
        Ok(bytes) => report.failures.push(format!(
            "{cpu} [{variant}] {relpath}: our output digests {} , reference {digest}",
            sha256_hex(&bytes)
        )),
        Err(e) => report
            .failures
            .push(format!("{cpu} [{variant}] {relpath}: {e}")),
    }
}

/// Replay one pattern verdict: rebuild the program with the Asm198x CLI, as
/// the curriculum's Makefile does, and compare with what the reference did.
///
/// Like a curriculum verdict, it needs the checkout but no reference tool.
/// A verdict whose source has gone, or whose include closure no longer
/// digests to its key, answers for text that is not there, so it is counted
/// as not reached rather than checked.
fn replay_pattern(cpu: &str, key: &str, outcome: &Outcome, report: &mut ReplayReport) {
    let (Some(root), Some((relpath, variant, closure))) =
        (code_samples_root(), parse_curriculum_key(key))
    else {
        report.unreplayable += 1;
        report
            .patterns_unreached
            .push(format!("{key}: no curriculum checkout"));
        return;
    };
    let scratch = super::scratch::dir("pattern-replay");
    let source = root.join(relpath);
    let job = match super::patterns::Job::new(&root, &source, &scratch) {
        Ok(job) if source.is_file() => job,
        Ok(_) => {
            report.unreplayable += 1;
            report
                .patterns_unreached
                .push(format!("{relpath}: not in the checkout"));
            return;
        }
        Err(e) => {
            report
                .failures
                .push(format!("{cpu} [{variant}] {relpath}: {e}"));
            return;
        }
    };
    // A verdict from another build of the source (another tool, or the other
    // Game Boy link) says nothing about the command the table now gives it.
    if job.tool.variant() != variant {
        report.unreplayable += 1;
        report.patterns_unreached.push(format!(
            "{relpath}: recorded as {variant}, but the table now builds it as {}",
            job.tool.variant()
        ));
        return;
    }
    match job.closure_digest(&root) {
        Ok(now) if now == closure => {}
        Ok(_) => {
            report.unreplayable += 1;
            report
                .patterns_unreached
                .push(format!("{relpath}: its includes changed since recording"));
            return;
        }
        Err(e) => {
            report
                .failures
                .push(format!("{cpu} [{variant}] {relpath}: {e}"));
            return;
        }
    }
    let ours = job.assemble(&scratch);
    report.checked += 1;
    *report.by_suite.entry("Pattern".to_string()).or_default() += 1;
    report.patterns_reached.insert(relpath.to_string());
    if let Some(failure) = judge_pattern(relpath, outcome, &ours) {
        report.failures.push(format!("{cpu} [{variant}] {failure}"));
    }
}

/// Whether Asm198x's result for a pattern source is acceptable against the
/// reference's: the same bytes, or both rejecting, unless the source is in
/// `verdict_corpus::patterns::KNOWN`, where it must still differ. `None` when
/// acceptable; otherwise what is wrong. Recording and replay both judge
/// through this.
pub fn judge_pattern(
    relpath: &str,
    reference: &Outcome,
    ours: &Result<Vec<u8>, String>,
) -> Option<String> {
    let agree = match (reference, ours) {
        (Outcome::Digest { digest }, Ok(bytes)) => &sha256_hex(bytes) == digest,
        (Outcome::Rejected { .. }, Err(_)) => true,
        _ => false,
    };
    let in_samples = relpath.strip_prefix("code-samples/").unwrap_or(relpath);
    match (agree, verdict_corpus::patterns::known(in_samples)) {
        (true, None) | (false, Some(_)) => None,
        (true, Some(issue)) => Some(format!(
            "{relpath}: matches the reference now, so take it off \
             verdict_corpus::patterns::KNOWN ({issue})"
        )),
        (false, None) => {
            let theirs = match reference {
                Outcome::Digest { digest } => format!("assembled it (digest {digest})"),
                Outcome::Rejected { diagnostic } => format!("rejected it: {diagnostic}"),
                other => format!("recorded {other:?}"),
            };
            let ours = match ours {
                Ok(bytes) => format!(
                    "assembled {} byte(s), digest {}",
                    bytes.len(),
                    sha256_hex(bytes)
                ),
                Err(e) => format!("rejected it: {e}"),
            };
            Some(format!("{relpath}: the reference {theirs}; Asm198x {ours}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use verdict_corpus::encode_hex;

    /// A corpus of exactly one fact about the 8080, whose source our own
    /// assembler can read.
    fn one_fact(outcome: Outcome) -> Corpus {
        let verdict = Verdict {
            suite: Suite::Form,
            cpu: "8080".to_string(),
            dialect: "asl".to_string(),
            case: "mvi a,imm".to_string(),
            source: "\tcpu 8080\n\torg 00000H\n\tmvi a,012H\n".to_string(),
            arbiter: Arbiter {
                tool: "asl".to_string(),
                identity: "test".to_string(),
            },
            outcome,
        };
        let mut corpus = Corpus::default();
        corpus.insert(verdict);
        corpus
    }

    fn replay(outcome: Outcome) -> ReplayReport {
        let mut report = ReplayReport::default();
        replay_corpus("8080", &one_fact(outcome), &mut report);
        report
    }

    /// One mutant verdict for the 8080: `source` is the instruction line.
    fn mutant(line: &str, outcome: Outcome) -> Corpus {
        let mut corpus = Corpus::default();
        corpus.insert(Verdict {
            suite: Suite::Mutant,
            cpu: "8080".to_string(),
            dialect: "asl".to_string(),
            case: line.to_string(),
            source: format!("\tcpu 8080\n\torg 00000H\n\t{line}\n"),
            arbiter: Arbiter {
                tool: "asl".to_string(),
                identity: "test".to_string(),
            },
            outcome,
        });
        corpus
    }

    fn refused() -> Outcome {
        Outcome::Rejected {
            diagnostic: "range overflow".to_string(),
        }
    }

    fn replay_mutant_with(line: &str, outcome: Outcome, gaps: &MutantGaps) -> ReplayReport {
        let mut report = ReplayReport::default();
        replay_corpus_with("8080", &mutant(line, outcome), gaps, &mut report);
        report
    }

    fn gap(line: &str) -> MutantGaps {
        MutantGaps::from([(("8080".to_string(), "asl".to_string(), line.to_string()), 1)])
    }

    /// The reference refused it and so do we: nothing to report.
    #[test]
    fn a_mutant_both_refuse_replays_clean() {
        let report = replay_mutant_with("mvi a,256", refused(), &MutantGaps::new());
        assert_eq!(report.checked, 1);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
    }

    /// The class this suite exists for: the reference refuses, we assemble.
    #[test]
    fn a_mutant_only_the_reference_refuses_fails() {
        let report = replay_mutant_with("mvi a,012H", refused(), &MutantGaps::new());
        assert_eq!(report.failures.len(), 1, "{:?}", report.failures);
        assert!(
            report.failures[0].contains("refuses it"),
            "{:?}",
            report.failures
        );
    }

    /// An accepted mutant replays like any other fact: we must accept it too.
    #[test]
    fn a_mutant_the_reference_accepts_must_assemble() {
        let accepted = Outcome::Bytes {
            hex: encode_hex(&[0x3E, 0x12]),
        };
        assert!(
            replay_mutant_with("mvi a,012H", accepted, &MutantGaps::new())
                .failures
                .is_empty()
        );
        let other = Outcome::Bytes {
            hex: encode_hex(&[0x3E, 0x12]),
        };
        let report = replay_mutant_with("mvi a,256", other, &MutantGaps::new());
        assert!(
            report.failures[0].contains("we refuse it"),
            "{:?}",
            report.failures
        );
    }

    /// A listed gap that is still wrong is counted, not failed.
    #[test]
    fn a_listed_gap_still_open_is_counted() {
        let report = replay_mutant_with("mvi a,012H", refused(), &gap("mvi a,012H"));
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert_eq!(report.mutant_gaps_open, 1);
    }

    /// A listed gap that now agrees fails, so the list cannot outlive the fix.
    #[test]
    fn a_listed_gap_that_closed_fails() {
        let report = replay_mutant_with("mvi a,256", refused(), &gap("mvi a,256"));
        assert_eq!(report.failures.len(), 1, "{:?}", report.failures);
        assert!(
            report.failures[0].contains("delete its line"),
            "{:?}",
            report.failures
        );
    }

    /// An entry no verdict reaches tracks nothing.
    #[test]
    fn a_gap_no_verdict_reaches_is_stale() {
        let gaps = gap("nop");
        let report = replay_mutant_with("mvi a,256", refused(), &gaps);
        assert_eq!(stale_mutant_gaps(&gaps, &report).len(), 1);
    }

    /// The list's own format: a malformed or doubled line is an error.
    #[test]
    fn the_gap_list_refuses_what_it_cannot_read() {
        let ok = read_mutant_gaps("# comment\n8080\tasl\t#1140\tjmp -1\n").expect("parse");
        assert_eq!(
            ok.get(&("8080".to_string(), "asl".to_string(), "jmp -1".to_string())),
            Some(&1140)
        );
        assert!(read_mutant_gaps("8080\t#1\tjmp -1\n").is_err());
        assert!(read_mutant_gaps("8080\tasl\tx\tjmp -1\n").is_err());
        assert!(read_mutant_gaps("8080\tasl\t1\tjmp -1\n8080\tasl\t2\tjmp -1\n").is_err());
        // The same line under two dialects is two entries.
        let two = "Z80\tpasmonext\t1\tld a\nZ80\tsjasmplus\t1\tld a\n";
        assert_eq!(read_mutant_gaps(two).expect("parse").len(), 2);
    }

    /// The ordinary case: the reference's bytes are ours too.
    #[test]
    fn a_fact_we_still_match_replays_clean() {
        let report = replay(Outcome::Bytes {
            hex: encode_hex(&[0x3E, 0x12]),
        });
        assert_eq!(report.checked, 1);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
    }

    /// The regression this whole net exists to catch, proven to fail rather
    /// than assumed to.
    #[test]
    fn a_fact_we_no_longer_match_fails() {
        let report = replay(Outcome::Bytes {
            hex: encode_hex(&[0x3E, 0x99]),
        });
        assert_eq!(report.checked, 1);
        assert_eq!(report.failures.len(), 1, "{:?}", report.failures);
        assert!(
            report.failures[0].contains("3E, 99"),
            "{:?}",
            report.failures
        );
    }

    /// A chunk mismatch names the instruction, not the byte vector.
    ///
    /// The largest sweep chunk is 12,288 bytes, so printing both vectors is
    /// ~147,000 characters that never say which instruction moved (asm198x#268).
    #[test]
    fn a_chunk_mismatch_names_the_line_that_moved() {
        let source = "\tcpu TMS9900\n\torg 01000H\n\ta r0,r0\n\ta r1,r0\n\ta r2,r0\n";
        let ours = asm198x::assemble_tms9900(source).expect("assemble").bytes;
        // Move the third instruction's first byte: it starts at byte 4.
        let mut reference = ours.clone();
        reference[4] ^= 0xFF;

        let out = localise_chunk(
            "TMS9900",
            "asl",
            "sweep chunk `a`",
            source,
            &ours,
            &reference,
        );
        assert!(out.contains("first difference at byte 4"), "{out}");
        assert!(
            out.contains("line 5"),
            "the third instruction is the fifth line: {out}"
        );
        assert!(out.contains("`a r2,r0`"), "and it is named: {out}");
        assert!(
            out.len() < 400,
            "the whole point is that it is short, got {} chars",
            out.len()
        );
    }

    /// Identical bytes of different lengths say so rather than pointing nowhere.
    #[test]
    fn a_chunk_that_only_differs_in_length_says_so() {
        let source = "\tcpu TMS9900\n\torg 01000H\n\ta r0,r0\n";
        let ours = asm198x::assemble_tms9900(source).expect("assemble").bytes;
        let reference = [ours.clone(), vec![0x00, 0x00]].concat();
        let out = localise_chunk("TMS9900", "asl", "chunk", source, &ours, &reference);
        assert!(
            out.contains("we produced 2 byte(s), the reference 4"),
            "{out}"
        );
    }

    /// A tracked divergence is a claim that we *do not* match. While that holds,
    /// replay is quiet.
    #[test]
    fn a_divergence_that_still_diverges_replays_clean() {
        let report = replay(Outcome::Divergence {
            divergence: "issue-99".to_string(),
            hex: encode_hex(&[0x3E, 0x99]),
        });
        assert!(report.failures.is_empty(), "{:?}", report.failures);
    }

    /// And when the gap closes, the marker becomes a lie — so replay fails,
    /// naming the divergence, rather than letting a stale ledger stand.
    #[test]
    fn a_divergence_that_now_matches_fails() {
        let report = replay(Outcome::Divergence {
            divergence: "issue-99".to_string(),
            hex: encode_hex(&[0x3E, 0x12]),
        });
        assert_eq!(report.failures.len(), 1, "{:?}", report.failures);
        assert!(
            report.failures[0].contains("issue-99") && report.failures[0].contains("delete"),
            "{:?}",
            report.failures
        );
    }

    /// A CPU no replay can drive counts as unreplayable, never as a pass.
    #[test]
    fn a_cpu_we_cannot_drive_is_not_a_silent_pass() {
        let mut report = ReplayReport::default();
        let corpus = one_fact(Outcome::Bytes {
            hex: encode_hex(&[0x3E, 0x12]),
        });
        // Same corpus, but asked for under a CPU whose dialect pair is unknown.
        let mut rewritten = Corpus::default();
        for v in corpus.verdicts() {
            let mut v = v.clone();
            v.dialect = "no-such-dialect".to_string();
            rewritten.insert(v);
        }
        replay_corpus("8080", &rewritten, &mut report);
        assert_eq!(report.checked, 0);
        assert_eq!(report.unreplayable, 1);
        assert!(report.failures.is_empty());
    }
}
