use anyhow::Result;
use std::collections::{BTreeMap, BTreeSet};
use terust_vault::sync::{Profile, Record, Snapshot};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Ask,
    Local,
    Remote,
}

#[derive(Debug)]
pub struct Conflict(String);
impl std::fmt::Display for Conflict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Conflict {}

fn references(record: &Record) -> Vec<String> {
    let mut ids = Vec::new();
    match record {
        Record::Host(h) => {
            if !h.group.is_empty() {
                ids.push(format!("group:{}", h.group));
            }
            ids.extend(h.key.clone());
            ids.extend(h.host_chain.iter().cloned());
            ids.extend(h.tags.iter().map(|t| format!("tag:{t}")));
        }
        Record::Rule { host, .. } => ids.extend(host.clone()),
        Record::Group {
            parent: Some(p), ..
        } => ids.push(format!("group:{p}")),
        Record::Snippet {
            package, targets, ..
        } => {
            ids.extend(package.clone());
            ids.extend(targets.iter().cloned());
        }
        _ => {}
    }
    ids
}

// A deletion and a new link involve different IDs. Keep the new content
// even when the user chooses to remove its link to the deleted item.
fn resolve_links(
    data: &mut Snapshot,
    local: &Snapshot,
    preferred: Option<&Snapshot>,
) -> Result<()> {
    let mut pending = data.keys().cloned().collect::<Vec<_>>();
    while let Some(id) = pending.pop() {
        for missing in references(&data[&id]) {
            if data.contains_key(&missing) {
                continue;
            }
            let Some(side) = preferred else {
                let (restore, remove) = if local.contains_key(&missing) {
                    ("local", "remote")
                } else {
                    ("remote", "local")
                };
                return Err(Conflict(format!("Linked records conflict. {id} references a deleted item ({missing}). Keep {restore} to restore it or {remove} to unlink it.")).into());
            };
            if let Some(item) = side.get(&missing) {
                data.insert(missing.clone(), item.clone());
                pending.push(missing);
                continue;
            }
            match data.get_mut(&id).unwrap() {
                Record::Snippet {
                    package, targets, ..
                } => {
                    if package.as_ref() == Some(&missing) {
                        *package = None;
                    }
                    targets.retain(|t| t != &missing);
                }
                Record::Rule { host, .. } => *host = None,
                Record::Group { parent, .. } => *parent = None,
                Record::Host(h) => {
                    if missing == format!("group:{}", h.group) {
                        h.group.clear();
                    }
                    if h.key.as_ref() == Some(&missing) {
                        h.key = None;
                    }
                    h.host_chain.retain(|hop| hop != &missing);
                    if let Some(tag) = missing.strip_prefix("tag:") {
                        h.tags.remove(tag);
                    }
                }
                _ => unreachable!(),
            }
        }
    }
    resolve_group_cycles(data, preferred)
}

// Two individually valid moves can combine into a cycle. Only reset parent
// links on the cycle, preserving other settings from the three-way merge.
fn resolve_group_cycles(data: &mut Snapshot, preferred: Option<&Snapshot>) -> Result<()> {
    let mut done = BTreeSet::new();
    for start in data
        .keys()
        .filter(|id| id.starts_with("group:"))
        .cloned()
        .collect::<Vec<_>>()
    {
        let mut id = start;
        let mut path = Vec::new();
        let mut seen = BTreeSet::new();
        while !done.contains(&id) {
            if !seen.insert(id.clone()) {
                let Some(side) = preferred else {
                    return Err(Conflict(
                        "Group moves conflict. Choose which parent folders to keep.".into(),
                    )
                    .into());
                };
                let mut changed = false;
                while let Some(member) = path.pop() {
                    let selected = match side.get(&member) {
                        Some(Record::Group { parent, .. }) => parent
                            .clone()
                            .filter(|p| data.contains_key(&format!("group:{p}"))),
                        _ => None,
                    };
                    if let Some(Record::Group { parent, .. }) = data.get_mut(&member) {
                        changed |= *parent != selected;
                        *parent = selected;
                    }
                    if member == id {
                        break;
                    }
                }
                anyhow::ensure!(changed, "Circular group in the selected version");
                // Recheck any new parent edges, including those outside this cycle.
                seen.clear();
                path.clear();
                continue;
            }
            let Some(Record::Group {
                parent: Some(next), ..
            }) = data.get(&id)
            else {
                break;
            };
            path.push(id);
            id = format!("group:{next}");
        }
        done.extend(path);
    }
    Ok(())
}

pub type Patch = BTreeMap<String, Option<Record>>;
pub fn diff(from: &Snapshot, to: &Snapshot) -> Patch {
    from.keys()
        .chain(to.keys())
        .filter(|id| from.get(*id) != to.get(*id))
        .map(|id| (id.clone(), to.get(id).cloned()))
        .collect()
}
pub fn apply(mut data: Snapshot, patch: Patch) -> Snapshot {
    for (id, entry) in patch {
        if let Some(entry) = entry {
            data.insert(id, entry);
        } else {
            data.remove(&id);
        }
    }
    data
}

// Only labels, presentation and independent tag edits can be combined
// with a concurrent change to credentials or the effective destination.
fn merge_host(base: &Profile, left: &Profile, right: &Profile) -> Option<Profile> {
    let reset = |p: &Profile| {
        let mut p = p.clone();
        p.label.clear();
        p.theme = None;
        p.tags.clear();
        p.backspace = false;
        p
    };
    let mut result = if reset(left) == reset(base) || reset(left) == reset(right) {
        right.clone()
    } else if reset(right) == reset(base) {
        left.clone()
    } else {
        return None;
    };
    macro_rules! field {
        ($name:ident) => {
            result.$name = if left.$name == base.$name || left.$name == right.$name {
                right.$name.clone()
            } else if right.$name == base.$name {
                left.$name.clone()
            } else {
                return None;
            };
        };
    }
    field!(label);
    field!(theme);
    field!(backspace);
    result.tags = left
        .tags
        .union(&right.tags)
        .filter(|tag| {
            !base.tags.contains(*tag) || left.tags.contains(*tag) && right.tags.contains(*tag)
        })
        .cloned()
        .collect();
    Some(result)
}
pub fn merge(
    base: &Snapshot,
    local: &Snapshot,
    remote: &Snapshot,
    choice: Choice,
) -> Result<Snapshot> {
    let mut result = local.clone();
    let mut conflicts = Vec::new();
    for id in base.keys().chain(remote.keys()).collect::<BTreeSet<_>>() {
        let (b, l, r) = (base.get(id), local.get(id), remote.get(id));
        if r == b || l == r {
            continue;
        }
        if l != b {
            if let (Some(Record::Host(b)), Some(Record::Host(l)), Some(Record::Host(r))) = (b, l, r)
                && let Some(host) = merge_host(b, l, r)
            {
                result.insert(id.clone(), Record::Host(Box::new(host)));
                continue;
            }
            match choice {
                Choice::Local => continue,
                Choice::Remote => {}
                Choice::Ask => {
                    conflicts.push(id.as_str());
                    continue;
                }
            }
        }
        if let Some(record) = r {
            result.insert(id.clone(), record.clone());
        } else {
            result.remove(id);
        }
    }
    if !conflicts.is_empty() {
        return Err(Conflict(format!(
            "{} conflicting records (first: {}). Both versions kept. Select a side to resolve.",
            conflicts.len(),
            conflicts[0]
        ))
        .into());
    }
    resolve_links(
        &mut result,
        local,
        match choice {
            Choice::Ask => None,
            Choice::Local => Some(local),
            Choice::Remote => Some(remote),
        },
    )?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use terust_model::{
        Authentication, Endpoint, ForwardProfile, ForwardTarget, HostProfile, SshTarget,
    };
    use terust_vault::Vault;

    #[test]
    fn simultaneous_group_moves_can_be_resolved_on_either_side() -> Result<()> {
        let group = |parent: Option<&str>| Record::Group {
            parent: parent.map(String::from),
            port: None,
        };
        let base = Snapshot::from([
            ("group:a".into(), group(None)),
            ("group:b".into(), group(None)),
        ]);
        let mut left = base.clone();
        let mut right = base.clone();
        left.insert("group:a".into(), group(Some("b")));
        right.insert("group:b".into(), group(Some("a")));
        assert!(
            merge(&base, &left, &right, Choice::Ask)
                .err()
                .unwrap()
                .is::<Conflict>()
        );
        assert!(merge(&base, &left, &right, Choice::Local)? == left);
        assert!(merge(&base, &left, &right, Choice::Remote)? == right);
        Ok(())
    }

    #[test]
    fn deleted_host_and_package_conflict_with_new_links_in_both_directions() -> Result<()> {
        let db = || Vault::open(Path::new(":memory:"));
        let a = db()?;
        let id = a.save(
            None,
            &HostProfile {
                label: "source".into(),
                group: String::new(),
                agent_forwarding: false,
                host_chain: Vec::new(),
                ssh_theme: None,
                telnet: None,
                backspace: Default::default(),
                target: SshTarget {
                    username: "qa".into(),
                    auth: Authentication::Password,
                    endpoint: Endpoint {
                        address: "qa.invalid".into(),
                        port: 22,
                    },
                },
            },
        )?;
        let pkg = a.save_snippet_package(None, "package")?;
        let base = a.snapshot(false)?;
        let b = db()?;
        b.apply_sync(&Snapshot::new(), &base, false, "test")?;
        let host = b.hosts()?[0].id;
        b.save_snippet_details(
            None,
            "script",
            "echo",
            Some(b.snippet_packages()?[0].id),
            &[host],
        )?;
        b.save_forward(
            None,
            &ForwardProfile {
                label: "tunnel".into(),
                host: Some(host),
                bind: "127.0.0.1:7400".parse()?,
                target: ForwardTarget::Dynamic,
            },
        )?;
        a.remove_host(id)?;
        a.remove_snippets(&[], &[pkg])?;
        let deleted = a.snapshot(false)?;
        let linked = b.snapshot(false)?;
        for (left, right) in [(&deleted, &linked), (&linked, &deleted)] {
            assert!(
                merge(&base, left, right, Choice::Ask)
                    .err()
                    .unwrap()
                    .is::<Conflict>()
            );
            for (choice, winner) in [(Choice::Local, left), (Choice::Remote, right)] {
                let merged = merge(&base, left, right, choice)?;
                let v = db()?;
                v.apply_sync(&Snapshot::new(), left, false, "initial")?;
                v.apply_sync(left, &merged, false, "resolved")?;
                let keep = winner == &linked;
                assert_eq!(v.hosts()?.len(), usize::from(keep));
                assert_eq!(v.snippets()?[0].targets.len(), usize::from(keep));
                assert_eq!(v.snippets()?[0].package.is_some(), keep);
                assert_eq!(v.forwards()?[0].profile.host.is_some(), keep);
                assert!(merged == v.snapshot(false)?);
            }
        }
        Ok(())
    }
}
