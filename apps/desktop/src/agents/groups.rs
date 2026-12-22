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
                "approval_denied" => Status::Denied,
                "approval_expired" => Status::Expired,
                "timed_out" | "cancelled" | "unknown" => Status::Unknown,
                _ => Status::Failed,
            },
        }
    }
}

// A later health check is not proof that an upload or deployment succeeded.
// Only suppress a failed attempt in the group header, never in the audit rows.
fn recovered(failed: &Audit, steps: &[Step<'_>]) -> bool {
    let Some(task) = &failed.task else {
        return false;
    };
    let mut others = steps.iter().filter_map(|step| match step {
        Step::Saved(a)
            if a.host == failed.host
                && a.grant_id == failed.grant_id
                && a.operation == failed.operation
                && a.id != failed.id =>
        {
            Some(*a)
        }
        _ => None,
    });
    let success = |a: &Audit| {
        a.id > failed.id
            && a.task.as_ref().is_some_and(|later| {
                later.started_ms >= task.started_ms + failed.duration
                    && later.retry_key == task.retry_key
            })
            && Step::Saved(a).status() == Status::Done
    };
    if task.retry_key.is_some() {
        return others.any(success);
    }
    // Old uploads have no target identity. Infer a retry only for a single
    // missing local source followed by the group's only other upload here.
    failed.operation == "upload_file"
        && failed.outcome == "local_file_unavailable"
        && others.next().is_some_and(success)
        && others.next().is_none()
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
            end = end.max(step.start() + step.duration());
            let result = step.status();
            if let Step::Saved(a) = step
                && result == Status::Failed
                && recovered(a, &steps)
            {
                continue;
            }
            status = status.max(result);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn upload(id: i64, outcome: &str) -> Audit {
        Audit {
            task: Some(TaskContext {
                group: Some([1; 32]),
                retry_key: Some([2; 32]),
                name: None,
                job: id as u64,
                started_ms: id * 100,
            }),
            command: None,
            host_label: None,
            id,
            created: 1,
            client: 1,
            host: 1,
            operation: "upload_file".into(),
            outcome: outcome.into(),
            error: None,
            exit_code: None,
            duration: 50,
            log: None,
            grant_id: 1,
        }
    }

    #[test]
    fn only_a_subsequent_matching_success_can_resolve_a_failure() {
        let failed = upload(1, "local_file_unavailable");
        let ok = upload(2, "completed");
        let status = |next: Audit| collect(&[next, failed.clone()], &[])[0].status;
        assert_eq!(status(ok.clone()), Status::Done);
        assert_eq!(status(upload(0, "completed")), Status::Failed);
        let mut different = ok.clone();
        different.task.as_mut().unwrap().retry_key = Some([3; 32]);
        assert_eq!(status(different), Status::Failed);
        let mut overlap = ok.clone();
        overlap.task.as_mut().unwrap().started_ms = 120;
        assert_eq!(status(overlap), Status::Failed);
        assert_eq!(
            status(Audit {
                host: 2,
                ..ok.clone()
            }),
            Status::Failed
        );
        assert_eq!(
            status(Audit {
                grant_id: 2,
                ..ok.clone()
            }),
            Status::Failed
        );
        assert_eq!(
            status(Audit {
                operation: "exec".into(),
                ..ok.clone()
            }),
            Status::Failed
        );
        for (outcome, expected) in [
            ("unknown", Status::Unknown),
            ("timed_out", Status::Unknown),
            ("approval_expired", Status::Expired),
            ("approval_denied", Status::Denied),
        ] {
            assert_eq!(
                collect(&[ok.clone(), upload(1, outcome)], &[])[0].status,
                expected
            );
        }
        let mut legacy = [failed, ok, upload(3, "completed")];
        for a in &mut legacy {
            a.task.as_mut().unwrap().retry_key = None;
        }
        assert!(collect(&legacy, &[])[0].attention());
    }
}
