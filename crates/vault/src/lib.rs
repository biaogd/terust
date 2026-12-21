//! Local SQLite persistence. Clones share a single connection; no lock spans a UI prompt.
mod forwarding;
mod groups;
mod import;
mod keychain;
mod login;
pub use login::{Login, LoginCredentials};
mod logs;
pub mod mcp;
pub use logs::{LogInfo, SessionLog};
mod passwords;
mod snippets;
mod ssh_options;
pub mod sync;
mod tags;
mod terminal_settings;
mod workspace;
use anyhow::{Result, anyhow, ensure};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, named_params, params};
use std::{
    path::Path,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};
use terust_model::{
    Authentication, BackspaceMode, Endpoint, Host, HostId, HostProfile, KeyId, KnownHost,
    KnownHosts, SshTarget, TelnetConfig,
};

#[derive(Clone)]
pub struct Vault {
    connection: Arc<Mutex<Connection>>,
    encryption: Arc<passwords::KeyStorage>,
}

#[derive(Default)]
pub struct HostEdits<'a> {
    pub inherit_ssh_port: bool,
    pub password: Option<&'a str>,
    pub telnet_password: Option<&'a str>,
    pub tags: Option<&'a [String]>,
    pub options: Option<&'a terust_model::SshOptions>,
}

fn copy_suffix(label: &str) -> (&str, u64) {
    if let Some(base) = label.strip_suffix(" copy") {
        return (base, 1);
    }
    if let Some((base, suffix)) = label.rsplit_once(" copy ")
        && let Ok(number) = suffix.parse::<u64>()
        && number >= 2
        && number.to_string() == suffix
    {
        return (base, number);
    }
    (label, 0)
}

impl Vault {
    pub fn open(path: &Path) -> Result<Self> {
        let mut db = Connection::open(path)?;
        db.pragma_update(None, "foreign_keys", true)?;
        db.busy_timeout(Duration::from_secs(3))?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version: i64 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
        match version {
            0 => {
                // Version zero includes the original unversioned schema.
                tx.execute_batch(include_str!("../migrations/001_initial.sql"))?;
            }
            1..=32 => (),
            _ => anyhow::bail!("Unsupported vault schema version {version}"),
        }
        // An earlier development build used version 9 for group policy and hierarchy.
        let legacy_group_schema = version == 9
            && tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('hosts') WHERE name='inherit_forwarding')",
                [],
                |row| row.get::<_, bool>(0),
            )?;
        if version < 2 {
            tx.execute_batch(include_str!("../migrations/002_groups.sql"))?;
        }
        if version < 3 {
            tx.execute_batch(include_str!("../migrations/003_passwords.sql"))?;
        }
        if version < 4 {
            tx.execute_batch(include_str!("../migrations/004_agent_forwarding.sql"))?;
        }
        if version < 5 {
            tx.execute_batch(include_str!("../migrations/005_telnet.sql"))?;
        }
        if version < 6 {
            tx.execute_batch(include_str!("../migrations/006_telnet_encoding.sql"))?;
        }
        if version < 7 {
            tx.execute_batch(include_str!("../migrations/007_telnet_theme.sql"))?;
        }
        if version < 8 {
            tx.execute_batch(include_str!("../migrations/008_ssh_theme.sql"))?;
        }
        if version < 9 || legacy_group_schema {
            tx.execute_batch(include_str!("../migrations/009_backspace.sql"))?;
        }
        if version < 10 {
            tx.execute_batch(include_str!("../migrations/010_keychain.sql"))?;
        }
        if version < 11 {
            tx.execute_batch(include_str!("../migrations/011_local_forwarding.sql"))?;
        }
        if version < 12 {
            tx.execute_batch(include_str!("../migrations/012_workspace_split.sql"))?;
        }
        if version < 13 {
            if legacy_group_schema {
                tx.execute_batch(include_str!("../migrations/013_legacy_group_policy.sql"))?;
            } else {
                tx.execute_batch(
                    "ALTER TABLE host_groups ADD COLUMN parent TEXT REFERENCES host_groups(name) ON DELETE SET NULL;",
                )?;
            }
            tx.execute_batch(include_str!("../migrations/013_host_group_settings.sql"))?;
        }
        if version < 14 {
            tx.execute_batch(include_str!("../migrations/014_snippets.sql"))?;
        }
        if version < 15 {
            tx.execute_batch(include_str!("../migrations/015_key_algorithm.sql"))?;
        }
        if version < 16 {
            tx.execute_batch(include_str!("../migrations/016_key_details.sql"))?;
        }
        if version < 17 {
            tx.execute_batch(include_str!("../migrations/017_terminal_settings.sql"))?;
        }
        if version < 18 {
            if !tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('local_forwarding') WHERE name='kind')",
                [],
                |row| row.get::<_, bool>(0),
            )? {
                tx.execute_batch(include_str!("../migrations/018_forwarding.sql"))?;
            }
            tx.pragma_update(None, "user_version", 18)?;
        }
        if version < 19 {
            tx.execute_batch(include_str!("../migrations/019_sync.sql"))?;
            tx.pragma_update(None, "user_version", 19)?;
        }
        if version < 20 {
            tx.execute_batch(include_str!("../migrations/020_desktop.sql"))?;
            tx.pragma_update(None, "user_version", 20)?;
        }
        if version < 21 {
            tx.execute_batch(include_str!("../migrations/021_snippet_packages.sql"))?;
            tx.pragma_update(None, "user_version", 21)?;
        }
        if version < 22 {
            tx.execute_batch(include_str!("../migrations/022_session_logs.sql"))?;
            tx.pragma_update(None, "user_version", 22)?;
        }
        if version < 23 {
            tx.execute_batch(include_str!("../migrations/023_mcp.sql"))?;
            // Some older single-feature databases have only settings or keys.
            // They cannot grant host access and have no target for these triggers.
            if tx.query_row("SELECT count(*)=2 FROM sqlite_schema WHERE type='table' AND name IN ('hosts','known_hosts')",[],|r|r.get::<_,bool>(0))? {
                tx.execute_batch(include_str!("../migrations/023_mcp_bindings.sql"))?;
            }
            tx.pragma_update(None, "user_version", 23)?;
        }
        if version < 24 {
            if tx.table_exists(None, "hosts")? && !tx.table_exists(None, "host_sequence")? {
                tx.execute_batch(include_str!("../migrations/024_host_versions.sql"))?;
                // Partial legacy fixtures may not have every related table.
                for table in ["host_passwords", "host_telnet", "host_tags"] {
                    if tx.table_exists(None, table)? {
                        for (event, row) in
                            [("INSERT", "NEW"), ("UPDATE", "NEW"), ("DELETE", "OLD")]
                        {
                            tx.execute_batch(&format!(
                                "CREATE TRIGGER revision_{table}_{event} AFTER {event} ON {table}
                                 BEGIN UPDATE hosts SET revision=revision+1 WHERE id={row}.host_id; END;"
                            ))?;
                        }
                    }
                }
            }
            tx.pragma_update(None, "user_version", 24)?;
        }
        if version < 25 {
            if !tx.table_exists(None, "change_counters")? {
                tx.execute_batch(include_str!("../migrations/025_activity.sql"))?;
            }
            Self::install_change_tracking(&tx)?;
            if tx.table_exists(None, "hosts")? {
                Self::revoke_moved_grants(&tx)?;
            }
            tx.pragma_update(None, "user_version", 25)?;
        }
        if version < 26 {
            tx.execute_batch(include_str!("../migrations/026_recent_connections.sql"))?;
            tx.pragma_update(None, "user_version", 26)?;
        }
        if version < 27 {
            // Partial legacy databases can already have the current audit table.
            let has_results = tx.query_row(
                "SELECT count(*)=2 FROM pragma_table_info('mcp_audit')
                 WHERE name IN ('exit_code','error')",
                [],
                |r| r.get::<_, bool>(0),
            )?;
            if !has_results {
                tx.execute_batch(include_str!("../migrations/027_mcp_results.sql"))?;
            }
            tx.pragma_update(None, "user_version", 27)?;
        }
        if version < 28 {
            tx.execute_batch(include_str!("../migrations/028_mcp_runtime.sql"))?;
            tx.pragma_update(None, "user_version", 28)?;
        }
        if version < 29 {
            // Partial upgrades can already contain the column but lack the
            // reset trigger. Always require fresh consent on an old schema.
            let has_http = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('mcp_runtime') WHERE name='http')",
                [],
                |r| r.get::<_, bool>(0),
            )?;
            if !has_http {
                tx.execute_batch(
                    "ALTER TABLE mcp_runtime ADD COLUMN http INTEGER NOT NULL DEFAULT 0 CHECK(http IN (0,1));",
                )?;
            }
            tx.execute_batch(include_str!("../migrations/029_mcp_http.sql"))?;
            tx.pragma_update(None, "user_version", 29)?;
        }
        if version < 30 {
            tx.execute_batch(include_str!("../migrations/030_mcp_tasks.sql"))?;
            tx.pragma_update(None, "user_version", 30)?;
        }
        if version < 31 {
            tx.execute_batch(include_str!("../migrations/031_host_chaining.sql"))?;
            tx.pragma_update(None, "user_version", 31)?;
        }
        if version < 32 {
            tx.execute_batch(include_str!("../migrations/032_mcp_routes.sql"))?;
            if tx.table_exists(None, "hosts")? && tx.table_exists(None, "known_hosts")? {
                tx.execute_batch(include_str!("../migrations/032_mcp_route_bindings.sql"))?;
            }
            if tx.table_exists(None, "host_passwords")? {
                for (name, event, row) in [
                    ("added", "INSERT", "NEW"),
                    ("changed", "UPDATE OF sealed", "NEW"),
                    ("removed", "DELETE", "OLD"),
                ] {
                    tx.execute_batch(&format!(
                        "CREATE TRIGGER IF NOT EXISTS jump_password_{name} AFTER {event} ON host_passwords BEGIN
                         UPDATE mcp_grants SET credential_epoch=credential_epoch+1 WHERE id IN
                         (SELECT grant_id FROM mcp_grant_hops WHERE jump_id={row}.host_id); END;"
                    ))?;
                }
            }
            if tx.table_exists(None, "private_keys")? && tx.table_exists(None, "hosts")? {
                tx.execute_batch(
                    "CREATE TRIGGER IF NOT EXISTS jump_key_changed AFTER UPDATE OF sealed ON private_keys
                     WHEN NEW.sealed IS NOT OLD.sealed BEGIN
                     UPDATE mcp_grants SET credential_epoch=credential_epoch+1 WHERE id IN
                     (SELECT grant_id FROM mcp_grant_hops JOIN hosts ON jump_id=hosts.id WHERE key_id=NEW.id); END;",
                )?;
            }
            tx.pragma_update(None, "user_version", 32)?;
        }
        // Optional device-local settings, also available on existing v32 vaults.
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS host_ssh_options (
            host_id INTEGER PRIMARY KEY REFERENCES hosts(id) ON DELETE CASCADE,
            sealed BLOB NOT NULL
        )",
        )?;
        tx.commit()?;
        Ok(Self {
            connection: Arc::new(Mutex::new(db)),
            encryption: Arc::new(passwords::KeyStorage::new(path)?),
        })
    }

    fn db(&self) -> Result<MutexGuard<'_, Connection>> {
        self.connection
            .lock()
            .map_err(|_| anyhow!("Vault connection unavailable"))
    }

    // Persisted counters also observe commits from separate Desktop and MCP processes.
    fn install_change_tracking(db: &Connection) -> Result<()> {
        for table in [
            "hosts",
            "host_groups",
            "host_passwords",
            "private_keys",
            "known_hosts",
            "host_telnet",
            "host_tags",
            "tags",
            "sync_fingerprints",
            "snippets",
            "snippet_targets",
            "snippet_packages",
            "snippet_membership",
            "local_forwarding",
            "mcp_state",
            "mcp_clients",
            "mcp_grants",
        ] {
            if !db.table_exists(None, table)? {
                continue;
            }
            let update = match table {
                "hosts" | "host_groups" | "known_hosts" | "host_passwords" | "private_keys" => {
                    "portable=portable+1,access=access+1"
                }
                "mcp_state" | "mcp_clients" | "mcp_grants" => "access=access+1",
                _ => "portable=portable+1",
            };
            for event in ["INSERT", "UPDATE", "DELETE"] {
                db.execute_batch(&format!(
                    "CREATE TRIGGER IF NOT EXISTS track_{table}_{event} AFTER {event} ON {table}
                    BEGIN UPDATE change_counters SET {update} WHERE id=1; END;"
                ))?;
            }
        }
        if db.table_exists(None, "host_passwords")? {
            db.execute_batch("CREATE TRIGGER IF NOT EXISTS password_added AFTER INSERT ON host_passwords BEGIN UPDATE mcp_grants SET credential_epoch=credential_epoch+1 WHERE host=NEW.host_id; END;
                CREATE TRIGGER IF NOT EXISTS password_changed AFTER UPDATE OF sealed ON host_passwords WHEN NEW.sealed IS NOT OLD.sealed BEGIN UPDATE mcp_grants SET credential_epoch=credential_epoch+1 WHERE host=NEW.host_id; END;
                CREATE TRIGGER IF NOT EXISTS password_removed AFTER DELETE ON host_passwords BEGIN UPDATE mcp_grants SET credential_epoch=credential_epoch+1 WHERE host=OLD.host_id; END;")?;
        }
        if db.table_exists(None, "private_keys")? && db.table_exists(None, "hosts")? {
            db.execute_batch("CREATE TRIGGER IF NOT EXISTS managed_key_changed AFTER UPDATE OF sealed ON private_keys WHEN NEW.sealed IS NOT OLD.sealed BEGIN
                UPDATE mcp_grants SET credential_epoch=credential_epoch+1 WHERE host IN (SELECT id FROM hosts WHERE key_id=NEW.id); END;")?;
        }
        Ok(())
    }

    pub fn groups(&self) -> Result<Vec<String>> {
        let db = self.db()?;
        let mut query = db.prepare("SELECT name FROM host_groups ORDER BY name COLLATE NOCASE")?;
        Ok(query
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn duplicate_host(&self, id: HostId) -> Result<HostId> {
        Ok(self.duplicate_hosts(&[id])?[0])
    }

    pub fn duplicate_hosts(&self, ids: &[HostId]) -> Result<Vec<HostId>> {
        self.copy_hosts(ids, None)
    }

    /// Duplicate preserves each source group. Copy to Personal supplies the
    /// destination group explicitly (empty for the root of the vault).
    pub fn copy_hosts(&self, ids: &[HostId], destination: Option<&str>) -> Result<Vec<HostId>> {
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(group) = destination.filter(|g| !g.is_empty()) {
            ensure!(
                tx.prepare("SELECT 1 FROM host_groups WHERE name=?")?
                    .exists([group])?,
                "This group no longer exists."
            );
        }
        let copies = ids
            .iter()
            .map(|&id| self.copy_host(&tx, id))
            .collect::<Result<Vec<_>>>()?;
        if let Some(group) = destination {
            for id in &copies {
                tx.execute(
                    "UPDATE hosts SET group_name=? WHERE id=?",
                    params![group, id.0],
                )?;
            }
        }
        tx.commit()?;
        Ok(copies)
    }

    fn copy_host(&self, tx: &rusqlite::Transaction<'_>, id: HostId) -> Result<HostId> {
        let source: String =
            tx.query_row("SELECT label FROM hosts WHERE id=?", [id.0], |r| r.get(0))?;
        let (base, _) = copy_suffix(&source);
        let mut highest = 0;
        {
            let mut labels = tx.prepare("SELECT label FROM hosts WHERE instr(label, ?) = 1")?;
            for label in labels.query_map([base], |r| r.get::<_, String>(0))? {
                let label = label?;
                let (family, number) = copy_suffix(&label);
                if family == base {
                    highest = highest.max(number);
                }
            }
        }
        let label = if highest == 0 {
            format!("{base} copy")
        } else {
            let next = highest
                .checked_add(1)
                .ok_or_else(|| anyhow!("Copy number exhausted"))?;
            format!("{base} copy {next}")
        };
        tx.execute(
            "INSERT INTO hosts(id,label,address,port,username,group_name,key_path,agent_forwarding,ssh_theme,backspace_ctrl_h,key_id,inherit_ssh_port)
             SELECT (SELECT last_id+1 FROM host_sequence),?,address,port,username,group_name,key_path,agent_forwarding,ssh_theme,backspace_ctrl_h,key_id,inherit_ssh_port FROM hosts WHERE id=?",
            params![label, id.0],
        )?;
        let copy = HostId(tx.last_insert_rowid());
        tx.execute(
            "INSERT INTO host_chain SELECT ?,position,jump_id FROM host_chain WHERE host_id=?",
            params![copy.0, id.0],
        )?;
        tx.execute(
            "INSERT INTO host_tags SELECT ?,tag FROM host_tags WHERE host_id=?",
            params![copy.0, id.0],
        )?;
        tx.execute(
            "INSERT INTO host_passwords SELECT ?,sealed FROM host_passwords WHERE host_id=?",
            params![copy.0, id.0],
        )?;
        tx.execute(
            "INSERT INTO host_telnet(host_id,port,username,sealed,encoding,theme)
             SELECT ?,port,username,sealed,encoding,theme FROM host_telnet WHERE host_id=?",
            params![copy.0, id.0],
        )?;
        self.write_options(tx, copy, &self.read_options(tx, id)?)?;
        Ok(copy)
    }

    pub fn remove_host(&self, id: HostId) -> Result<()> {
        self.remove_hosts(&[id])
    }

    pub fn remove_reviewed_hosts(&self, hosts: &[Host]) -> Result<()> {
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        for host in hosts {
            Self::check_revision(&tx, host.id, host.revision)?;
            tx.execute("DELETE FROM hosts WHERE id=?", [host.id.0])?;
        }
        Self::check_jump_references(&tx)?;
        Ok(tx.commit()?)
    }

    fn check_revision(db: &Connection, id: HostId, revision: i64) -> Result<()> {
        let current: Option<i64> = db
            .query_row("SELECT revision FROM hosts WHERE id=?", [id.0], |r| {
                r.get(0)
            })
            .optional()?;
        ensure!(
            current == Some(revision),
            "Host changed or was removed. Reopen it before saving or removing it."
        );
        Ok(())
    }

    pub fn check_host_revision(&self, id: HostId, revision: i64) -> Result<()> {
        Self::check_revision(&*self.db()?, id, revision)
    }

    pub fn remove_hosts(&self, ids: &[HostId]) -> Result<()> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        {
            let mut delete = tx.prepare("DELETE FROM hosts WHERE id=?")?;
            for id in ids {
                ensure!(delete.execute([id.0])? == 1, "This host no longer exists.");
            }
        }
        Self::check_jump_references(&tx)?;
        tx.commit()?;
        Ok(())
    }

    pub fn hosts(&self) -> Result<Vec<Host>> {
        let db = self.db()?;
        Self::read_hosts(&db)
    }

    fn read_hosts(db: &Connection) -> Result<Vec<Host>> {
        Self::query_hosts(db, None)
    }

    fn query_hosts(db: &Connection, id: Option<HostId>) -> Result<Vec<Host>> {
        let filter = if id.is_some() {
            "WHERE hosts.id=?1"
        } else {
            "WHERE ?1 IS NULL ORDER BY label COLLATE NOCASE, id"
        };
        let mut q = db.prepare_cached(&format!(
            "SELECT id, label, address, hosts.port, hosts.username, group_name, key_path, agent_forwarding,
                    t.port, t.username, t.encoding, t.theme, ssh_theme, backspace_ctrl_h, key_id, revision
             FROM hosts LEFT JOIN host_telnet t ON t.host_id=hosts.id
             {filter}"
        ))?;
        let mut chain =
            db.prepare_cached("SELECT jump_id FROM host_chain WHERE host_id=? ORDER BY position")?;
        Ok(q.query_map([id.map(|i| i.0)], |r| {
            let path: String = r.get(6)?;
            Ok(Host {
                id: HostId(r.get(0)?),
                revision: r.get(15)?,
                profile: HostProfile {
                    label: r.get(1)?,
                    group: r.get(5)?,
                    agent_forwarding: r.get(7)?,
                    host_chain: chain
                        .query_map([r.get::<_, i64>(0)?], |row| Ok(HostId(row.get(0)?)))?
                        .collect::<rusqlite::Result<_>>()?,
                    ssh_theme: r.get(12)?,
                    backspace: if r.get(13)? {
                        BackspaceMode::CtrlH
                    } else {
                        BackspaceMode::Default
                    },
                    telnet: match r.get::<_, Option<u16>>(8)? {
                        Some(port) => Some(TelnetConfig {
                            port,
                            username: r.get(9)?,
                            encoding: r.get(10)?,
                            theme: r.get(11)?,
                        }),
                        None => None,
                    },
                    target: SshTarget {
                        endpoint: Endpoint {
                            address: r.get(2)?,
                            port: r.get(3)?,
                        },
                        username: r.get(4)?,
                        auth: match r.get::<_, Option<i64>>(14)? {
                            Some(id) => Authentication::ManagedKey { id: KeyId(id) },
                            None if path.is_empty() => Authentication::Password,
                            None => Authentication::PrivateKey { path },
                        },
                    },
                },
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
    }

    pub fn save(&self, id: Option<HostId>, profile: &HostProfile) -> Result<HostId> {
        self.save_with_password(id, profile, None)
    }

    /// None preserves the current secret. An empty replacement clears it.
    pub fn save_with_password(
        &self,
        id: Option<HostId>,
        profile: &HostProfile,
        password: Option<&str>,
    ) -> Result<HostId> {
        self.save_with_passwords(id, profile, password, None)
    }

    pub fn save_prompted_username(
        &self,
        id: HostId,
        target: &SshTarget,
        username: &str,
    ) -> Result<()> {
        let mut updated = target.clone();
        updated.username = username.trim().to_owned();
        updated.validate()?;
        ensure!(
            !updated.username.is_empty() && target.username.trim().is_empty(),
            "Enter a username."
        );
        let mut connection = self.db()?;
        let db = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        ensure!(groups::effective_ssh_port(&db, id)? == target.endpoint.port && db.execute(
            "UPDATE hosts SET username=?6 WHERE id=?1 AND address=?2 AND username=?3 AND key_path=?4 AND key_id IS ?5",
            params![id.0, target.endpoint.address, target.username, target.auth.key_path().unwrap_or(""),
                target.auth.key_id().map(|id|id.0), updated.username],
        )? == 1, "Host settings changed while signing in.");
        db.commit()?;
        Ok(())
    }

    /// Commit a prompted password only while the host still identifies the same login.
    pub fn save_prompted_password(
        &self,
        id: HostId,
        target: &SshTarget,
        password: &str,
    ) -> Result<()> {
        target.validate()?;
        let mut connection = self.db()?;
        let db = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let can_save: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM hosts
             WHERE id=?1 AND address=?2 AND username=?3 AND key_path=?4 AND key_id IS ?5
             AND NOT EXISTS(SELECT 1 FROM host_passwords WHERE host_id=?1))",
            params![
                id.0,
                target.endpoint.address,
                target.username,
                target.auth.key_path().unwrap_or(""),
                target.auth.key_id().map(|id| id.0),
            ],
            |row| row.get(0),
        )?;
        ensure!(
            can_save && groups::effective_ssh_port(&db, id)? == target.endpoint.port,
            "Host settings or the saved password changed while signing in."
        );
        self.encryption.replace(&db, id, password)?;
        db.commit()?;
        Ok(())
    }

    pub fn save_with_passwords(
        &self,
        id: Option<HostId>,
        profile: &HostProfile,
        password: Option<&str>,
        telnet_password: Option<&str>,
    ) -> Result<HostId> {
        self.save_host_edit(id, profile, false, password, telnet_password, None)
    }

    pub fn save_host_edit(
        &self,
        id: Option<HostId>,
        profile: &HostProfile,
        inherit_ssh_port: bool,
        password: Option<&str>,
        telnet_password: Option<&str>,
        tags: Option<&[String]>,
    ) -> Result<HostId> {
        let mut connection = self.db()?;
        let db = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let edits = HostEdits {
            options: None,
            inherit_ssh_port,
            password,
            telnet_password,
            tags,
        };
        let result = self.store_host(&db, id, profile, edits)?;
        db.commit()?;
        Ok(result)
    }

    /// Interactive edits must carry the version displayed when editing began.
    /// Return the version produced by all related writes before releasing the lock.
    pub fn save_reviewed_host(
        &self,
        expected: Option<(HostId, i64)>,
        profile: &HostProfile,
        inherit_ssh_port: bool,
        password: Option<&str>,
        telnet_password: Option<&str>,
        tags: Option<&[String]>,
    ) -> Result<Host> {
        self.save_reviewed_edit(
            expected,
            profile,
            HostEdits {
                inherit_ssh_port,
                password,
                telnet_password,
                tags,
                options: None,
            },
        )
    }

    pub fn save_reviewed_edit(
        &self,
        expected: Option<(HostId, i64)>,
        profile: &HostProfile,
        edits: HostEdits<'_>,
    ) -> Result<Host> {
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some((id, revision)) = expected {
            Self::check_revision(&tx, id, revision)?;
        }
        let id = self.store_host(&tx, expected.map(|(id, _)| id), profile, edits)?;
        let host = Self::query_hosts(&tx, Some(id))?
            .pop()
            .ok_or_else(|| anyhow!("Host disappeared"))?;
        tx.commit()?;
        Ok(host)
    }

    fn store_host(
        &self,
        db: &Connection,
        id: Option<HostId>,
        profile: &HostProfile,
        edits: HostEdits<'_>,
    ) -> Result<HostId> {
        let HostEdits {
            options,
            inherit_ssh_port,
            password,
            telnet_password,
            tags,
        } = edits;
        let target = &profile.target;
        target.validate_profile()?;
        let backspace_ctrl_h = profile.backspace == BackspaceMode::CtrlH;
        let key_id = target.auth.key_id().map(|id| id.0);
        let id = if let Some(id) = id {
            let changed = db.execute(
                "UPDATE hosts SET label=:label, address=:address, port=:port, username=:user,
                 group_name=:group, key_path=:key, agent_forwarding=:forwarding, ssh_theme=:theme,
                 backspace_ctrl_h=:backspace, key_id=:key_id, inherit_ssh_port=:inherit WHERE id=:id",
                named_params! {
                    ":label": profile.label,
                    ":address": target.endpoint.address,
                    ":port": target.endpoint.port,
                    ":user": target.username,
                    ":group": profile.group,
                    ":key": target.auth.key_path().unwrap_or(""),
                    ":key_id": key_id,
                    ":forwarding": profile.agent_forwarding,
                    ":theme": profile.ssh_theme,
                    ":backspace": backspace_ctrl_h,
                    ":inherit": inherit_ssh_port,
                    ":id": id.0,
                },
            )?;
            ensure!(changed == 1, "This host no longer exists.");
            id
        } else {
            db.execute(
                "INSERT INTO hosts(id,label,address,port,username,group_name,key_path,agent_forwarding,ssh_theme,backspace_ctrl_h,key_id,inherit_ssh_port)
                 VALUES ((SELECT last_id+1 FROM host_sequence), ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    profile.label,
                    target.endpoint.address,
                    target.endpoint.port,
                    target.username,
                    profile.group,
                    target.auth.key_path().unwrap_or(""),
                    profile.agent_forwarding,
                    profile.ssh_theme,
                    backspace_ctrl_h,
                    key_id,
                    inherit_ssh_port,
                ],
            )?;
            HostId(db.last_insert_rowid())
        };
        Self::set_host_chain(db, id, &profile.host_chain)?;
        if let Some(options) = options {
            self.write_options(db, id, options)?;
        }
        if let Some(password) = password {
            self.encryption.replace(db, id, password)?;
        }
        if let Some(tags) = tags {
            tags::replace_tags(db, id, tags)?;
        }
        if let Some(config) = &profile.telnet {
            db.execute(
                "INSERT INTO host_telnet(host_id,port,username,encoding,theme) VALUES(?,?,?,?,?)
                ON CONFLICT(host_id) DO UPDATE SET port=excluded.port,username=excluded.username,encoding=excluded.encoding,theme=excluded.theme",
                params![id.0, config.port, config.username, config.encoding, config.theme],
            )?;
            if let Some(password) = telnet_password {
                let sealed = if password.is_empty() {
                    None
                } else {
                    Some(self.encryption.seal(db, password)?)
                };
                db.execute(
                    "UPDATE host_telnet SET sealed=? WHERE host_id=?",
                    params![sealed, id.0],
                )?;
            }
        } else {
            db.execute("DELETE FROM host_telnet WHERE host_id=?", [id.0])?;
        }
        Ok(id)
    }
}

impl Vault {
    pub fn known_hosts(&self) -> Result<Vec<KnownHost>> {
        let db = self.db()?;
        let mut query =
            db.prepare("SELECT address, port, fingerprint FROM known_hosts ORDER BY rowid DESC")?;
        Ok(query
            .query_map([], |row| {
                Ok(KnownHost {
                    endpoint: Endpoint {
                        address: row.get(0)?,
                        port: row.get(1)?,
                    },
                    fingerprint: row.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn forget_known_host(&self, entry: &KnownHost) -> Result<()> {
        self.forget_known_hosts(std::slice::from_ref(entry))
    }

    pub fn forget_known_hosts(&self, entries: &[KnownHost]) -> Result<()> {
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        for entry in entries {
            let removed = tx.execute(
                "DELETE FROM known_hosts WHERE address=? AND port=? AND fingerprint=?",
                params![
                    entry.endpoint.address,
                    entry.endpoint.port,
                    entry.fingerprint
                ],
            )?;
            ensure!(
                removed == 1,
                "The saved fingerprint already changed or was removed."
            );
        }
        tx.commit()?;
        Ok(())
    }

    /// Import explicit pins without replacing a previously verified key.
    pub fn import_known_hosts(&self, entries: &[KnownHost]) -> Result<usize> {
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut inserted = 0;
        {
            let mut insert = tx.prepare(
                "INSERT INTO known_hosts(address, port, fingerprint) VALUES (?, ?, ?)
                 ON CONFLICT(address, port) DO NOTHING",
            )?;
            for entry in entries {
                inserted += insert.execute(params![
                    entry.endpoint.address,
                    entry.endpoint.port,
                    entry.fingerprint
                ])?;
            }
        }
        tx.commit()?;
        Ok(inserted)
    }
}

impl KnownHosts for Vault {
    fn fingerprint(&self, endpoint: &Endpoint) -> Result<Option<String>> {
        Ok(self
            .db()?
            .query_row(
                "SELECT fingerprint FROM known_hosts WHERE address=? AND port=?",
                params![endpoint.address, endpoint.port],
                |r| r.get(0),
            )
            .optional()?)
    }
    fn trust(&self, endpoint: &Endpoint, fingerprint: &str) -> Result<()> {
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO known_hosts(address, port, fingerprint) VALUES (?, ?, ?)
             ON CONFLICT(address, port) DO NOTHING",
            params![endpoint.address, endpoint.port, fingerprint],
        )?;
        let stored: String = tx.query_row(
            "SELECT fingerprint FROM known_hosts WHERE address=? AND port=?",
            params![endpoint.address, endpoint.port],
            |r| r.get(0),
        )?;
        ensure!(
            stored == fingerprint,
            "Host key changed. Connection blocked."
        );
        tx.commit()?;
        Ok(())
    }

    fn replace_trusted_key(&self, previous: &KnownHost, fingerprint: &str) -> Result<()> {
        let updated = self.db()?.execute(
            "UPDATE known_hosts SET fingerprint=?1 WHERE address=?2 AND port=?3 AND fingerprint=?4",
            params![
                fingerprint,
                previous.endpoint.address,
                previous.endpoint.port,
                previous.fingerprint
            ],
        )?;
        ensure!(
            updated == 1,
            "The saved fingerprint already changed or was removed."
        );
        Ok(())
    }
}
