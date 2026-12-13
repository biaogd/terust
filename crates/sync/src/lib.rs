//! Encrypted personal Vault replication. Network work runs outside the UI loop.
mod crypto;
mod merge;
mod protocol;
use anyhow::{Context, Result, bail, ensure};
use crypto::*;
pub use merge::{Choice, Conflict};
use protocol::*;
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};
use terust_vault::{Vault, sync::Snapshot};
use zeroize::Zeroizing;

#[derive(Serialize, Deserialize, Clone)]
struct State {
    server: String,
    device: Identity,
    header: Header,
    head: String,
    base: Snapshot,
    // The server cursor may advance independently of local content during
    // revocation or recovery. Keep the original common ancestor until applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ancestor: Option<Snapshot>,
    // Exact signed request, sealed with the device identity before any PUT.
    // Never persist the recovery seed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    recovery: Option<Packet>,
    paused: bool,
    last: u64,
}
impl State {
    fn save(&self, v: &Vault) -> Result<()> {
        let text = Zeroizing::new(serde_json::to_string(self)?);
        v.save_sync_state(Some(&text))
    }
    fn pull(&self, api: &Api) -> Result<(Header, String, Snapshot)> {
        let p = api.fetch(&self.device, &self.header.root, &self.head)?;
        let next = p.verify(&self.header.root)?;
        let head = hash(&p.header);
        ensure!(
            next.rev >= self.header.rev && next.generation >= self.header.generation,
            "Rollback detected. Local records kept."
        );
        if head == self.head {
            return Ok((next, head, self.base.clone()));
        }
        ensure!(
            next.rev > self.header.rev
                && (next.rev != self.header.rev + 1 || next.prev == self.head),
            "History diverged. Local records kept."
        );
        let data = p.records(&next, &self.device, &self.head, &self.base)?;
        Ok((next, head, data))
    }
}

pub enum Action {
    Status,
    Prepare {
        invitation: String,
        credentials: bool,
    },
    Request,
    Join(String),
    Recover(String),
    Confirm,
    Cancel,
    Authorize(String),
    Revoke(String),
    Pause(bool),
    Disconnect,
    Sync(Choice),
    Auto,
}
#[derive(Default)]
pub struct Status {
    pub connected: bool,
    pub recovering: bool,
    pub server: String,
    pub id: String,
    pub owner: bool,
    pub credentials: bool,
    pub devices: Vec<String>,
    pub version: u64,
    pub paused: bool,
    pub last: u64,
    pub local_revision: u64,
    pub pending: usize,
    pub records: usize,
    pub hosts: usize,
}
enum Pending {
    Request(Identity),
    Create(State, Zeroizing<String>, Packet),
    Restore(State, Snapshot, Option<Identity>),
}
#[derive(Default)]
pub struct Engine {
    applied: bool,
    pending: Option<Pending>,
    conflict: Option<(String, Snapshot)>,
}
#[derive(Default)]
pub struct Output {
    pub message: String,
    pub copy: Option<Zeroizing<String>>,
    pub confirm: bool,
    pub changed: bool,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn load(v: &Vault) -> Result<Option<State>> {
    v.sync_state()?
        .map(|s| Ok(serde_json::from_str(&s)?))
        .transpose()
}
fn split(s: &str) -> Result<(String, &str)> {
    let (url, code) = s
        .trim()
        .split_once('#')
        .context("Expected a Terust invitation or recovery code")?;
    Ok((endpoint(url)?, code))
}

impl Engine {
    /// A successful local commit is independent of subsequent network work.
    pub fn applied_changes(&self) -> bool {
        self.applied
    }
    pub fn status(&self, v: &Vault) -> Result<Status> {
        let Some(s) = load(v)? else {
            return Ok(Status::default());
        };
        let roster = s.header.members()?;
        if s.recovery.is_some() {
            return Ok(Status {
                recovering: true,
                server: s.server,
                ..Default::default()
            });
        }
        let (current, local_revision) = v.snapshot_with_revision(roster.credentials)?;
        let pending = current
            .iter()
            .filter(|(id, entry)| s.base.get(*id) != Some(*entry))
            .count()
            + s.base
                .keys()
                .filter(|id| !current.contains_key(*id))
                .count();
        // Equal local/remote records still need the outstanding cursor applied.
        let pending = pending.max(usize::from(s.ancestor.is_some()));
        Ok(Status {
            connected: true,
            recovering: false,
            server: s.server,
            id: s.device.id(),
            owner: s.header.owner == s.device.id(),
            credentials: roster.credentials,
            devices: roster.devices.into_keys().collect(),
            version: s.header.rev,
            paused: s.paused,
            last: s.last,
            local_revision,
            pending,
            records: s.base.len(),
            hosts: s
                .base
                .values()
                .filter(|r| matches!(r, terust_vault::sync::Record::Host(_)))
                .count(),
        })
    }

    // Run from a single serial background worker. No SQLite lock spans HTTP.
    pub fn run(&mut self, v: &Vault, action: Action) -> Result<Output> {
        self.applied = false;
        let mut output = Output::default();
        let Some(mut state) = load(v)? else {
            match action {
                Action::Auto | Action::Status => return Ok(output),
                Action::Cancel => {
                    self.pending = None;
                    return Ok(output);
                }
                Action::Prepare {
                    invitation,
                    credentials,
                } => {
                    let (server, token) = split(&invitation)?;
                    ensure!(decode(token)?.len() == 32, "Invalid setup invitation");
                    let device = Identity::new();
                    let root = Identity::new();
                    let key = Zeroizing::new(rand::random());
                    let mut header = Header::initial(&root, &device, credentials, &key)?;
                    let base = v.snapshot(credentials)?;
                    // Reuse exactly this signed creation request after a lost response.
                    let packet = header.commit(&device, "", &key, &base, None)?;
                    output.message = format!(
                        "Create at {server} with {} records. {} Save the recovery code offline before confirming.",
                        base.len(),
                        if credentials {
                            "Includes managed keys and passwords."
                        } else {
                            "Keys and passwords stay local."
                        }
                    );
                    output.copy = Some(Zeroizing::new(format!(
                        "{server}#recovery.{}.{}",
                        encode(root.0),
                        root.id()
                    )));
                    output.confirm = true;
                    self.pending = Some(Pending::Create(
                        State {
                            server,
                            device,
                            header,
                            base,
                            ancestor: None,
                            recovery: None,
                            head: String::new(),
                            paused: false,
                            last: 0,
                        },
                        Zeroizing::new(token.to_owned()),
                        packet,
                    ));
                }
                Action::Request => {
                    let device = Identity::new();
                    let public = format!("device-v1.{}.{}", device.id(), device.recipient());
                    output.copy =
                        Some(Zeroizing::new(format!("{public}.{}", device.sign(&public))));
                    output.message = format!(
                        "Send this request to your management device. Check ID {} before approval. Paste its reply here.",
                        &device.id()[..12]
                    );
                    self.pending = Some(Pending::Request(device));
                }
                mode @ (Action::Join(_) | Action::Recover(_)) => {
                    let recovering = matches!(mode, Action::Recover(_));
                    let code = match mode {
                        Action::Join(code) | Action::Recover(code) => code,
                        _ => unreachable!(),
                    };
                    let (server, secret) = split(&code)?;
                    let parts: Vec<_> = secret.split('.').collect();
                    let (device, root, recovery) = match parts.as_slice() {
                        ["recovery", seed, root] if recovering => {
                            let signer = Identity(
                                decode(seed)?
                                    .try_into()
                                    .ok()
                                    .context("Incorrect recovery code")?,
                            );
                            ensure!(&signer.id() == root, "Incorrect recovery code");
                            (Identity::new(), *root, Some(signer))
                        }
                        ["join", root, id] if !recovering => {
                            let Some(Pending::Request(key)) = &self.pending else {
                                bail!("Create a device request first")
                            };
                            ensure!(key.id() == *id, "Approval for a different device");
                            (key.clone(), *root, None)
                        }
                        _ => bail!("Invalid approval or recovery code"),
                    };
                    let reader = recovery.as_ref().unwrap_or(&device);
                    let p = Api::new(&server)?.fetch(reader, root, "")?;
                    let header = p.verify(root)?;
                    let credentials = header.members()?.credentials;
                    let base = p.records(&header, reader, "", &Snapshot::new())?;
                    let local = v.snapshot(credentials)?;
                    output.message = format!(
                        "{} records from {server} + {} local. {} {}",
                        base.len(),
                        local.len(),
                        if credentials {
                            "Includes passwords and managed keys."
                        } else {
                            "No credentials."
                        },
                        if recovery.is_some() {
                            "Recovery revokes all prior devices."
                        } else {
                            "Confirm to merge and enable sync."
                        }
                    );
                    // A same-name group or pin with different settings cannot be
                    // reconciled by guessing during first import.
                    merge::merge(&Snapshot::new(), &local, &base, Choice::Ask)
                        .context("Local and remote records overlap. Resolve the different settings before joining.")?;
                    output.confirm = true;
                    self.pending = Some(Pending::Restore(
                        State {
                            server,
                            device,
                            header,
                            base,
                            ancestor: None,
                            recovery: None,
                            head: hash(&p.header),
                            paused: false,
                            last: 0,
                        },
                        local,
                        recovery,
                    ));
                }
                Action::Confirm => {
                    match self
                        .pending
                        .as_ref()
                        .context("Prepare a connection first")?
                    {
                        Pending::Request(_) => bail!("Approval needed"),
                        Pending::Create(s, token, packet) => {
                            let mut s = s.clone();
                            ensure!(
                                v.snapshot(s.header.members()?.credentials)? == s.base,
                                "Local records changed. Prepare again."
                            );
                            let api = Api::new(&s.server)?;
                            v.check_sync_storage()?;
                            api.put(packet, Some(token))?;
                            s.head = hash(&packet.header);
                            s.last = now();
                            s.save(v)?;
                        }
                        Pending::Restore(s, local, recovery) => {
                            let mut s = s.clone();
                            let credentials = s.header.members()?.credentials;
                            let merged =
                                merge::merge(&Snapshot::new(), local, &s.base, Choice::Ask)?;
                            ensure!(
                                v.snapshot(credentials)? == *local,
                                "Local records changed. Review again."
                            );
                            if let Some(root) = recovery {
                                let key = Zeroizing::new(rand::random());
                                s.header.reset(root, &s.device, credentials, &key)?;
                                let p = s.header.commit(&s.device, &s.head, &key, &s.base, None)?;
                                s.head = hash(&p.header);
                                s.recovery = Some(p);
                                s.ancestor = Some(Snapshot::new());
                                v.stage_recovery(
                                    local,
                                    &merged,
                                    credentials,
                                    &Zeroizing::new(serde_json::to_string(&s)?),
                                )?;
                                self.pending = None;
                                return self.resume_recovery(v, s);
                            } else {
                                let latest = Api::new(&s.server)?.fetch(
                                    &s.device,
                                    &s.header.root,
                                    &s.head,
                                )?;
                                latest.verify(&s.header.root)?;
                                ensure!(
                                    hash(&latest.header) == s.head,
                                    "Vault changed. Review the new approval again."
                                );
                            }
                            s.last = now();
                            v.apply_sync(
                                local,
                                &merged,
                                credentials,
                                &Zeroizing::new(serde_json::to_string(&s)?),
                            )?;
                            output.changed = true;
                            self.applied = true;
                        }
                    }
                    self.pending = None;
                    output.message = "Connected. Automatic sync enabled.".into();
                }
                _ => bail!("No sync server connected"),
            }
            return Ok(output);
        };
        if state.recovery.is_some() {
            ensure!(
                matches!(
                    action,
                    Action::Confirm | Action::Status | Action::Auto | Action::Sync(Choice::Ask)
                ),
                "Finish the pending recovery before changing sync settings."
            );
            return self.resume_recovery(v, state);
        }
        match action {
            Action::Status => return Ok(output),
            Action::Auto if state.paused => return Ok(output),
            Action::Disconnect => {
                v.save_sync_state(None)?;
                self.conflict = None;
                output.message = "Disconnected. Local data retained.".into();
                return Ok(output);
            }
            Action::Pause(paused) => {
                state.paused = paused;
                state.save(v)?;
                output.message = if paused {
                    "Sync paused"
                } else {
                    "Automatic sync enabled"
                }
                .into();
                return Ok(output);
            }
            Action::Sync(_) | Action::Auto | Action::Authorize(_) | Action::Revoke(_) => {}
            _ => bail!("Already connected"),
        }
        let api = Api::new(&state.server)?;
        let (mut h, head, remote) = state.pull(&api)?;
        let received = h.clone();
        let mut roster = h.members()?;
        ensure!(
            roster.credentials == state.header.members()?.credentials,
            "Credential policy changed. Review before reconnecting."
        );
        let credentials = roster.credentials;
        if let Action::Revoke(id) = action {
            // Revocation must never publish local edits or depend on a local
            // snapshot fitting the server limit. Rewrap only the verified head.
            ensure!(
                id != h.owner && roster.devices.remove(&id).is_some(),
                "Cannot revoke this device"
            );
            let key = Zeroizing::new(rand::random());
            for (id, item) in &mut roster.devices {
                *item = wrap(&h.root, id, &item.recipient, &key)?;
            }
            roster.recovery = wrap(&h.root, &h.root, &roster.recovery.recipient, &key)?;
            h.authorize(&state.device, &roster)?;
            let packet = h.commit(&state.device, &head, &key, &remote, None)?;
            api.put(&packet, None)?;
            if state.base != remote && state.ancestor.is_none() {
                state.ancestor = Some(std::mem::take(&mut state.base));
            }
            state.base = remote;
            state.head = hash(&packet.header);
            state.header = h;
            state.save(v)?;
            self.conflict = None;
            output.message = "Device revoked. Encryption key rotated.".into();
            return Ok(output);
        }
        let local = v.snapshot(credentials)?;
        let choice = if let Action::Sync(c) = &action {
            *c
        } else {
            Choice::Ask
        };
        if choice != Choice::Ask {
            ensure!(
                self.conflict
                    .as_ref()
                    .is_some_and(|(expected, old)| *expected == head && *old == local),
                "Data changed. Check conflicts again."
            );
        }
        let ancestor = state.ancestor.as_ref().unwrap_or(&state.base);
        let merged = match merge::merge(ancestor, &local, &remote, choice) {
            Ok(m) => m,
            Err(e) => {
                self.conflict = Some((head, local));
                return Err(e);
            }
        };
        self.conflict = None;
        let key = h.key(&state.device)?;
        let mut membership = false;
        if let Action::Authorize(request) = action {
            let parts: Vec<_> = request.trim().split('.').collect();
            let ["device-v1", id, recipient, signature] = parts.as_slice() else {
                bail!("Paste the new device request")
            };
            verify(id, &format!("device-v1.{id}.{recipient}"), signature)?;
            ensure!(
                !roster.devices.contains_key(*id) && roster.devices.len() < 32,
                "Device already authorized or limit reached"
            );
            roster
                .devices
                .insert(id.to_string(), wrap(&h.root, id, recipient, &key)?);
            membership = true;
            output.copy = Some(Zeroizing::new(format!(
                "{}#join.{}.{}",
                state.server, h.root, id
            )));
            output.message = "Approved. Paste the reply on the requesting device.".into();
            h.authorize(&state.device, &roster)?;
        }
        // Commit received data and cursor before publishing. A failed push leaves
        // local edits in the Vault relative to the last acknowledged baseline.
        if state.head != head || state.ancestor.is_some() {
            let incoming = State {
                server: state.server.clone(),
                device: state.device.clone(),
                header: received,
                head: head.clone(),
                base: remote.clone(),
                ancestor: None,
                recovery: None,
                paused: state.paused,
                // A local push may still fail after this pull. Only advance
                // the success timestamp after the server acknowledges it.
                last: state.last,
            };
            v.apply_sync(
                &local,
                &merged,
                credentials,
                &Zeroizing::new(serde_json::to_string(&incoming)?),
            )?;
            output.changed = merged != local;
            self.applied = output.changed;
        }
        if membership || merged != remote {
            let p = h.commit(
                &state.device,
                &head,
                &key,
                &merged,
                (!membership).then_some(&remote),
            )?;
            api.put(&p, None)?;
            state.head = hash(&p.header);
        } else {
            state.head = head;
        }
        state.header = h;
        state.base = merged;
        state.ancestor = None;
        state.last = now();
        state.save(v)?;
        if output.message.is_empty() {
            output.message = "Up to date".into();
        }
        Ok(output)
    }

    fn resume_recovery(&mut self, v: &Vault, mut state: State) -> Result<Output> {
        let packet = state
            .recovery
            .as_ref()
            .context("Missing recovery request")?;
        // Worker acknowledges a replay of the exact same signed head. A timeout
        // leaves this journal in place for the next launch or explicit retry.
        if let Err(error) = Api::new(&state.server)?.put(packet, None) {
            if error.is::<ConcurrentUpdate>() {
                v.discard_recovery(&Zeroizing::new(serde_json::to_string(&state)?))?;
                bail!("Vault changed before recovery. Review the recovery code again.");
            }
            return Err(error);
        }
        state.recovery = None;
        state.last = now();
        // Persist the acknowledged identity even if edits now conflict or local
        // import fails. The empty ancestor prevents treating remote data as deleted.
        state.save(v)?;
        let credentials = state.header.members()?.credentials;
        let local = v.snapshot(credentials)?;
        let merged = match merge::merge(&Snapshot::new(), &local, &state.base, Choice::Ask) {
            Ok(m) => m,
            Err(e) => {
                self.conflict = Some((state.head, local));
                return Err(e);
            }
        };
        state.ancestor = None;
        v.apply_sync(
            &local,
            &merged,
            credentials,
            &Zeroizing::new(serde_json::to_string(&state)?),
        )?;
        self.applied = true;
        Ok(Output {
            changed: true,
            message: "Connected. Automatic sync enabled.".into(),
            ..Default::default()
        })
    }
}

#[cfg(test)]
mod recovery_tests;
