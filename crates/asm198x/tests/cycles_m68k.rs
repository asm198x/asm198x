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

mod amiga {
    //! `--machine amiga500` (a quiet bus) and `amiga500-any-dma`: the A500's
    //! wait states from `machine198x::amiga500`, with an A590 for fast RAM.
    //! Chip-bus accesses wait 0 to 3 clocks on a quiet bus and have no upper
    //! bound with any DMA; A590 fast RAM waits 0 or 1; the CIAs have no upper
    //! bound.
    use asm198x::machine198x::{MemoryTiming, amiga500};
    use asm198x::source::MemoryLoader;

    const ANY: &MemoryTiming = &amiga500::MEMORY_TIMING;
    const QUIET: &MemoryTiming = &amiga500::MEMORY_TIMING_QUIET;

    fn ranges_on(source: &str, machine: &'static MemoryTiming) -> Vec<(u64, Option<u64>)> {
        let (result, _) =
            asm198x::assemble_vasm_exe_files_on(source, "main.s", &MemoryLoader::new(), machine)
                .unwrap_or_else(|e| panic!("{}", e.error.message));
        result
            .section_debug
            .iter()
            .flat_map(|s| s.debug.cycles.iter().map(|c| c.range()))
            .collect()
    }

    fn refusal(source: &str, machine: &'static MemoryTiming) -> asm198x::AsmError {
        asm198x::assemble_vasm_exe_files_on(source, "main.s", &MemoryLoader::new(), machine)
            .expect_err("refused")
            .error
    }

    /// Code and data in fast RAM are bounded even with any DMA: MOVE.W
    /// (A0),D0 is 8 clocks and two bus cycles, RTS 16 and four, each 0 or 1.
    #[test]
    fn fast_ram_routines_are_bounded_with_any_dma() {
        let source =
            " section code,code_f\nread: move.w (a0),d0\n rts\n; asm198x: data(read) = fast\n";
        assert_eq!(ranges_on(source, ANY), [(8, Some(10)), (16, Some(20))]);
        let budget = |n: u32| format!("{source}; asm198x: cycles(read) <= {n}\n");
        asm198x::assemble_vasm_exe_files_on(&budget(30), "main.s", &MemoryLoader::new(), ANY)
            .expect("8 + 2 and 16 + 4 is 30");
        let over = refusal(&budget(29), ANY);
        assert_eq!(over.code, asm198x::Code::CycleBudgetExceeded);
    }

    /// Without `data(read)`, the read through A0 and RTS's pop could be
    /// anywhere, the CIAs included, so the routine has no worst case.
    #[test]
    fn unseen_data_is_anywhere() {
        let source = " section code,code_f\nread: move.w (a0),d0\n rts\n";
        assert_eq!(ranges_on(source, ANY), [(8, None), (16, None)]);
        assert_eq!(ranges_on(source, QUIET), [(8, None), (16, None)]);
        let error = refusal(&format!("{source}; asm198x: cycles(read) <= 1000\n"), QUIET);
        assert!(
            error.message.contains("no finite worst case"),
            "{}",
            error.message
        );
    }

    /// Fetches come from the section's memory: MOVE.W D0,D1 is one bus
    /// cycle. Chip RAM is open-ended with any DMA and 0 to 3 on a quiet bus;
    /// an untyped section may load into either memory.
    #[test]
    fn fetches_take_the_sections_memory() {
        let code = |flag: &str| format!(" section code,code{flag}\nstart: move.w d0,d1\n");
        assert_eq!(ranges_on(&code("_c"), ANY), [(4, None)]);
        assert_eq!(ranges_on(&code("_c"), QUIET), [(4, Some(7))]);
        assert_eq!(ranges_on(&code("_f"), ANY), [(4, Some(5))]);
        assert_eq!(ranges_on(&code(""), ANY), [(4, None)]);
        assert_eq!(ranges_on(&code(""), QUIET), [(4, Some(7))]);
    }

    /// An absolute address is priced by its region: a custom register on the
    /// chip bus, a CIA open-ended. MOVE.W D0,$DFF180 is 16 clocks and four
    /// bus cycles; MOVE.B $BFE001,D0 is 16 and four.
    #[test]
    fn absolute_addresses_take_their_region() {
        let custom = " section code,code_f\nput: move.w d0,$dff180\n";
        assert_eq!(ranges_on(custom, QUIET), [(16, Some(28))]);
        assert_eq!(ranges_on(custom, ANY), [(16, None)]);
        let cia = " section code,code_f\nget: move.b $bfe001,d0\n";
        assert_eq!(ranges_on(cia, QUIET), [(16, None)]);
    }

    /// A label is priced by the memory its section loads into.
    #[test]
    fn labels_take_their_sections_memory() {
        let source = |flag: &str| {
            format!(
                " section code,code_f\nget: move.w counter,d0\n section vars,data{flag}\ncounter: dc.w 0\n"
            )
        };
        assert_eq!(ranges_on(&source("_f"), ANY), [(16, Some(20))]);
        assert_eq!(ranges_on(&source("_c"), QUIET), [(16, Some(28))]);
        assert_eq!(ranges_on(&source("_c"), ANY), [(16, None)]);
    }

    /// `data(<label>)` covers the routine's local labels. LEA and PEA compute
    /// an address without reading it, so LEA (A0),A1 is just its fetch.
    #[test]
    fn data_covers_local_labels_and_lea_reads_nothing() {
        let source = " section code,code_f\ncopy: lea (a0),a1\n moveq #3,d0\n.loop: move.w (a0)+,(a1)+\n dbra d0,.loop\nnext: lea (a2),a3\n; asm198x: data(copy) = fast\n";
        let ranges = ranges_on(source, ANY);
        // LEA (An) is 4(1/0); MOVE.W (An)+,(An)+ 12(2/1); `next` has no
        // assertion, but its LEA reads nothing.
        assert_eq!(ranges[0], (4, Some(5)));
        assert_eq!(ranges[2], (12, Some(15)));
        assert_eq!(ranges[4], (4, Some(5)));
    }

    /// `data(<label>)` needs a machine, names a routine, and says one thing.
    #[test]
    fn data_assertions_are_checked() {
        let source = " section code,code_f\nread: move.w (a0),d0\n";
        let unpriced = asm198x::assemble_vasm_exe_files(
            &format!("{source}; asm198x: data(read) = fast\n"),
            "main.s",
            &MemoryLoader::new(),
        )
        .expect_err("needs a machine")
        .error;
        assert!(
            unpriced.message.contains("--machine amiga500"),
            "{}",
            unpriced.message
        );
        let nowhere = refusal(&format!("{source}; asm198x: data(gone) = fast\n"), ANY);
        assert!(
            nowhere.message.contains("names no label"),
            "{}",
            nowhere.message
        );
        let both = refusal(
            &format!("{source}; asm198x: data(read) = fast\n; asm198x: data(read) = chip\n"),
            ANY,
        );
        assert!(
            both.message.contains("both fast and chip"),
            "{}",
            both.message
        );
        let malformed = refusal(&format!("{source}; asm198x: data(read) = rom\n"), ANY);
        assert!(
            malformed.message.contains("malformed"),
            "{}",
            malformed.message
        );
    }
}
