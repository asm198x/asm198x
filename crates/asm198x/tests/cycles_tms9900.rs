//! TMS9900 cycle capture: the shared ISA owns the hardware facts (TI's 1976
//! data manual, Table 3 and Address Modification Tables A and B); these tests
//! prove the assembler hands it the final instruction word and keeps the
//! documented ranges. Figures are the CPU's own clock cycles, without the
//! machine's wait states.
use asm198x::{CycleCoverage, assemble_tms9900};

fn capture(source: &str) -> Vec<(u64, Option<u64>)> {
    let result = assemble_tms9900(source).expect(source);
    assert_eq!(result.debug.cycle_coverage, CycleCoverage::Full);
    result.debug.cycles.iter().map(|c| c.range()).collect()
}

#[test]
fn operand_modes_add_their_table_cost() {
    assert_eq!(
        capture(
            " org 1000h\n mov r1,r2\n mov *r1+,*r2+\n movb @1234h,r2\n movb *r1+,*r2+\n blwp @1234h\n ldcr *r1+,8\n ldcr *r1+,9\n li r1,5\n"
        ),
        vec![
            (14, Some(14)),
            (30, Some(30)),
            (22, Some(22)),
            (26, Some(26)),
            (34, Some(34)),
            (42, Some(42)),
            (46, Some(46)),
            (12, Some(12)),
        ]
    );
}

#[test]
fn data_dependent_costs_keep_their_ranges() {
    assert_eq!(
        capture(
            " org 1000h\nhere: jeq here\nthere: jmp there\n abs r1\n div r1,r2\n sla r1,3\n sla r1,0\n x *r1\n"
        ),
        vec![
            (8, Some(10)),
            (10, Some(10)),
            (12, Some(14)),
            (16, Some(124)),
            (18, Some(18)),
            (22, Some(52)),
            // X's own cost; the executed instruction is chosen at run time.
            (12, None),
        ]
    );
}

#[test]
fn budget_uses_the_documented_maximum() {
    for (instruction, max) in [("div r1,r2", 124), ("jne start", 10), ("sla r1,0", 52)] {
        let source =
            format!(" org 1000h\nstart: {instruction}\n; asm198x: cycles(start) <= {max}\n");
        assemble_tms9900(&source).expect("at ceiling");
        let error =
            assemble_tms9900(&source.replace(&format!("<= {max}"), &format!("<= {}", max - 1)))
                .expect_err("below ceiling");
        assert_eq!(error.code, asm198x::Code::CycleBudgetExceeded);
    }
    let error = assemble_tms9900(" org 1000h\nstart: x *r1\n; asm198x: cycles(start) <= 1000\n")
        .expect_err("X has no finite ceiling");
    assert_eq!(error.line, 3);
    assert!(error.message.contains("`X`"), "{}", error.message);
}

/// Data words are not instructions and carry no timing.
#[test]
fn data_carries_no_timing() {
    assert_eq!(
        capture(" org 1000h\n word 1234h\n mov r1,r2\n"),
        vec![(14, Some(14))]
    );
}

/// With a machine, each instruction's own words take the wait states of the
/// region they are fetched from (TI's 1983 Technical Data, Figure B, via
/// machine198x), and its other accesses take the machine's whole range.
mod on_the_ti_99_4a {
    use asm198x::machine198x::ti99_4a::MEMORY_TIMING;
    use asm198x::{assemble_tms9900, assemble_tms9900_on};

    fn on(source: &str) -> Vec<(u64, Option<u64>)> {
        let result = assemble_tms9900_on(source, &MEMORY_TIMING).expect(source);
        assert_eq!(result.debug.cycle_machine.as_deref(), Some("ti-99-4a"));
        result.debug.cycles.iter().map(|c| c.range()).collect()
    }

    #[test]
    fn the_bytes_do_not_change() {
        let source = " org 6000h\n mov r1,r2\n li r1,5\n div r1,r2\n";
        assert_eq!(
            assemble_tms9900(source).expect("plain").bytes,
            assemble_tms9900_on(source, &MEMORY_TIMING)
                .expect("on")
                .bytes
        );
        assert_eq!(
            assemble_tms9900(source).expect("plain").debug.cycle_machine,
            None
        );
    }

    #[test]
    fn fetches_are_priced_where_the_code_is() {
        // MOV R1,R2: 14 cycles, 4 accesses, of which 1 is its fetch. LWPI: 10
        // cycles, 2 accesses, both fetches (the opcode and its immediate).
        let source = |org: &str| format!(" org {org}\n mov r1,r2\n lwpi 8300h\n");
        // Console ROM: no wait states, so LWPI is exact and MOV's three
        // workspace accesses leave only the top open.
        assert_eq!(on(&source("0h")), vec![(14, None), (10, Some(10))]);
        // Cartridge ROM and expansion RAM: at least 4 per fetch.
        for org in ["6000h", "0a000h"] {
            assert_eq!(on(&source(org)), vec![(18, None), (18, None)], "{org}");
        }
    }

    #[test]
    fn data_dependent_ranges_keep_their_minimum() {
        // In console ROM. A jump's only access is its own fetch, so it keeps
        // its whole 8-10; DIV keeps its minimum with the top left open by its
        // workspace accesses; X stays open as before.
        assert_eq!(
            on(" org 0h\nhere: jeq here\n div r1,r2\n x *r1\n"),
            vec![(8, Some(10)), (16, None), (12, None)]
        );
    }

    #[test]
    fn a_budget_holds_only_where_every_access_is_bounded() {
        let source = |limit: u32| {
            format!(" org 0h\nstart: lwpi 8300h\n; asm198x: cycles(start) <= {limit}\n")
        };
        assemble_tms9900_on(&source(10), &MEMORY_TIMING).expect("at ceiling");
        let error = assemble_tms9900_on(&source(9), &MEMORY_TIMING).expect_err("below");
        assert_eq!(error.code, asm198x::Code::CycleBudgetExceeded);
        let error = assemble_tms9900_on(
            " org 0h\nstart: mov r1,r2\n; asm198x: cycles(start) <= 1000\n",
            &MEMORY_TIMING,
        )
        .expect_err("workspace accesses have no documented ceiling");
        assert_eq!(error.line, 3);
    }
}
