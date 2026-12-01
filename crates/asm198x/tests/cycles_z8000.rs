//! Z8000 cycle figures: Zilog's clock cycles from `isa198x::z8000::timing`,
//! nonsegmented for the Z8002 and segmented (long offsets) for the Z8001.

use asm198x::{CycleCoverage, assemble_z8000, assemble_z8001, render_listing};

fn ranges(result: &asm198x::AssemblyResult) -> Vec<(u64, Option<u64>)> {
    result.debug.cycles.iter().map(|c| c.range()).collect()
}

const PROGRAM: &str = " org 1000h
start: ld r1,@r2
 add r1,r3
 add r1,1234h
 ldir @r1,@r2,r3
 jp nz,start
 divl rq0,rr4
 sla r1,#3
 ret
";

/// One instruction of each kind, from Zilog's tables.
#[test]
fn each_instruction_takes_zilogs_cycles() {
    let result = assemble_z8000(PROGRAM).expect("assembles");
    assert_eq!(result.debug.cycle_coverage, CycleCoverage::Full);
    assert_eq!(
        ranges(&result),
        [
            (7, Some(7)),
            (4, Some(4)),
            // A direct address: 9 nonsegmented.
            (9, Some(9)),
            // 11 + 9n for 1 to 65,536 words.
            (20, Some(11 + 9 * 65_536)),
            // JP to a direct address is 7 taken or not.
            (7, Some(7)),
            // DIVL: 30 for a zero divisor, 744 otherwise.
            (30, Some(744)),
            // 13 + 3·3.
            (22, Some(22)),
            (10, Some(10)),
        ]
    );
}

/// The Z8001 takes the segmented figures: a direct address with asl's long
/// offset is 12, and RET 13.
#[test]
fn the_z8001_takes_segmented_figures() {
    let result = assemble_z8001(" org 1000h\n add r1,<<1>>1234h\n ret\n").expect("assembles");
    assert_eq!(ranges(&result), [(12, Some(12)), (13, Some(13))]);
}

/// Figures above 255 cycles keep their value: DIVL's 744 and a block
/// repeat's 589,835 used to be beyond the analyzer's 8-bit records.
#[test]
fn large_figures_are_kept() {
    let result = assemble_z8000(" org 1000h\nstart: divl rq0,rr4\n").expect("assembles");
    let listing = render_listing(" org 1000h\nstart: divl rq0,rr4\n", &result, 1);
    assert!(listing.contains("30/744"), "{listing}");
    assert!(!listing.contains("backfill pending"), "{listing}");
}

/// A budget holds at the worst case and fails one under it; a routine that
/// can HALT has no worst case to prove.
#[test]
fn budgets_use_the_worst_case() {
    let source = |limit: u32| {
        format!(
            " org 1000h\nstart: ld r1,@r2\n add r1,r3\n ret\n; asm198x: cycles(start) <= {limit}\n"
        )
    };
    assemble_z8000(&source(21)).expect("7 + 4 + 10 is 21");
    let error = assemble_z8000(&source(20)).expect_err("over budget");
    assert_eq!(error.code, asm198x::Code::CycleBudgetExceeded);
    let halts = " org 1000h\nwait: halt\n; asm198x: cycles(wait) <= 1000\n";
    let error = assemble_z8000(halts).expect_err("HALT waits without limit");
    assert!(
        error.message.contains("no finite worst case"),
        "{}",
        error.message
    );
}
