use crate::Vault;
use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use terust_model::{HostId, SavedSession, SavedSplit};

impl Vault {
    /// Insertion order also distinguishes several logins in the same second.
    pub fn record_connection(&self, host: HostId) -> Result<()> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        tx.execute(
            "INSERT OR REPLACE INTO recent_connections(host_id,ubuntu)
             SELECT id,COALESCE((SELECT ubuntu FROM recent_connections WHERE host_id=?1),0)
             FROM hosts WHERE id=?1",
            [host.0],
        )?;
        tx.execute(
            "DELETE FROM recent_connections WHERE id IN
             (SELECT id FROM recent_connections ORDER BY id DESC LIMIT -1 OFFSET 50)",
            [],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn mark_ubuntu(&self, host: HostId) -> Result<()> {
        self.db()?.execute(
            "UPDATE recent_connections SET ubuntu=1 WHERE host_id=?",
            [host.0],
        )?;
        Ok(())
    }

    pub fn recent_connections(&self) -> Result<Vec<(HostId, bool)>> {
        let db = self.db()?;
        let mut query =
            db.prepare("SELECT host_id,ubuntu FROM recent_connections ORDER BY id DESC")?;
        Ok(query
            .query_map([], |row| Ok((HostId(row.get(0)?), row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn workspace_split(&self) -> Result<Option<SavedSplit>> {
        let db = self.db()?;
        let session = |host: Option<i64>| {
            host.map_or(SavedSession::Local, |id| SavedSession::Host(HostId(id)))
        };
        Ok(db.query_row(
            "SELECT upper_host,lower_host,upper_ratio,lower_focused FROM workspace_split WHERE id=1",
            [],
            |row| Ok(SavedSplit {
                upper: session(row.get(0)?),
                lower: session(row.get(1)?),
                upper_ratio: row.get(2)?,
                lower_focused: row.get(3)?,
            }),
        ).optional()?)
    }

    pub fn save_workspace_split(&self, split: Option<SavedSplit>) -> Result<()> {
        let db = self.db()?;
        if let Some(split) = split {
            let host = |session| match session {
                SavedSession::Local => None,
                SavedSession::Host(id) => Some(id.0),
            };
            db.execute(
                "INSERT INTO workspace_split(id,upper_host,lower_host,upper_ratio,lower_focused)
                 VALUES(1,?1,?2,?3,?4)
                 ON CONFLICT(id) DO UPDATE SET upper_host=excluded.upper_host,lower_host=excluded.lower_host,
                 upper_ratio=excluded.upper_ratio,lower_focused=excluded.lower_focused",
                params![host(split.upper), host(split.lower), split.upper_ratio, split.lower_focused],
            )?;
        } else {
            db.execute("DELETE FROM workspace_split WHERE id=1", [])?;
        }
        Ok(())
    }
}
