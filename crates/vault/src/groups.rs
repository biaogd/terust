use crate::Vault;
use anyhow::{Result, ensure};
use rusqlite::{Connection, TransactionBehavior, params};
use terust_model::{HostGroup, HostId};

pub(super) fn effective_ssh_port(db: &Connection, host: HostId) -> Result<u16> {
    resolve_ssh_port(db, Some(host), "")
}

fn resolve_ssh_port(db: &Connection, host: Option<HostId>, group: &str) -> Result<u16> {
    Ok(db.query_row(
        "WITH RECURSIVE target(group_name, port_override) AS (
           SELECT group_name, CASE WHEN inherit_ssh_port=0 THEN port END FROM hosts WHERE id=?1
           UNION ALL
           SELECT ?2, NULL WHERE ?1 IS NULL
         ),
         inherited(name, parent, port, depth) AS (
           SELECT g.name,g.parent,g.ssh_port,0 FROM host_groups g
           JOIN target t ON g.name=t.group_name WHERE t.port_override IS NULL
           UNION ALL
           SELECT g.name,g.parent,g.ssh_port,i.depth+1 FROM host_groups g
           JOIN inherited i ON g.name=i.parent
         )
         SELECT coalesce(
           port_override,
           (SELECT port FROM inherited WHERE port IS NOT NULL ORDER BY depth LIMIT 1),
           22
         ) FROM target",
        params![host.map(|id| id.0), group],
        |row| row.get(0),
    )?)
}

fn ensure_parent_valid(
    tx: &Connection,
    name: &str,
    previous_name: Option<&str>,
    parent: &str,
) -> Result<()> {
    let parent_exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM host_groups WHERE name=?1)",
        [parent],
        |row| row.get(0),
    )?;
    ensure!(parent_exists, "The selected parent group does not exist.");
    let check_name = previous_name.unwrap_or(name);
    let cycle: bool = tx.query_row(
        "WITH RECURSIVE ancestors(name,parent) AS (
             SELECT name,parent FROM host_groups WHERE name=?1
             UNION
             SELECT g.name,g.parent FROM host_groups g
             JOIN ancestors a ON g.name=a.parent
         )
         SELECT ?1=?2 OR ?1=?3 OR EXISTS(SELECT 1 FROM ancestors WHERE name=?2 OR name=?3)",
        params![parent, name, check_name],
        |row| row.get(0),
    )?;
    ensure!(!cycle, "A group cannot be moved into itself.");
    Ok(())
}

impl Vault {
    pub fn host_groups(&self) -> Result<Vec<HostGroup>> {
        self.read_groups(
            "SELECT name,parent,ssh_port FROM host_groups ORDER BY name COLLATE NOCASE",
        )
    }

    pub fn host_groups_by_creation(&self) -> Result<Vec<HostGroup>> {
        self.read_groups("SELECT name,parent,ssh_port FROM host_groups ORDER BY rowid")
    }

    fn read_groups(&self, sql: &str) -> Result<Vec<HostGroup>> {
        let db = self.db()?;
        let mut query = db.prepare(sql)?;
        Ok(query
            .query_map([], |row| {
                Ok(HostGroup {
                    name: row.get(0)?,
                    parent: row.get(1)?,
                    ssh_port: row.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn save_host_group(&self, group: &HostGroup, existing: bool) -> Result<()> {
        if existing {
            return self.update_host_group(&group.name, group);
        }
        let name = group.name.trim();
        ensure!(!name.is_empty(), "Enter a group name.");
        ensure!(
            group.ssh_port != Some(0),
            "Enter an SSH port from 1 to 65535."
        );
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(parent) = &group.parent {
            ensure_parent_valid(&tx, name, None, parent)?;
        }
        ensure!(
            tx.execute(
                "INSERT INTO host_groups(name,parent,ssh_port) VALUES(?1,?2,?3)
                 ON CONFLICT(name) DO NOTHING",
                params![name, group.parent, group.ssh_port],
            )? == 1,
            "A group with that name already exists."
        );
        tx.commit()?;
        Ok(())
    }

    pub fn update_host_group(&self, previous_name: &str, group: &HostGroup) -> Result<()> {
        let name = group.name.trim();
        ensure!(!name.is_empty(), "Enter a group name.");
        ensure!(
            group.ssh_port != Some(0),
            "Enter an SSH port from 1 to 65535."
        );
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM host_groups WHERE name=?1)",
            [previous_name],
            |row| row.get(0),
        )?;
        ensure!(exists, "This group no longer exists.");
        if let Some(parent) = &group.parent {
            ensure_parent_valid(&tx, name, Some(previous_name), parent)?;
        }
        if previous_name == name {
            tx.execute(
                "UPDATE host_groups SET parent=?2, ssh_port=?3 WHERE name=?1",
                params![name, group.parent, group.ssh_port],
            )?;
        } else {
            let duplicate: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM host_groups WHERE name=?1)",
                [name],
                |row| row.get(0),
            )?;
            ensure!(!duplicate, "A group with that name already exists.");
            tx.execute(
                "INSERT INTO host_groups(name,parent,ssh_port) VALUES(?1,?2,?3)",
                params![name, group.parent, group.ssh_port],
            )?;
            tx.execute(
                "UPDATE host_groups SET parent=?1 WHERE parent=?2",
                params![name, previous_name],
            )?;
            tx.execute(
                "UPDATE hosts SET group_name=?1 WHERE group_name=?2",
                params![name, previous_name],
            )?;
            tx.execute("DELETE FROM host_groups WHERE name=?1", [previous_name])?;
        }
        Self::revoke_moved_grants(&tx)?;
        tx.commit()?;
        Ok(())
    }

    pub fn remove_host_group(&self, name: &str) -> Result<()> {
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM host_groups WHERE name=?1)",
            [name],
            |row| row.get(0),
        )?;
        ensure!(exists, "This group no longer exists.");
        tx.execute(
            "WITH RECURSIVE subtree(name) AS (
               SELECT name FROM host_groups WHERE name=?1
               UNION
               SELECT g.name FROM host_groups g JOIN subtree s ON g.parent=s.name
             )
             DELETE FROM hosts WHERE group_name IN (SELECT name FROM subtree)",
            [name],
        )?;
        tx.execute(
            "WITH RECURSIVE subtree(name) AS (
               SELECT name FROM host_groups WHERE name=?1
               UNION
               SELECT g.name FROM host_groups g JOIN subtree s ON g.parent=s.name
             )
             DELETE FROM host_groups WHERE name IN (SELECT name FROM subtree)",
            [name],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn move_hosts_to_group(&self, ids: &[HostId], group: Option<&str>) -> Result<()> {
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(group) = group {
            let exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM host_groups WHERE name=?1)",
                [group],
                |row| row.get(0),
            )?;
            ensure!(exists, "This group no longer exists.");
        }
        for id in ids {
            ensure!(
                tx.execute(
                    "UPDATE hosts SET group_name=?1 WHERE id=?2",
                    params![group.unwrap_or(""), id.0],
                )? == 1,
                "A selected host no longer exists."
            );
        }
        tx.commit()?;
        Ok(())
    }

    pub fn inherits_ssh_port(&self, host: HostId) -> Result<bool> {
        Ok(self.db()?.query_row(
            "SELECT inherit_ssh_port FROM hosts WHERE id=?1",
            [host.0],
            |row| row.get(0),
        )?)
    }

    pub fn ssh_port(&self, host: HostId) -> Result<u16> {
        let db = self.db()?;
        effective_ssh_port(&db, host)
    }

    pub fn group_ssh_port(&self, group: &str) -> Result<u16> {
        let db = self.db()?;
        resolve_ssh_port(&db, None, group)
    }
}
