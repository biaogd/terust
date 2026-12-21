use super::{Vault, groups, keychain::KEY_DOMAIN};
use anyhow::{Context, Result, ensure};
use rusqlite::Connection;
use std::sync::Arc;
use terust_model::{ForwardProfile, Host, HostId, KeyId, PrivateKeys, SshLogin};
use zeroize::Zeroizing;

pub struct Login {
    pub host: Host,
    pub credentials: LoginCredentials,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::passwords::KeyStorage;
    use std::path::Path;
    use terust_model::{
        Authentication, Endpoint, ForwardTarget, HostGroup, HostProfile, SshTarget,
    };

    fn profile() -> HostProfile {
        HostProfile {
            label: "fixture".into(),
            group: "lab".into(),
            agent_forwarding: false,
            host_chain: Vec::new(),
            ssh_theme: None,
            telnet: None,
            backspace: Default::default(),
            target: SshTarget {
                username: "test".into(),
                auth: Authentication::Password,
                endpoint: Endpoint {
                    address: "old.invalid".into(),
                    port: 22,
                },
            },
        }
    }

    #[test]
    fn p1_host_links_copies_and_telnet_credentials() -> Result<()> {
        let v = Vault::open(Path::new(":memory:"))?;
        let mut p = profile();
        p.group.clear();
        p.telnet = Some(terust_model::TelnetConfig {
            port: 2323,
            username: "listener".into(),
            theme: None,
            encoding: "GBK".into(),
        });
        let id = v.save_with_passwords(None, &p, Some("ssh-only"), None)?;
        let revision = v.login(id)?.host.revision;
        assert!(v.telnet_login(id, revision)?.1.is_none());
        let link = v.host_link(id)?;
        assert_eq!(link.len(), "terust://host/".len() + 32);
        assert!(!link.contains("invalid"));
        assert!(v.resolve_host_link(&format!("{link}?run=abc")).is_err());
        p.label = "renamed".into();
        v.save_with_passwords(Some(id), &p, Some("ssh-only"), Some("telnet-only"))?;
        assert!(v.telnet_login(id, revision).is_err());
        assert_eq!(v.host_link(id)?, link);
        assert_eq!(v.resolve_host_link(&link)?, id);
        assert!(v.copy_hosts(&[id, HostId(999)], Some("")).is_err());
        assert!(v.copy_hosts(&[id], Some("missing")).is_err());
        assert_eq!(v.hosts()?.len(), 1);
        let other = Vault::open(Path::new(":memory:"))?;
        let seed = other.save(None, &profile())?;
        other.remove_host(seed)?;
        other.apply_sync(&other.snapshot(true)?, &v.snapshot(true)?, true, "state")?;
        assert_eq!(
            other
                .login(other.resolve_host_link(&link)?)?
                .host
                .profile
                .label,
            "renamed"
        );
        let copy = v.copy_hosts(&[id], Some(""))?[0];
        let revision = v.login(copy)?.host.revision;
        assert_eq!(
            v.telnet_login(copy, revision)?.1.unwrap().as_str(),
            "telnet-only"
        );
        assert_ne!(v.host_link(copy)?, link);
        v.save_host_group(
            &HostGroup {
                name: "lab".into(),
                parent: None,
                ssh_port: None,
            },
            false,
        )?;
        let grouped = v.copy_hosts(&[id, copy], Some("lab"))?;
        assert_eq!(grouped.len(), 2);
        for host in grouped {
            assert_eq!(v.login(host)?.host.profile.group, "lab");
        }
        assert!(v.login(id)?.host.profile.group.is_empty());
        v.remove_host(id)?;
        assert!(v.resolve_host_link(&link).is_err());
        Ok(())
    }

    #[test]
    fn host_chaining_is_ordered_atomic_and_portable() -> Result<()> {
        let v = Vault::open(Path::new(":memory:"))?;
        let mut p = profile();
        p.group.clear();
        let first = v.save_with_password(None, &p, Some("first"))?;
        p.target.endpoint.port = 2222;
        let second = v.save_with_password(None, &p, Some("second"))?;
        p.host_chain = vec![second, first];
        p.label = "destination".into();
        p.target.endpoint.port = 2200;
        let dest = v.save_with_password(None, &p, Some("last"))?;
        let copy = v.duplicate_host(dest)?;
        assert_eq!(v.login(copy)?.host.profile.host_chain, p.host_chain);
        assert!(v.remove_host(first).is_err());
        for invalid in [vec![dest], vec![first, first], vec![HostId(999)]] {
            p.host_chain = invalid;
            assert!(
                v.save_with_password(Some(dest), &p, Some("invalid"))
                    .is_err()
            );
        }
        let other = Vault::open(Path::new(":memory:"))?;
        let seed = other.save(None, &profile())?;
        other.remove_host(seed)?;
        other.apply_sync(&other.snapshot(true)?, &v.snapshot(true)?, true, "state")?;
        let other_dest = other
            .hosts()?
            .into_iter()
            .find(|h| h.profile.label == "destination")
            .unwrap();
        assert_ne!(other_dest.profile.host_chain, vec![second, first]);
        for login in [v.login(dest)?, other.login(other_dest.id)?] {
            let jumps = login.credentials.jumps;
            assert_eq!(jumps.len(), 2);
            assert_eq!(jumps[0].target.endpoint.port, 2222);
            assert_eq!(jumps[0].password.as_deref().unwrap(), "second");
            assert_eq!(jumps[1].password.as_deref().unwrap(), "first");
            assert_eq!(login.credentials.password.as_deref().unwrap(), "last");
        }
        v.remove_hosts(&[first, second, dest, copy])?;
        Ok(())
    }

    #[test]
    fn forwarding_and_ssh_read_one_snapshot_during_concurrent_commit() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("login.sqlite");
        let mut vault = Vault::open(&path)?;
        vault.db()?.pragma_update(None, "journal_mode", "WAL")?;
        // Independent SQLite connections, shared ephemeral test encryption key.
        vault.encryption = Arc::new(KeyStorage::new(Path::new(":memory:"))?);
        let mut writer = Vault::open(&path)?;
        writer.encryption = vault.encryption.clone();
        let mut group = HostGroup {
            name: "lab".into(),
            parent: None,
            ssh_port: Some(2222),
        };
        vault.save_host_group(&group, false)?;
        let mut p = profile();
        let id = vault.save_host_edit(None, &p, true, Some("first"), None, None)?;
        let mut rule = ForwardProfile {
            label: "rule".into(),
            host: Some(id),
            bind: "127.0.0.1:4321".parse()?,
            target: ForwardTarget::Dynamic,
        };
        let rule_id = vault.save_forward(None, &rule)?;
        {
            let mut db = vault.db()?;
            let tx = db.transaction()?;
            let old_rule = Vault::read_forwards(&tx, Some(rule_id))?.remove(0);
            // Force the writer to commit between reading the rule and resolving its login.
            p.target.endpoint.address = "new.invalid".into();
            writer.save_host_edit(Some(id), &p, true, Some("second"), None, None)?;
            group.ssh_port = Some(2223);
            writer.update_host_group("lab", &group)?;
            rule.label = "updated".into();
            writer.save_forward(Some(rule_id), &rule)?;
            let old = vault.read_login(&tx, old_rule.profile.host.unwrap())?;
            assert_eq!(old.host.profile.target.endpoint.address, "old.invalid");
            assert_eq!(old.host.profile.target.endpoint.port, 2222);
            assert_eq!(old.credentials.password.unwrap().as_str(), "first");
            tx.commit()?;
        }
        let (latest, forward) = vault.forwarding_login(rule_id)?;
        assert_eq!(latest, rule);
        for login in [forward, vault.login(id)?] {
            assert_eq!(login.host.profile.target.endpoint.address, "new.invalid");
            assert_eq!(login.host.profile.target.endpoint.port, 2223);
            assert_eq!(login.credentials.password.unwrap().as_str(), "second");
        }
        Ok(())
    }

    #[test]
    fn delayed_authentication_cannot_pick_up_replaced_key_or_password() -> Result<()> {
        let v = Vault::open(Path::new(":memory:"))?;
        let mut p = profile();
        let key = v.import_key("key", "old key", None, "", "old cert")?;
        p.target.auth = Authentication::ManagedKey { id: key };
        let id = v.save_with_password(None, &p, Some("old password"))?;
        let before = v.login(id)?;
        v.update_key(key, "key", "new key", None, "", "new cert")?;
        p.target.endpoint.address = "new.invalid".into();
        v.save_with_password(Some(id), &p, Some("new password"))?;
        let after = v.login(id)?;
        assert_eq!(
            before.credentials.password.unwrap().as_str(),
            "old password"
        );
        let (old, cert) = before.credentials.keys.unwrap().identity(key)?;
        assert_eq!(old.as_str(), "old key");
        assert_eq!(cert, "old cert");
        assert_eq!(after.credentials.password.unwrap().as_str(), "new password");
        let (new, cert) = after.credentials.keys.unwrap().identity(key)?;
        assert_eq!(new.as_str(), "new key");
        assert_eq!(cert, "new cert");
        Ok(())
    }
}

#[derive(Clone, Default)]
pub struct LoginCredentials {
    pub options: terust_model::SshOptions,
    pub jumps: Vec<SshLogin>,
    pub password: Option<Zeroizing<String>>,
    pub keys: Option<Arc<dyn PrivateKeys>>,
}

// Authentication can be delayed by a host-key or passphrase prompt. Never
// resolve the ID against a different key after the read transaction ends.
struct LoginKey {
    id: KeyId,
    sealed: Vec<u8>,
    certificate: String,
    vault: Vault,
}

impl PrivateKeys for LoginKey {
    fn identity(&self, id: KeyId) -> Result<(Zeroizing<String>, String)> {
        Ok((self.private_key(id)?, self.certificate.clone()))
    }

    fn private_key(&self, id: KeyId) -> Result<Zeroizing<String>> {
        ensure!(self.id == id, "Unexpected login key");
        let db = self.vault.db()?;
        self.vault
            .encryption
            .open_secret(&db, self.sealed.clone(), KEY_DOMAIN)
    }
}

impl Vault {
    pub(super) fn check_jump_references(db: &Connection) -> Result<()> {
        ensure!(
            !db.prepare("SELECT 1 FROM host_chain WHERE jump_id NOT IN (SELECT id FROM hosts)")?
                .exists([])?,
            "This host is used for Host Chaining. Remove it from the chain first."
        );
        Ok(())
    }

    pub(super) fn set_host_chain(db: &Connection, id: HostId, jumps: &[HostId]) -> Result<()> {
        let current = db
            .prepare_cached("SELECT jump_id FROM host_chain WHERE host_id=? ORDER BY position")?
            .query_map([id.0], |r| Ok(HostId(r.get(0)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if current == jumps {
            return Ok(());
        }
        db.execute("DELETE FROM host_chain WHERE host_id=?", [id.0])?;
        let mut seen = std::collections::HashSet::from([id]);
        for (position, &hop) in jumps.iter().enumerate() {
            ensure!(seen.insert(hop), "Circular host chain.");
            let inserted = db.execute(
                "INSERT INTO host_chain SELECT ?,?,id FROM hosts WHERE id=?",
                rusqlite::params![id.0, position as i64, hop.0],
            )?;
            ensure!(inserted == 1, "Jump host no longer exists.");
        }
        Ok(())
    }

    fn read_login(&self, db: &Connection, id: HostId) -> Result<Login> {
        let mut login = self.read_single_login(db, id)?;
        // The editor stores the full ordered path on the destination.
        for &via in &login.host.profile.host_chain {
            let hop = self.read_single_login(db, via)?;
            login.credentials.jumps.push(SshLogin {
                proxy: hop.credentials.options.proxy,
                target: hop.host.profile.target,
                password: hop.credentials.password,
                keys: hop.credentials.keys,
            });
        }
        Ok(login)
    }

    fn read_single_login(&self, db: &Connection, id: HostId) -> Result<Login> {
        let mut host = Self::query_hosts(db, Some(id))?
            .pop()
            .context("This host no longer exists.")?;
        host.profile.target.endpoint.port = groups::effective_ssh_port(db, id)?;
        let mut credentials = LoginCredentials {
            options: self.read_options(db, id)?,
            jumps: Vec::new(),
            password: self.ssh_password(db, id)?,
            keys: None,
        };
        if let Some(key) = host.profile.target.auth.key_id() {
            let (sealed, certificate) = db.query_row(
                "SELECT sealed, certificate FROM private_keys WHERE id=?",
                [key.0],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            credentials.keys = Some(Arc::new(LoginKey {
                id: key,
                sealed,
                certificate,
                vault: self.clone(),
            }));
        }
        Ok(Login { host, credentials })
    }

    pub fn login(&self, id: HostId) -> Result<Login> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let login = self.read_login(&tx, id)?;
        tx.commit()?;
        Ok(login)
    }

    pub fn forwarding_login(&self, id: i64) -> Result<(ForwardProfile, Login)> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let rule = Self::read_forwards(&tx, Some(id))?
            .pop()
            .context("This forwarding rule no longer exists.")?
            .profile;
        let login = self.read_login(&tx, rule.host.context("This host no longer exists.")?)?;
        tx.commit()?;
        Ok((rule, login))
    }
}
