//! Portable records. Sync never reads a key from a filesystem path.
use super::{Vault, keychain::KEY_DOMAIN};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use zeroize::{Zeroize, Zeroizing};

const STATE: &[u8] = b"terust-sync-local-v1";
pub type Snapshot = BTreeMap<String, Record>;

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Secret(String);
impl Drop for Secret {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Telnet {
    port: u16,
    username: String,
    encoding: String,
    theme: Option<String>,
    password: Option<Secret>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Profile {
    pub label: String,
    pub address: String,
    pub port: u16,
    pub username: String,
    pub group: String,
    pub inherit: bool,
    pub agent: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub host_chain: Vec<String>,
    pub theme: Option<String>,
    pub backspace: bool,
    pub key: Option<String>,
    pub password: Option<Secret>,
    pub telnet: Option<Telnet>,
    pub tags: BTreeSet<String>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub enum Record {
    Group {
        parent: Option<String>,
        port: Option<u16>,
    },
    Tag,
    Host(Box<Profile>),
    Key {
        label: String,
        private: Secret,
        algorithm: Option<String>,
        public: String,
        certificate: String,
    },
    SnippetPackage {
        label: String,
    },
    Snippet {
        label: String,
        script: Secret,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        package: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        targets: Vec<String>,
    },
    Rule {
        label: String,
        host: Option<String>,
        bind: String,
        port: u16,
        kind: String,
        destination: Option<String>,
        destination_port: Option<u16>,
    },
    Fingerprint {
        address: String,
        port: u16,
        fingerprint: String,
    },
}

fn local(db: &Connection, uid: &str, kind: &str) -> Result<Option<i64>> {
    Ok(db
        .query_row(
            "SELECT local FROM sync_ids WHERE uid=? AND kind=?",
            params![uid, kind],
            |r| r.get(0),
        )
        .optional()?)
}
fn bind(db: &Connection, kind: &str, uid: &str) -> Result<()> {
    db.execute(
        "INSERT INTO sync_ids(kind,local,uid) VALUES (?,last_insert_rowid(),?)",
        params![kind, uid],
    )?;
    Ok(())
}

impl Vault {
    /// Ensure the local encryption key is available before a one-time remote
    /// enrollment or recovery can consume an invitation or revoke devices.
    pub fn check_sync_storage(&self) -> Result<()> {
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        self.encryption.seal_secret(&tx, "preflight", STATE)?;
        Ok(tx.commit()?)
    }

    pub fn sync_state(&self) -> Result<Option<Zeroizing<String>>> {
        let db = self.db()?;
        let sealed: Option<Vec<u8>> = db
            .query_row("SELECT sealed FROM sync_state WHERE id=1", [], |r| r.get(0))
            .optional()?;
        sealed
            .map(|s| self.encryption.open_secret(&db, s, STATE))
            .transpose()
    }

    pub fn save_sync_state(&self, state: Option<&str>) -> Result<()> {
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(state) = state {
            self.write_state(&tx, state)?;
        } else {
            // Stable IDs allow the same database to rejoin without duplicating every host.
            tx.execute_batch("DELETE FROM sync_state; DELETE FROM sync_fingerprints;")?;
        }
        Ok(tx.commit()?)
    }

    pub fn stage_recovery(
        &self,
        before: &Snapshot,
        after: &Snapshot,
        credentials: bool,
        state: &str,
    ) -> Result<()> {
        self.apply_or_stage(before, after, credentials, state, true)
    }

    pub fn discard_recovery(&self, expected: &str) -> Result<()> {
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let sealed = tx.query_row("SELECT sealed FROM sync_state WHERE id=1", [], |r| r.get(0))?;
        ensure!(
            self.encryption.open_secret(&tx, sealed, STATE)?.as_str() == expected,
            "Sync state changed"
        );
        tx.execute("DELETE FROM sync_state WHERE id=1", [])?;
        Ok(tx.commit()?)
    }

    fn write_state(&self, db: &Connection, state: &str) -> Result<()> {
        let sealed = self.encryption.seal_secret(db, state, STATE)?;
        db.execute(
            "INSERT OR REPLACE INTO sync_state(id,sealed) VALUES(1,?)",
            [sealed],
        )?;
        Ok(())
    }

    pub fn host_link(&self, id: terust_model::HostId) -> Result<String> {
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT OR IGNORE INTO sync_ids(kind,local,uid)
            SELECT 'host',id,'host:'||lower(hex(randomblob(16))) FROM hosts WHERE id=?",
            [id.0],
        )?;
        let uid: String = tx.query_row(
            "SELECT uid FROM sync_ids WHERE kind='host' AND local=?",
            [id.0],
            |r| r.get(0),
        )?;
        tx.commit()?;
        let token = uid
            .strip_prefix("host:")
            .context("Invalid host identifier")?;
        ensure!(
            token.len() == 32 && token.bytes().all(|b| b.is_ascii_hexdigit()),
            "Invalid host identifier"
        );
        Ok(format!("terust://host/{token}"))
    }

    pub fn resolve_host_link(&self, link: &str) -> Result<terust_model::HostId> {
        let token = link
            .strip_prefix("terust://host/")
            .filter(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .context("Invalid Terust host link.")?;
        let db = self.db()?;
        let id = local(&db, &format!("host:{token}"), "host")?
            .context("This host is unavailable in this vault.")?;
        Ok(terust_model::HostId(id))
    }

    pub fn snapshot(&self, credentials: bool) -> Result<Snapshot> {
        self.snapshot_with_revision(credentials)
            .map(|(records, _)| records)
    }

    /// Ignore local logs, audit history, window preferences and MCP activity.
    pub fn local_revision(&self) -> Option<u64> {
        let db = self.connection.try_lock().ok()?;
        Self::revision(&db).ok()
    }

    fn revision(db: &Connection) -> rusqlite::Result<u64> {
        db.query_row("SELECT portable FROM change_counters WHERE id=1", [], |r| {
            Ok(r.get::<_, i64>(0)? as u64)
        })
    }

    pub fn snapshot_with_revision(&self, credentials: bool) -> Result<(Snapshot, u64)> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let snap = self.read_records(&tx, credentials)?;
        let revision = Self::revision(&tx)?;
        tx.commit()?;
        Ok((snap, revision))
    }

    fn read_records(&self, db: &Connection, credentials: bool) -> Result<Snapshot> {
        for (kind, table) in [
            ("host", "hosts"),
            ("key", "private_keys"),
            ("snippet", "snippets"),
            ("package", "snippet_packages"),
            ("rule", "local_forwarding"),
        ] {
            let missing = format!(
                "FROM {table} WHERE NOT EXISTS (SELECT 1 FROM sync_ids WHERE kind=?1 AND local={table}.id)"
            );
            if db
                .prepare(&format!("SELECT 1 {missing} LIMIT 1"))?
                .exists([kind])?
            {
                db.execute(&format!("INSERT INTO sync_ids SELECT ?1,id,?1||':'||lower(hex(randomblob(16))) {missing}"),[kind])?;
            }
        }
        let mut key = None;
        let mut open = |sealed, domain: &[u8]| -> Result<Secret> {
            if key.is_none() {
                key = Some(self.encryption.key(db, false)?);
            }
            Ok(Secret(
                super::passwords::KeyStorage::decrypt(key.as_ref().unwrap(), sealed, domain)?
                    .to_string(),
            ))
        };
        let mut out = Snapshot::new();
        let mut stmt = db.prepare("SELECT name,parent,ssh_port FROM host_groups")?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            out.insert(
                format!("group:{}", r.get::<_, String>(0)?),
                Record::Group {
                    parent: r.get(1)?,
                    port: r.get(2)?,
                },
            );
        }
        let mut stmt = db.prepare("SELECT name FROM tags")?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            out.insert(format!("tag:{}", r.get::<_, String>(0)?), Record::Tag);
        }
        let mut tags_by_host = BTreeMap::<i64, BTreeSet<String>>::new();
        let mut tags = db.prepare("SELECT host_id,tag FROM host_tags")?;
        let mut rows = tags.query([])?;
        while let Some(row) = rows.next()? {
            tags_by_host
                .entry(row.get(0)?)
                .or_default()
                .insert(row.get(1)?);
        }
        let mut chain = db.prepare(
            "SELECT s.uid FROM host_chain c JOIN sync_ids s ON s.kind='host' AND s.local=c.jump_id
             WHERE c.host_id=? ORDER BY c.position",
        )?;
        let mut stmt=db.prepare("SELECT s.uid,h.label,h.address,h.port,h.username,h.group_name,h.inherit_ssh_port,
            h.agent_forwarding,h.ssh_theme,h.backspace_ctrl_h,k.uid,p.sealed,t.port,t.username,t.encoding,t.theme,t.sealed,h.id
            FROM hosts h JOIN sync_ids s ON s.kind='host' AND s.local=h.id
            LEFT JOIN sync_ids k ON k.kind='key' AND k.local=h.key_id
            LEFT JOIN host_passwords p ON p.host_id=h.id LEFT JOIN host_telnet t ON t.host_id=h.id")?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            let tags = tags_by_host
                .remove(&r.get::<_, i64>(17)?)
                .unwrap_or_default();
            let mut secret = |col| -> Result<Option<Secret>> {
                if credentials {
                    r.get::<_, Option<Vec<u8>>>(col)?
                        .map(|bytes| open(bytes, b""))
                        .transpose()
                } else {
                    Ok(None)
                }
            };
            let telnet = match r.get(12)? {
                Some(port) => Some(Telnet {
                    port,
                    username: r.get(13)?,
                    encoding: r.get(14)?,
                    theme: r.get(15)?,
                    password: secret(16)?,
                }),
                None => None,
            };
            out.insert(
                r.get(0)?,
                Record::Host(Box::new(Profile {
                    label: r.get(1)?,
                    address: r.get(2)?,
                    port: r.get(3)?,
                    username: r.get(4)?,
                    group: r.get(5)?,
                    inherit: r.get(6)?,
                    agent: r.get(7)?,
                    host_chain: chain
                        .query_map([r.get::<_, i64>(17)?], |row| row.get(0))?
                        .collect::<rusqlite::Result<_>>()?,
                    theme: r.get(8)?,
                    backspace: r.get(9)?,
                    key: if credentials { r.get(10)? } else { None },
                    password: secret(11)?,
                    telnet,
                    tags,
                })),
            );
        }
        if credentials {
            let mut stmt=db.prepare("SELECT uid,label,sealed,algorithm,public_key,certificate FROM private_keys JOIN sync_ids ON kind='key' AND local=id")?;
            let mut rows = stmt.query([])?;
            while let Some(r) = rows.next()? {
                out.insert(
                    r.get(0)?,
                    Record::Key {
                        label: r.get(1)?,
                        private: open(r.get(2)?, KEY_DOMAIN)?,
                        algorithm: r.get(3)?,
                        public: r.get(4)?,
                        certificate: r.get(5)?,
                    },
                );
            }
        }
        let mut stmt = db.prepare(
            "SELECT uid,label FROM snippet_packages JOIN sync_ids ON kind='package' AND local=id",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            out.insert(r.get(0)?, Record::SnippetPackage { label: r.get(1)? });
        }
        let mut targets = db.prepare("SELECT snippet,uid FROM snippet_targets JOIN sync_ids ON kind='host' AND local=host ORDER BY snippet,uid")?;
        let mut by_snippet = BTreeMap::<i64, Vec<String>>::new();
        let mut rows = targets.query([])?;
        while let Some(row) = rows.next()? {
            by_snippet.entry(row.get(0)?).or_default().push(row.get(1)?);
        }
        let mut stmt = db.prepare(
            "SELECT s.uid,label,script,p.uid,id FROM snippets JOIN sync_ids s ON s.kind='snippet' AND s.local=id
             LEFT JOIN snippet_membership ON snippet=id LEFT JOIN sync_ids p ON p.kind='package' AND p.local=package",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            out.insert(
                r.get(0)?,
                Record::Snippet {
                    label: r.get(1)?,
                    script: Secret(r.get(2)?),
                    package: r.get(3)?,
                    targets: by_snippet.remove(&r.get::<_, i64>(4)?).unwrap_or_default(),
                },
            );
        }
        let mut stmt=db.prepare("SELECT s.uid,f.label,h.uid,f.bind_address,f.bind_port,f.kind,f.destination,f.destination_port
           FROM local_forwarding f JOIN sync_ids s ON s.kind='rule' AND s.local=f.id LEFT JOIN sync_ids h ON h.kind='host' AND h.local=f.host_id")?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            out.insert(
                r.get(0)?,
                Record::Rule {
                    label: r.get(1)?,
                    host: r.get(2)?,
                    bind: r.get(3)?,
                    port: r.get(4)?,
                    kind: r.get(5)?,
                    destination: r.get(6)?,
                    destination_port: r.get(7)?,
                },
            );
        }
        let mut stmt=db.prepare("SELECT address,port,fingerprint FROM sync_fingerprints UNION ALL SELECT address,port,fingerprint FROM known_hosts")?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            let address: String = r.get(0)?;
            let port = r.get(1)?;
            out.insert(
                format!("pin:{}:{port}", address.to_ascii_lowercase()),
                Record::Fingerprint {
                    address,
                    port,
                    fingerprint: r.get(2)?,
                },
            );
        }
        Ok(out)
    }

    /// Compare against the exact export taken before network I/O. Changes made
    /// while awaiting the Worker must be merged again, never overwritten.
    pub fn apply_sync(
        &self,
        before: &Snapshot,
        after: &Snapshot,
        credentials: bool,
        state: &str,
    ) -> Result<()> {
        self.apply_or_stage(before, after, credentials, state, false)
    }

    fn apply_or_stage(
        &self,
        before: &Snapshot,
        after: &Snapshot,
        credentials: bool,
        state: &str,
        staging: bool,
    ) -> Result<()> {
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        ensure!(
            self.read_records(&tx, credentials)? == *before,
            "Local edits pending. Sync again."
        );
        tx.execute_batch("PRAGMA defer_foreign_keys=ON")?;
        if staging {
            // Before replacing the owner on the server, exercise the entire
            // import transaction, but commit only the encrypted recovery journal.
            let sealed = self.encryption.seal_secret(&tx, state, STATE)?;
            tx.execute("INSERT INTO sync_state(id,sealed) VALUES(1,?)", [sealed])?;
            tx.execute_batch("SAVEPOINT recovery_import")?;
        }
        // Group edits can change a host's effective port even when its own row
        // did not change. Never redirect a local-only credential through sync.
        let mut guarded = Vec::new();
        let mut query = tx.prepare(
            "SELECT h.id, s.uid FROM hosts h JOIN sync_ids s ON s.kind='host' AND s.local=h.id
             WHERE h.key_path <> '' OR (?1=0 AND (h.key_id IS NOT NULL
                OR EXISTS(SELECT 1 FROM host_passwords WHERE host_id=h.id)
                OR EXISTS(SELECT 1 FROM host_telnet WHERE host_id=h.id AND sealed IS NOT NULL)))",
        )?;
        for row in query.query_map([credentials], |r| {
            Ok((super::HostId(r.get(0)?), r.get::<_, String>(1)?))
        })? {
            let (id, uid) = row?;
            let (Some(Record::Host(old)), Some(Record::Host(new))) =
                (before.get(&uid), after.get(&uid))
            else {
                anyhow::bail!("Remove local-only credentials before accepting host deletion");
            };
            ensure!(
                old.address == new.address
                    && old.host_chain == new.host_chain
                    && old.username == new.username
                    && old.key == new.key
                    && old.telnet == new.telnet,
                "Review local credentials before changing target"
            );
            guarded.push((id, super::groups::effective_ssh_port(&tx, id)?));
        }
        drop(query);
        let changes = || {
            after
                .iter()
                .filter(|(uid, rec)| before.get(*uid) != Some(*rec))
        };
        for (uid, rec) in changes() {
            match rec {
                Record::Group { parent, port } => {
                    let name = uid.strip_prefix("group:").context("Invalid group")?;
                    let mut cursor = parent.as_ref();
                    let mut seen = BTreeSet::new();
                    while let Some(p) = cursor {
                        ensure!(seen.insert(p) && p != name, "Circular group");
                        let Some(Record::Group { parent, .. }) = after.get(&format!("group:{p}"))
                        else {
                            anyhow::bail!("Missing parent group")
                        };
                        cursor = parent.as_ref();
                    }
                    tx.execute("INSERT INTO host_groups(name,parent,ssh_port) VALUES(?,?,?) ON CONFLICT(name) DO UPDATE SET parent=excluded.parent,ssh_port=excluded.ssh_port",params![name,parent,port])?;
                }
                Record::Tag => {
                    tx.execute(
                        "INSERT OR IGNORE INTO tags(name) VALUES(?)",
                        [uid.strip_prefix("tag:").context("Invalid tag")?],
                    )?;
                }
                Record::Key {
                    label,
                    private,
                    algorithm,
                    public,
                    certificate,
                } => {
                    ensure!(
                        credentials && !private.0.is_empty(),
                        "Credential sync is disabled or key missing"
                    );
                    let id = local(&tx, uid, "key")?;
                    let sealed = if matches!(before.get(uid),Some(Record::Key{private:old,..}) if old==private)
                    {
                        tx.query_row("SELECT sealed FROM private_keys WHERE id=?", [id], |r| {
                            r.get(0)
                        })?
                    } else {
                        self.encryption.seal_secret(&tx, &private.0, KEY_DOMAIN)?
                    };
                    tx.execute("INSERT INTO private_keys(id,label,sealed,algorithm,public_key,certificate) VALUES(?,?,?,?,?,?)
                        ON CONFLICT(id) DO UPDATE SET label=excluded.label,sealed=excluded.sealed,algorithm=excluded.algorithm,public_key=excluded.public_key,certificate=excluded.certificate",
                        params![id,label,sealed,algorithm,public,certificate])?;
                    if id.is_none() {
                        bind(&tx, "key", uid)?;
                    }
                }
                Record::SnippetPackage { label } => {
                    let id = local(&tx, uid, "package")?;
                    tx.execute(
                        "INSERT INTO snippet_packages(id,label) VALUES(?,?)
                         ON CONFLICT(id) DO UPDATE SET label=excluded.label",
                        params![id, label],
                    )?;
                    if id.is_none() {
                        bind(&tx, "package", uid)?;
                    }
                }
                Record::Snippet { label, script, .. } => {
                    super::snippets::validate(&script.0)?;
                    let id = local(&tx, uid, "snippet")?;
                    tx.execute("INSERT INTO snippets(id,label,script) VALUES(?,?,?) ON CONFLICT(id) DO UPDATE SET label=excluded.label,script=excluded.script",params![id,label,script.0])?;
                    if id.is_none() {
                        bind(&tx, "snippet", uid)?;
                    }
                }
                _ => {}
            }
        }
        for (uid, rec) in changes() {
            let Record::Host(h) = rec else { continue };
            ensure!(
                !h.address.trim().is_empty() && !h.address.chars().any(char::is_control),
                "Invalid address"
            );
            let id = local(&tx, uid, "host")?;
            let key = match &h.key {
                Some(k) => Some(local(&tx, k, "key")?.context("Missing private key")?),
                None => None,
            };
            tx.execute("INSERT INTO hosts(id,label,address,port,username,group_name,key_path,key_id,inherit_ssh_port,agent_forwarding,ssh_theme,backspace_ctrl_h)
                VALUES(coalesce(?,(SELECT last_id+1 FROM host_sequence)),?,?,?,?,?,'',?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET
                label=excluded.label,address=excluded.address,port=excluded.port,username=excluded.username,group_name=excluded.group_name,
                key_id=CASE WHEN ?12 THEN excluded.key_id ELSE hosts.key_id END,inherit_ssh_port=excluded.inherit_ssh_port,agent_forwarding=excluded.agent_forwarding,ssh_theme=excluded.ssh_theme,backspace_ctrl_h=excluded.backspace_ctrl_h",
                params![id,h.label,h.address,h.port,h.username,h.group,key,h.inherit,h.agent,h.theme,h.backspace,credentials])?;
            if id.is_none() {
                bind(&tx, "host", uid)?;
            }
            let id = local(&tx, uid, "host")?.context("Missing host mapping")?;
            if credentials
                && !matches!(before.get(uid), Some(Record::Host(old)) if old.password==h.password)
            {
                self.encryption.replace(
                    &tx,
                    super::HostId(id),
                    h.password.as_ref().map(|s| s.0.as_str()).unwrap_or(""),
                )?;
            }
            if let Some(t) = &h.telnet {
                let password = t
                    .password
                    .as_ref()
                    .map(|s| self.encryption.seal(&tx, &s.0))
                    .transpose()?;
                tx.execute("INSERT INTO host_telnet(host_id,port,username,encoding,theme,sealed) VALUES(?,?,?,?,?,?)
                    ON CONFLICT(host_id) DO UPDATE SET port=excluded.port,username=excluded.username,encoding=excluded.encoding,theme=excluded.theme,sealed=CASE WHEN ?7 THEN excluded.sealed ELSE host_telnet.sealed END",
                    params![id,t.port,t.username,t.encoding,t.theme,password,credentials])?;
            } else {
                tx.execute("DELETE FROM host_telnet WHERE host_id=?", [id])?;
            }
            tx.execute("DELETE FROM host_tags WHERE host_id=?", [id])?;
            for tag in &h.tags {
                tx.execute("INSERT INTO host_tags VALUES(?,?)", params![id, tag])?;
            }
        }
        for (uid, rec) in changes() {
            match rec {
                Record::Host(h) => {
                    let jumps = h
                        .host_chain
                        .iter()
                        .map(|uid| {
                            Ok(super::HostId(
                                local(&tx, uid, "host")?.context("Missing jump host")?,
                            ))
                        })
                        .collect::<Result<Vec<_>>>()?;
                    let id = local(&tx, uid, "host")?.context("Missing host")?;
                    Self::set_host_chain(&tx, super::HostId(id), &jumps)?;
                }
                Record::Snippet {
                    package, targets, ..
                } => {
                    // Resolve portable IDs only after hosts and packages have been inserted.
                    let id = local(&tx, uid, "snippet")?.context("Missing snippet")?;
                    let package = package
                        .as_ref()
                        .map(|p| local(&tx, p, "package")?.context("Missing snippet package"))
                        .transpose()?;
                    let hosts = targets
                        .iter()
                        .map(|h| {
                            Ok(terust_model::HostId(
                                local(&tx, h, "host")?.context("Missing snippet host")?,
                            ))
                        })
                        .collect::<Result<Vec<_>>>()?;
                    super::snippets::set_links(&tx, id, package, &hosts)?;
                }
                Record::Rule {
                    label,
                    host,
                    bind: address,
                    port,
                    kind,
                    destination,
                    destination_port,
                } => {
                    address.parse::<std::net::IpAddr>()?;
                    let id = local(&tx, uid, "rule")?;
                    let host = host
                        .as_ref()
                        .map(|h| local(&tx, h, "host")?.context("Missing forwarding host"))
                        .transpose()?;
                    tx.execute("INSERT INTO local_forwarding(id,label,host_id,bind_address,bind_port,kind,destination,destination_port) VALUES(?,?,?,?,?,?,?,?)
                        ON CONFLICT(id) DO UPDATE SET label=excluded.label,host_id=excluded.host_id,bind_address=excluded.bind_address,bind_port=excluded.bind_port,kind=excluded.kind,destination=excluded.destination,destination_port=excluded.destination_port",
                        params![id,label,host,address,port,kind,destination,destination_port])?;
                    if id.is_none() {
                        bind(&tx, "rule", uid)?;
                    }
                }
                Record::Fingerprint {
                    address,
                    port,
                    fingerprint,
                } => {
                    // A remote change invalidates existing trust. A new local
                    // pin requires explicit confirmation in Desktop.
                    tx.execute(
                        "DELETE FROM known_hosts WHERE address=? AND port=? AND fingerprint<>?",
                        params![address, port, fingerprint],
                    )?;
                    tx.execute(
                        "INSERT OR REPLACE INTO sync_fingerprints VALUES(?,?,?)",
                        params![address, port, fingerprint],
                    )?;
                }
                _ => {}
            }
        }
        for (uid, rec) in before.iter().filter(|(k, _)| !after.contains_key(*k)) {
            match rec {
                Record::Group { .. } => {
                    tx.execute("DELETE FROM host_groups WHERE name=?", [&uid[6..]])?;
                }
                Record::Tag => {
                    tx.execute("DELETE FROM tags WHERE name=?", [&uid[4..]])?;
                }
                Record::Fingerprint { address, port, .. } => {
                    tx.execute(
                        "DELETE FROM known_hosts WHERE address=? AND port=?",
                        params![address, port],
                    )?;
                    tx.execute(
                        "DELETE FROM sync_fingerprints WHERE address=? AND port=?",
                        params![address, port],
                    )?;
                }
                _ => {
                    let (kind, table) = match rec {
                        Record::Host(_) => ("host", "hosts"),
                        Record::Rule { .. } => ("rule", "local_forwarding"),
                        Record::Snippet { .. } => ("snippet", "snippets"),
                        Record::SnippetPackage { .. } => ("package", "snippet_packages"),
                        Record::Key { .. } => ("key", "private_keys"),
                        _ => unreachable!(),
                    };
                    tx.execute(
                        &format!("DELETE FROM {table} WHERE id=?"),
                        [local(&tx, uid, kind)?],
                    )?;
                }
            }
        }
        ensure!(
            self.read_records(&tx, credentials)? == *after,
            "Inconsistent remote data. No changes applied."
        );
        for (id, port) in guarded {
            ensure!(
                super::groups::effective_ssh_port(&tx, id)? == port,
                "Review local credentials before changing port"
            );
        }
        Self::revoke_moved_grants(&tx)?;
        if staging {
            ensure!(
                !tx.prepare("PRAGMA foreign_key_check")?.exists([])?,
                "Recovery would break local references"
            );
            tx.execute_batch("ROLLBACK TO recovery_import; RELEASE recovery_import")?;
        } else {
            self.write_state(&tx, state)?;
        }
        Ok(tx.commit()?)
    }
}
