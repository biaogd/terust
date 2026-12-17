//! The monitor and Vault may briefly report the same job. Prefer its durable
//! record. A group identifies related calls, never an execution capability.
use super::{Audit, Report, ipc};
use std::collections::{BTreeMap, BTreeSet};
use terust_vault::mcp::TaskContext;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum Identity {
    Group([u8; 32]),
    Job(u64),
    Legacy(i64),
    Live(u64, u64),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(super) struct Key(pub i64, Identity);

#[derive(Clone, Copy)]
pub(super) enum Step<'a> {
    Saved(&'a Audit),
    Live(u64, &'a ipc::Activity),
}

impl<'a> Step<'a> {
    fn context(self) -> Option<&'a TaskContext> {
        match self {
            Self::Saved(a) => a.task.as_ref(),
            Self::Live(_, j) => j.task.as_ref(),
        }
    }
    fn key(self, client: i64) -> Key {
        let identity = if let Some(t) = self.context() {
            t.group.map(Identity::Group).unwrap_or(Identity::Job(t.job))
        } else {
            match self {
                Self::Saved(a) => Identity::Legacy(a.id),
                Self::Live(peer, j) => Identity::Live(peer, j.id),
            }
        };
        Key(client, identity)
    }
    pub fn host(self) -> i64 {
        match self {
            Self::Saved(a) => a.host,
            Self::Live(_, j) => j.host,
        }
    }
    pub fn label(self) -> &'a str {
        match self {
            Self::Saved(a) => a.host_label.as_deref().unwrap_or("Unknown host"),
            Self::Live(_, j) => &j.label,
        }
    }
    pub fn operation(self) -> &'a str {
        match self {
            Self::Saved(a) => &a.operation,
            Self::Live(_, j) => &j.operation,
        }
    }
    pub fn command(self) -> &'a str {
        match self {
            Self::Saved(a) => a.command.as_deref(),
            Self::Live(_, j) => j.command.as_deref(),
        }
        .unwrap_or_else(|| self.operation())
    }
    pub fn duration(self) -> i64 {
        match self {
            Self::Saved(a) => a.duration,
            Self::Live(_, j) => j.duration,
        }
    }
    fn start(self) -> i64 {
        self.context()
            .map(|t| t.started_ms)
            .unwrap_or_else(|| match self {
                Self::Saved(a) => a.created * 1000 - a.duration,
                Self::Live(_, j) => chrono::Utc::now().timestamp_millis() - j.duration,
            })
    }
    pub fn status(self) -> Status {
        match self {
            Self::Live(_, j) if j.approval.is_some() => Status::Approval,
            Self::Live(..) => Status::Running,
            Self::Saved(a) if a.error.as_deref() == Some("approval_denied") => Status::Denied,
            Self::Saved(a) if a.error.as_deref() == Some("approval_expired") => Status::Expired,
            Self::Saved(a) => match a.outcome.as_str() {
                "success" | "completed" => Status::Done,
                "timed_out" | "cancelled" | "unknown" => Status::Unknown,
                _ => Status::Failed,
            },
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Status {
    Done,
    Denied,
    Expired,
    Failed,
    Unknown,
    Running,
    Approval,
}

pub(super) struct Group<'a> {
    pub key: Key,
    pub steps: Vec<Step<'a>>,
    pub hosts: Vec<i64>,
    pub start: i64,
    pub end: i64,
    pub status: Status,
}
impl Group<'_> {
    pub fn title(&self) -> String {
        if let Some(name) = self.steps.iter().find_map(|s| s.context()?.name.as_ref()) {
            return name.clone();
        }
        let first = self.steps[0];
        if self.hosts.len() > 1 {
            format!("Operations on {} hosts", self.hosts.len())
        } else if self.steps.len() > 1 {
            format!("Operations on {}", first.label())
        } else {
            format!("{} · {}", first.label(), first.operation())
        }
    }
    pub fn live(&self) -> bool {
        self.status >= Status::Running
    }
    pub fn attention(&self) -> bool {
        !self.live() && self.status != Status::Done
    }
    pub fn matches(&self, host: Option<i64>, query: &str, agent: &str) -> bool {
        host.is_none_or(|h| self.hosts.contains(&h))
            && (query.is_empty()
                || self.title().to_lowercase().contains(query)
                || agent.to_lowercase().contains(query)
                || self.steps.iter().any(|s| {
                    s.label().to_lowercase().contains(query)
                        || s.command().to_lowercase().contains(query)
                        || s.operation().contains(query)
                }))
    }
}

pub(super) fn collect<'a>(history: &'a [Audit], reports: &'a [(u64, Report)]) -> Vec<Group<'a>> {
    let mut saved = BTreeSet::new();
    let mut tasks = BTreeMap::<Key, Vec<Step>>::new();
    for a in history {
        if let Some(t) = &a.task {
            saved.insert((a.client, t.job));
        }
        let step = Step::Saved(a);
        tasks.entry(step.key(a.client)).or_default().push(step);
    }
    for (peer, r) in reports {
        for job in &r.jobs {
            if saved.contains(&(r.client, job.id)) {
                continue;
            }
            let step = Step::Live(*peer, job);
            tasks.entry(step.key(r.client)).or_default().push(step);
        }
    }
    let mut groups = Vec::with_capacity(tasks.len());
    for (key, mut steps) in tasks {
        steps.sort_by_key(|s| (s.start(), s.context().map(|t| t.job)));
        let mut hosts = Vec::new();
        let mut end = 0;
        let mut status = Status::Done;
        for step in &steps {
            if !hosts.contains(&step.host()) {
                hosts.push(step.host())
            }
            status = status.max(step.status());
            end = end.max(step.start() + step.duration());
        }
        groups.push(Group {
            key,
            start: steps[0].start(),
            end,
            steps,
            hosts,
            status,
        });
    }
    // Elapsed times arrive independently from different peers. Sorting by a
    // moving end time would reshuffle rows while the user is clicking.
    groups.sort_by_key(|g| {
        std::cmp::Reverse((g.live(), if g.live() { g.start } else { g.end }, g.key))
    });
    groups
}
