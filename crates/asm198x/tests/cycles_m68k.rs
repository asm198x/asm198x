//! 68000 cycle figures on the vasm path: Motorola's clock periods from
//! `isa198x::m68k::timing`, with no wait states.

use asm198x::source::MemoryLoader;
use asm198x::{CycleCoverage, assemble_vasm_warned, assemble_vasm_warned_files};

fn ranges(source: &str) -> Vec<(u64, Option<u64>)> {
    let result =
        assemble_vasm_warned_files(source, "main.s", &MemoryLoader::new()).expect("assembles");
    let [section] = result.section_debug.as_slice() else {
        panic!("one section: {:?}", result.section_debug);
    };
    assert_eq!(section.debug.cycle_coverage, CycleCoverage::Full);
    section.debug.cycles.iter().map(|c| c.range()).collect()
}

/// One instruction of each kind, from section 8 of the user's manual.
#[test]
fn each_instruction_takes_motorolas_clock_periods() {
    let source = "start:\tmove.w (a0)+,d1
\tadd.l d1,d2
\tmove.l d2,-(a7)
\tbne.s start
\tdbra d0,start
\tmulu (a1),d3
\tdivu d1,d0
\tlsl.l d4,d5
\tmovem.l d0-d3/a0,-(a7)
\trts
";
    assert_eq!(
        ranges(source),
        [
            // 8(2/0).
            (8, Some(8)),
            // The ** rule: a long into a register from a register is 8.
            (8, Some(8)),
            // 12(1/2).
            (12, Some(12)),
            // 8 not taken, 10 taken.
            (8, Some(10)),
            // 10 looping, 14 when the counter expires.
            (10, Some(14)),
            // 38 + 2n for n from 0 to 16, plus 4 for (A1).
            (42, Some(74)),
            // The safe floor of one read up to the manual's 140.
            (4, Some(140)),
            // 8 + 2n for a count from 0 to 63.
            (8, Some(134)),
            // 8 + 8n for five registers.
            (48, Some(48)),
            (16, Some(16)),
        ]
    );
}

/// An include's instructions are priced where they land.
#[test]
fn included_instructions_are_priced() {
    let loader = MemoryLoader::new().text("body.inc", "\tnop\n\tnop\n");
    let result = assemble_vasm_warned_files("\tinclude \"body.inc\"\n\trts\n", "main.s", &loader)
        .expect("assembles");
    let cycles = &result.section_debug[0].debug.cycles;
    let placed: Vec<(u64, u64)> = cycles.iter().map(|c| (c.offset, c.range().0)).collect();
    assert_eq!(placed, [(0, 4), (2, 4), (4, 16)]);
    assert_eq!(cycles[0].file.0, 1, "the NOPs count in body.inc");
}

/// A budget holds at the worst case and fails one under it.
#[test]
fn budgets_use_the_worst_case() {
    let source = |limit: u32| {
        format!("start:\tmove.w d0,d1\n\tbeq.s start\n\trts\n; asm198x: cycles(start) <= {limit}\n")
    };
    // 4 + 10 + 16.
    assemble_vasm_warned(&source(30)).expect("within budget");
    let error = assemble_vasm_warned(&source(29)).expect_err("over budget");
    assert_eq!(error.code, asm198x::Code::CycleBudgetExceeded);
}

/// A budget in an included file is checked, and its failure names the file.
#[test]
fn budgets_in_includes_name_their_file() {
    let loader = MemoryLoader::new().text(
        "body.inc",
        "loop:\tnop\n\tbra.s loop\n; asm198x: cycles(loop) <= 13\n",
    );
    let error = assemble_vasm_warned_files("\tinclude \"body.inc\"\n", "main.s", &loader)
        .expect_err("4 + 10 is over 13");
    assert_eq!(error.error.code, asm198x::Code::CycleBudgetExceeded);
    let span = error.error.span.as_ref().expect("budget span");
    assert_eq!(
        error.source_map.file_table()[span.file.0 as usize],
        "body.inc"
    );
    assert_eq!(span.line, 3);
}
