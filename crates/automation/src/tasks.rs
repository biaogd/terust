//! Presentation hints never identify a job for authorization or control.
use super::SessionId;
use ring::digest::{Context, SHA256};
use std::{collections::VecDeque, time::SystemTime};
use terust_vault::mcp::TaskContext;

#[derive(Default)]
pub struct TaskHint {
    pub group: Option<String>,
    pub name: Option<String>,
}

#[derive(Default)]
pub(super) struct Labels(VecDeque<([u8; 32], String)>);

#[derive(Default)]
pub(super) struct Resolved {
    group: Option<[u8; 32]>,
    name: Option<String>,
}

impl Labels {
    pub(super) fn resolve(&mut self, session: SessionId, hint: TaskHint) -> Resolved {
        let group = hint.group.map(|id| {
            let mut hash = Context::new(&SHA256);
            hash.update(&session.0);
            hash.update(id.as_bytes());
            hash.finish().as_ref().try_into().unwrap()
        });
        let mut name = hint.name;
        if let Some(key) = group {
            if let Some(i) = self.0.iter().position(|(k, _)| *k == key) {
                name = self.0.remove(i).map(|(_, n)| n);
            }
            if let Some(label) = &name {
                self.0.push_front((key, label.clone()));
                self.0.truncate(128);
            }
        }
        Resolved { group, name }
    }
}

impl Resolved {
    pub(super) fn context(self, job: u64) -> TaskContext {
        TaskContext {
            group: self.group,
            retry_key: None,
            name: self.name,
            job,
            started_ms: SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as i64,
        }
    }
}

#[test]
fn labels_are_scoped_to_one_transport_and_never_group_by_name() {
    let mut labels = Labels::default();
    let a = SessionId([1; 16]);
    let b = SessionId([2; 16]);
    let hint = |name| TaskHint {
        group: Some("abc".into()),
        name,
    };
    let first = labels.resolve(a, hint(Some("Deploy".into()))).context(1);
    let next = labels.resolve(a, hint(None)).context(2);
    assert_eq!(first.group, next.group);
    assert_eq!(next.name.as_deref(), Some("Deploy"));
    let other = labels.resolve(b, hint(None));
    assert_ne!(first.group, other.group);
    assert_eq!(other.name, None);
    assert_eq!(
        labels
            .resolve(
                a,
                TaskHint {
                    group: None,
                    name: first.name
                }
            )
            .group,
        None
    );
}
