//! Ordered inspections. Only precompiled system queries use SSH exec.
//! The virtual cwd, application paths and file contents stay on the SFTP side.
use super::*;
use crate::readonly::text::Lines;
use md5::{Digest, Md5};
use ring::digest::{Context as Sha, SHA256};
use terust_ssh::ExecEvent;
mod filters;
use filters::Filter;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Gate {
    Always,
    Success,
    Failure,
    Check,
    Branch(bool),
}

#[derive(Debug)]
enum Action {
    Query(String),
    Cd,
    Test(String),
    Echo(String),
    List {
        all: bool,
        long: bool,
    },
    Find {
        depth: usize,
        kind: Option<char>,
        pattern: Option<glob::Pattern>,
    },
    Stat(String),
    Hash(bool),
    Read(Option<Lines>),
    Tail(usize),
    End,
}

#[derive(Debug)]
struct Step {
    gate: Gate,
    path: String,
    operand: String,
    action: Action,
    filters: Vec<Filter>,
}

fn find_options(mut args: &[&str]) -> Option<Action> {
    let (mut depth, mut kind, mut pattern) = (None, None, None);
    while !args.is_empty() {
        let [key, value, rest @ ..] = args else {
            return None;
        };
        args = rest;
        match *key {
            "-maxdepth" if depth.is_none() => {
                depth = Some(value.parse::<usize>().ok().filter(|&d| d <= 8)?)
            }
            "-type" if kind.is_none() && matches!(*value, "d" | "f") => kind = value.chars().next(),
            "-name"
                if pattern.is_none()
                    && value.len() <= 128
                    && !value.contains('/')
                    && value.matches('*').count() <= 2 =>
            {
                pattern = Some(glob::Pattern::new(value).ok()?)
            }
            _ => return None,
        }
    }
    Some(Action::Find {
        depth: depth.unwrap_or(8),
        kind,
        pattern,
    })
}

impl Step {
    async fn read(
        &self,
        conn: &SshConnection,
        fs: &SftpSession,
        root: &str,
    ) -> Result<(u32, Vec<u8>)> {
        let test = matches!(self.action, Action::Test(_));
        let (path, exists) = checked(Lookup::Files(fs), root, &self.path, test).await?;
        if !exists {
            return Ok((1, vec![]));
        }
        let meta = fs.symlink_metadata(path.as_str()).await?;
        ensure!(!meta.is_symlink(), "symlink_denied");
        let regular = meta.file_type().is_file();
        let label = &self.operand;
        let data = match &self.action {
            Action::Cd => {
                ensure!(meta.is_dir(), "path_unavailable");
                vec![]
            }
            Action::Test(flag) => {
                let yes = match flag.as_str() {
                    "-e" => true,
                    "-d" => meta.is_dir(),
                    "-s" => !meta.is_empty(),
                    _ => regular,
                };
                return Ok((u32::from(!yes), vec![]));
            }
            Action::Echo(text) => format!("{text}\n").into_bytes(),
            Action::Stat(fmt) => {
                let value = fmt
                    .replace("%s", &meta.len().to_string())
                    .replace("%Y", &meta.mtime.unwrap_or_default().to_string())
                    .replace(
                        "%a",
                        &format!("{:o}", meta.permissions.unwrap_or_default() & 0o7777),
                    )
                    .replace("%n", label);
                format!("{value}\n").into_bytes()
            }
            Action::Hash(sha) => {
                ensure!(regular, "not_regular_file");
                let mut file = fs.open(path).await?;
                let mut sha256 = Sha::new(&SHA256);
                let mut md5 = Md5::new();
                let mut buf = vec![0; 65536];
                loop {
                    let n = file.read(&mut buf).await?;
                    if n == 0 {
                        break;
                    }
                    if *sha {
                        sha256.update(&buf[..n]);
                    } else {
                        md5.update(&buf[..n]);
                    }
                }
                let hash: String = if *sha {
                    sha256
                        .finish()
                        .as_ref()
                        .iter()
                        .map(|b| format!("{b:02x}"))
                        .collect()
                } else {
                    format!("{:x}", md5.finalize())
                };
                format!("{hash}  {label}\n").into_bytes()
            }
            Action::Read(_) | Action::Tail(_) => {
                ensure!(regular, "not_regular_file");
                let mut bytes = Vec::new();
                fs.open(path)
                    .await?
                    .take((LIMIT + 1) as u64)
                    .read_to_end(&mut bytes)
                    .await?;
                ensure!(bytes.len() <= LIMIT, "file_too_large");
                self.lines(bytes)?
            }
            Action::List { .. } | Action::Find { .. } => self.walk(conn, root, meta).await?,
            Action::Query(_) | Action::End => unreachable!(),
        };
        let mut output = (0, data);
        for filter in &self.filters {
            output = filter.apply(output.1, label)?;
        }
        Ok(output)
    }

    fn lines(&self, bytes: Vec<u8>) -> Result<Vec<u8>> {
        let lines = bytes.split_inclusive(|b| *b == b'\n');
        Ok(match &self.action {
            Action::Read(Some(Lines::Range(lo, hi))) => lines
                .skip(lo - 1)
                .take(hi - lo + 1)
                .flatten()
                .copied()
                .collect(),
            Action::Tail(n) => {
                let skip = lines.clone().count().saturating_sub(*n);
                lines.skip(skip).flatten().copied().collect()
            }
            Action::Read(Some(Lines::Fields(fields))) => {
                let mut out = Vec::new();
                for line in lines {
                    let cols = line
                        .split(|b| b.is_ascii_whitespace())
                        .filter(|s| !s.is_empty())
                        .take(256)
                        .collect::<Vec<_>>();
                    for (i, field) in fields.iter().enumerate() {
                        if i > 0 {
                            out.push(b' ');
                        }
                        if let Some(col) = cols.get(*field) {
                            out.extend_from_slice(col);
                        }
                    }
                    out.push(b'\n');
                    ensure!(out.len() <= LIMIT, "file_too_large");
                }
                out
            }
            _ => bytes,
        })
    }

    async fn walk(
        &self,
        conn: &SshConnection,
        root: &str,
        meta: FileAttributes,
    ) -> Result<Vec<u8>> {
        let mut out = String::new();
        let mut pending = vec![(self.path.clone(), self.operand.clone(), meta, 0)];
        let mut remaining = DIRECTORY_LIMIT;
        while let Some((path, label, meta, level)) = pending.pop() {
            let base = label.rsplit('/').next().unwrap_or_default();
            let descend = match &self.action {
                Action::List { all, long } => {
                    if (level > 0 || !meta.is_dir()) && (*all || !base.starts_with('.')) {
                        if *long {
                            out.push_str(&format!(
                                "{:o} {} {} ",
                                meta.permissions.unwrap_or_default() & 0o7777,
                                meta.len(),
                                meta.mtime.unwrap_or_default()
                            ));
                        }
                        out.push_str(&label);
                        out.push('\n');
                    }
                    level == 0
                }
                Action::Find {
                    depth,
                    kind,
                    pattern,
                } => {
                    if kind.is_none_or(|k| {
                        if k == 'f' {
                            meta.file_type().is_file()
                        } else {
                            meta.is_dir()
                        }
                    }) && pattern.as_ref().is_none_or(|p| p.matches(base))
                    {
                        out.push_str(&label);
                        out.push('\n');
                    }
                    level < *depth
                }
                _ => unreachable!(),
            };
            ensure!(out.len() <= LIMIT, "file_too_large");
            if !descend || !meta.is_dir() || meta.is_symlink() {
                continue;
            }
            let reader = conn
                .open_directory_reader()
                .await
                .context("sftp_unavailable")?;
            checked(Lookup::Directory(reader.filesystem()), root, &path, false).await?;
            let mut entries = reader
                .read_directory_prefix(path.clone(), remaining + 1)
                .await?;
            ensure!(entries.len() <= remaining, "directory_too_large");
            remaining -= entries.len();
            entries.sort_by(|a, b| b.0.as_bytes().cmp(a.0.as_bytes()));
            for (name, attrs) in entries {
                let name = name.to_str()?;
                ensure!(
                    !matches!(name, "" | "." | "..")
                        && !name.contains('/')
                        && !name.contains(char::is_control),
                    "path_unavailable"
                );
                let child = format!("{}/{name}", path.trim_end_matches('/'));
                let display = if matches!(self.action, Action::List { .. }) {
                    name.to_owned()
                } else {
                    format!("{}/{name}", label.trim_end_matches('/'))
                };
                pending.push((child, display, attrs, level + 1));
            }
        }
        Ok(out.into_bytes())
    }
}

#[derive(Debug)]
pub(crate) struct Batch {
    root: String,
    cwd: String,
    steps: Vec<Step>,
    errexit: bool,
}

fn normalize(path: &str) -> Option<String> {
    let parts = components(path).ok()?;
    if path.contains(char::is_control) || parts.len() > 64 {
        return None;
    }
    Some(format!("/{}", parts.join("/")))
}

impl Batch {
    pub(crate) fn new(root: &str) -> Option<Self> {
        let root = normalize(root)?;
        Some(Self {
            cwd: root.clone(),
            root,
            steps: vec![],
            errexit: false,
        })
    }

    pub(crate) fn finish(self) -> Option<Self> {
        // A failed Shell plan cannot re-enter as a series of smaller execs.
        let mut bytes = 0;
        let mut files = false;
        for step in &self.steps {
            match &step.action {
                Action::Query(script) => bytes += script.len(),
                Action::End => {}
                _ => files = true,
            }
        }
        (files && bytes <= 65536).then_some(self)
    }

    fn control(&mut self, gate: Gate, action: Action) {
        self.steps.push(Step {
            gate,
            path: String::new(),
            operand: String::new(),
            action,
            filters: vec![],
        });
    }

    pub(crate) fn end_branch(&mut self) {
        self.control(Gate::Always, Action::End);
    }

    pub(crate) fn query(&mut self, gate: Gate, script: String) {
        self.control(gate, Action::Query(script));
    }

    pub(crate) fn push(&mut self, gate: Gate, cmd: &str, args: &[&str]) -> Option<()> {
        let (operand, action) = match (cmd, args) {
            ("set", ["-e" | "-eu" | "-ue"]) if self.steps.is_empty() && gate == Gate::Always => {
                self.errexit = true;
                return Some(());
            }
            ("cd", [dir])
                if gate == Gate::Always
                    && self
                        .steps
                        .iter()
                        .all(|s| matches!(s.action, Action::Query(_))) =>
            {
                (*dir, Action::Cd)
            }
            ("pwd", []) => (".", Action::Echo(self.cwd.clone())),
            ("echo", args)
                if !args.first().is_some_and(|s| s.starts_with('-'))
                    && args.iter().all(|s| !s.contains('\\')) =>
            {
                (".", Action::Echo(args.join(" ")))
            }
            ("test", [flag @ ("-e" | "-f" | "-d" | "-s"), path]) => {
                (*path, Action::Test((*flag).into()))
            }
            ("stat", [path]) => (*path, Action::Stat("%n %s bytes mode=%a mtime=%Y".into())),
            ("stat", ["-c", fmt @ ("%n" | "%s" | "%a" | "%Y" | "%n %s"), path]) => {
                (*path, Action::Stat((*fmt).into()))
            }
            ("ls", args) => {
                let (path, flags) = match args.split_last() {
                    Some((p, opts)) if !p.starts_with('-') => (*p, opts),
                    _ => (".", args),
                };
                let options = flags.concat();
                if !crate::readonly::flags(flags, "laAh1") {
                    return None;
                }
                (
                    path,
                    Action::List {
                        all: options.contains(['a', 'A']),
                        long: options.contains('l'),
                    },
                )
            }
            ("find", [dir, rest @ ..]) => (*dir, find_options(rest)?),
            ("sha256sum" | "md5sum", [path]) => (*path, Action::Hash(cmd == "sha256sum")),
            ("cat", [path]) => (*path, Action::Read(None)),
            ("head" | "tail", [opts @ .., path]) => {
                let n = match opts {
                    [] => 10,
                    ["-n", n] if crate::readonly::count(n) => n.parse().ok()?,
                    [opt] => {
                        let n = opt.strip_prefix("-n").or_else(|| opt.strip_prefix('-'))?;
                        if !crate::readonly::count(n) {
                            return None;
                        }
                        n.parse().ok()?
                    }
                    _ => return None,
                };
                (
                    *path,
                    if cmd == "head" {
                        Action::Read(Some(Lines::Range(1, n)))
                    } else {
                        Action::Tail(n)
                    },
                )
            }
            ("awk" | "sed", [opts @ .., path]) => {
                (*path, Action::Read(Some(Lines::parse(cmd, opts)?)))
            }
            _ => return None,
        };
        if gate == Gate::Check
            && !matches!(action, Action::Test(_) | Action::Read(_) | Action::Tail(_))
        {
            return None;
        }
        if operand.is_empty() || operand.starts_with('-') {
            return None;
        }
        let path = if operand.starts_with('/') {
            normalize(operand)?
        } else {
            normalize(&format!("{}/{operand}", self.cwd))?
        };
        if !components(&path)
            .ok()?
            .starts_with(&components(&self.root).ok()?)
        {
            return None;
        }
        if matches!(action, Action::Cd) {
            self.cwd.clone_from(&path);
        }
        self.steps.push(Step {
            gate,
            path,
            operand: operand.into(),
            action,
            filters: vec![],
        });
        Some(())
    }

    // Use the validated read limit, never the original file operand.
    pub(crate) fn source_template(&self) -> Option<String> {
        match &self.steps.last()?.action {
            Action::Read(None) => Some("cat FILE".into()),
            Action::Read(Some(Lines::Range(1, n))) => Some(format!("head -n {n} FILE")),
            Action::Tail(n) => Some(format!("tail -n {n} FILE")),
            _ => None,
        }
    }

    pub(crate) fn filter(&mut self, cmd: &str, args: &[&str], file: bool) -> Option<String> {
        let step = self.steps.last_mut()?;
        if !matches!(step.action, Action::Read(_) | Action::Tail(_)) {
            return None;
        }
        let (filter, template) = Filter::parse(cmd, args, file)?;
        step.filters.push(filter);
        Some(template)
    }

    pub(crate) async fn run(
        self,
        conn: SshConnection,
        verify: impl Fn() -> Result<()> + Clone + Send + 'static,
        notify: impl Fn(ExecEvent<'_>) -> Result<()> + Clone + Send + 'static,
    ) -> Result<u32> {
        let sftp = conn.open_sftp().await.context("sftp_unavailable")?;
        let mut status = 0;
        let mut branch = None;
        let mut ran = false;
        for (index, step) in self.steps.iter().enumerate() {
            match step.gate {
                Gate::Success if status != 0 => continue,
                Gate::Failure if status == 0 => continue,
                Gate::Branch(expected) if branch != Some(expected) => continue,
                _ => {}
            }
            if matches!(step.action, Action::End) {
                if !ran {
                    status = 0;
                }
                branch = None;
                continue;
            }
            status = if let Action::Query(script) = &step.action {
                let report = notify.clone();
                let check = verify.clone();
                conn.exec_with_events(script.clone(), move |event| match event {
                    // An intermediate exit must not make the whole job appear
                    // completed if a later read fails or the batch is cancelled.
                    ExecEvent::ExitStatus(_) | ExecEvent::Rejected => Ok(()),
                    ExecEvent::Dispatching => {
                        check()?;
                        report(event)
                    }
                    ExecEvent::Output { .. } => report(event),
                })
                .await?
            } else {
                verify()?;
                notify(ExecEvent::Dispatching)?;
                let (code, data) = step.read(&conn, sftp.filesystem(), &self.root).await?;
                verify()?;
                notify(ExecEvent::Output {
                    stderr: false,
                    data: &data,
                })?;
                code
            };
            if step.gate == Gate::Check {
                branch = Some(status == 0);
                ran = false;
            } else {
                ran = true;
                if self.errexit
                    && status != 0
                    && !self
                        .steps
                        .get(index + 1)
                        .is_some_and(|s| matches!(s.gate, Gate::Success | Gate::Failure))
                {
                    break;
                }
            }
        }
        verify()?;
        notify(ExecEvent::ExitStatus(status))?;
        Ok(status)
    }
}
