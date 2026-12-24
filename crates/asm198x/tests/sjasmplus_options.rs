//! `OPT -W` and `OPT --syntax=i`, and the R800's `mulub` and `muluw`,
//! against what SjASMPlus 1.24.0 did with each program and `--raw`: whether
//! it took it, the bytes, and every warning with its line.

use asm198x::assemble_sjasmplus;
use serde_json::Value;

#[test]
fn options_do_what_sjasmplus_does() {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/sjasmplus-options.json")).expect("a fixture");
    let cases = fixture["cases"].as_array().expect("cases");
    let mut run = 0;
    for case in cases {
        let source = case["source"].as_str().expect("a source");
        // Without the feature, Lua is refused.
        if !cfg!(feature = "lua") && source.to_ascii_lowercase().contains(" lua") {
            continue;
        }
        run += 1;
        let result = assemble_sjasmplus(source);
        let accepted = case["accepted"].as_bool().expect("a verdict");
        assert_eq!(result.is_ok(), accepted, "{source}{:?}", result.err());
        let Ok(result) = result else { continue };
        let bytes: String = result.bytes.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(bytes, case["bytes"].as_str().expect("bytes"), "{source}");
        let mut given: Vec<(u64, String)> = result
            .warnings
            .iter()
            .filter(|warning| warning.kind.is_advisory())
            .map(|warning| (warning.line as u64, warning.message.clone()))
            .collect();
        let mut wanted: Vec<(u64, String)> = case["warnings"]
            .as_array()
            .expect("warnings")
            .iter()
            .map(|w| {
                (
                    w[0].as_u64().expect("a line"),
                    w[1].as_str().expect("text").to_owned(),
                )
            })
            .collect();
        given.sort();
        wanted.sort();
        assert_eq!(given, wanted, "{source}");
    }
    assert!(run > 150, "only {run} programs ran");
}
