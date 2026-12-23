//! The model can only approve a complete, locally rebuilt plan. Never send
//! source text, paths or arbitrary operands to the classifier.
use super::super::{count, flags, name, process_fields};
use super::*;
use terust_vault::mcp::{Access, Files};

pub(crate) fn candidate(
    input: &str,
    policy: &Policy,
    risks: &[RiskSpan],
) -> Option<(Plan, Vec<String>)> {
    if policy.access != Access::AskBeforeChanges
        || risks.is_empty()
        || risks.iter().any(|risk| risk.kind != RiskKind::Unverified)
    {
        return None;
    }
    let tree = parse(input).ok()?;
    let root = tree.root_node();
    let mut compiler = Compiler::new(input, policy);
    compiler.checks = Some(Vec::new());
    let plan = match compiler.statement(root, false, 0) {
        Ok(script) if script.len() <= 65536 => Plan::Shell(script),
        Err(Unknown) if policy.files != Files::Disabled => {
            compiler = Compiler::new(input, policy);
            compiler.checks = Some(Vec::new());
            Plan::Files(compiler.paths(root).ok()?)
        }
        _ => return None,
    };
    let checks = compiler.checks?;
    (1..=16).contains(&checks.len()).then_some((plan, checks))
}

// Only fixed vocabulary may be copied into a template. Variable arguments
// get a typed placeholder, even if they were quoted or bound to a variable.
pub(super) fn diagnostic(cmd: &str, args: &[&str], piped: bool) -> Option<String> {
    if piped {
        return match (cmd, args) {
            ("head" | "tail", ["--lines", n]) if count(n) => Some(format!("{cmd} --lines COUNT")),
            (
                "grep",
                [
                    opt @ ("--fixed-strings" | "--ignore-case" | "--line-number"),
                    pattern,
                ],
            ) if !pattern.starts_with('-')
                && pattern.len() <= 256
                && !pattern.contains(['\r', '\n']) =>
            {
                Some(format!("grep {opt} PATTERN"))
            }
            ("wc", ["--lines" | "--bytes" | "--words"])
            | ("sort", ["--reverse" | "--numeric-sort" | "--unique"])
            | ("uniq", ["--count" | "--repeated" | "--unique"]) => {
                Some(format!("{cmd} {}", args[0]))
            }
            _ => None,
        };
    }
    let fixed = match (cmd, args) {
        ("date", [fmt] | ["-u", fmt])
            if fmt.starts_with('+')
                && fmt.len() <= 96
                && fmt
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"+%:/ _.-".contains(&c)) =>
        {
            return Some("date +FORMAT".into());
        }
        ("ps", ["-C", process, "-o", fields]) if name(process) && process_fields(fields) => {
            return Some("ps -C PROCESS -o FIELDS".into());
        }
        ("ps", ["-eo", fields, sort])
            if process_fields(fields)
                && matches!(
                    *sort,
                    "--sort=pid" | "--sort=-etime" | "--sort=-vsz" | "--sort=-time"
                ) =>
        {
            return Some(format!("ps -eo FIELDS {sort}"));
        }
        ("lsblk", [opts @ .., "-o" | "--output", columns])
            if flags(opts, "abdfilmnprSt")
                && columns.split(',').all(|c| {
                    matches!(
                        c,
                        "NAME"
                            | "KNAME"
                            | "MAJ:MIN"
                            | "RM"
                            | "SIZE"
                            | "RO"
                            | "TYPE"
                            | "FSTYPE"
                            | "MOUNTPOINT"
                            | "MOUNTPOINTS"
                            | "MODEL"
                            | "FSUSE%"
                            | "FSAVAIL"
                    )
                }) =>
        {
            return Some("lsblk --output COLUMNS".into());
        }
        ("ss", [opts @ .., "sport" | "dport", "=", port])
            if flags(opts, "46atuxlnpsreo")
                && port.strip_prefix(':').is_some_and(|s| {
                    s.bytes().all(|b| b.is_ascii_digit()) && matches!(s.parse::<u16>(), Ok(1..))
                }) =>
        {
            return Some("ss PORT_FILTER".into());
        }
        ("systemctl", ["list-dependencies", unit]) if name(unit) => {
            return Some(format!("systemctl {} UNIT", args[0]));
        }
        ("ip", ["-4" | "-6", "route", "show", "default"])
        | ("ip", ["route", "show", "default"])
        | (
            "getconf",
            ["LONG_BIT" | "PAGESIZE" | "PAGE_SIZE" | "_NPROCESSORS_ONLN" | "_PHYS_PAGES"],
        )
        | ("nproc", ["--all"])
        | ("uname", ["--all" | "--kernel-name" | "--kernel-release" | "--machine"])
        | ("df", ["--human-readable" | "--print-type" | "--total"])
        | ("lscpu", ["-e" | "--extended" | "--json"])
        | ("vmstat", ["-s" | "-d" | "-w" | "-a"])
        | ("iostat", ["-x" | "-xz" | "-dx" | "-dxz" | "-c"])
        | ("mpstat", ["-P", "ALL"])
        | ("top", ["-b", "-n", "1", "-o", "%CPU" | "%MEM"])
        | ("systemctl", ["list-sockets" | "list-jobs" | "list-machines"])
        | ("journalctl", ["--list-boots" | "--header"])
        | ("lsmem" | "arch" | "logname" | "groups" | "lsipc" | "ipcs", []) => args,
        _ => return None,
    };
    Some(
        std::iter::once(cmd)
            .chain(fixed.iter().copied())
            .collect::<Vec<_>>()
            .join(" "),
    )
}
