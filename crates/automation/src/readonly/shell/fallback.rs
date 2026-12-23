//! The model can only approve a complete, locally rebuilt plan. Never send
//! source text, paths or arbitrary operands to the classifier.
use super::super::{count, flags, name, process_fields, system_file};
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
            Plan::Batch(compiler.paths(root).ok()?)
        }
        _ => return None,
    };
    let checks = compiler.checks?;
    (1..=16)
        .contains(&(checks.len() + compiler.joined_checks))
        .then_some((plan, checks))
}

// Keep validated options and bounded counts. Replace identifiers and free
// text even when they look numeric or are supplied through a variable.
fn filter(cmd: &str, args: &[&str]) -> Option<String> {
    match (cmd, args) {
        ("head" | "tail", [opt @ ("--lines" | "--bytes" | "-c"), n]) if count(n) => {
            Some(format!("{cmd} {opt} {n}"))
        }
        ("head" | "tail", [arg]) => {
            let (opt, n) = arg.split_once('=')?;
            (matches!(opt, "--lines" | "--bytes") && count(n)).then(|| format!("{cmd} {opt}={n}"))
        }
        ("grep", [opts @ .., pattern])
            if !pattern.starts_with('-')
                && pattern.len() <= 256
                && !pattern.contains(['\r', '\n'])
                && opts.iter().all(|opt| {
                    flags(&[opt], "FEinvwcxohsq")
                        || matches!(
                            *opt,
                            "--fixed-strings"
                                | "--ignore-case"
                                | "--line-number"
                                | "--invert-match"
                                | "--count"
                                | "--quiet"
                                | "--word-regexp"
                        )
                }) =>
        {
            Some(format!("grep {} PATTERN", opts.join(" ")))
        }
        ("wc", ["--lines" | "--bytes" | "--words" | "--chars"])
        | ("sort", ["--reverse" | "--numeric-sort" | "--unique"])
        | ("uniq", ["--count" | "--repeated" | "--unique"]) => Some(format!("{cmd} {}", args[0])),
        ("sort", _) if sort_key(args) => Some(format!("sort {}", args.join(" "))),
        _ => None,
    }
}

fn sort_key(args: &[&str]) -> bool {
    let (opts, key) = match args {
        [opts @ .., "-k", key] => (opts, *key),
        [opts @ .., key] if key.starts_with("-k") => (opts, &key[2..]),
        _ => return false,
    };
    let field = |s: &str| count(s.trim_end_matches(['n', 'r', 'h']));
    flags(opts, "nrufhVbg")
        && key
            .split_once(',')
            .map_or_else(|| field(key), |(a, b)| field(a) && field(b))
}

// Require both values. A delay alone would start an unbounded sampler.
fn sample<'a>(args: &'a [&'a str]) -> Option<&'a [&'a str]> {
    let [opts @ .., delay, samples] = args else {
        return None;
    };
    let bounded =
        |s: &str, max| count(s) && !s.starts_with('0') && s.parse::<u32>().is_ok_and(|n| n <= max);
    (bounded(delay, 5) && bounded(samples, 6)).then_some(opts)
}

fn port(value: &str) -> bool {
    value.strip_prefix(':').is_some_and(|s| {
        s.bytes().all(|b| b.is_ascii_digit()) && matches!(s.parse::<u16>(), Ok(1..))
    })
}

fn socket_query(mut args: &[&str]) -> Option<String> {
    let mut selected = None;
    let mut listen = false;
    let mut flags_out = String::from("-nP");
    while let Some((&arg, rest)) = args.split_first() {
        args = rest;
        if flags(&[arg], "nPat") {
            for flag in arg.chars().skip(1) {
                if !flags_out.contains(flag) {
                    flags_out.push(flag);
                }
            }
            continue;
        }
        if arg == "-sTCP:LISTEN" && !listen {
            listen = true;
            continue;
        }
        if selected.is_some() {
            return None;
        }
        let selector = match (arg, rest) {
            ("-i", [value, tail @ ..]) if !value.starts_with('-') => {
                args = tail;
                *value
            }
            _ => arg.strip_prefix("-i")?,
        };
        let protocol = ["TCP", "UDP"]
            .into_iter()
            .find(|p| selector.starts_with(p))
            .unwrap_or("");
        let number = &selector[protocol.len()..];
        if !number.is_empty() && !port(number) {
            return None;
        }
        let suffix = if number.is_empty() { "" } else { ":PORT" };
        selected = Some(format!("-i{protocol}{suffix}"));
    }
    let state = if listen { " -sTCP:LISTEN" } else { "" };
    Some(format!("lsof {flags_out} {}{state}", selected?))
}

pub(super) fn diagnostic(cmd: &str, args: &[&str], piped: bool) -> Option<String> {
    if piped {
        return filter(cmd, args);
    }
    if let [opts @ .., path] = args
        && system_file(path)
        && let Some(check) = filter(cmd, opts)
    {
        return Some(format!("{check} SYSTEM_FILE"));
    }
    if let Some(opts) = sample(args) {
        let allowed = match cmd {
            "vmstat" => flags(opts, "anwt"),
            "iostat" => flags(opts, "cdxzkmt"),
            "mpstat" => matches!(opts, [] | ["-P", "ALL"]),
            _ => false,
        };
        if allowed {
            return Some(format!("{cmd} {}", args.join(" ")));
        }
    }
    let fixed = match (cmd, args) {
        ("date", [fmt] | ["-u", fmt])
            if fmt.starts_with('+')
                && fmt.len() <= 96
                && fmt
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"+%:/ _.-".contains(&c)) =>
        {
            // A date format can also contain arbitrary literal text.
            let utc = if args.len() == 2 { " -u" } else { "" };
            let format = match *fmt {
                "+%Y-%m-%d %H:%M:%S"
                | "+%Y-%m-%d"
                | "+%F %T"
                | "+%Y%m%d"
                | "+%Y-%m-%dT%H:%M:%S%z" => super::super::quote(fmt),
                _ => "+FORMAT".into(),
            };
            return Some(format!("date{utc} {format}"));
        }
        ("ps", ["-C", process, "-o", fields]) if name(process) && process_fields(fields) => {
            return Some(format!("ps -C PROCESS -o {fields}"));
        }
        ("ps", [base @ .., sort])
            if super::super::processes(base)
                && !base.iter().any(|arg| arg.starts_with("--sort"))
                && sort.strip_prefix("--sort=").is_some_and(|keys| {
                    keys.split(',').all(|key| {
                        let key = key.strip_prefix(['+', '-']).unwrap_or(key);
                        !key.ends_with('=') && process_fields(key)
                    })
                }) =>
        {
            let mut words = args.to_vec();
            if base.first() == Some(&"-p") {
                words[1] = "PID";
            }
            return Some(format!("ps {}", words.join(" ")));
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
            args
        }
        ("ss", [opts @ .., direction @ ("sport" | "dport"), "=", value])
            if flags(opts, "46atuxlnpsreo") && port(value) =>
        {
            return Some(
                [&["ss"], opts, &[*direction, "=", ":PORT"]]
                    .concat()
                    .join(" "),
            );
        }
        ("lsof", _) => return socket_query(args),
        ("journalctl", _) => {
            let mut query = String::from("journalctl");
            return super::super::journal(args, true, |words| {
                for word in words {
                    query.push(' ');
                    query.push_str(word);
                }
            })
            .then_some(query);
        }
        ("systemctl", _) => {
            let words = args
                .iter()
                .copied()
                .filter(|a| {
                    !matches!(
                        *a,
                        "--no-pager" | "--no-legend" | "--all" | "--plain" | "--full"
                    )
                })
                .collect::<Vec<_>>();
            match words.as_slice() {
                ["list-dependencies", unit] if name(unit) => {}
                ["list-sockets" | "list-jobs" | "list-machines" | "list-paths" | "list-slices"] => {
                }
                _ => return None,
            }
            let mut query = String::from("systemctl");
            let mut seen_verb = false;
            for &arg in args {
                query.push(' ');
                if arg.starts_with('-') {
                    query.push_str(arg);
                } else if seen_verb {
                    query.push_str("UNIT");
                } else {
                    query.push_str(arg);
                    seen_verb = true;
                }
            }
            return Some(query);
        }
        ("df", opts)
            if opts.iter().all(|a| {
                flags(&[a], "ahHTiklmP")
                    || matches!(
                        *a,
                        "--human-readable" | "--print-type" | "--total" | "--local" | "--inodes"
                    )
            }) =>
        {
            opts
        }
        ("free", opts)
            if opts.iter().all(|a| {
                matches!(
                    *a,
                    "--human" | "--wide" | "--total" | "--mega" | "--giga" | "--mebi" | "--gibi"
                )
            }) =>
        {
            opts
        }
        ("nginx", ["-v" | "-V"])
        | ("openssl", ["version"] | ["version", "-a"])
        | ("ss", ["-s" | "--summary"])
        | (
            "ip",
            [
                "-br" | "-j" | "-s",
                "a" | "r" | "addr" | "link" | "route",
                "show",
            ],
        )
        | ("ip", ["-j", "a" | "r" | "addr" | "link" | "route"])
        | ("uptime", ["--pretty" | "--since"])
        | ("lsblk", ["--json" | "--fs" | "--list" | "--topology"])
        | ("systemd-analyze", ["time" | "blame" | "critical-chain"])
        | ("ip", ["-4" | "-6", "route", "show", "default"])
        | ("ip", ["route", "show", "default"])
        | (
            "getconf",
            ["LONG_BIT" | "PAGESIZE" | "PAGE_SIZE" | "_NPROCESSORS_ONLN" | "_PHYS_PAGES"],
        )
        | ("nproc", ["--all"])
        | ("uname", ["--all" | "--kernel-name" | "--kernel-release" | "--machine"])
        | ("lscpu", ["-e" | "--extended" | "--json"])
        | ("vmstat", ["-s" | "-d" | "-w" | "-a"])
        | ("iostat", ["-x" | "-xz" | "-dx" | "-dxz" | "-c"])
        | ("mpstat", ["-P", "ALL"])
        | ("top", ["-b", "-n", "1", "-o", "%CPU" | "%MEM"])
        | ("lsmem" | "lsipc" | "ipcs" | "lslocks" | "lsns" | "systemd-analyze", []) => args,
        _ => return None,
    };
    Some(
        std::iter::once(cmd)
            .chain(fixed.iter().copied())
            .collect::<Vec<_>>()
            .join(" "),
    )
}
