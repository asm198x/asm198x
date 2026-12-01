//! CP1610 cycle figures: GI's CPU cycles from `isa198x::cp1610::timing`, the
//! `SDBD` prefix carried from one instruction to the next, and the
//! Intellivision's memory, which never makes the CPU wait.

use asm198x::machine198x::intellivision::MEMORY_TIMING;
use asm198x::{assemble_cp1610, assemble_cp1610_on, render_listing};

fn ranges(source: &str) -> Vec<(u64, Option<u64>)> {
    let result = assemble_cp1610(source).expect(source);
    result.debug.cycles.iter().map(|c| c.range()).collect()
}

/// GI's manual, one instruction of each kind.
#[test]
fn each_instruction_takes_gis_cycles() {
    let source = " org 5000h
 movr r0, r1
 movr r1, r7
 incr r2
 sll r0, 2
 mvi 0100h, r1
 mvo r1, 0100h
 mvi@ r4, r1
 pulr r1
 pshr r1
 mvii 12h, r0
 j 5000h
 setc
";
    assert_eq!(
        ranges(source),
        [6, 7, 6, 8, 10, 11, 8, 11, 9, 8, 12, 4]
            .map(|c| (c, Some(c)))
            .to_vec()
    );
    let result = assemble_cp1610(source).expect(source);
    assert_eq!(result.debug.cycle_coverage, asm198x::CycleCoverage::Full);
    assert_eq!(result.debug.cycle_machine, None);
}

/// A conditional branch is 7 not taken and 9 taken; `B` always branches.
#[test]
fn branches_keep_their_range() {
    assert_eq!(
        ranges(" org 5000h\nloop: bneq loop\n b loop\n nopp\n"),
        [(7, Some(9)), (9, Some(9)), (7, Some(7))]
    );
}

/// `SDBD` is 4, and the instruction after it reads two bytes: 10 for an
/// indirect read and for an immediate, so 14 together (GI, PDF pp. 57–58).
#[test]
fn sdbd_prices_the_instruction_after_it() {
    assert_eq!(
        ranges(" org 5000h\n sdbd\n mvii 1234h, r0\n sdbd\n mvi@ r1, r2\n mvi@ r1, r2\n"),
        [
            (4, Some(4)),
            (10, Some(10)),
            (4, Some(4)),
            (10, Some(10)),
            (8, Some(8))
        ]
    );
}

/// A label between `SDBD` and its instruction can be reached by a jump that
/// skips the `SDBD`, so the instruction there takes either cost.
#[test]
fn a_label_after_sdbd_takes_both_costs() {
    assert_eq!(
        ranges(" org 5000h\n sdbd\nhere: mvi@ r1, r2\n"),
        [(4, Some(4)), (8, Some(10))]
    );
}

/// GI gives no cost for `SDBD` before an instruction that reads no data, so
/// there is no figure, and the listing says its figures are lower bounds.
#[test]
fn sdbd_before_a_register_instruction_has_no_cost() {
    let source = " org 5000h\n sdbd\n movr r1, r2\n";
    let result = assemble_cp1610(source).expect(source);
    assert_eq!(result.debug.cycles.len(), 1, "SDBD only");
    assert_eq!(result.debug.cycle_coverage, asm198x::CycleCoverage::Partial);
}

/// The listing shows each figure and the label totals, by decle.
#[test]
fn the_listing_carries_the_cycles() {
    let source =
        "\torg 5000h\nstart:\tmovr r0, r1\n\tsdbd\n\tmvii 1234h, r0\nloop:\tdecr r0\n\tbneq loop\n";
    let result = assemble_cp1610(source).expect(source);
    let listing = render_listing(source, &result, 2);
    assert!(
        listing.contains("cycle totals (spec, straight-line to the next label):"),
        "{listing}"
    );
    assert!(
        listing.contains("start ($5000)  10 bytes, 20 cycles"),
        "{listing}"
    );
    assert!(
        listing.contains("loop ($5005)   6 bytes, 13/15 cycles"),
        "{listing}"
    );
    assert!(!listing.contains("backfill pending"), "{listing}");
}

/// The Intellivision ties the CPU's wait line high, so its figures are GI's
/// own, named as the machine's.
#[test]
fn on_the_intellivision_nothing_waits() {
    let source =
        " org 5000h\nstart: mvi 0100h, r1\n mvo r1, 0100h\n sdbd\n mvii 1234h, r0\n bneq start\n";
    let plain = assemble_cp1610(source).expect(source);
    let on = assemble_cp1610_on(source, &MEMORY_TIMING).expect(source);
    assert_eq!(plain.bytes, on.bytes);
    let range = |r: &asm198x::AssemblyResult| -> Vec<_> {
        r.debug.cycles.iter().map(|c| c.range()).collect()
    };
    assert_eq!(range(&on), range(&plain));
    assert_eq!(on.debug.cycle_machine.as_deref(), Some("intellivision"));
    let listing = render_listing(source, &on, 2);
    assert!(
        listing.contains("cycle totals (spec plus intellivision wait states"),
        "{listing}"
    );
}

/// A budget holds at the routine's worst case and fails one below it.
#[test]
fn a_budget_holds_at_the_worst_case() {
    let source = |limit: u32| {
        format!(
            " org 5000h\nstart: sdbd\n mvii 1234h, r0\nloop: decr r0\n bneq loop\n\
             ; asm198x: cycles(start) <= {limit}\n; asm198x: cycles(loop) <= 15\n"
        )
    };
    assemble_cp1610_on(&source(14), &MEMORY_TIMING).expect("at the ceiling");
    let error = assemble_cp1610(&source(13)).expect_err("over");
    assert_eq!(error.code, asm198x::Code::CycleBudgetExceeded);
}
