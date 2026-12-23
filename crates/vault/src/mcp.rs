//! Device-local grants. A client name or a host ID alone conveys no authority.
use crate::{LogInfo, Vault, groups::effective_ssh_port, logs::domain, passwords::KeyStorage};
use anyhow::{Context, Result, ensure};
use ring::{
    digest::{SHA256, digest},
    rand::{SecureRandom, SystemRandom},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use terust_model::{Host, HostId, SavedSnippet, SshTarget};
use zeroize::Zeroizing;

mod jev;
pub use jev::JevSettings;
mod logs;
pub use logs::LogAction;
#[cfg(test)]
mod tests;

pub const RECENT_ACTIVITY_LIMIT: usize = 100;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Client {
    pub id: i64,
    pub label: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    #[default]
    Disabled,
    ReadOnly,
    AskBeforeChanges,
    // Existing v32 values remain distinct restrictions of Ask Before Changes.
    SnippetsOnly,
    Ask,
    Full,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Files {
    #[default]
    Disabled,
    Read,
    Write,
}

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClusterReads {
    pub context: String,
    pub namespace: String,
    pub logs: bool,
}

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct QueryAccess {
    pub docker: bool,
    pub docker_logs: bool,
    pub git: bool,
    pub kubernetes: Option<ClusterReads>,
}

impl QueryAccess {
    pub fn disabled(&self) -> bool {
        self == &Self::default()
    }
}

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Policy {
    pub access: Access,
    pub snippets: BTreeMap<i64, Vec<u8>>,
    pub files: Files,
    pub root: String,
    pub logs: bool,
    pub group: Option<String>,
    #[serde(default, skip_serializing_if = "QueryAccess::disabled")]
    pub queries: QueryAccess,
}

impl Policy {
    pub fn can_write_files(&self) -> bool {
        self.files == Files::Write && !matches!(self.access, Access::Disabled | Access::ReadOnly)
    }

    fn validate_access(&self) -> Result<()> {
        let q = &self.queries;
        ensure!(
            q.disabled() || matches!(self.access, Access::ReadOnly | Access::AskBeforeChanges),
            "Optional queries require Read Only or Ask Before Changes."
        );
        ensure!(
            !q.docker_logs || q.docker,
            "Enable Docker queries before granting log access."
        );
        ensure!(
            !q.git
                || (self.files != Files::Disabled
                    && self.root.starts_with('/')
                    && self.root.split('/').any(|s| !matches!(s, "" | "."))
                    && !self.root.split('/').any(|s| s == "..")
                    && !self.root.contains(char::is_control)),
            "Choose a trusted Git repository as the SFTP folder."
        );
        if let Some(k) = &q.kubernetes {
            ensure!(
                !k.context.is_empty()
                    && k.context.len() <= 253
                    && !k.context.starts_with('-')
                    && k.context
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_.:@/-".contains(&b)),
                "Enter a Kubernetes context."
            );
            ensure!(
                !k.namespace.is_empty()
                    && k.namespace.len() <= 63
                    && !k.namespace.starts_with('-')
                    && !k.namespace.ends_with('-')
                    && k.namespace
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
                "Enter one Kubernetes namespace."
            );
        }
        ensure!(
            self.access != Access::ReadOnly
                || (self.files != Files::Write && self.snippets.is_empty()),
            "Read Only cannot grant SFTP writes or shared scripts."
        );
        Ok(())
    }

    pub fn allow_snippet(&mut self, s: &SavedSnippet) {
        self.snippets.insert(s.id, hash(&s.script));
    }
    pub fn allows(&self, s: &SavedSnippet) -> bool {
        !matches!(self.access, Access::Disabled | Access::ReadOnly)
            && self.snippets.get(&s.id) == Some(&hash(&s.script))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Jump {
    pub id: HostId,
    pub target: SshTarget,
    pub fingerprint: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedRoute {
    pub fingerprint: String,
    pub jumps: Vec<Jump>,
}

pub type McpTarget = (Host, Option<VerifiedRoute>);

#[derive(Clone, Debug)]
pub struct Grant {
    pub id: i64,
    pub host: Host,
    pub fingerprint: String,
    pub jumps: Vec<Jump>,
    pub policy: Policy,
    credential_epoch: i64,
}
impl Grant {
    pub fn matches_host(&self, host: &Host) -> bool {
        self.host.id == host.id
            && self.host.profile.host_chain == host.profile.host_chain
            && self.host.profile.target == host.profile.target
            && self.host.profile.group == host.profile.group
    }
}
impl PartialEq for Grant {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.matches_host(&other.host)
            && self.fingerprint == other.fingerprint
            && self.jumps == other.jumps
            && self.policy == other.policy
            && self.credential_epoch == other.credential_epoch
    }
}
impl Eq for Grant {}
/// Local correlation only. The grouping key is scoped to the MCP session.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TaskContext {
    pub group: Option<[u8; 32]>,
    /// Opaque, group-local operation identity for displaying successful retries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_key: Option<[u8; 32]>,
    pub name: Option<String>,
    pub job: u64,
    pub started_ms: i64,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Audit {
    #[serde(skip)]
    pub task: Option<TaskContext>,
    #[serde(skip)]
    pub command: Option<String>,
    #[serde(skip)]
    pub host_label: Option<String>,
    pub id: i64,
    pub created: i64,
    pub client: i64,
    pub host: i64,
    pub operation: String,
    pub outcome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<u32>,
    pub duration: i64,
    pub log: Option<i64>,
    pub grant_id: i64,
}
pub struct Record<'a> {
    pub host_label: &'a str,
    pub client: i64,
    pub host: i64,
    pub grant_id: i64,
    pub operation: &'a str,
    pub outcome: &'a str,
    pub error: Option<&'a str>,
    pub exit_code: Option<u32>,
    pub duration: i64,
    pub output: Option<(i64, LogInfo, &'a str)>,
}

fn hash(text: &str) -> Vec<u8> {
    digest(&SHA256, text.as_bytes()).as_ref().to_owned()
}
fn random(db: &Connection) -> Result<String> {
    let mut material = [0; 32];
    SystemRandom::new()
        .fill(&mut material)
        .map_err(|_| anyhow::anyhow!("System randomness unavailable"))?;
    Ok(db.query_row("SELECT lower(hex(?))", [&material[..]], |r| r.get(0))?)
}
fn profile(db: &Connection, mut h: Host) -> Result<Host> {
    h.profile.target.endpoint.port = effective_ssh_port(db, h.id)?;
    Ok(h)
}
fn pin(db: &Connection, h: &Host) -> Result<Option<String>> {
    let ep = &h.profile.target.endpoint;
    Ok(db
        .query_row(
            "SELECT fingerprint FROM known_hosts WHERE address=? AND port=?",
            params![ep.address, ep.port],
            |r| r.get(0),
        )
        .optional()?)
}

fn verified_route(db: &Connection, host: &Host) -> Result<Option<VerifiedRoute>> {
    let Some(fingerprint) = pin(db, host)? else {
        return Ok(None);
    };
    let mut jumps = Vec::new();
    for &id in &host.profile.host_chain {
        let Some(hop) = Vault::query_hosts(db, Some(id))?.pop() else {
            return Ok(None);
        };
        let hop = profile(db, hop)?;
        let Some(fingerprint) = pin(db, &hop)? else {
            return Ok(None);
        };
        jumps.push(Jump {
            id,
            target: hop.profile.target,
            fingerprint,
        });
    }
    Ok(Some(VerifiedRoute { fingerprint, jumps }))
}

fn matches_saved_route(db: &Connection, grant: i64, jumps: &[Jump]) -> Result<bool> {
    let mut stmt = db.prepare_cached(
        "SELECT jump_id,address,port,username,fingerprint FROM mcp_grant_hops
         WHERE grant_id=? ORDER BY position",
    )?;
    let mut rows = stmt.query([grant])?;
    for jump in jumps {
        let Some(row) = rows.next()? else {
            return Ok(false);
        };
        let ep = &jump.target.endpoint;
        if jump.id.0 != row.get::<_, i64>(0)?
            || ep.address != row.get::<_, String>(1)?
            || ep.port != row.get::<_, u16>(2)?
            || jump.target.username != row.get::<_, String>(3)?
            || jump.fingerprint != row.get::<_, String>(4)?
        {
            return Ok(false);
        }
    }
    Ok(rows.next()?.is_none())
}

fn verification_candidate(
    vault: &Vault,
    db: &Connection,
    reviewed: &Host,
) -> Result<Option<String>> {
    ensure!(
        vault.read_options(db, reviewed.id)?.proxy.is_none(),
        "Connect through the proxy in Hosts to verify the SSH key."
    );
    ensure!(
        reviewed.profile.host_chain.is_empty(),
        "Connect through the chain in Hosts to verify each SSH key."
    );
    let host = Vault::read_hosts(db)?
        .into_iter()
        .find(|h| h.id == reviewed.id)
        .context("Host removed.")?;
    ensure!(
        profile(db, host)? == *reviewed && pin(db, reviewed)?.is_none(),
        "Host or local trust changed. Review the host again."
    );
    let ep = &reviewed.profile.target.endpoint;
    Ok(db
        .query_row(
            "SELECT fingerprint FROM sync_fingerprints WHERE address=? AND port=?",
            params![ep.address, ep.port],
            |row| row.get(0),
        )
        .optional()?)
}
fn logging(db: &Connection) -> Result<Option<i64>> {
    Ok(db.query_row("SELECT log_epoch FROM mcp_state,desktop_preferences WHERE json_valid(preferences) AND json_extract(preferences,'$.session_logs')=1",[],|r|r.get(0)).optional()?)
}
impl Vault {
    pub fn mcp_enabled(&self) -> Result<bool> {
        Ok(self
            .db()?
            .query_row("SELECT enabled FROM mcp_state", [], |r| r.get(0))?)
    }
    pub fn mcp_http_enabled(&self) -> Result<bool> {
        Ok(self.db()?.query_row(
            "SELECT enabled AND http FROM mcp_state,mcp_runtime",
            [],
            |r| r.get(0),
        )?)
    }
    pub fn enable_mcp_http(&self, enable: bool) -> Result<()> {
        ensure!(
            self.db()?.execute(
                "UPDATE mcp_runtime SET http=?1 WHERE NOT ?1 OR (SELECT enabled FROM mcp_state)",
                [enable],
            )? == 1,
            "Enable MCP first."
        );
        Ok(())
    }
    pub fn enable_mcp(&self, enable: bool) -> Result<()> {
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        self.set_mcp_enabled(&tx, enable)?;
        tx.commit()?;
        Ok(())
    }
    fn set_mcp_enabled(&self, tx: &Connection, enable: bool) -> Result<()> {
        if enable
            && tx.query_row("SELECT control IS NULL FROM mcp_state", [], |r| {
                r.get::<_, bool>(0)
            })?
        {
            let secret = Zeroizing::new(random(tx)?);
            let sealed = self
                .encryption
                .seal_secret(tx, &secret, b"terust:mcp:ipc")?;
            tx.execute("UPDATE mcp_state SET control=?", [sealed])?;
        }
        tx.execute("UPDATE mcp_state SET enabled=?", [enable])?;
        Ok(())
    }
    pub fn mcp_control_key(&self) -> Result<Zeroizing<String>> {
        let db = self.db()?;
        let sealed = db.query_row("SELECT control FROM mcp_state WHERE enabled=1", [], |r| {
            r.get(0)
        })?;
        self.encryption.open_secret(&db, sealed, b"terust:mcp:ipc")
    }
    pub fn mcp_clients(&self) -> Result<Vec<Client>> {
        let db = self.db()?;
        let mut q = db.prepare("SELECT id,label FROM mcp_clients ORDER BY id")?;
        Ok(q.query_map([], |r| {
            Ok(Client {
                id: r.get(0)?,
                label: r.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
    }
    pub fn add_mcp_client(&self, label: &str) -> Result<Client> {
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        ensure!(
            tx.query_row("SELECT enabled FROM mcp_state", [], |r| r.get::<_, bool>(0))?,
            "MCP is disabled."
        );
        let (client, _) = self.insert_mcp_client(&tx, label)?;
        tx.commit()?;
        Ok(client)
    }
    fn insert_mcp_client(
        &self,
        tx: &Connection,
        label: &str,
    ) -> Result<(Client, Zeroizing<String>)> {
        let label = label.trim();
        ensure!(
            !label.is_empty() && label.len() <= 64 && !label.chars().any(char::is_control),
            "Enter a client name (1–64 bytes)."
        );
        let token = Zeroizing::new(random(tx)?);
        let sealed =
            self.encryption
                .seal_secret(tx, &token, format!("terust:mcp:{label}").as_bytes())?;
        tx.execute(
            "INSERT INTO mcp_clients(label,verifier,sealed) VALUES(?,?,?)",
            params![label, hash(&token), sealed],
        )
        .context("Use a unique client name.")?;
        let id = tx.last_insert_rowid();
        Ok((
            Client {
                id,
                label: label.into(),
            },
            token,
        ))
    }
    pub fn mcp_token(&self, client: &Client) -> Result<Zeroizing<String>> {
        let db = self.db()?;
        self.read_mcp_token(&db, client)
    }
    fn read_mcp_token(&self, db: &Connection, client: &Client) -> Result<Zeroizing<String>> {
        let sealed = db.query_row(
            "SELECT sealed FROM mcp_clients WHERE id=? AND label=?",
            params![client.id, client.label],
            |r| r.get(0),
        )?;
        self.encryption.open_secret(
            db,
            sealed,
            format!("terust:mcp:{}", client.label).as_bytes(),
        )
    }

    /// Keep a new identity and the global switch uncommitted until the local
    /// configuration is written. The writer must not re-enter the Vault.
    pub fn configure_mcp_client(
        &self,
        existing: Option<&Client>,
        label: &str,
        was_enabled: bool,
        write: impl FnOnce(&str) -> Result<()>,
    ) -> Result<Client> {
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let enabled: bool = tx.query_row("SELECT enabled FROM mcp_state", [], |r| r.get(0))?;
        ensure!(enabled == was_enabled, "MCP settings changed. Check again.");
        if !enabled {
            self.set_mcp_enabled(&tx, true)?;
        }
        let (client, token) = if let Some(client) = existing {
            (client.clone(), self.read_mcp_token(&tx, client)?)
        } else {
            ensure!(
                !tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM mcp_clients WHERE label=? COLLATE NOCASE)",
                    [label],
                    |r| r.get::<_, bool>(0)
                )?,
                "Client changed. Check again."
            );
            self.insert_mcp_client(&tx, label)?
        };
        write(&token)?;
        tx.commit()?;
        Ok(client)
    }
    pub fn authenticate_mcp(&self, token: &str) -> Result<Client> {
        Ok(self.authenticate_mcp_session(token)?.0)
    }

    /// Read identity and service generation in the same snapshot. No bearer
    /// token needs to be retained by the session after authentication.
    pub fn authenticate_mcp_session(&self, token: &str) -> Result<(Client, i64)> {
        self.lookup_mcp_token(token, false)?
            .context("MCP is disabled or this client is not authorized.")
    }

    /// Resolve a saved binding even while MCP is off. Never use for authentication.
    pub fn mcp_config_owner(&self, token: &str) -> Result<Option<Client>> {
        Ok(self
            .lookup_mcp_token(token, true)?
            .map(|(client, _)| client))
    }
    fn lookup_mcp_token(
        &self,
        token: &str,
        include_disabled: bool,
    ) -> Result<Option<(Client, i64)>> {
        Ok(self
            .db()?
            .query_row(
                "SELECT id,label,generation FROM mcp_clients,mcp_state,mcp_runtime
                 WHERE (enabled=1 OR ?) AND verifier=?",
                params![include_disabled, hash(token)],
                |r| {
                    Ok((
                        Client {
                            id: r.get(0)?,
                            label: r.get(1)?,
                        },
                        r.get(2)?,
                    ))
                },
            )
            .optional()?)
    }
    pub fn revoke_mcp_client(&self, id: i64) -> Result<()> {
        self.db()?
            .execute("DELETE FROM mcp_clients WHERE id=?", [id])?;
        Ok(())
    }
    pub fn mcp_targets(&self) -> Result<Vec<McpTarget>> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        Self::read_hosts(&tx)?
            .into_iter()
            .map(|h| {
                let h = profile(&tx, h)?;
                let route = verified_route(&tx, &h)?;
                Ok((h, route))
            })
            .collect()
    }
    /// A synced fingerprint can be compared with a live key, never used as a local pin.
    pub fn mcp_verification_candidate(&self, host: &Host) -> Result<Option<String>> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        verification_candidate(self, &tx, host)
    }

    /// First trust only, independent of any client's grants. Check the profile,
    /// effective port, local trust and synced candidate again after the sheet closes.
    pub fn confirm_mcp_host(
        &self,
        reviewed: &Host,
        synced: Option<&str>,
        fingerprint: &str,
    ) -> Result<()> {
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        ensure!(
            verification_candidate(self, &tx, reviewed)?.as_deref() == synced,
            "Synced fingerprint changed. Verify the host again."
        );
        ensure!(
            synced.is_none_or(|s| s == fingerprint),
            "SSH fingerprint differs from the synced key."
        );
        let ep = &reviewed.profile.target.endpoint;
        tx.execute(
            "INSERT INTO known_hosts(address,port,fingerprint) VALUES(?,?,?)",
            params![ep.address, ep.port, fingerprint],
        )?;
        tx.commit()?;
        Ok(())
    }

    // Compare the exact targets displayed by Desktop before committing any grant.
    pub fn grant_mcp(&self, client: i64, targets: &[McpTarget], policy: &Policy) -> Result<()> {
        policy.validate_access()?;
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let hosts = Self::read_hosts(&tx)?;
        if policy.files != Files::Disabled {
            ensure!(
                policy.root.starts_with('/')
                    && !policy.root.contains('\0')
                    && !policy.root.split('/').any(|s| s == ".."),
                "Choose an absolute remote folder."
            );
        }
        for (reviewed, expected) in targets {
            if policy.access == Access::Disabled {
                tx.execute(
                    "DELETE FROM mcp_grants WHERE client=? AND host=?",
                    params![client, reviewed.id.0],
                )?;
                continue;
            }
            let current = profile(
                &tx,
                hosts
                    .iter()
                    .find(|h| h.id == reviewed.id)
                    .context("Host removed.")?
                    .clone(),
            )?;
            ensure!(
                reviewed == &current && verified_route(&tx, &current)? == *expected,
                "Host changed. Review it again."
            );
            let route = expected
                .as_ref()
                .context("Trust this host and all jump hosts in Desktop first.")?;
            let fp = &route.fingerprint;
            let target = &current.profile.target;
            ensure!(
                !target.username.trim().is_empty()
                    && route
                        .jumps
                        .iter()
                        .all(|j| !j.target.username.trim().is_empty()),
                "Save an SSH username for every host first."
            );
            tx.execute("DELETE FROM mcp_grants WHERE client=? AND host=? AND (address<>? OR port<>? OR fingerprint<>?)",
                params![client,current.id.0,target.endpoint.address,target.endpoint.port,fp])?;
            let grant: i64 = tx.query_row(
                "INSERT INTO mcp_grants(client,host,address,port,fingerprint,policy) VALUES(?,?,?,?,?,?)
                 ON CONFLICT(client,host) DO UPDATE SET
                   credential_epoch=credential_epoch+(policy<>excluded.policy),
                   policy=excluded.policy RETURNING id",
                params![client,current.id.0,target.endpoint.address,target.endpoint.port,fp,serde_json::to_string(policy)?],
                |r| r.get(0),
            )?;
            tx.execute("DELETE FROM mcp_grant_hops WHERE grant_id=?", [grant])?;
            for (pos, hop) in route.jumps.iter().enumerate() {
                let ep = &hop.target.endpoint;
                tx.execute(
                    "INSERT INTO mcp_grant_hops(grant_id,position,jump_id,address,port,username,fingerprint)
                     VALUES(?,?,?,?,?,?,?)",
                    params![grant, pos as i64, hop.id.0, ep.address, ep.port, hop.target.username, hop.fingerprint],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }
    pub fn access_revision(&self) -> Result<i64> {
        Ok(self
            .db()?
            .query_row("SELECT access FROM change_counters WHERE id=1", [], |r| {
                r.get(0)
            })?)
    }

    pub(super) fn revoke_moved_grants(db: &Connection) -> Result<()> {
        // This also runs during the v25 upgrade, before route bindings exist.
        if db.table_exists(None, "mcp_grant_hops")? {
            let mut q = db.prepare("SELECT DISTINCT jump_id,port FROM mcp_grant_hops")?;
            let hops = q
                .query_map([], |r| Ok((HostId(r.get(0)?), r.get::<_, u16>(1)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            for (id, port) in hops {
                if effective_ssh_port(db, id)? != port {
                    db.execute(
                        "DELETE FROM mcp_grants WHERE id IN
                         (SELECT grant_id FROM mcp_grant_hops WHERE jump_id=? AND port=?)",
                        params![id.0, port],
                    )?;
                }
            }
        }
        let mut q = db.prepare("SELECT DISTINCT host,port FROM mcp_grants")?;
        let bindings = q
            .query_map([], |r| Ok((HostId(r.get(0)?), r.get::<_, u16>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (id, port) in bindings {
            if effective_ssh_port(db, id)? != port {
                db.execute(
                    "DELETE FROM mcp_grants WHERE host=? AND port=?",
                    params![id.0, port],
                )?;
            }
        }
        Ok(())
    }

    pub fn mcp_grants(&self, client: i64) -> Result<Vec<Grant>> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        Self::read_grants(&tx, client, None)
    }

    pub fn mcp_session_grants(&self, client: &Client, generation: i64) -> Result<Vec<Grant>> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        ensure!(
            tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM mcp_clients,mcp_state,mcp_runtime
                 WHERE id=? AND label=? AND enabled=1 AND generation=?)",
                params![client.id, client.label, generation],
                |row| row.get::<_, bool>(0),
            )?,
            "client_revoked"
        );
        Self::read_grants(&tx, client.id, None)
    }

    /// One atomic SQLite write per block across all processes sharing this vault.
    /// Unused numbers are discarded on exit. Never wrap or exceed JS safe integers.
    pub fn reserve_mcp_task_ids(&self) -> Result<std::ops::Range<u64>> {
        const BLOCK: i64 = 1024;
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let end: i64 = tx.query_row(
            "UPDATE mcp_runtime SET next_task=next_task+?1
             WHERE singleton=1 AND next_task BETWEEN 1 AND ?2 RETURNING next_task",
            params![BLOCK, (1i64 << 53) - BLOCK],
            |row| row.get(0),
        )?;
        // Do not hand out a range if another connection prevented the commit.
        tx.commit()?;
        Ok((end - BLOCK) as u64..end as u64)
    }

    fn read_grants(tx: &Connection, client: i64, grant: Option<i64>) -> Result<Vec<Grant>> {
        let mut q=tx.prepare("SELECT id,host,address,port,fingerprint,policy,credential_epoch FROM mcp_grants,mcp_state
            WHERE enabled=1 AND client=?1 AND (?2 IS NULL OR id=?2)")?;
        let mut rows = q.query(params![client, grant])?;
        let mut grants = vec![];
        while let Some(row) = rows.next()? {
            let Some(host) = Self::query_hosts(tx, Some(HostId(row.get(1)?)))?.pop() else {
                continue;
            };
            let host = profile(tx, host)?;
            let ep = &host.profile.target.endpoint;
            let fingerprint: String = row.get(4)?;
            let Some(route) = verified_route(tx, &host)? else {
                continue;
            };
            if ep.address != row.get::<_, String>(2)?
                || ep.port != row.get::<_, u16>(3)?
                || route.fingerprint != fingerprint
                || !matches_saved_route(tx, row.get(0)?, &route.jumps)?
            {
                continue;
            }
            let policy: Policy = serde_json::from_str(&row.get::<_, String>(5)?)?;
            policy.validate_access()?;
            if policy.access != Access::Disabled {
                grants.push(Grant {
                    credential_epoch: row.get(6)?,
                    id: row.get(0)?,
                    host,
                    fingerprint,
                    jumps: route.jumps,
                    policy,
                });
            }
        }
        Ok(grants)
    }
    pub fn mcp_log_epoch(&self) -> Result<Option<i64>> {
        logging(&*self.db()?)
    }
    pub fn mcp_record(&self, record: Record<'_>) -> Result<()> {
        self.mcp_record_task(record, None)
    }
    pub fn mcp_record_task(&self, record: Record<'_>, task: Option<&TaskContext>) -> Result<()> {
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut log = None;
        if let Some((epoch, info, body)) = record.output
            && logging(&tx)? == Some(epoch)
        {
            tx.execute("INSERT INTO session_logs(kind,event,created,ended) VALUES('MCP',?,unixepoch()-?,unixepoch())",params![record.outcome,record.duration/1000])?;
            let id = tx.last_insert_rowid();
            self.write_info(&tx, id, &info)?;
            let data = self
                .encryption
                .seal_secret(&tx, body, domain(id, "output").as_bytes())?;
            tx.execute(
                "UPDATE session_logs SET transcript=? WHERE id=?",
                params![data, id],
            )?;
            if matches!(record.operation, "exec" | "run_snippet")
                && let Some(command) = body.strip_prefix("$ ").and_then(|s| s.lines().next())
            {
                let preview: String = command.chars().take(200).collect();
                let sealed = self.encryption.seal_secret(
                    &tx,
                    &preview,
                    domain(id, "command-preview").as_bytes(),
                )?;
                tx.execute(
                    "INSERT INTO mcp_command_previews(log,sealed) VALUES(?,?)",
                    params![id, sealed],
                )?;
            }
            self.prune_mcp_logs(&tx)?;
            log = Some(id);
        }
        tx.execute(
            "INSERT INTO mcp_audit(client,host,grant_id,operation,outcome,duration,log,error,exit_code)
             VALUES(?,?,?,?,?,?,?,?,?)",
            params![
                record.client,
                record.host,
                record.grant_id,
                record.operation,
                record.outcome,
                record.duration,
                log,
                record.error,
                record.exit_code
            ],
        )?;
        let id = tx.last_insert_rowid();
        if let Some(task) = task {
            let data = self.encryption.seal_secret(
                &tx,
                &serde_json::to_string(task)?,
                domain(id, "audit-task").as_bytes(),
            )?;
            tx.execute(
                "INSERT INTO mcp_audit_tasks(audit,sealed) VALUES(?,?)",
                params![id, data],
            )?;
        }
        let sealed = self.encryption.seal_secret(
            &tx,
            record.host_label,
            domain(id, "audit-host").as_bytes(),
        )?;
        tx.execute(
            "UPDATE mcp_audit SET source_label=? WHERE id=?",
            params![sealed, id],
        )?;
        tx.execute("DELETE FROM mcp_audit WHERE id <= (SELECT max(id)-1000 FROM mcp_audit) AND log IS NULL",[])?;
        tx.commit()?;
        Ok(())
    }
    pub fn mcp_history(&self, grant: Option<i64>) -> Result<Vec<Audit>> {
        self.audit_rows(grant, 1000, false)
    }

    pub fn recent_activity(&self) -> Result<Vec<Audit>> {
        self.audit_rows(None, RECENT_ACTIVITY_LIMIT, true)
    }

    fn audit_rows(&self, grant: Option<i64>, limit: usize, labels: bool) -> Result<Vec<Audit>> {
        let db = self.db()?;
        let mut q=db.prepare("SELECT a.id,a.created,a.client,a.host,a.operation,a.outcome,a.duration,a.log,a.grant_id,
            CASE WHEN ?3 THEN a.source_label END,
            CASE WHEN ?3 AND a.source_label IS NULL THEN (SELECT metadata FROM session_logs WHERE id=a.log AND kind='MCP') END,
            a.error,a.exit_code, CASE WHEN ?3 THEN t.sealed END, CASE WHEN ?3 THEN c.sealed END
            FROM mcp_audit a LEFT JOIN mcp_audit_tasks t ON t.audit=a.id
            LEFT JOIN mcp_command_previews c ON c.log=a.log
            WHERE ?1 IS NULL OR a.grant_id=?1 ORDER BY a.id DESC LIMIT ?2")?;
        let mut rows = q.query(params![grant, limit as i64, labels])?;
        let mut key = None;
        let mut result = Vec::new();
        while let Some(r) = rows.next()? {
            let label = r.get::<_, Option<Vec<u8>>>(9)?;
            let legacy = r.get::<_, Option<Vec<u8>>>(10)?;
            if key.is_none() && (label.is_some() || legacy.is_some()) {
                key = Some(self.encryption.key(&db, false));
            }
            let host_label = match (key.as_ref(), label, legacy) {
                (Some(Ok(key)), Some(data), _) => {
                    KeyStorage::decrypt(key, data, domain(r.get(0)?, "audit-host").as_bytes())
                        .ok()
                        .map(|v| v.to_string())
                }
                (Some(Ok(key)), None, Some(data)) => {
                    KeyStorage::decrypt(key, data, domain(r.get(7)?, "info").as_bytes())
                        .ok()
                        .and_then(|v| serde_json::from_str::<LogInfo>(&v).ok())
                        .map(|info| info.host)
                }
                _ => None,
            };
            let decrypt = |index: usize, id: i64, purpose: &str| {
                let data = r.get::<_, Option<Vec<u8>>>(index).ok()??;
                KeyStorage::decrypt(
                    key.as_ref()?.as_ref().ok()?,
                    data,
                    domain(id, purpose).as_bytes(),
                )
                .ok()
            };
            result.push(Audit {
                task: decrypt(13, r.get(0)?, "audit-task")
                    .and_then(|s| serde_json::from_str(&s).ok()),
                command: r
                    .get::<_, Option<i64>>(7)?
                    .and_then(|id| decrypt(14, id, "command-preview"))
                    .map(|s| s.to_string()),
                host_label,
                id: r.get(0)?,
                created: r.get(1)?,
                client: r.get(2)?,
                host: r.get(3)?,
                operation: r.get(4)?,
                outcome: r.get(5)?,
                duration: r.get(6)?,
                log: r.get(7)?,
                grant_id: r.get(8)?,
                error: r.get(11)?,
                exit_code: r.get(12)?,
            });
        }
        Ok(result)
    }

    // Fetch only the selected audit's encrypted snapshot. Metadata and output
    // must still belong to the same entry when the user opens the row.
    pub fn mcp_transcript(&self, audit: &Audit) -> Result<Option<(LogInfo, Zeroizing<String>)>> {
        let Some(id) = audit.log else { return Ok(None) };
        let db = self.db()?;
        let row = db
            .query_row(
                "SELECT s.metadata,s.transcript FROM session_logs s
             JOIN mcp_audit a ON a.log=s.id
             WHERE a.id=? AND s.id=? AND s.kind='MCP' AND s.transcript IS NOT NULL",
                params![audit.id, id],
                |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, Vec<u8>>(1)?)),
            )
            .optional()?;
        let Some((metadata, transcript)) = row else {
            return Ok(None);
        };
        let key = self.encryption.key(&db, false)?;
        let info = KeyStorage::decrypt(&key, metadata, domain(id, "info").as_bytes())?;
        let text = KeyStorage::decrypt(&key, transcript, domain(id, "output").as_bytes())?;
        Ok(Some((serde_json::from_str(&info)?, text)))
    }
}
