//! Small, closed grammar for unattended Unix diagnostics. Never run the
//! caller's shell text on a match. Build each stage from validated words
//! with a system-only PATH, no inherited pager, aliases or tool options.
const ENV: &str = "/usr/bin/env -i PATH=/usr/bin:/bin:/usr/sbin:/sbin LC_ALL=C";

pub(super) fn compile(input: &str) -> Option<String> {
    if !input
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b" \t|_./:@%+=,-".contains(&b))
    {
        return None;
    }
    let mut pipeline = Vec::new();
    for stage in input.split('|') {
        let words: Vec<_> = stage.split_ascii_whitespace().collect();
        let (&cmd, args) = words.split_first()?;
        if words.len() > 32 || pipeline.len() >= 5 {
            return None;
        }
        let cmd = ["/usr/bin/", "/bin/", "/usr/sbin/", "/sbin/"]
            .iter()
            .find_map(|prefix| cmd.strip_prefix(prefix))
            .unwrap_or(cmd);
        let allowed = if pipeline.is_empty() {
            query(cmd, args)
        } else {
            filter(cmd, args)
        };
        if !allowed {
            return None;
        }
        let mut out = format!("{ENV} {cmd}");
        if matches!(
            cmd,
            "systemctl" | "journalctl" | "hostnamectl" | "timedatectl"
        ) {
            out.push_str(" --no-pager");
        }
        for arg in args {
            out.push_str(" '");
            out.push_str(arg);
            out.push('\'');
        }
        pipeline.push(out);
    }
    Some(pipeline.join(" | "))
}

fn flags(args: &[&str], allowed: &str) -> bool {
    args.iter().all(|s| {
        s.strip_prefix('-')
            .is_some_and(|f| !f.is_empty() && f.chars().all(|c| allowed.contains(c)))
    })
}

fn count(s: &str) -> bool {
    s.bytes().all(|b| b.is_ascii_digit()) && matches!(s.parse::<u32>(), Ok(1..=10000))
}

fn name(s: &str) -> bool {
    s.len() <= 255
        && s.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_@.-".contains(&b))
}

fn filter(cmd: &str, args: &[&str]) -> bool {
    match (cmd, args) {
        ("head" | "tail", []) => true,
        ("head" | "tail", ["-n", n]) => count(n),
        ("head" | "tail", [n]) => n
            .strip_prefix('-')
            .is_some_and(|n| count(n.strip_prefix('n').unwrap_or(n))),
        ("wc", args) => flags(args, "lcwm"),
        // No file operands, option-like patterns, regex programs or recursion.
        ("grep", [opts @ .., needle]) => {
            flags(opts, "Finvwc") && !needle.starts_with('-') && needle.len() <= 128
        }
        _ => false,
    }
}

fn query(cmd: &str, args: &[&str]) -> bool {
    match cmd {
        "whoami" | "groups" | "users" | "logname" | "nproc" | "arch" | "lscpu" | "lsusb"
        | "lsmod" | "lsns" | "vmstat" | "iostat" | "mpstat" => args.is_empty(),
        "swapon" => matches!(args, ["--show"] | ["-s"]),
        "pwd" => matches!(args, [] | ["-P" | "-L"]),
        "uptime" => matches!(args, [] | ["-p" | "-s"]),
        "w" => flags(args, "hfsu"),
        "who" => flags(args, "abHqu"),
        "id" => flags(args, "ugGnr"),
        "uname" => flags(args, "asnrvmpio"),
        "hostname" => matches!(args, [] | ["-s" | "-f" | "-d" | "-i" | "-I"]),
        "date" => matches!(
            args,
            [] | ["-u" | "-R" | "-I" | "-Is" | "+%s" | "+%F" | "+%T"]
        ),
        "hostnamectl" | "timedatectl" => matches!(args, [] | ["status" | "show"]),
        "df" => match args.split_last() {
            Some((path, opts)) if directory(path) => flags(opts, "ahHTiklmP"),
            _ => flags(args, "ahHTiklmP"),
        },
        "free" => flags(args, "bkmghtw"),
        "lsblk" => flags(args, "abdfilmnprSt"),
        "mount" | "findmnt" | "lspci" => args.is_empty(),
        "ps" => processes(args),
        "pgrep" | "pidof" => matches!(args, [process] if name(process)),
        "top" => matches!(args, ["-bn1"] | ["-b", "-n", "1"] | ["-b", "-n1"]),
        "ip" => {
            let args = match args {
                ["-4" | "-6" | "-br" | "-s" | "-o", rest @ ..] => rest,
                _ => args,
            };
            matches!(
                args,
                ["a" | "addr" | "address" | "r" | "route" | "link" | "neigh" | "rule"]
                    | [
                        "addr" | "address" | "route" | "link" | "neigh" | "rule",
                        "show" | "list"
                    ]
            ) || matches!(args, ["addr" | "link", "show", "dev", dev] if name(dev))
        }
        "ss" => flags(args, "46atuxlnpsreo"),
        "netstat" => flags(args, "46atuxlnpsrei"),
        "ifconfig" => matches!(args, [] | ["-a"]),
        "systemctl" => service(args),
        "journalctl" => journal(args),
        "dmesg" => flags(args, "THkx"),
        "cat" | "head" | "tail" | "wc" | "grep" => {
            let Some((path, opts)) = args.split_last() else {
                return false;
            };
            system_file(path) && (cmd == "cat" && opts.is_empty() || filter(cmd, opts))
        }
        "ls" | "du" | "stat" => {
            let opts = match args.split_last() {
                Some((path, rest)) if directory(path) || system_file(path) => rest,
                _ if cmd == "ls" => args,
                _ => return false,
            };
            match cmd {
                "ls" => flags(opts, "laAhitrdnFS1"),
                "du" => flags(opts, "shxkm"),
                _ => opts.is_empty(),
            }
        }
        _ => false,
    }
}

fn processes(args: &[&str]) -> bool {
    let args = match args {
        [
            rest @ ..,
            "--sort=-%cpu" | "--sort=-%mem" | "--sort=-rss" | "--sort=-pcpu" | "--sort=-pmem",
        ] => rest,
        _ => args,
    };
    match args {
        [] | ["aux" | "ax" | "auxww" | "-ef" | "-e" | "-A" | "-aux" | "-efH"] => true,
        ["-p", pid] => pid.bytes().all(|b| b.is_ascii_digit()),
        ["-eo", fields] => fields.split(',').all(|f| {
            matches!(
                f,
                "pid"
                    | "ppid"
                    | "user"
                    | "uid"
                    | "comm"
                    | "cmd"
                    | "args"
                    | "stat"
                    | "rss"
                    | "vsz"
                    | "etime"
                    | "pcpu"
                    | "pmem"
                    | "%cpu"
                    | "%mem"
            )
        }),
        _ => false,
    }
}

// Arbitrary application files belong to the separately rooted SFTP tools.
// In particular, never allow arbitrary /proc paths, devices or user secrets.
fn system_file(path: &str) -> bool {
    matches!(
        path,
        "/etc/os-release"
            | "/usr/lib/os-release"
            | "/etc/issue"
            | "/etc/hostname"
            | "/etc/hosts"
            | "/etc/resolv.conf"
            | "/proc/cpuinfo"
            | "/proc/meminfo"
            | "/proc/loadavg"
            | "/proc/uptime"
            | "/proc/version"
            | "/proc/stat"
            | "/proc/diskstats"
            | "/proc/mounts"
            | "/proc/partitions"
            | "/proc/swaps"
            | "/proc/net/dev"
            | "/proc/net/route"
            | "/proc/sys/kernel/osrelease"
    )
}

fn directory(path: &str) -> bool {
    matches!(
        path.trim_end_matches('/'),
        "" | "."
            | "/etc"
            | "/var"
            | "/var/log"
            | "/opt"
            | "/usr"
            | "/usr/local"
            | "/srv"
            | "/home"
            | "/tmp"
            | "/run"
            | "/boot"
    )
}

fn service(args: &[&str]) -> bool {
    let args: Vec<_> = args
        .iter()
        .copied()
        .filter(|a| {
            !matches!(
                *a,
                "--no-pager"
                    | "--no-legend"
                    | "--failed"
                    | "--all"
                    | "-l"
                    | "--full"
                    | "--type=service"
                    | "--state=running"
                    | "--state=failed"
            )
        })
        .collect();
    match args.as_slice() {
        [] | ["list-units" | "list-unit-files" | "list-timers" | "is-system-running"] => true,
        [
            "status" | "is-active" | "is-enabled" | "is-failed",
            units @ ..,
        ] => units.iter().all(|unit| name(unit)),
        _ => false,
    }
}

fn journal(mut args: &[&str]) -> bool {
    while !args.is_empty() {
        args = match args {
            [
                "--no-pager" | "-b" | "-k" | "-xe" | "-x" | "-e" | "-r" | "--disk-usage",
                rest @ ..,
            ] => rest,
            ["-u" | "--unit", unit, rest @ ..] if name(unit) => rest,
            ["-n" | "--lines", n, rest @ ..] if count(n) => rest,
            [
                "-p",
                "err" | "warning" | "crit" | "info" | "0" | "1" | "2" | "3" | "4",
                rest @ ..,
            ] => rest,
            [opt, rest @ ..]
                if opt.strip_prefix("--unit=").is_some_and(name)
                    || opt
                        .strip_prefix("--lines=")
                        .or_else(|| opt.strip_prefix("-n"))
                        .is_some_and(count) =>
            {
                rest
            }
            _ => return false,
        };
    }
    true
}

#[cfg(test)]
mod tests;
