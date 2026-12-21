use super::{Connection, HostId, OptionalExtension, Result, Vault, params};
use terust_model::SshOptions;
use zeroize::Zeroizing;

fn domain(id: HostId) -> String {
    format!("terust/host/ssh-options/{}", id.0)
}

#[test]
fn old_options_keep_environment_and_default_to_utf8() {
    let old = r#"{"proxy":null,"environment":[["LANG","C"]],"startup":null}"#;
    let options: SshOptions = serde_json::from_str(old).unwrap();
    assert_eq!(options.encoding, None);
    assert_eq!(options.environment, [("LANG".into(), "C".into())]);
}

impl Vault {
    /// List protocol badges without keeping any connection secrets in the
    /// host catalog. Unlock once for the whole list, only if options exist.
    pub fn mosh_hosts(&self) -> Result<std::collections::HashSet<HostId>> {
        #[derive(serde::Deserialize)]
        struct Summary {
            mosh: Option<serde::de::IgnoredAny>,
        }
        let db = self.db()?;
        let mut stmt = db.prepare("SELECT host_id,sealed FROM host_ssh_options")?;
        let mut rows = stmt.query([])?;
        let mut hosts = std::collections::HashSet::new();
        let Some(mut row) = rows.next()? else {
            return Ok(hosts);
        };
        let key = self.encryption.key(&db, false)?;
        loop {
            let id = HostId(row.get(0)?);
            let json =
                super::passwords::KeyStorage::decrypt(&key, row.get(1)?, domain(id).as_bytes())?;
            if serde_json::from_str::<Summary>(&json)?.mosh.is_some() {
                hosts.insert(id);
            }
            let Some(next) = rows.next()? else { break };
            row = next;
        }
        Ok(hosts)
    }

    pub fn ssh_options(&self, id: HostId) -> Result<SshOptions> {
        self.read_options(&*self.db()?, id)
    }

    pub(super) fn read_options(&self, db: &Connection, id: HostId) -> Result<SshOptions> {
        let sealed = db
            .query_row(
                "SELECT sealed FROM host_ssh_options WHERE host_id=?",
                [id.0],
                |r| r.get(0),
            )
            .optional()?;
        let Some(sealed) = sealed else {
            return Ok(SshOptions::default());
        };
        let json = self
            .encryption
            .open_secret(db, sealed, domain(id).as_bytes())?;
        let options: SshOptions = serde_json::from_str(&json)?;
        options.validate()?;
        Ok(options)
    }

    pub(super) fn write_options(
        &self,
        db: &Connection,
        id: HostId,
        options: &SshOptions,
    ) -> Result<()> {
        options.validate()?;
        if let Some(startup) = &options.startup {
            super::snippets::validate(&startup.script)?;
        }
        let previous = self.read_options(db, id)?;
        if previous == *options {
            return Ok(());
        }
        if previous.proxy != options.proxy {
            // A permission drawer may still hold a destination reviewed
            // before one of its jump proxies changed.
            db.execute(
                "UPDATE hosts SET revision=revision+1 WHERE id IN
                (SELECT host_id FROM host_chain WHERE jump_id=?)",
                [id.0],
            )?;
            db.execute(
                "DELETE FROM mcp_grants WHERE host=?1 OR id IN
                (SELECT grant_id FROM mcp_grant_hops WHERE jump_id=?1)",
                [id.0],
            )?;
        }
        if *options == SshOptions::default() {
            db.execute("DELETE FROM host_ssh_options WHERE host_id=?", [id.0])?;
        } else {
            let json = Zeroizing::new(serde_json::to_string(options)?);
            let sealed = self
                .encryption
                .seal_secret(db, &json, domain(id).as_bytes())?;
            db.execute("INSERT INTO host_ssh_options VALUES(?,?) ON CONFLICT(host_id) DO UPDATE SET sealed=excluded.sealed",
                params![id.0, sealed])?;
        }
        Ok(())
    }
}
