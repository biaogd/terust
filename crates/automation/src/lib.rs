//! One isolated pool per authenticated MCP session, independent of transport.
mod engine;
mod files;
pub mod ipc;
mod jev;
mod jobs;
mod readonly;
mod tasks;
use anyhow::{Context, Result, bail, ensure};
pub use engine::{Engine, SessionId};
use ipc::{Action, Activity, Report};
use jobs::{Job, Operation};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
pub use tasks::TaskHint;
use terust_model::{Authentication, Endpoint, KnownHost, KnownHosts};
use terust_session::{AuthPrompt, Event};
use terust_ssh::{SshClient, SshConnection};
use terust_vault::{
    Vault,
    mcp::{Access, Client, Files, Grant, LogAction, Policy},
};
use tokio::{sync::Mutex as AsyncMutex, time::sleep};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

struct Pinned(HashMap<Endpoint, String>);
impl KnownHosts for Pinned {
    fn fingerprint(&self, endpoint: &Endpoint) -> Result<Option<String>> {
        self.0
            .get(endpoint)
            .cloned()
            .map(Some)
            .context("access_revoked")
    }
    fn trust(&self, _: &Endpoint, _: &str) -> Result<()> {
        bail!("host_key_required")
    }
    fn replace_trusted_key(&self, _: &KnownHost, _: &str) -> Result<()> {
        bail!("host_key_changed")
    }
}

struct Slot {
    grant: Grant,
    connection: AsyncMutex<Option<SshConnection>>,
    last: Mutex<Instant>,
}
impl Slot {
    fn connected(&self) -> bool {
        self.connection
            .try_lock()
            .is_ok_and(|guard| guard.as_ref().is_some_and(|c| !c.is_closed()))
    }
}

pub struct Session {
    id: SessionId,
    vault: Vault,
    client: Client,
    generation: i64,
    slots: Mutex<BTreeMap<i64, Arc<Slot>>>,
    jobs: Mutex<BTreeMap<u64, Arc<Job>>>,
    labels: Mutex<tasks::Labels>,
    jev: jev::Reviewer,
    changed: tokio::sync::Notify,
    ids: Mutex<std::ops::Range<u64>>,
    closed: CancellationToken,
    workers: TaskTracker,
    revision: AtomicU64,
    online: AtomicBool,
}
fn string<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v[key].as_str().context("invalid_arguments")
}
fn number(v: &Value, key: &str) -> Result<i64> {
    v[key]
        .as_i64()
        .filter(|i| *i > 0)
        .context("invalid_arguments")
}
fn label(g: &Grant) -> String {
    let h = &g.host.profile;
    if h.label.is_empty() {
        h.target.endpoint.address.clone()
    } else {
        h.label.clone()
    }
}
impl Session {
    fn new(vault: Vault, token: &str) -> Result<Arc<Self>> {
        let (client, generation) = vault.authenticate_mcp_session(token)?;
        Ok(Arc::new(Self {
            id: SessionId::generate()?,
            vault,
            client,
            generation,
            slots: Default::default(),
            jobs: Default::default(),
            labels: Default::default(),
            jev: Default::default(),
            changed: Default::default(),
            ids: Mutex::new(0..0),
            closed: CancellationToken::new(),
            workers: TaskTracker::new(),
            revision: Default::default(),
            online: Default::default(),
        }))
    }
    pub fn id(&self) -> SessionId {
        self.id
    }
    pub async fn closed(&self) {
        self.closed.cancelled().await;
    }
    fn check_open(&self) -> Result<()> {
        ensure!(!self.closed.is_cancelled(), "session_unavailable");
        Ok(())
    }
    fn grants(&self) -> Result<Vec<Grant>> {
        self.check_open()?;
        self.vault.mcp_session_grants(&self.client, self.generation)
    }
    fn verify(&self, grant: &Grant) -> Result<()> {
        ensure!(self.grants()?.contains(grant), "access_revoked");
        Ok(())
    }
    fn prune(&self, grants: &[Grant]) {
        let jobs = self.jobs.lock().unwrap();
        for job in jobs.values() {
            if !grants.contains(&job.grant) {
                job.cancel();
            }
        }
        self.slots.lock().unwrap().retain(|_, s| {
            let active = jobs
                .values()
                .any(|j| j.grant.id == s.grant.id && !j.finished());
            grants.contains(&s.grant)
                && (active
                    || (s.connected()
                        && s.last.lock().unwrap().elapsed() < Duration::from_secs(300)))
        });
    }
    fn shutdown(&self) {
        let mut jobs = self.jobs.lock().unwrap();
        self.closed.cancel();
        self.online.store(false, Ordering::Release);
        for j in jobs.values() {
            j.cancel();
        }
        jobs.clear();
        self.slots.lock().unwrap().clear();
        self.workers.close();
    }

    /// Wait until cancellation and final audit writes have completed.
    pub async fn drained(&self) {
        self.workers.wait().await;
    }
    fn disconnect(&self, host: i64) {
        for j in self
            .jobs
            .lock()
            .unwrap()
            .values()
            .filter(|j| j.grant.host.id.0 == host)
        {
            j.cancel();
        }
        self.slots.lock().unwrap().remove(&host);
    }
    fn control(&self, action: Action) {
        if self.closed.is_cancelled() {
            return;
        }
        let id = match action {
            Action::Disconnect(host) => {
                self.disconnect(host);
                return;
            }
            Action::Allow(id) | Action::Deny(id) | Action::Cancel(id) => id,
        };
        if let Some(job) = self.jobs.lock().unwrap().get(&id) {
            match action {
                Action::Cancel(_) => job.cancel(),
                Action::Allow(_) | Action::Deny(_) => {
                    job.decide(matches!(action, Action::Allow(_)))
                }
                _ => {}
            }
        }
    }
    fn report(&self) -> Report {
        let epoch = self.vault.mcp_log_epoch().unwrap_or(None);
        let jobs = self
            .jobs
            .lock()
            .unwrap()
            .values()
            .rev()
            .filter(|j| !j.finished())
            .map(|j| j.activity(epoch))
            .collect();
        let connections = self
            .slots
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, s)| s.connected())
            .map(|(id, s)| (*id, label(&s.grant)))
            .collect();
        Report {
            http: false,
            client: self.client.id,
            label: self.client.label.clone(),
            jobs,
            connections,
            revision: self.revision.load(Ordering::Relaxed),
        }
    }

    async fn connect(&self, grant: &Grant) -> Result<SshConnection> {
        let id = grant.host.id;
        let slot = {
            let mut slots = self.slots.lock().unwrap();
            self.check_open()?;
            if slots.get(&id.0).is_some_and(|s| s.grant != *grant) {
                slots.remove(&id.0);
            }
            slots
                .entry(id.0)
                .or_insert_with(|| {
                    Arc::new(Slot {
                        grant: grant.clone(),
                        last: Mutex::new(Instant::now()),
                        connection: AsyncMutex::new(None),
                    })
                })
                .clone()
        };
        let mut guard = slot.connection.lock().await;
        *slot.last.lock().unwrap() = Instant::now();
        self.verify(grant)?;
        if let Some(c) = guard.as_ref().filter(|c| !c.is_closed()) {
            return Ok(c.clone());
        }
        let mut login = self.vault.login(id).context("authentication_required")?;
        ensure!(
            grant.matches_host(&login.host)
                && login
                    .credentials
                    .jumps
                    .iter()
                    .map(|j| &j.target)
                    .eq(grant.jumps.iter().map(|j| &j.target)),
            "access_revoked"
        );
        let target = login.host.profile.target;
        let mut pins = HashMap::from([(target.endpoint.clone(), grant.fingerprint.clone())]);
        for (hop, binding) in login.credentials.jumps.iter_mut().zip(&grant.jumps) {
            if !matches!(hop.target.auth, Authentication::Password) {
                hop.password = None;
            }
            pins.insert(hop.target.endpoint.clone(), binding.fingerprint.clone());
        }
        let password = if matches!(target.auth, Authentication::Password) {
            login.credentials.password
        } else {
            None
        };
        self.verify(grant)?;
        let ssh = SshClient::new(tokio::runtime::Handle::current(), Arc::new(Pinned(pins)))
            .for_login(login.credentials.keys)
            .proxy(login.credentials.options.proxy)
            .via(login.credentials.jumps);
        let (send, receive) = async_channel::bounded(2);
        let dial = ssh.connect(target, password, &send);
        tokio::pin!(dial);
        let connection = loop {
            tokio::select! {
                biased;
                event = receive.recv() => match event {
                    Ok(Event::JumpHost(_)) => self.verify(grant)?,
                    Ok(Event::Prompt(AuthPrompt::Trust(..))) => bail!("host_key_changed"),
                    _ => bail!("authentication_required"),
                },
                result = &mut dial => break result.context("connection_failed")?,
            }
        };
        self.verify(grant)?;
        let identity = connection.identity();
        ensure!(
            identity.fingerprint == grant.fingerprint
                && identity.jumps.len() == grant.jumps.len()
                && identity
                    .jumps
                    .iter()
                    .zip(&grant.jumps)
                    .all(|((ep, user, fp), hop)| {
                        ep == &hop.target.endpoint
                            && user == &hop.target.username
                            && fp == &hop.fingerprint
                    }),
            "host_key_changed"
        );
        *guard = Some(connection.clone());
        Ok(connection)
    }
    fn connected(&self, g: &Grant) -> bool {
        self.slots
            .lock()
            .unwrap()
            .get(&g.host.id.0)
            .is_some_and(|s| s.grant == *g && s.connected())
    }
    fn catalog(&self, op: &str, args: &Value, grants: &[Grant]) -> Result<Value> {
        let tags = self.vault.host_tags()?;
        let mut groups = BTreeSet::new();
        let mut available = BTreeSet::new();
        let mut hosts = vec![];
        for g in grants {
            let h = &g.host;
            let name = label(g);
            let group = &h.profile.group;
            let tags = tags.get(&h.id).cloned().unwrap_or_default();
            if !group.is_empty() {
                groups.insert(group);
            }
            available.extend(tags.iter().cloned());
            if args["query"]
                .as_str()
                .is_some_and(|q| !name.to_lowercase().contains(&q.to_lowercase()))
                || args["group"].as_str().is_some_and(|v| v != group)
                || args["tag"]
                    .as_str()
                    .is_some_and(|v| !tags.iter().any(|t| t == v))
            {
                continue;
            }
            let item = json!({"id":h.id.0,"label":name,"group":group,"tags":tags,"access":g.policy.access,"connected":self.connected(g),"files":g.policy.files,"root":if g.policy.files==Files::Disabled{None}else{Some(&g.policy.root)},"logs":g.policy.logs,"queries":g.policy.queries});
            if op == "get_host" && number(args, "host_id")? == h.id.0 {
                return Ok(item);
            }
            hosts.push(item);
        }
        match op {
            "list_hosts" => Ok(json!({"hosts":hosts})),
            "list_tags" => Ok(json!({"tags":available})),
            "list_groups" => Ok(json!({"groups":groups})),
            _ => bail!("host_not_authorized"),
        }
    }
    pub async fn call(
        self: &Arc<Self>,
        op: &str,
        args: Value,
        cancel: CancellationToken,
    ) -> Result<Value> {
        self.call_grouped(op, args, cancel, TaskHint::default())
            .await
    }
    pub async fn call_grouped(
        self: &Arc<Self>,
        op: &str,
        args: Value,
        cancel: CancellationToken,
        hint: TaskHint,
    ) -> Result<Value> {
        let grants = self.grants()?;
        let hint = self.labels.lock().unwrap().resolve(self.id, hint);
        match op {
            "list_hosts" | "list_groups" | "list_tags" | "get_host" => {
                return self.catalog(op, &args, &grants);
            }
            "list_tasks" => {
                return Ok(
                    json!({"tasks":self.jobs.lock().unwrap().values().filter(|j|grants.contains(&j.grant)).map(|j|j.summary()).collect::<Vec<_>>()}),
                );
            }
            "get_task" | "cancel_task" | "session_write" | "session_read" | "close_session" => {
                let id = number(&args, "task_id")? as u64;
                let job = self
                    .jobs
                    .lock()
                    .unwrap()
                    .get(&id)
                    .filter(|j| grants.contains(&j.grant))
                    .cloned()
                    .context("task_unavailable")?;
                self.check_open()?;
                return job.command(op, &args);
            }
            _ => {}
        }
        let id = number(&args, "host_id")?;
        let grant = grants
            .into_iter()
            .find(|g| g.host.id.0 == id)
            .context("host_not_authorized")?;
        match op {
            "get_connection_status" => Ok(json!({"host_id":id,"connected":self.connected(&grant)})),
            "disconnect" => {
                self.disconnect(id);
                Ok(json!({"disconnected":true}))
            }
            "list_snippets" | "get_snippet" => {
                let scripts = self
                    .vault
                    .snippets()?
                    .into_iter()
                    .filter(|s| grant.policy.allows(s));
                if op == "list_snippets" {
                    return Ok(
                        json!({"snippets":scripts.map(|s|json!({"id":s.id,"label":s.label})).collect::<Vec<_>>()}),
                    );
                }
                let target = number(&args, "snippet_id")?;
                let s = scripts
                    .into_iter()
                    .find(|s| s.id == target)
                    .context("snippet_not_authorized")?;
                Ok(json!({"id":s.id,"label":s.label,"script":s.script}))
            }
            "bookmark_log" | "comment_log" if grant.policy.access == Access::ReadOnly => {
                bail!("read_only")
            }
            "list_logs" | "get_log" | "bookmark_log" | "comment_log" => {
                self.logs(op, &args, &grant)
            }
            _ => {
                let operation = Operation::parse(self, &grant, op, &args)?;
                self.submit(grant, operation, op, args, cancel, hint).await
            }
        }
    }
    fn logs(&self, op: &str, args: &Value, grant: &Grant) -> Result<Value> {
        let client = self.client.id;
        if op == "list_logs" {
            let cursor = args
                .get("cursor")
                .map(|c| c.as_i64().context("invalid_arguments"))
                .transpose()?
                .unwrap_or(0);
            let (logs, next) = self.vault.mcp_logs(client, grant, cursor)?;
            let rows = logs
                .into_iter()
                .map(|log| {
                    json!({
                        "id":log.id,
                        "created":log.created,
                        "event":log.event,
                        "saved":log.info.saved,
                        "comment":log.info.comment
                    })
                })
                .collect::<Vec<_>>();
            return Ok(json!({"logs":rows,"next_cursor":next}));
        }
        let id = number(args, "log_id")?;
        let action = match op {
            "get_log" => LogAction::Read,
            "bookmark_log" => {
                LogAction::Bookmark(args["saved"].as_bool().context("invalid_arguments")?)
            }
            "comment_log" => LogAction::Comment(string(args, "comment")?),
            _ => bail!("unknown_tool"),
        };
        let output = self.vault.mcp_log(client, grant, id, action)?;
        if op == "get_log" {
            return Ok(json!({"output":output.as_deref()}));
        }
        self.revision.fetch_add(1, Ordering::Relaxed);
        Ok(json!({"updated":true}))
    }
}
