//! Closed grammar for unattended Unix diagnostics. Only the compiler can
//! construct a query. An unrecognized operation requires the same approval
//! as a write, even when it is in a branch that might never execute.
mod shell;
pub(super) mod text;
mod tools;
pub(super) use shell::{Plan, candidate, plan};

#[cfg(test)]
fn compile(input: &str) -> Result<String, Review> {
    match plan(input, &Default::default()).map_err(|e| e.severity)? {
        Plan::Shell(script) => Ok(script),
        Plan::Batch(_) => Err(Review::Unknown),
    }
}

const ENV: &str = "/usr/bin/env -i PATH=/usr/bin:/bin:/usr/sbin:/sbin LC_ALL=C";

fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Review {
    Unknown,
    Write,
}

fn system_command(cmd: &str) -> &str {
    ["/usr/bin/", "/bin/", "/usr/sbin/", "/sbin/"]
        .iter()
        .find_map(|prefix| cmd.strip_prefix(prefix))
        .unwrap_or(cmd)
}

fn command(cmd: &str, args: &[&str], piped: bool) -> Result<String, Review> {
    let cmd = system_command(cmd);
    let permitted = if piped {
        text::filter(cmd, args)
    } else {
        query(cmd, args)
    };
    if !permitted {
        return Err(if writes(cmd, args) {
            Review::Write
        } else {
            Review::Unknown
        });
    }
    Ok(render(cmd, args))
}

fn render(cmd: &str, args: &[&str]) -> String {
    let mut out = format!("{ENV} {cmd}");
    if matches!(
        cmd,
        "systemctl" | "journalctl" | "hostnamectl" | "timedatectl" | "systemd-analyze"
    ) {
        out.push_str(" --no-pager");
    }
    if cmd == "lsof" {
        // Keep port lookups numeric, including when the caller omitted -nP.
        out.push_str(" -nP");
    }
    for arg in args {
        out.push(' ');
        out.push_str(&quote(arg));
    }
    out
}

// This classification only explains a refusal. It can never grant access.
fn writes(cmd: &str, args: &[&str]) -> bool {
    match cmd {
        "rm" | "rmdir" | "mv" | "cp" | "touch" | "install" | "mkdir" | "chmod" | "chown"
        | "kill" | "pkill" | "tee" | "reboot" | "shutdown" | "truncate" => true,
        "systemctl" => args
            .iter()
            .find(|arg| !arg.starts_with('-'))
            .is_some_and(|verb| {
                matches!(
                    *verb,
                    "restart"
                        | "start"
                        | "stop"
                        | "reload"
                        | "enable"
                        | "disable"
                        | "mask"
                        | "unmask"
                        | "daemon-reload"
                        | "edit"
                        | "set-property"
                        | "reset-failed"
                )
            }),
        "journalctl" => args
            .iter()
            .any(|a| a.starts_with("--vacuum-") || matches!(*a, "--rotate" | "--flush")),
        "sort" => args
            .iter()
            .any(|a| a.starts_with("-o") || a.starts_with("--output")),
        "sed" => args
            .iter()
            .any(|a| a.starts_with("-i") || a.starts_with("--in-place")),
        "date" => args
            .iter()
            .any(|a| a.starts_with("-s") || a.starts_with("--set")),
        "find" => args.contains(&"-delete"),
        _ => false,
    }
}

pub(super) fn flags(args: &[&str], allowed: &str) -> bool {
    args.iter().all(|s| {
        s.strip_prefix('-')
            .is_some_and(|f| !f.is_empty() && f.chars().all(|c| allowed.contains(c)))
    })
}

pub(super) fn count(s: &str) -> bool {
    s.bytes().all(|b| b.is_ascii_digit()) && matches!(s.parse::<u32>(), Ok(1..=10000))
}

fn name(s: &str) -> bool {
    s.len() <= 255
        && s.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_@.-".contains(&b))
}

fn query(cmd: &str, args: &[&str]) -> bool {
    match cmd {
        "true" | "false" => args.is_empty(),
        "echo" => {
            let rest = args.strip_prefix(&["-n"]).unwrap_or(args);
            !rest
                .first()
                .is_some_and(|s| matches!(*s, "-e" | "-E" | "--version" | "--help"))
                && rest.iter().all(|s| !s.contains('\\'))
        }
        "printf" => text::printf(args),
        "test" => match args {
            ["-e" | "-r" | "-f" | "-d" | "-s" | "-L" | "-x" | "-w", path] => {
                directory(path) || system_file(path)
            }
            ["-n" | "-z", _] => true,
            [a, "=" | "!=", b] => !a.starts_with('-') && !b.starts_with('-'),
            _ => false,
        },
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
        "pgrep" => matches!(args, [opts @ .., process] if name(process) && flags(opts, "aflxonc")),
        "pidof" => matches!(args, [process] if name(process)),
        "pstree" => match args.split_last() {
            Some((pid, opts)) if pid.parse::<u32>().is_ok() => flags(opts, "apnsuAclg"),
            _ => flags(args, "apnsuAclg"),
        },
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
        "journalctl" => journal(args, false, |_| {}),
        "dmesg" => flags(args, "THkx"),
        "cat" | "sha256sum" | "md5sum" => !args.is_empty() && args.iter().all(|p| system_file(p)),
        "head" | "tail" | "wc" | "grep" | "cut" | "sort" | "uniq" | "sed" | "awk" => {
            let Some((path, opts)) = args.split_last() else {
                return false;
            };
            system_file(path) && text::filter(cmd, opts)
        }
        "ls" | "du" | "stat" | "file" | "readlink" => {
            let opts = match args.split_last() {
                Some((path, rest)) if directory(path) || system_file(path) => rest,
                _ if cmd == "ls" => args,
                _ => return false,
            };
            match cmd {
                "ls" => flags(opts, "laAhitrdnFS1"),
                "du" => flags(opts, "shxkm"),
                "file" => flags(opts, "bi"),
                "readlink" => flags(opts, "fen"),
                "stat" => matches!(
                    opts,
                    [] | [
                        "-c",
                        "%s" | "%n" | "%a" | "%U" | "%G" | "%y" | "%Y" | "%n %s" | "%n %s %y"
                    ]
                ),
                _ => false,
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
        ["-p", pid] => pid.parse::<u32>().is_ok(),
        ["-p", pid, "-o", fields] if pid.parse::<u32>().is_ok() => process_fields(fields),
        ["-eo" | "-o", fields] | ["-e", "-o", fields] => process_fields(fields),
        _ => false,
    }
}

fn process_fields(fields: &str) -> bool {
    fields.split(',').all(|f| {
        matches!(
            f.strip_suffix('=').unwrap_or(f),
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
                | "etimes"
                | "time"
                | "state"
                | "start"
                | "lstart"
                | "pcpu"
                | "pmem"
                | "%cpu"
                | "%mem"
        )
    })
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
    !path.is_empty()
        && matches!(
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

fn service(mut args: &[&str]) -> bool {
    let mut verb = None;
    let mut units = 0;
    let mut properties = false;
    let mut value_only = false;
    while let Some((&arg, rest)) = args.split_first() {
        args = rest;
        match arg {
            "--no-pager" | "--no-legend" | "--failed" | "--all" | "-l" | "--full" | "-q"
            | "--quiet" | "--type=service" | "--state=running" | "--state=failed" | "--plain" => {}
            "--type" | "-t" if args.first() == Some(&"service") => args = &args[1..],
            "--state" if matches!(args.first(), Some(&"running" | &"failed")) => args = &args[1..],
            "--value" => value_only = true,
            "-p" | "--property" => {
                let Some((&list, rest)) = args.split_first() else {
                    return false;
                };
                if !property_list(list) {
                    return false;
                }
                args = rest;
                properties = true;
            }
            _ if arg
                .strip_prefix("--property=")
                .or_else(|| arg.strip_prefix("-p"))
                .is_some_and(property_list) =>
            {
                properties = true
            }
            _ if verb.is_none() => verb = Some(arg),
            _ if name(arg) => units += 1,
            _ => return false,
        }
    }
    if verb == Some("show") {
        // Unfiltered show also exposes environment variables and command lines.
        return properties;
    }
    !properties
        && !value_only
        && match verb {
            None | Some("list-units" | "list-unit-files" | "list-timers" | "is-system-running") => {
                units == 0
            }
            Some("status" | "is-active" | "is-enabled" | "is-failed") => true,
            _ => false,
        }
}

fn property_list(list: &str) -> bool {
    list.split(',').all(|p| {
        matches!(
            p,
            "Id" | "Names"
                | "Description"
                | "Type"
                | "LoadState"
                | "ActiveState"
                | "SubState"
                | "UnitFileState"
                | "MainPID"
                | "ExecMainPID"
                | "ExecMainCode"
                | "ExecMainStatus"
                | "StatusText"
                | "Result"
                | "NRestarts"
                | "Restart"
                | "FragmentPath"
                | "DropInPaths"
                | "WorkingDirectory"
                | "User"
                | "Group"
                | "StandardOutput"
                | "StandardError"
                | "TimeoutStartUSec"
                | "TimeoutStopUSec"
                | "ActiveEnterTimestamp"
                | "ActiveExitTimestamp"
                | "InactiveEnterTimestamp"
                | "ExecMainStartTimestamp"
                | "ExecMainExitTimestamp"
                | "MemoryCurrent"
                | "MemoryMax"
                | "CPUUsageNSec"
                | "TasksCurrent"
                | "ControlGroup"
        )
    })
}

fn journal_time(value: &str) -> bool {
    !value.trim().is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" +:-.".contains(&b))
}

// Emit only the validated portion of each option. Unit names and free-form
// times are always replaced, including the --option=value spellings.
fn journal(mut args: &[&str], extended: bool, mut emit: impl FnMut(&[&str])) -> bool {
    while !args.is_empty() {
        let (safe, rest) = match args {
            [
                "--utc" | "--no-hostname" | "--reverse" | "--list-boots" | "--header" | "--quiet"
                | "-q",
                rest @ ..,
            ] if extended => (&args[..1], rest),
            [
                "-o" | "--output",
                "short-full" | "short-unix" | "short-iso-precise" | "short-monotonic",
                rest @ ..,
            ] if extended => (&args[..2], rest),
            [
                "--no-pager" | "-b" | "-k" | "-xe" | "-x" | "-e" | "-r" | "--disk-usage",
                rest @ ..,
            ] => (&args[..1], rest),
            ["-u" | "--unit", unit, rest @ ..] if name(unit) => (&["-u", "UNIT"][..], rest),
            ["-n" | "--lines", n, rest @ ..] if count(n) => (&args[..2], rest),
            ["-S" | "--since", value, rest @ ..] if journal_time(value) => {
                (&["--since", "TIME"][..], rest)
            }
            ["-U" | "--until", value, rest @ ..] if journal_time(value) => {
                (&["--until", "TIME"][..], rest)
            }
            [
                "-o" | "--output",
                "short" | "short-iso" | "short-precise" | "cat" | "json",
                rest @ ..,
            ] => (&args[..2], rest),
            [opt, rest @ ..] if opt.strip_prefix("--since=").is_some_and(journal_time) => {
                (&["--since", "TIME"][..], rest)
            }
            [opt, rest @ ..] if opt.strip_prefix("--until=").is_some_and(journal_time) => {
                (&["--until", "TIME"][..], rest)
            }
            [
                "-p",
                "err" | "warning" | "crit" | "info" | "0" | "1" | "2" | "3" | "4",
                rest @ ..,
            ] => (&args[..2], rest),
            [opt, rest @ ..] if opt.strip_prefix("--unit=").is_some_and(name) => {
                (&["-u", "UNIT"][..], rest)
            }
            [opt, rest @ ..]
                if opt
                    .strip_prefix("--lines=")
                    .or_else(|| opt.strip_prefix("-n"))
                    .is_some_and(count) =>
            {
                (&args[..1], rest)
            }
            _ => return false,
        };
        emit(safe);
        args = rest;
    }
    true
}

#[cfg(test)]
mod tests;
