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
