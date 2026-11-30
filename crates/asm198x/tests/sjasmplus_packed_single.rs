use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

#[path = "support/scratch.rs"]
mod scratch;

fn run(root: &Path, args: &[&str]) -> Output {
    let stdout = root.join("cli.stdout");
    let stderr = root.join("cli.stderr");
    let mut child = Command::new(env!("CARGO_BIN_EXE_asm198x"))
        .current_dir(root)
        .args(args)
        .stdout(Stdio::from(
            std::fs::File::create(&stdout).expect("stdout log"),
        ))
        .stderr(Stdio::from(
            std::fs::File::create(&stderr).expect("stderr log"),
        ))
        .spawn()
        .expect("spawn CLI");
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if child.try_wait().expect("poll CLI").is_some() {
            break;
        }
        if Instant::now() >= deadline {
            child.kill().expect("kill timed-out CLI");
            child.wait().expect("reap timed-out CLI");
            panic!("CLI failed to complete within five seconds: {args:?}");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Output {
        status: child.wait().expect("completed CLI"),
        stdout: std::fs::read(stdout).expect("stdout"),
        stderr: std::fs::read(stderr).expect("stderr"),
    }
}

/// The text of each warning SjASMPlus printed, without its
/// `input.asm(1): warning[id]: ` prefix.
fn native_warnings(case: &serde_json::Value) -> Vec<&str> {
    let stderr = case["native"][0]["stderr"].as_str().expect("native stderr");
    stderr
        .lines()
        .filter_map(|line| {
            let (_, warning) = line.split_once("): warning")?;
            Some(warning.split_once(": ").expect("warning text").1)
        })
        .collect()
}

/// A value-truncation warning, whoever wrote it. The two are worded
/// differently (#1118); the cases still check that both warn.
fn value_truncation_as_one(message: &str) -> &str {
    let value = message.starts_with("value ") && message.contains(" truncated to ");
    if value { "value truncated" } else { message }
}

#[test]
fn native_single_quotes_and_empty_lists_follow_their_context() {
    let facts: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/sjasmplus-packed-single.json"))
            .expect("native facts");
    let cases = facts["cases"].as_array().expect("native cases");
    assert_eq!(cases.len(), 293);
    let mut mismatched = Vec::new();
    for case in cases {
        let source = case["source"].as_str().expect("source");
        let name = case["name"].as_str().expect("name");
        let accepted = case["native"][0]["exit"] == 0;
        for assemble in [
            asm198x::assemble_sjasmplus,
            asm198x::assemble_sjasmplus_next,
        ] {
            let result = assemble(source);
            assert_eq!(result.is_ok(), accepted, "{name}: {result:?}");
            if !accepted {
                continue;
            }
            let result = result.expect("native acceptance");
            let hex: String = result.bytes.iter().map(|b| format!("{b:02x}")).collect();
            assert_eq!(
                hex,
                case["native_hex"].as_str().expect("native bytes"),
                "{name}"
            );
            let ours: Vec<&str> = result
                .warnings
                .iter()
                .map(|w| value_truncation_as_one(&w.message))
                .collect();
            let native: Vec<&str> = native_warnings(case)
                .into_iter()
                .map(value_truncation_as_one)
                .collect();
            // A case recording a tracked gap lacks exactly that many of the
            // reference's warnings, and says the rest word for word.
            let missing = case["known_missing_warning_count"]
                .as_u64()
                .expect("tracked warning gaps") as usize;
            let matches = if missing == 0 {
                ours == native
            } else {
                ours.len() + missing == native.len() && {
                    let mut native = native.iter();
                    ours.iter().all(|o| native.any(|n| n == o))
                }
            };
            if !matches {
                mismatched.push(format!(
                    "{name} {source:?}: ours {ours:?}, native {native:?}, tracked gap {missing}"
                ));
            }
            let formatted = asm198x::format_sjasmplus(source).expect("format native source");
            if [
                "data_db_2",
                "data_dw_2",
                "data_d24_2",
                "data_dd_2",
                "data_dc_2",
                "scalar_2",
            ]
            .contains(&name)
            {
                assert!(
                    formatted.contains("'FF'"),
                    "{name}: preserve operand spelling: {formatted}"
                );
            }
            assert_eq!(
                asm198x::format_sjasmplus(&formatted).expect("format again"),
                formatted,
                "{name}: idempotence"
            );
            let roundtrip = assemble(&formatted).expect("formatted assembly");
            assert_eq!(roundtrip.bytes, result.bytes, "{name}: formatted bytes");
            assert_eq!(
                roundtrip.symbols, result.symbols,
                "{name}: formatted symbols"
            );
        }
    }
    assert!(mismatched.is_empty(), "{}", mismatched.join("\n"));
}

#[test]
fn quoted_data_advisories_follow_native_decoded_length_and_context() {
    let cases: &[(&str, &[u8], &[&str])] = &[
        (r#" db "",1"#, &[1], &[r#"empty string: "",1"#]),
        (r#" db '',2"#, &[2], &[r#"empty string: '',2"#]),
        (
            r#" dw 1+("")"#,
            &[1, 0],
            &[
                r#"empty string: "")"#,
                r#"Empty string literal converted to value 0!: "")"#,
            ],
        ),
        (
            r#" dd """#,
            &[0; 4],
            &[
                r#"empty string: """#,
                r#"Empty string literal converted to value 0!: """#,
            ],
        ),
        (
            r#" dd ''"#,
            &[0; 4],
            &[
                r#"empty string: ''"#,
                r#"Empty string literal converted to value 0!: ''"#,
            ],
        ),
        (
            r#" db 1+("")"#,
            &[1],
            &[
                r#"empty string: "")"#,
                r#"Empty string literal converted to value 0!: "")"#,
            ],
        ),
        (
            r#" db ("")"#,
            &[0],
            &[
                r#"empty string: "")"#,
                r#"Empty string literal converted to value 0!: "")"#,
            ],
        ),
        (
            r#" dw "",1"#,
            &[0, 0, 1, 0],
            &[
                r#"empty string: "",1"#,
                r#"Empty string literal converted to value 0!: "",1"#,
            ],
        ),
        (
            r#" dd "","""#,
            &[0; 8],
            &[
                r#"empty string: "","""#,
                r#"Empty string literal converted to value 0!: "","""#,
                r#"empty string: """#,
                r#"Empty string literal converted to value 0!: """#,
            ],
        ),
        (
            r#" db 1, "" , 2 ; note"#,
            &[1, 2],
            &[r#"empty string: "" , 2"#],
        ),
        (
            r#" dw 3, "" ,4"#,
            &[3, 0, 0, 0, 4, 0],
            &[
                r#"empty string: "" ,4"#,
                r#"Empty string literal converted to value 0!: "" ,4"#,
            ],
        ),
        (
            r#" db 1+(""), 5"#,
            &[1, 5],
            &[
                r#"empty string: ""), 5"#,
                r#"Empty string literal converted to value 0!: ""), 5"#,
            ],
        ),
        (
            r#" dd "\0abcd""#,
            b"dcba",
            &[r#"String literal truncated to 0x61626364: "\0abcd""#],
        ),
        (
            r#" dw "\0\0\0ab""#,
            b"ba",
            &[r#"String literal truncated to 0x6162: "\0\0\0ab""#],
        ),
        (r#" dd "a\ncd""#, b"dc\na", &[]),
        (
            r#" dd "a\ncdx""#,
            b"xdc\n",
            &[r#"String literal truncated to 0xA636478: "a\ncdx""#],
        ),
        (
            r#" dd 'abcde'"#,
            b"edcb",
            &[r#"String literal truncated to 0x62636465: 'abcde'"#],
        ),
        (
            r#" dd 1+("abcde")"#,
            b"fdcb",
            &[r#"String literal truncated to 0x62636465: "abcde""#],
        ),
        (
            r#" dw "abcde""#,
            b"ed",
            &[
                r#"String literal truncated to 0x62636465: "abcde""#,
                r#"value truncated"#,
            ],
        ),
        (
            r#" d24 "ABCDE""#,
            b"EDC",
            &[
                r#"String literal truncated to 0x42434445: "ABCDE""#,
                r#"value truncated"#,
            ],
        ),
        (r#" db "abcde""#, b"abcde", &[]),
        (r#" dd 0"#, &[0; 4], &[]),
    ];
    // Captured with SjASMPlus 1.24.0, the arbiter pin, using --raw. Every empty
    // quoted data value warns; one used as a value also warns it became zero.
    // Both quote the statement from the literal to its end, without the
    // comment; a truncated literal is quoted alone.
    for &(directive, bytes, advisories) in cases {
        let source = format!(" org $8000\n{directive}\n");
        for assemble in [
            asm198x::assemble_sjasmplus,
            asm198x::assemble_sjasmplus_next,
        ] {
            let result = assemble(&source).expect("native acceptance");
            assert_eq!(result.bytes, bytes, "{directive}");
            assert_eq!(
                result.warnings.len(),
                advisories.len(),
                "{directive}: {:?}",
                result.warnings
            );
            for (warning, advisory) in result.warnings.iter().zip(advisories) {
                assert_eq!(warning.line, 2, "{directive}");
                assert_eq!(
                    value_truncation_as_one(&warning.message),
                    *advisory,
                    "{directive}"
                );
            }
        }
    }
    assert!(asm198x::assemble_sjasmplus(" db \"\"\n").is_err());
}

#[test]
fn quoted_data_warnings_name_the_include_and_follow_the_final_pass() {
    let root = scratch::dir("quoted-data-warning-location");
    std::fs::write(
        root.join("input.asm"),
        " org $8000\n include \"quoted.inc\"\n",
    )
    .expect("root");
    std::fs::write(
        root.join("quoted.inc"),
        " IF target\n dd ''\n ELSE\n dd \"abcde\"\n ENDIF\ntarget: nop\n dd \"ABCDE\"\n",
    )
    .expect("include");
    for mode in ["human", "json"] {
        let output = run(
            &root,
            &[
                "--dialect",
                "sjasmplus",
                &format!("--message-format={mode}"),
                "input.asm",
            ],
        );
        assert!(output.status.success(), "{output:?}");
        if mode == "json" {
            let result: asm198x::AssemblyResult =
                serde_json::from_slice(&output.stdout).expect("JSON");
            let warnings: Vec<_> = result
                .warnings
                .iter()
                .filter(|w| {
                    w.message.starts_with("Empty string literal")
                        || w.message.starts_with("String literal truncated")
                })
                .collect();
            assert_eq!(warnings.len(), 2, "{:?}", result.warnings);
            for (warning, (line, message)) in warnings
                .into_iter()
                .zip([(2, "Empty string literal"), (7, "String literal truncated")])
            {
                assert_eq!(warning.line, line);
                assert!(warning.message.starts_with(message));
                assert!(result.files[warning.file.0 as usize].ends_with("quoted.inc"));
            }
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                stderr.contains("quoted.inc: line 2: warning: Empty string literal"),
                "{stderr}"
            );
            assert!(
                stderr.contains("quoted.inc: line 7: warning: String literal truncated"),
                "{stderr}"
            );
            assert_eq!(
                stderr.matches("String literal truncated").count(),
                1,
                "{stderr}"
            );
        }
    }
}

#[test]
fn invalid_included_quotes_and_empty_lists_preserve_outputs_and_source() {
    let root = scratch::dir("sjasmplus-packed-single-preserve");
    let source = " org $8000\n include \"definitions.inc\"\n";
    let valid = " ; included context\n dd 'FF'\n";
    let facts: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/sjasmplus-packed-single.json"))
            .expect("native facts");
    let cases = facts["cases"].as_array().expect("native cases");
    std::fs::write(root.join("input.asm"), source).expect("source");
    let outputs = [
        "out.bin",
        "out.sym",
        "out.debug198x",
        "out.lst",
        "out.lst.json",
    ];
    for cpu in ["z80", "z80n"] {
        for mode in ["human", "json"] {
            let execute = || {
                run(
                    &root,
                    &[
                        "--dialect",
                        "sjasmplus",
                        "--cpu",
                        cpu,
                        "--message-format",
                        mode,
                        "input.asm",
                        "-o",
                        "out.bin",
                        "--sym=out.sym",
                        "--debug=out.debug198x",
                        "--listing=out.lst",
                        "--listing-json=out.lst.json",
                    ],
                )
            };
            std::fs::write(root.join("definitions.inc"), valid).expect("valid include");
            let success = execute();
            assert!(success.status.success(), "{success:?}");
            assert_eq!(
                std::fs::read(root.join("out.bin")).expect("image"),
                [0x46, 0x46, 0, 0]
            );
            let previous: Vec<_> = outputs
                .iter()
                .map(|name| std::fs::read(root.join(name)).expect("output"))
                .collect();
            for name in [
                "malformed_unclosed",
                "data_db_0",
                "empty_data_0",
                "control_0_dd",
            ] {
                let case = cases
                    .iter()
                    .find(|c| c["name"] == name)
                    .expect("native refusal");
                assert_eq!(case["native"][0]["exit"], 1);
                let invalid = format!(
                    " ; included context\n{}",
                    case["source"].as_str().expect("source")
                );
                std::fs::write(root.join("definitions.inc"), &invalid).expect("invalid include");
                let failure = execute();
                assert_eq!(
                    failure.status.code(),
                    Some(1),
                    "{name}/{cpu}/{mode}: {failure:?}"
                );
                if mode == "json" {
                    let errors: serde_json::Value =
                        serde_json::from_slice(&failure.stdout).expect("diagnostics");
                    assert_eq!(errors[0]["span"]["line"], 2, "{name}");
                    assert!(
                        errors[0]["span"]["path"]
                            .as_str()
                            .expect("path")
                            .ends_with("definitions.inc")
                    );
                } else {
                    assert!(
                        String::from_utf8_lossy(&failure.stderr).contains("definitions.inc:2:"),
                        "{name}: {failure:?}"
                    );
                }
                for (name, bytes) in outputs.iter().zip(&previous) {
                    assert_eq!(
                        &std::fs::read(root.join(name)).expect("preserved output"),
                        bytes,
                        "{name}"
                    );
                }
                assert_eq!(
                    std::fs::read_to_string(root.join("input.asm")).expect("source"),
                    source
                );
                assert_eq!(
                    std::fs::read_to_string(root.join("definitions.inc")).expect("include"),
                    invalid
                );
            }
        }
    }
}
