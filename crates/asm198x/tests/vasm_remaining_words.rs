//! What vasm source asks for beyond its bytes (#274): files, warnings,
//! formatting and the addresses a listing gives. The bytes are compared with
//! vasm's own in `differential.rs`.

use asm198x::{
    AssemblyResult, VasmOutput, assemble_vasm_files_with, assemble_vasm_warned, format_vasm,
    source::MemoryLoader,
};

fn warnings(source: &str) -> Vec<(usize, String)> {
    assemble_vasm_warned(source)
        .expect("assembles")
        .warnings
        .into_iter()
        .map(|w| (w.line, w.message))
        .collect()
}

fn flat(source: &str, loader: &MemoryLoader) -> AssemblyResult {
    assemble_vasm_files_with(source, "main.s", loader, VasmOutput::Flat, true)
        .expect("assembles")
        .0
}

#[test]
fn image_includes_a_file_as_incbin_does() {
    let loader = MemoryLoader::new().binary("pic.raw", vec![1, 2, 3, 4]);
    assert_eq!(flat("\timage \"pic.raw\"\n", &loader).bytes, [1, 2, 3, 4]);
}

#[test]
fn formatting_keeps_a_label_in_front_of_a_conditional() {
    let source = "start:\tif 1\n\tnop\nend:\tendc\n\tdc.l start,end\n";
    let formatted = format_vasm(source).expect("formats");
    for kept in ["start:", "if 1", "end:", "endc"] {
        assert!(formatted.contains(kept), "{kept} in {formatted}");
    }
    let nothing = MemoryLoader::new();
    assert_eq!(
        flat(source, &nothing).bytes,
        flat(&formatted, &nothing).bytes
    );
    assert_eq!(formatted, format_vasm(&formatted).expect("formats again"));
}

#[test]
fn a_number_in_front_of_pc_warns_where_the_section_can_load_anywhere() {
    let found = warnings("\tsection a,code\n\tmove.w 2(pc),d0\n");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, 2);
    assert!(found[0].1.contains("displacement itself"), "{found:?}");
    // At a fixed address it is the address to reach, and says nothing.
    assert_eq!(warnings("\torg $100\n\tmove.w $110(pc),d0\n"), []);
}

#[test]
fn data_after_dx_warns_that_the_space_is_written() {
    // Only a hunk can leave trailing space out of the file.
    let found = assemble_vasm_files_with(
        "\tsection a,code\n\tdc.b 9\n\tdx.b 2\n\tdc.b 1\n",
        "main.s",
        &MemoryLoader::new(),
        VasmOutput::Hunk(None),
        false,
    )
    .expect("assembles")
    .0
    .warnings;
    assert!(
        found.iter().any(|w| w.message.contains("`dx`")),
        "{found:?}"
    );
}

#[test]
fn each_org_gives_its_section_its_own_address() {
    let result = flat(
        "\torg $100\na:\tnop\n\torg $200\nb:\trts\n",
        &MemoryLoader::new(),
    );
    let listing = asm198x::render_listing("\torg $100\na:\tnop\n\torg $200\nb:\trts\n", &result, 1);
    assert_eq!(result.bytes.len(), 0x102);
    for row in ["0100  4E 71", "0200  4E 75"] {
        assert!(listing.to_uppercase().contains(row), "{row} in\n{listing}");
    }
}

#[test]
fn formatting_keeps_a_label_beside_org_and_popsection() {
    let same = |source: &str, output: fn() -> VasmOutput| {
        let assembled = |source: &str| {
            assemble_vasm_files_with(source, "main.s", &MemoryLoader::new(), output(), false)
                .expect("assembles")
                .0
                .bytes
        };
        let formatted = format_vasm(source).expect("formats");
        assert_eq!(assembled(source), assembled(&formatted), "{formatted}");
    };
    same("start:\torg $10\n\tdc.w start\n", || VasmOutput::Flat);
    same(
        "\tnop\n\tpushsection\n\tsection d,data\n\tdc.w 1\nl:\tpopsection\n\tdc.l l\n",
        || VasmOutput::Hunk(None),
    );
}
