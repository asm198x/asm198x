//! CLI boundary for the opt-in, verified recovery workflow.
use std::io::Write as _;
use std::ops::Range;
use std::path::PathBuf;

use super::Assembler;
use super::recovery_input::{Container, Program};

pub(super) fn run(args: &[String]) -> Result<String, String> {
    let mut options = asm198x::RecoveryOptions::new(0);
    let mut recover = false;
    let mut input = None;
    let mut output: Option<PathBuf> = None;
    let mut origin = None;
    let mut sidecar = None;
    let mut dialect = None;
    let mut cpu = None;
    let mut container = None;
    let mut file = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--recover" => recover = true,
            flag if let Some(kind) = Container::from_flag(flag) => {
                if container.replace(kind).is_some() {
                    return Err("choose one of `--prg`, `--sna` and `--tap`".into());
                }
            }
            "--org" | "--code" | "--data" | "--label" | "--dialect" | "-d" | "--cpu"
            | "--target" | "--sidecar" | "--file" | "-o" | "--output" => {
                let flag = args[i].as_str();
                i += 1;
                let value = args
                    .get(i)
                    .ok_or_else(|| format!("`{flag}` needs a value"))?;
                match flag {
                    "--org" => origin = Some(super::parse_u16(value)?),
                    "--sidecar" => sidecar = Some(value),
                    "--file" => {
                        file = Some(
                            value
                                .parse()
                                .map_err(|_| format!("`--file` needs a number, not `{value}`"))?,
                        );
                    }
                    "--code" => options.code.push(range(value)?),
                    "--data" => options.data.push(range(value)?),
                    "--label" => {
                        let (address, name) = value
                            .split_once(':')
                            .ok_or("`--label` needs ADDRESS:NAME")?;
                        let address = super::parse_u16(address)?;
                        if options.labels.insert(address, name.to_string()).is_some() {
                            return Err(format!("more than one `--label` for ${address:04X}"));
                        }
                    }
                    "-o" | "--output" => output = Some(PathBuf::from(value)),
                    "--cpu" | "--target" => cpu = Some(value.as_str()),
                    _ => dialect = Some(value.as_str()),
                }
            }
            flag if flag.starts_with('-') => {
                return Err(format!("unsupported recovery option `{flag}`"));
            }
            path if input.is_none() => input = Some(path),
            _ => return Err("only one input file is supported".into()),
        }
        i += 1;
    }
    if !recover {
        return Err(
            "`--code`, `--data`, `--label`, `--sidecar` and `--file` require `disasm --recover`"
                .into(),
        );
    }
    let input = input.ok_or("no binary input given")?;
    let bytes = std::fs::read(input).map_err(|e| format!("cannot read {input}: {e}"))?;
    let program = match container {
        Some(container) => Some(
            container
                .read(&bytes, file)
                .map_err(|e| format!("{input}: {e}"))?,
        ),
        None if file.is_some() => return Err("`--file` needs `--tap`".into()),
        None => None,
    };
    if let Some(path) = sidecar {
        options.debug = Some(read_sidecar(path)?);
    }
    options.origin = match (origin, &program, &options.debug) {
        (Some(origin), ..) => origin,
        (None, Some(program), _) => program.origin,
        (None, None, None) => 0,
        (None, None, Some(info)) => asm198x::RecoveryOptions::origin_in(info).ok_or(
            "the sidecar doesn't give one address for the whole binary; say where its first byte goes with `--org`",
        )?,
    };
    // The container and the sidecar know their CPU, so only a reader who wants
    // another says one.
    let cpu = cpu
        .or(program.as_ref().map(|program| program.cpu))
        .or(options.debug.as_ref().map(|info| info.header.cpu.as_str()));
    let (bytes, about) = program.map_or((bytes, None), |Program { bytes, note, .. }| (bytes, note));
    let (source, syntax) = match Assembler::resolve(dialect, cpu)? {
        Assembler::Acme => (asm198x::recover_6502(&bytes, &options), "ACME"),
        Assembler::Pasmo { z80n } => (asm198x::recover_z80(&bytes, &options, z80n), "PasmoNext"),
        _ => {
            return Err("`disasm --recover` writes ACME source for the 6502 (`-d acme`) and PasmoNext source for the Z80 (`-d pasmonext`)".into());
        }
    };
    let source = source.map_err(|e| e.to_string())?;
    let destination = if let Some(path) = output {
        // Recovery is followed by hand editing. Exclusive creation protects
        // those edits, the binary input, and any symlink or hard-link alias.
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| {
                format!(
                    "cannot create {} (recovery output must be a new file): {e}",
                    path.display()
                )
            })?;
        file.write_all(source.as_bytes())
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        path.display().to_string()
    } else {
        print!("{source}");
        "stdout".into()
    };
    // Names alone look like a result, so say why no instruction came out.
    let note = if options.debug.is_some() && options.code.is_empty() {
        "\nevery byte is data: mark instructions with `--code START:END`, and the sidecar keeps what can't be one as data"
    } else {
        ""
    };
    let about = about.map_or_else(String::new, |about| format!("\n{about}"));
    Ok(format!(
        "recovered {} byte(s) at ${:04X} as {syntax} source (verified byte-identical) -> {destination}{about}{note}",
        bytes.len(),
        options.origin
    ))
}

fn read_sidecar(path: &str) -> Result<asm198x::debug198x::DebugInfo, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?;
    asm198x::debug198x::DebugInfo::read(&text).map_err(|e| {
        format!("{path} is not a debug sidecar, which `--debug` writes when assembling: {e}")
    })
}

fn range(value: &str) -> Result<Range<u32>, String> {
    let (start, end) = value
        .split_once(':')
        .ok_or("a recovery range needs START:END (end exclusive)")?;
    let address = |text: &str| {
        let parsed = if let Some(hex) = text.strip_prefix('$').or_else(|| text.strip_prefix("0x")) {
            u32::from_str_radix(hex, 16)
        } else {
            text.parse::<u32>()
        };
        parsed
            .ok()
            .filter(|&n| n <= 0x10000)
            .ok_or_else(|| format!("invalid recovery address `{text}`"))
    };
    Ok(address(start)?..address(end)?)
}
