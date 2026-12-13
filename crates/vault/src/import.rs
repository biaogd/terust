use crate::{HostEdits, Vault};
use anyhow::{Result, ensure};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use terust_model::{HostId, ImportedHost};

impl Vault {
    pub fn import_hosts<'a>(
        &self,
        records: impl IntoIterator<Item = &'a ImportedHost>,
    ) -> Result<Vec<HostId>> {
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut ids = Vec::new();
        for host in records {
            ensure!(
                host.group_path.last().map_or("", String::as_str) == host.profile.group,
                "Imported host group does not match its path."
            );
            add_group_path(&tx, &host.group_path)?;
            let id = self.store_host(
                &tx,
                None,
                &host.profile,
                HostEdits {
                    password: host.password.as_ref().map(|password| password.as_str()),
                    tags: Some(&host.tags),
                    ..Default::default()
                },
            )?;
            ids.push(id);
        }
        tx.commit()?;
        Ok(ids)
    }
}

fn add_group_path(db: &Connection, path: &[String]) -> Result<()> {
    let mut parent: Option<&str> = None;
    for name in path {
        let existing = db
            .query_row(
                "SELECT parent FROM host_groups WHERE name=?1",
                [name],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()?;
        if let Some(existing) = existing {
            ensure!(
                existing.as_deref() == parent,
                "Group '{name}' already has a different parent."
            );
        } else {
            db.execute(
                "INSERT INTO host_groups(name,parent) VALUES(?1,?2)",
                params![name, parent],
            )?;
        }
        parent = Some(name);
    }
    Ok(())
}
