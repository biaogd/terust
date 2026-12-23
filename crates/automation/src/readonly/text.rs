//! Filters take stdin only. A system file, where allowed, is checked separately.
use super::{count, flags};

pub(super) fn filter(cmd: &str, args: &[&str]) -> bool {
    match (cmd, args) {
        ("head" | "tail", []) => true,
        ("head" | "tail", ["-n", n]) => count(n),
        ("head" | "tail", [n]) => n
            .strip_prefix('-')
            .is_some_and(|n| count(n.strip_prefix('n').unwrap_or(n))),
        ("wc", args) => flags(args, "lcwm"),
        ("grep", [opts @ .., needle]) => {
            let opts = opts.strip_suffix(&["--"]).unwrap_or(opts);
            grep_options(opts)
                && !needle.starts_with('-')
                && needle.len() <= 256
                && !needle.contains(['\n', '\r'])
        }
        ("sort", args) => flags(args, "nrufhVbg"),
        ("uniq", args) => flags(args, "cdiu"),
        ("cut", args) => cut(args),
        ("tr", [a, b]) if !a.starts_with('-') => !b.starts_with('-'),
        ("tr", ["-s" | "-d", a]) => !a.starts_with('-'),
        ("tr", ["-s" | "-ds", a, b]) => !a.starts_with('-') && !b.starts_with('-'),
        ("sha256sum" | "md5sum", []) => true,
        _ => false,
    }
}

fn grep_options(mut opts: &[&str]) -> bool {
    while let Some((&opt, rest)) = opts.split_first() {
        opts = rest;
        if matches!(opt, "-m" | "-A" | "-B" | "-C") {
            let Some((&n, rest)) = opts.split_first() else {
                return false;
            };
            if !count(n) {
                return false;
            }
            opts = rest;
        } else if !flags(&[opt], "FEinvwcxohs")
            && !["-m", "-A", "-B", "-C"]
                .iter()
                .any(|flag| opt.strip_prefix(flag).is_some_and(count))
        {
            return false;
        }
    }
    true
}

fn cut(mut args: &[&str]) -> bool {
    let mut fields = false;
    while let Some((&opt, rest)) = args.split_first() {
        args = rest;
        if opt == "-s" {
            continue;
        }
        let Some(kind) = opt.get(..2) else {
            return false;
        };
        let value = if opt.len() == 2 {
            let Some((&next, rest)) = args.split_first() else {
                return false;
            };
            args = rest;
            next
        } else {
            &opt[2..]
        };
        match kind {
            "-d" if value.len() == 1 && value.is_ascii() => {}
            "-f" | "-c" | "-b"
                if !fields
                    && value.split(',').all(|range| {
                        range.split_once('-').map_or_else(
                            || count(range),
                            |(lo, hi)| {
                                (!lo.is_empty() || !hi.is_empty())
                                    && (lo.is_empty() || count(lo))
                                    && (hi.is_empty() || count(hi))
                            },
                        )
                    }) =>
            {
                fields = true
            }
            _ => return false,
        }
    }
    fields
}

// No dynamic widths, %b escapes, or extra format programs.
pub(super) fn printf(args: &[&str]) -> bool {
    let Some((&format, values)) = args.split_first() else {
        return false;
    };
    if format.starts_with('-') || format.len() > 512 {
        return false;
    }
    let mut chars = format.chars();
    let mut placeholders = 0;
    while let Some(c) = chars.next() {
        match c {
            '%' => match chars.next() {
                Some('s' | 'd') => placeholders += 1,
                Some('%') => {}
                _ => return false,
            },
            '\\' if !matches!(chars.next(), Some('n' | 't' | '\\')) => return false,
            _ => {}
        }
    }
    if placeholders == 0 {
        values.is_empty()
    } else {
        values.len().is_multiple_of(placeholders)
    }
}
