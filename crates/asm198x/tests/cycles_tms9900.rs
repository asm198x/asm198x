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
        // Expansion RAM: exactly 4 per fetch, since TI's 32K expansions
        // never hold READY, so LWPI is exact there too.
        assert_eq!(on(&source("0a000h")), vec![(18, None), (18, Some(18))]);
        // Cartridge space: at least 4 per fetch, since a GROM-port device can
        // hold READY.
        assert_eq!(on(&source("6000h")), vec![(18, None), (18, None)]);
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

    /// The workspace comes from the program, never from a guess: an
    /// assertion on the routine's label, or an `LWPI` earlier in the same
    /// span. Anything that could change it makes it unknown again.
    mod workspace {
        use super::MEMORY_TIMING;
        use asm198x::assemble_tms9900_on;

        fn on(source: &str) -> Vec<(u64, Option<u64>)> {
            let result = assemble_tms9900_on(source, &MEMORY_TIMING).expect(source);
            result.debug.cycles.iter().map(|c| c.range()).collect()
        }

        #[test]
        fn an_asserted_workspace_prices_register_accesses_there() {
            // MOV R1,R2 from expansion RAM: 14, a 4-wait fetch, and three
            // register accesses in scratchpad.
            let source = " org 0a000h\nmain: mov r1,r2\n; asm198x: workspace(main) = $8300\n";
            assert_eq!(on(source), vec![(18, Some(18))]);
            // Without the assertion the registers could be anywhere.
            assert_eq!(on(" org 0a000h\nmain: mov r1,r2\n"), vec![(18, None)]);
            // With the workspace in expansion RAM too: 14 + 4 + 3 * 4.
            let source = " org 0a000h\nmain: mov r1,r2\n; asm198x: workspace(main) = $a100\n";
            assert_eq!(on(source), vec![(30, Some(30))]);
        }

        #[test]
        fn lwpi_sets_the_workspace_for_what_follows() {
            // LWPI from expansion RAM: 10 + 4 per word fetched. Then MOV runs
            // with the workspace LWPI loaded.
            assert_eq!(
                on(" org 0a000h\n lwpi 8300h\n mov r1,r2\n"),
                vec![(18, Some(18)), (18, Some(18))]
            );
            assert_eq!(
                on(" org 0a000h\n lwpi 0a100h\n mov r1,r2\n"),
                vec![(18, Some(18)), (30, Some(30))]
            );
        }

        #[test]
        fn a_label_or_a_context_switch_forgets_it() {
            // A label can be reached from anywhere, with any workspace.
            assert_eq!(
                on(" org 0a000h\n lwpi 8300h\nloop: mov r1,r2\n"),
                vec![(18, Some(18)), (18, None)]
            );
            // Unless the label asserts one.
            assert_eq!(
                on(
                    " org 0a000h\n lwpi 8300h\nloop: mov r1,r2\n; asm198x: workspace(loop) = $8300\n"
                ),
                vec![(18, Some(18)), (18, Some(18))]
            );
            // RTWP reads R13-R15 from the known workspace (14 + 4 for its
            // fetch), then restores one the assembler cannot see.
            assert_eq!(
                on(" org 0a000h\n lwpi 8300h\n rtwp\n mov r1,r2\n"),
                vec![(18, Some(18)), (18, Some(18)), (18, None)]
            );
        }

        #[test]
        fn symbolic_operands_are_priced_at_their_address() {
            let with =
                |line: &str| format!(" org 0h\nmain: {line}\n; asm198x: workspace(main) = $8300\n");
            // MOVB R1,@>8C00 (VDP write data) from console ROM: 14 + 8, the
            // address-word fetch, R1, and the VDP read and write at exactly 4.
            assert_eq!(on(&with("movb r1,@8c00h")), vec![(30, Some(30))]);
            // The sound chip can hold READY, so there is no maximum.
            assert_eq!(on(&with("movb r1,@8400h")), vec![(30, None)]);
            // Through a register the address is unknown.
            assert_eq!(on(&with("movb r1,*r2")), vec![(18, None)]);
            // BLWP @>83FE reads its vector's two words at >83FE (scratchpad)
            // and >8400 (sound): 26 + 8, and at least 4 for the second.
            assert_eq!(on(&with("blwp @83feh")), vec![(38, None)]);
            // CLR @>83FE reads and writes the one word, all in scratchpad:
            // 10 + 8, exactly.
            assert_eq!(on(&with("clr @83feh")), vec![(18, Some(18))]);
        }

        #[test]
        fn a_budget_holds_only_with_the_workspace_known() {
            let source = |limit: u32, assert: bool| {
                format!(
                    " org 0a000h\nstart: mov r1,r2\n inc r3\n; asm198x: cycles(start) <= {limit}\n{}",
                    if assert {
                        "; asm198x: workspace(start) = $8300\n"
                    } else {
                        ""
                    }
                )
            };
            // 18 for MOV, and 10 + 4 for INC R3's fetch.
            assemble_tms9900_on(&source(32, true), &MEMORY_TIMING).expect("at ceiling");
            let error = assemble_tms9900_on(&source(31, true), &MEMORY_TIMING).expect_err("below");
            assert_eq!(error.code, asm198x::Code::CycleBudgetExceeded);
            assemble_tms9900_on(&source(1000, false), &MEMORY_TIMING)
                .expect_err("registers could be anywhere");
        }

        /// An assertion is the author's word for every way into the label
        /// but one: code that runs straight on into it, whose workspace the
        /// assembler can see.
        #[test]
        fn an_assertion_the_code_contradicts_is_refused() {
            let error = assemble_tms9900_on(
                " org 0h
 lwpi 83e0h
main: mov r1,r2
; asm198x: workspace(main) = $8300
",
                &MEMORY_TIMING,
            )
            .expect_err("falls into main with >83E0");
            assert_eq!(error.line, 3);
            assert!(
                error.message.contains("asserts $8300")
                    && error.message.contains("workspace $83E0"),
                "{}",
                error.message
            );
            // Nothing runs on into the label after a branch, a return, or
            // data, so there is nothing to check it against.
            for between in [" b *r11\n", " rtwp\n", " jmp 0\n", " data 0\n"] {
                let source = format!(
                    " org 0h\n lwpi 83e0h\n{between}main: mov r1,r2\n\
                     ; asm198x: workspace(main) = $8300\n"
                );
                assemble_tms9900_on(&source, &MEMORY_TIMING).expect(&source);
            }
        }

        /// Every figure that rests on an assertion says so, in the listing
        /// and in its JSON.
        #[test]
        fn figures_resting_on_an_assertion_say_so() {
            let source = " org 0h\nmain: mov r1,r2\n\
                          ; asm198x: workspace(main) = $8300\nnext: inc r3\n";
            let result = assemble_tms9900_on(source, &MEMORY_TIMING).expect(source);
            let listing = asm198x::render_listing(source, &result, 1);
            assert!(
                listing.contains("14 cycles, assuming workspace $8300"),
                "{listing}"
            );
            let next = listing
                .lines()
                .find(|l| l.contains("next ($0002)"))
                .expect("next's total");
            assert!(!next.contains("assuming"), "{next}");
            let json: serde_json::Value =
                serde_json::from_str(&asm198x::render_listing_json("in.asm", &result, 1))
                    .expect("json");
            assert_eq!(json["labels"][0]["assumes"]["workspace"], 0x8300);
            assert!(json["labels"][1].get("assumes").is_none());
        }

        #[test]
        fn a_misused_assertion_is_refused() {
            let error = asm198x::assemble_tms9900(
                " org 0h\nmain: mov r1,r2\n; asm198x: workspace(main) = $8300\n",
            )
            .expect_err("no machine");
            assert!(
                error.message.contains("needs `--machine`"),
                "{}",
                error.message
            );
            let error = assemble_tms9900_on(
                " org 0h\nmain: mov r1,r2\n; asm198x: workspace(nowhere) = $8300\n",
                &MEMORY_TIMING,
            )
            .expect_err("unknown label");
            assert!(
                error.message.contains("names no label"),
                "{}",
                error.message
            );
            let error = assemble_tms9900_on(
                " org 0h\nmain: mov r1,r2\n; asm198x: workspace(main) = $8300\n\
                 ; asm198x: workspace(main) = $83e0\n",
                &MEMORY_TIMING,
            )
            .expect_err("two workspaces");
            assert!(
                error.message.contains("both $8300 and $83E0"),
                "{}",
                error.message
            );
        }
    }
}
