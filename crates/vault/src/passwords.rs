use super::{HostId, Vault};
use anyhow::{Result, anyhow, ensure};
use ring::{
    aead,
    rand::{SecureRandom, SystemRandom},
};
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;
use zeroize::Zeroizing;

pub(super) struct KeyStorage(Option<Zeroizing<[u8; 32]>>);

#[cfg(test)]
thread_local! {
    pub(crate) static KEY_LOOKUPS: std::cell::Cell<usize> = const {std::cell::Cell::new(0)};
}

fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0; N];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| anyhow!("System randomness unavailable"))?;
    Ok(bytes)
}

impl KeyStorage {
    pub(super) fn new(path: &Path) -> Result<Self> {
        Ok(Self(if path == Path::new(":memory:") {
            Some(Zeroizing::new(random()?))
        } else {
            None
        }))
    }

    pub(super) fn key(&self, db: &Connection, create: bool) -> Result<aead::LessSafeKey> {
        #[cfg(test)]
        KEY_LOOKUPS.set(KEY_LOOKUPS.get() + 1);
        let bytes = match &self.0 {
            Some(bytes) => Zeroizing::new(bytes.to_vec()),
            None => device_key(db, create)?,
        };
        Ok(aead::LessSafeKey::new(
            aead::UnboundKey::new(&aead::AES_256_GCM, &bytes)
                .map_err(|_| anyhow!("Invalid vault encryption key"))?,
        ))
    }

    pub(super) fn replace(&self, db: &Connection, id: HostId, password: &str) -> Result<()> {
        if password.is_empty() {
            db.execute("DELETE FROM host_passwords WHERE host_id=?", [id.0])?;
            return Ok(());
        }
        db.execute("INSERT INTO host_passwords(host_id,sealed) VALUES(?,?) ON CONFLICT(host_id) DO UPDATE SET sealed=excluded.sealed",
            params![id.0,self.seal(db, password)?])?;
        Ok(())
    }

    pub(super) fn seal(&self, db: &Connection, password: &str) -> Result<Vec<u8>> {
        self.seal_secret(db, password, b"")
    }

    pub(super) fn seal_secret(
        &self,
        db: &Connection,
        secret: &str,
        domain: &[u8],
    ) -> Result<Vec<u8>> {
        let nonce = random()?;
        let mut sealed = Zeroizing::new(secret.as_bytes().to_vec());
        self.key(db, true)?
            .seal_in_place_append_tag(
                aead::Nonce::assume_unique_for_key(nonce),
                aead::Aad::from(domain),
                &mut *sealed,
            )
            .map_err(|_| anyhow!("Unable to encrypt vault secret"))?;
        Ok([nonce.as_slice(), sealed.as_slice()].concat())
    }

    pub(super) fn open_secret(
        &self,
        db: &Connection,
        sealed: Vec<u8>,
        domain: &[u8],
    ) -> Result<Zeroizing<String>> {
        Self::decrypt(&self.key(db, false)?, sealed, domain)
    }

    pub(super) fn decrypt(
        key: &aead::LessSafeKey,
        sealed: Vec<u8>,
        domain: &[u8],
    ) -> Result<Zeroizing<String>> {
        let mut sealed = Zeroizing::new(sealed);
        ensure!(
            sealed.len() >= aead::NONCE_LEN,
            "Invalid encrypted vault secret"
        );
        let (nonce, data) = sealed.split_at_mut(aead::NONCE_LEN);
        let plain = key
            .open_in_place(
                aead::Nonce::try_assume_unique_for_key(nonce)
                    .map_err(|_| anyhow!("Invalid vault secret nonce"))?,
                aead::Aad::from(domain),
                data,
            )
            .map_err(|_| anyhow!("Cannot decrypt vault secret"))?;
        Ok(Zeroizing::new(std::str::from_utf8(plain)?.to_owned()))
    }
}

fn device_key(db: &Connection, create: bool) -> Result<Zeroizing<Vec<u8>>> {
    let account: Option<String> = db
        .query_row("SELECT account FROM vault_key WHERE singleton=1", [], |r| {
            r.get(0)
        })
        .optional()?;
    if let Some(account) = account {
        return terust_platform::keys::load(&account);
    }
    ensure!(create, "Vault encryption key reference is missing");
    // A damaged reference must not split an existing vault across two keys.
    let encrypted: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM host_passwords)
          OR EXISTS(SELECT 1 FROM host_telnet WHERE sealed IS NOT NULL)
          OR EXISTS(SELECT 1 FROM private_keys)
          OR EXISTS(SELECT 1 FROM sync_state)
          OR EXISTS(SELECT 1 FROM desktop_preferences WHERE json_valid(preferences)
                    AND json_extract(preferences,'$.mcp_jev.sealed') IS NOT NULL)
          OR EXISTS(SELECT 1 FROM session_logs WHERE metadata IS NOT NULL OR transcript IS NOT NULL)
          OR EXISTS(SELECT 1 FROM mcp_state WHERE control IS NOT NULL)
          OR EXISTS(SELECT 1 FROM mcp_clients)
          OR EXISTS(SELECT 1 FROM mcp_audit WHERE source_label IS NOT NULL)",
        [],
        |row| row.get(0),
    )?;
    ensure!(!encrypted, "Encrypted vault data has no key reference");
    let account: String = db.query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))?;
    let key = Zeroizing::new(random::<32>()?);
    let reference = terust_platform::keys::store(&account, &key)?;
    db.execute("INSERT INTO vault_key VALUES(1,?)", [reference])?;
    Ok(Zeroizing::new(key.to_vec()))
}

#[test]
fn missing_key_reference_never_rekeys_existing_ciphertext() -> Result<()> {
    let vault = Vault::open(Path::new(":memory:"))?;
    let db = vault.db()?;
    assert!(device_key(&db, false).is_err());
    db.execute(
        "INSERT INTO desktop_preferences VALUES(1,?)",
        [r#"{"mcp_jev":{"sealed":[1,2,3]}}"#],
    )?;
    assert!(device_key(&db, true).is_err());
    db.execute("DELETE FROM desktop_preferences", [])?;
    db.execute("INSERT INTO sync_state VALUES(1,x'012345')", [])?;
    assert!(device_key(&db, true).is_err());
    let count: i64 = db.query_row("SELECT count(*) FROM vault_key", [], |r| r.get(0))?;
    assert_eq!(count, 0);
    Ok(())
}

impl Vault {
    pub fn telnet_login(
        &self,
        id: HostId,
        revision: i64,
    ) -> Result<(terust_model::Host, Option<Zeroizing<String>>)> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        Self::check_revision(&tx, id, revision)?;
        let host = Self::query_hosts(&tx, Some(id))?
            .pop()
            .ok_or_else(|| anyhow!("Host no longer exists."))?;
        ensure!(
            host.profile.telnet.is_some(),
            "Telnet is not configured for this host."
        );
        let password = self.read_password(
            &tx,
            id,
            "SELECT sealed FROM host_telnet WHERE host_id=? AND sealed IS NOT NULL",
        )?;
        tx.commit()?;
        Ok((host, password))
    }

    pub fn password(&self, id: HostId) -> Result<Option<Zeroizing<String>>> {
        self.ssh_password(&*self.db()?, id)
    }

    pub(super) fn ssh_password(
        &self,
        db: &Connection,
        id: HostId,
    ) -> Result<Option<Zeroizing<String>>> {
        self.read_password(db, id, "SELECT sealed FROM host_passwords WHERE host_id=?")
    }

    pub fn telnet_password(&self, id: HostId) -> Result<Option<Zeroizing<String>>> {
        self.read_password(
            &*self.db()?,
            id,
            "SELECT sealed FROM host_telnet WHERE host_id=? AND sealed IS NOT NULL",
        )
    }

    fn read_password(
        &self,
        db: &Connection,
        id: HostId,
        query: &str,
    ) -> Result<Option<Zeroizing<String>>> {
        let sealed: Option<Vec<u8>> = db.query_row(query, [id.0], |r| r.get(0)).optional()?;
        sealed
            .map(|sealed| self.encryption.open_secret(db, sealed, b""))
            .transpose()
    }
}
