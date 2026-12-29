//! One CPU's labels, as source for another CPU's program (#949).
//!
//! Two CPUs that share memory see the same byte at different addresses. This
//! reads the debug sidecar of one program and writes an include file that
//! gives each of its labels the address the other CPU sees. The machine's
//! memory views, from [`machine198x`], say what that address is.
//!
//! The output is ordinary source, so nothing in the importing program depends
//! on Asm198x.

use std::fmt::Write;

use debug198x::{DebugInfo, SymbolKind};
use machine198x::MemoryViews;

/// An include file, and what went into it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SharedSymbols {
    /// The source: one `name equ $address` line for each label.
    pub source: String,
    /// How many labels it defines.
    pub shared: usize,
    /// Labels left out, in name order, because the other CPU has no fixed
    /// address for them.
    pub out_of_reach: Vec<String>,
}

/// Write the labels of the program `info` describes at the addresses `to` sees.
///
/// Every global label in memory the two CPUs share is included, with `prefix`
/// in front of its name. Constants are left out, because the sidecar doesn't
/// say which are addresses, and so are local labels.
///
/// # Errors
/// The sidecar's CPU or `to` is not one of the machine's, both are the same,
/// two labels would get one name, none of the labels is in shared memory, or
/// the program is bigger than the shared memory it starts in.
pub fn share_symbols(
    info: &DebugInfo,
    views: &MemoryViews,
    to: &str,
    prefix: &str,
) -> Result<SharedSymbols, String> {
    let known = |id: &str| {
        views.cpu(id).map(|cpu| cpu.id).ok_or_else(|| {
            let cpus: Vec<_> = views.cpus.iter().map(|c| c.id).collect();
            format!(
                "`{}` has no `{id}` CPU; it has {}",
                views.machine,
                cpus.join(" and ")
            )
        })
    };
    // PasmoNext's default target is the Spectrum Next's Z80, which runs the
    // same programs at the same addresses.
    let from = match info.header.cpu.as_str() {
        "z80n" => "z80",
        cpu => cpu,
    };
    let (from, to) = (known(from)?, known(to)?);
    if from == to {
        return Err(format!("the program already runs on the {to}"));
    }

    // The other CPU puts the program in shared memory, so it has to fit there.
    for line in &info.lines {
        let base = (info.sections.iter())
            .find(|s| s.id == line.section && s.space.is_none())
            .and_then(|s| s.base);
        let Some(start) = base.and_then(|b| b.checked_add(line.offset)) else {
            continue;
        };
        let shared = |address: u64| {
            u32::try_from(address).is_ok_and(|a| views.translate(from, to, a).is_some())
        };
        if line.length > 0 && !(shared(start) && shared(start + line.length - 1)) {
            return Err(format!(
                "{}:{} puts bytes at ${start:X}, outside the memory the {from} shares with the {to}",
                line.file, line.line
            ));
        }
    }

    let mut rows = Vec::new();
    let mut out_of_reach = Vec::new();
    for symbol in &info.symbols {
        let SymbolKind::Label {
            section,
            offset,
            space,
        } = &symbol.kind
        else {
            continue;
        };
        if !is_global(&symbol.name) {
            continue;
        }
        let section = info.sections.iter().find(|s| s.id == *section);
        let address = section
            // A switched bank has no one address, so it can't be shared.
            .filter(|s| space.is_none() && s.space.is_none())
            .and_then(|s| s.base?.checked_add(*offset))
            .and_then(|a| u32::try_from(a).ok())
            .and_then(|a| views.translate(from, to, a));
        match address {
            Some(address) => rows.push((address, format!("{prefix}{}", symbol.name))),
            None => out_of_reach.push(symbol.name.clone()),
        }
    }
    rows.sort();
    rows.dedup();
    out_of_reach.sort();
    out_of_reach.dedup();
    if rows.is_empty() {
        return Err(format!(
            "no label is in memory the {from} shares with the {to}"
        ));
    }
    let mut names: Vec<_> = rows.iter().map(|(_, name)| name).collect();
    names.sort();
    if let Some(pair) = names.windows(2).find(|pair| pair[0] == pair[1]) {
        return Err(format!("`{}` has more than one address", pair[0]));
    }

    let mut source = format!(
        "; Labels of the {from} program, at the addresses the {to} sees.\n\
         ; Written by `asm198x share`. Change the program, not this file.\n"
    );
    for (address, name) in &rows {
        // Writing to a String cannot fail.
        let _ = writeln!(source, "{name}\tequ\t${address:X}");
    }
    Ok(SharedSymbols {
        source,
        shared: rows.len(),
        out_of_reach,
    })
}

/// A name another assembler can define: a letter or underscore, then letters,
/// digits and underscores. Local and module-qualified labels have dots or
/// other marks in them.
fn is_global(name: &str) -> bool {
    !name.starts_with(|c: char| c.is_ascii_digit())
        && !name.is_empty()
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;
    use machine198x::mega_drive::MEMORY_VIEWS;

    fn info(cpu: &str, base: &str, labels: &[(&str, u64)]) -> DebugInfo {
        let mut text = format!(
            "{{\"t\":\"header\",\"format\":\"debug198x\",\"format_version\":\"0.1\",\"tool\":\"t\",\
             \"tool_version\":\"0\",\"cpu\":\"{cpu}\",\"dialect\":\"d\",\"sources\":[]}}\n\
             {{\"t\":\"section\",\"id\":0,\"name\":\"main\"{base}}}\n\
             {{\"t\":\"symbol\",\"name\":\"COMMAND\",\"kind\":\"const\",\"value\":5}}\n"
        );
        for (name, offset) in labels {
            let _ = writeln!(
                text,
                "{{\"t\":\"symbol\",\"name\":\"{name}\",\"kind\":\"label\",\"section\":0,\"offset\":{offset}}}"
            );
        }
        DebugInfo::read(&text).expect("a valid sidecar")
    }

    #[test]
    fn labels_move_to_the_other_cpus_addresses() {
        for cpu in ["z80", "z80n"] {
            let info = info(cpu, ",\"base\":0", &[("mailbox", 0x1F00), ("start", 0)]);
            let shared = share_symbols(&info, &MEMORY_VIEWS, "68000", "z80_").expect("shares");
            assert!(shared.source.ends_with(
                "the 68000 sees.\n\
                 ; Written by `asm198x share`. Change the program, not this file.\n\
                 z80_start\tequ\t$A00000\n\
                 z80_mailbox\tequ\t$A01F00\n"
            ));
            assert_eq!(shared.shared, 2);
            assert!(shared.out_of_reach.is_empty());
        }
    }

    /// A label the other CPU can't see is reported, and never guessed at.
    /// Local labels and constants are not for sharing.
    #[test]
    fn what_cannot_be_shared_is_left_out() {
        let labels = [("start", 0), ("bank", 0x8000), ("start.loop", 2)];
        let shared = share_symbols(
            &info("z80", ",\"base\":0", &labels),
            &MEMORY_VIEWS,
            "68000",
            "",
        )
        .expect("shares");
        assert_eq!(
            (shared.shared, shared.out_of_reach),
            (1, vec!["bank".into()])
        );
        assert!(!shared.source.contains("loop") && !shared.source.contains("COMMAND"));
    }

    /// A program that runs past the end of the shared memory names the line
    /// that does it.
    #[test]
    fn a_program_too_big_for_the_shared_memory_is_refused() {
        let with_bytes = |offset, length| {
            let mut info = info("z80", ",\"base\":0", &[("start", 0)]);
            info.lines.push(debug198x::LineSpan {
                file: "sound.asm".into(),
                line: 7,
                section: 0,
                offset,
                length,
            });
            share_symbols(&info, &MEMORY_VIEWS, "68000", "")
        };
        assert!(with_bytes(0x1FF0, 0x10).is_ok());
        for (offset, length) in [(0x1FF0, 0x11), (0x2000, 1), (0x8000, 1)] {
            let refused = with_bytes(offset, length).expect_err("too big");
            assert!(
                refused.starts_with("sound.asm:7 puts bytes at $"),
                "{refused}"
            );
        }
    }

    #[test]
    fn a_mistake_is_refused() {
        let good = info("z80", ",\"base\":0", &[("start", 0)]);
        let refuse =
            |info: &DebugInfo, to| share_symbols(info, &MEMORY_VIEWS, to, "").expect_err("refused");
        assert!(refuse(&good, "6502").contains("it has 68000 and z80"));
        assert!(refuse(&good, "z80").contains("already runs on"));
        assert!(refuse(&info("6502", ",\"base\":0", &[("a", 0)]), "68000").contains("no `6502`"));
        assert!(refuse(&info("z80", ",\"base\":32768", &[("a", 0)]), "68000").contains("no label"));
        // A relocatable program has no addresses to share.
        assert!(refuse(&info("z80", "", &[("a", 0)]), "68000").contains("no label"));
        let twice = info("z80", ",\"base\":0", &[("a", 0), ("a", 1)]);
        assert!(refuse(&twice, "68000").contains("more than one address"));
    }
}
