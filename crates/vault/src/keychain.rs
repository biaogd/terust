use super::Vault;
use anyhow::{Result, anyhow, ensure};
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use terust_model::{KeyDetails, KeyEntry, KeyId, PrivateKeys};
use zeroize::Zeroizing;

pub(super) const KEY_DOMAIN: &[u8] = b"terust-private-key-v1";

impl Vault {
    pub fn keys(&self) -> Result<Vec<KeyEntry>> {
        let db = self.db()?;
        let mut query = db.prepare(
            "SELECT id, label, algorithm, certificate <> '' FROM private_keys ORDER BY label COLLATE NOCASE, id",
        )?;
        Ok(query
            .query_map([], |row| {
                Ok(KeyEntry {
                    id: KeyId(row.get(0)?),
                    label: row.get(1)?,
                    algorithm: row.get(2)?,
                    has_certificate: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn import_private_key(&self, label: &str, private_key: &str) -> Result<KeyId> {
        self.import_private_key_with_algorithm(label, private_key, None)
    }

    pub fn import_private_key_with_algorithm(
        &self,
        label: &str,
        private_key: &str,
        algorithm: Option<&str>,
    ) -> Result<KeyId> {
        self.import_key(label, private_key, algorithm, "", "")
    }

    pub fn import_key(
        &self,
        label: &str,
        private_key: &str,
        algorithm: Option<&str>,
        public_key: &str,
        certificate: &str,
    ) -> Result<KeyId> {
        ensure!(!label.trim().is_empty(), "Enter a key label");
        ensure!(!private_key.trim().is_empty(), "Enter a private key");
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let sealed = self.encryption.seal_secret(&tx, private_key, KEY_DOMAIN)?;
        tx.execute(
            "INSERT INTO private_keys(label, sealed, algorithm, public_key, certificate) VALUES (?, ?, ?, ?, ?)",
            params![
                label.trim(),
                sealed,
                algorithm,
                public_key.trim(),
                certificate.trim()
            ],
        )?;
        let id = KeyId(tx.last_insert_rowid());
        tx.commit()?;
        Ok(id)
    }

    pub fn update_key(
        &self,
        id: KeyId,
        label: &str,
        private_key: &str,
        algorithm: Option<&str>,
        public_key: &str,
        certificate: &str,
    ) -> Result<()> {
        ensure!(!label.trim().is_empty(), "Enter a key label");
        ensure!(!private_key.trim().is_empty(), "Enter a private key");
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let existing: Vec<u8> =
            tx.query_row("SELECT sealed FROM private_keys WHERE id=?", [id.0], |r| {
                r.get(0)
            })?;
        let sealed = if self
            .encryption
            .open_secret(&tx, existing.clone(), KEY_DOMAIN)?
            .as_str()
            == private_key
        {
            existing
        } else {
            self.encryption.seal_secret(&tx, private_key, KEY_DOMAIN)?
        };
        let changed = tx.execute(
            "UPDATE private_keys SET label=?, sealed=?, algorithm=?, public_key=?, certificate=? WHERE id=?",
            params![
                label.trim(),
                sealed,
                algorithm,
                public_key.trim(),
                certificate.trim(),
                id.0
            ],
        )?;
        ensure!(changed == 1, "This private key no longer exists");
        tx.commit()?;
        Ok(())
    }

    pub fn key_details(&self, id: KeyId) -> Result<KeyDetails> {
        let db = self.db()?;
        let (label, sealed, algorithm, public_key, certificate): (
            String,
            Vec<u8>,
            Option<String>,
            String,
            String,
        ) = db
            .query_row(
                "SELECT label, sealed, algorithm, public_key, certificate FROM private_keys WHERE id=?",
                [id.0],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                },
            )
            .optional()?
            .ok_or_else(|| anyhow!("This private key no longer exists"))?;
        let private_key = self.encryption.open_secret(&db, sealed, KEY_DOMAIN)?;
        Ok(KeyDetails {
            id,
            label,
            algorithm,
            private_key,
            public_key,
            certificate,
        })
    }

    pub fn rename_private_key(&self, id: KeyId, label: &str) -> Result<()> {
        ensure!(!label.trim().is_empty(), "Enter a key label");
        let changed = self.db()?.execute(
            "UPDATE private_keys SET label=? WHERE id=?",
            params![label.trim(), id.0],
        )?;
        ensure!(changed == 1, "This private key no longer exists");
        Ok(())
    }

    pub fn remove_private_key(&self, id: KeyId) -> Result<()> {
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let in_use: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM hosts WHERE key_id=?)",
            [id.0],
            |row| row.get(0),
        )?;
        ensure!(!in_use, "Detach this key from its hosts before removing it");
        let changed = tx.execute("DELETE FROM private_keys WHERE id=?", [id.0])?;
        ensure!(changed == 1, "This private key no longer exists");
        tx.commit()?;
        Ok(())
    }
}

impl PrivateKeys for Vault {
    fn identity(&self, id: KeyId) -> Result<(Zeroizing<String>, String)> {
        let details = self.key_details(id)?;
        Ok((details.private_key, details.certificate))
    }

    fn private_key(&self, id: KeyId) -> Result<Zeroizing<String>> {
        let db = self.db()?;
        let sealed = db
            .query_row(
                "SELECT sealed FROM private_keys WHERE id=?",
                [id.0],
                |row| row.get(0),
            )
            .optional()?
            .ok_or_else(|| anyhow!("This private key no longer exists"))?;
        self.encryption.open_secret(&db, sealed, KEY_DOMAIN)
    }
}
