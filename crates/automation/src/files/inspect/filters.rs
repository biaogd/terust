//! Apply a short pipeline locally to a bounded, already authorized file.
use super::*;
use crate::readonly::{count, flags};

#[test]
fn local_file_filters_preserve_counts_no_match_and_pipeline_status() -> Result<()> {
    let apply = |cmd, args: &[&str], file, input: &[u8]| {
        Filter::parse(cmd, args, file)
            .unwrap()
            .0
            .apply(input.to_vec(), "app.log")
    };
    let input = b"ok\nError\nerrOr\nok";
    assert_eq!(
        apply("wc", &["-l"], true, input)?,
        (0, b"3 app.log\n".to_vec())
    );
    assert_eq!(apply("grep", &["absent"], true, input)?, (1, vec![]));
    let (code, data) = apply("grep", &["-in", "error"], true, input)?;
    assert_eq!(
        (code, data.as_slice()),
        (0, b"2:Error\n3:errOr\n".as_slice())
    );
    assert_eq!(
        apply("tail", &["-1"], false, &data)?,
        (0, b"3:errOr\n".to_vec())
    );
    let (_, sorted) = apply("sort", &[], false, b"b\na\nb\n")?;
    assert_eq!(
        apply("uniq", &["-c"], false, &sorted)?,
        (0, b"      1 a\n      2 b\n".to_vec())
    );
    assert!(apply("grep", &["-n", "x"], true, &b"x\n".repeat(LIMIT / 2)).is_err());
    Ok(())
}

#[derive(Debug)]
pub(super) enum Filter {
    Count {
        bytes: bool,
        file: bool,
    },
    Grep {
        needle: String,
        number: bool,
        insensitive: bool,
    },
    Head(usize),
    Tail(usize),
    Sort,
    Uniq(bool),
}

impl Filter {
    pub(super) fn parse(cmd: &str, args: &[&str], file: bool) -> Option<(Self, String)> {
        let suffix = if file { " FILE" } else { "" };
        match (cmd, args) {
            ("wc", ["-l" | "-c"]) => Some((
                Self::Count {
                    bytes: args[0] == "-c",
                    file,
                },
                format!("wc {}{suffix}", args[0]),
            )),
            ("grep", [opts @ .., needle])
                if flags(opts, "inF")
                    && !needle.starts_with('-')
                    && !needle.is_empty()
                    && needle.len() <= 256
                    && needle.is_ascii()
                    && !needle.contains(['\n', '\r', '\0']) =>
            {
                let opts = opts.concat();
                if !opts.contains('F') && needle.contains(['.', '^', '$', '[', '*', '\\']) {
                    return None;
                }
                let number = opts.contains('n');
                let insensitive = opts.contains('i');
                let flags = format!(
                    "-F{}{}",
                    if insensitive { "i" } else { "" },
                    if number { "n" } else { "" }
                );
                Some((
                    Self::Grep {
                        needle: (*needle).into(),
                        number,
                        insensitive,
                    },
                    format!("grep {flags} PATTERN{suffix}"),
                ))
            }
            _ if file => None,
            ("head" | "tail", opts) => {
                let n = match opts {
                    [] => "10",
                    ["-n", value] => value,
                    [opt] => opt.strip_prefix("-n").or_else(|| opt.strip_prefix('-'))?,
                    _ => return None,
                };
                if !count(n) {
                    return None;
                }
                let n = n.parse().ok()?;
                Some((
                    if cmd == "head" {
                        Self::Head(n)
                    } else {
                        Self::Tail(n)
                    },
                    format!("{cmd} -n COUNT"),
                ))
            }
            ("sort", []) => Some((Self::Sort, "sort".into())),
            ("uniq", [] | ["-c"]) => Some((
                Self::Uniq(!args.is_empty()),
                if args.is_empty() { "uniq" } else { "uniq -c" }.into(),
            )),
            _ => None,
        }
    }

    pub(super) fn apply(&self, data: Vec<u8>, label: &str) -> Result<(u32, Vec<u8>)> {
        let lines = data.split_inclusive(|b| *b == b'\n');
        let mut out = Vec::new();
        match self {
            Self::Count { bytes, file } => {
                let n = if *bytes {
                    data.len()
                } else {
                    data.iter().filter(|&&b| b == b'\n').count()
                };
                out = if *file {
                    format!("{n} {label}\n")
                } else {
                    format!("{n}\n")
                }
                .into_bytes();
            }
            Self::Grep {
                needle,
                number,
                insensitive,
            } => {
                ensure!(!data.contains(&0), "binary_file");
                for (i, line) in lines.enumerate() {
                    if line.windows(needle.len()).any(|w| {
                        if *insensitive {
                            w.eq_ignore_ascii_case(needle.as_bytes())
                        } else {
                            w == needle.as_bytes()
                        }
                    }) {
                        if *number {
                            out.extend_from_slice(format!("{}:", i + 1).as_bytes());
                        }
                        out.extend_from_slice(line);
                        if !line.ends_with(b"\n") {
                            out.push(b'\n');
                        }
                        ensure!(out.len() <= LIMIT, "file_too_large");
                    }
                }
                return Ok((u32::from(out.is_empty()), out));
            }
            Self::Head(n) => out.extend(lines.take(*n).flatten()),
            Self::Tail(n) => {
                let skip = lines.clone().count().saturating_sub(*n);
                out.extend(lines.skip(skip).flatten());
            }
            Self::Sort | Self::Uniq(_) => {
                let mut rows: Vec<_> = lines
                    .map(|line| line.strip_suffix(b"\n").unwrap_or(line))
                    .collect();
                if matches!(self, Self::Sort) {
                    rows.sort_unstable();
                }
                for group in rows.chunk_by(|a, b| a == b) {
                    if matches!(self, Self::Uniq(true)) {
                        out.extend_from_slice(format!("{:7} ", group.len()).as_bytes());
                    }
                    let repeats = if matches!(self, Self::Sort) {
                        group.len()
                    } else {
                        1
                    };
                    for _ in 0..repeats {
                        out.extend_from_slice(group[0]);
                        out.push(b'\n');
                    }
                    ensure!(out.len() <= LIMIT, "file_too_large");
                }
            }
        }
        Ok((0, out))
    }
}
