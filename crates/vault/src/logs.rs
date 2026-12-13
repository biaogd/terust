//! Device-local sessions. A log is never included in a sync snapshot.
use crate::{Vault, mcp::RECENT_ACTIVITY_LIMIT, passwords::KeyStorage};
use anyhow::{Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use zeroize::Zeroizing;

#[cfg(test)]
mod tests;

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogInfo {
    pub scope: String,
    pub account: String,
    pub device: String,
    pub host: String,
    pub detail: String,
    pub saved: bool,
    pub comment: String,
}

pub struct SessionLog {
    pub id: i64,
    pub created: i64,
    pub ended: Option<i64>,
    pub kind: String,
    pub event: String,
    pub info: LogInfo,
}

pub(super) fn domain(id: i64, field: &str) -> String {
    format!("terust:session-log:v1:{id}:{field}")
}

impl Vault {
    fn read_logs(&self, db: &Connection) -> Result<Vec<SessionLog>> {
        let mut stmt = db.prepare(
            "SELECT id,created,ended,kind,event,metadata FROM session_logs ORDER BY created DESC,id DESC"
        )?;
        self.decode_logs(db, stmt.query([])?)
    }

    pub(super) fn decode_logs(
        &self,
        db: &Connection,
        mut rows: rusqlite::Rows<'_>,
    ) -> Result<Vec<SessionLog>> {
        let mut result = Vec::new();
        // Resolve the Keychain key once per list, never retain it between reads.
        let mut key = None;
        while let Some(r) = rows.next()? {
            let id = r.get(0)?;
            let info = if let Some(sealed) = r.get::<_, Option<Vec<u8>>>(5)? {
                if key.is_none() {
                    key = Some(self.encryption.key(db, false)?);
                }
                let plain = KeyStorage::decrypt(
                    key.as_ref().unwrap(),
                    sealed,
                    domain(id, "info").as_bytes(),
                )?;
                serde_json::from_str(&plain)?
            } else {
                LogInfo::default()
            };
            result.push(SessionLog {
                id,
                created: r.get(1)?,
                ended: r.get(2)?,
                kind: r.get(3)?,
                event: r.get(4)?,
                info,
            });
        }
        Ok(result)
    }

    pub fn session_logs(&self) -> Result<Vec<SessionLog>> {
        self.read_logs(&*self.db()?)
    }

    pub fn has_logs(&self) -> Result<bool> {
        Ok(self
            .db()?
            .query_row("SELECT EXISTS(SELECT 1 FROM session_logs)", [], |r| {
                r.get(0)
            })?)
    }

    pub(super) fn write_info(&self, db: &Connection, id: i64, info: &LogInfo) -> Result<()> {
        let json = Zeroizing::new(serde_json::to_string(info)?);
        let sealed = self
            .encryption
            .seal_secret(db, &json, domain(id, "info").as_bytes())?;
        ensure!(
            db.execute(
                "UPDATE session_logs SET metadata=? WHERE id=?",
                params![sealed, id]
            )? == 1,
            "This log is no longer available."
        );
        Ok(())
    }

    pub fn begin_session_log(&self, kind: &str, info: &LogInfo) -> Result<i64> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        tx.execute(
            "INSERT INTO session_logs(kind,event) VALUES(?,'Connected')",
            [kind],
        )?;
        let id = tx.last_insert_rowid();
        self.write_info(&tx, id, info)?;
        tx.commit()?;
        Ok(id)
    }

    // Sessions can overlap or close out of order. Keep the newest completed
    // session per target, every bookmark and any still running sessions.
    fn prune_logs(&self, db: &Connection) -> Result<()> {
        let mut recent = HashSet::new();
        let mut remove = db.prepare("DELETE FROM session_logs WHERE id=?")?;
        for log in self.read_logs(db)? {
            if log.kind != "MCP"
                && log.ended.is_some()
                && !log.info.scope.is_empty()
                && !recent.insert(log.info.scope)
                && !log.info.saved
            {
                remove.execute([log.id])?;
            }
        }
        Ok(())
    }

    // MCP rows are inserted on completion. Their IDs preserve completion order
    // even when a long-running job started before other tasks in the same grant.
    pub(super) fn prune_mcp_logs(&self, db: &Connection) -> Result<()> {
        let mut stmt = db.prepare(
            "SELECT id,metadata FROM session_logs WHERE kind='MCP'
             ORDER BY id DESC LIMIT -1 OFFSET ?",
        )?;
        let mut rows = stmt.query([RECENT_ACTIVITY_LIMIT as i64])?;
        let mut key = None;
        let mut remove = Vec::new();
        while let Some(row) = rows.next()? {
            let id = row.get(0)?;
            if key.is_none() {
                key = Some(self.encryption.key(db, false)?);
            }
            let json = KeyStorage::decrypt(
                key.as_ref().unwrap(),
                row.get(1)?,
                domain(id, "info").as_bytes(),
            )?;
            if !serde_json::from_str::<LogInfo>(&json)?.saved {
                remove.push(id);
            }
        }
        for id in remove {
            db.execute("DELETE FROM session_logs WHERE id=?", [id])?;
        }
        Ok(())
    }

    pub fn write_session_output(&self, id: i64, output: &str) -> Result<()> {
        let db = self.db()?;
        let sealed = self
            .encryption
            .seal_secret(&db, output, domain(id, "output").as_bytes())?;
        db.execute(
            "UPDATE session_logs SET transcript=? WHERE id=? AND ended IS NULL",
            params![sealed, id],
        )?;
        Ok(())
    }

    pub fn session_output(&self, id: i64) -> Result<Option<Zeroizing<String>>> {
        self.read_output(&*self.db()?, id)
    }

    pub(super) fn read_output(
        &self,
        db: &Connection,
        id: i64,
    ) -> Result<Option<Zeroizing<String>>> {
        let sealed: Option<Vec<u8>> = db.query_row(
            "SELECT transcript FROM session_logs WHERE id=?",
            [id],
            |r| r.get(0),
        )?;
        sealed
            .map(|s| {
                self.encryption
                    .open_secret(db, s, domain(id, "output").as_bytes())
            })
            .transpose()
    }

    pub fn end_session_log(&self, id: i64, event: &str) -> Result<()> {
        self.finish_session_log(id, event, None)
    }

    // Commit the final output and close together. A late background checkpoint
    // cannot replace this snapshot once ended is set.
    pub fn finish_session_log(&self, id: i64, event: &str, output: Option<&str>) -> Result<()> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let sealed = output
            .map(|s| {
                self.encryption
                    .seal_secret(&tx, s, domain(id, "output").as_bytes())
            })
            .transpose()?;
        if tx.execute("UPDATE session_logs SET ended=max(created,unixepoch()),event=?,transcript=COALESCE(?,transcript) WHERE id=? AND ended IS NULL",params![event,sealed,id])? > 0 {
            self.prune_logs(&tx)?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn interrupt_open_logs(&self) -> Result<()> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        if tx.execute(
            "UPDATE session_logs SET event='Interrupted',ended=created WHERE ended IS NULL",
            [],
        )? > 0
        {
            self.prune_logs(&tx)?;
        }
        tx.commit()?;
        Ok(())
    }

    fn edit_info(&self, id: i64, edit: impl FnOnce(&mut LogInfo) -> Result<()>) -> Result<()> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let row = tx
            .query_row("SELECT metadata FROM session_logs WHERE id=?", [id], |r| {
                r.get::<_, Option<Vec<u8>>>(0)
            })
            .optional()?;
        let info = match row {
            None => anyhow::bail!("This log is no longer available."),
            Some(None) => LogInfo::default(),
            Some(Some(data)) => serde_json::from_str(&self.encryption.open_secret(
                &tx,
                data,
                domain(id, "info").as_bytes(),
            )?)?,
        };
        self.update_info(&tx, id, info, edit)?;
        tx.commit()?;
        Ok(())
    }

    pub(super) fn update_info(
        &self,
        db: &Connection,
        id: i64,
        mut info: LogInfo,
        edit: impl FnOnce(&mut LogInfo) -> Result<()>,
    ) -> Result<()> {
        let saved = info.saved;
        edit(&mut info)?;
        self.write_info(db, id, &info)?;
        if saved && !info.saved && info.scope.starts_with("mcp:") {
            self.prune_mcp_logs(db)?;
        }
        Ok(())
    }

    pub fn set_log_saved(&self, id: i64, saved: bool) -> Result<()> {
        self.edit_info(id, |info| {
            info.saved = saved;
            Ok(())
        })
    }

    pub fn set_log_comment(&self, id: i64, comment: &str) -> Result<()> {
        self.edit_info(id, |info| {
            ensure!(info.saved, "This log is no longer bookmarked.");
            info.comment = comment.to_owned();
            Ok(())
        })
    }

    pub fn record_connection_event(&self, kind: &str, event: &str) -> Result<()> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        tx.execute(
            "INSERT INTO session_logs(kind,event,ended) VALUES (?,?,unixepoch())",
            [kind, event],
        )?;
        tx.execute(
            "DELETE FROM session_logs WHERE id IN (
            SELECT id FROM session_logs WHERE metadata IS NULL ORDER BY id DESC LIMIT -1 OFFSET 1000
        )",
            [],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn connection_events(&self) -> Result<Vec<(i64, String, String)>> {
        let db = self.db()?;
        let mut stmt =
            db.prepare("SELECT created,kind,event FROM session_logs ORDER BY id DESC")?;
        Ok(stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn clear_connection_events(&self) -> Result<()> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        tx.execute("UPDATE mcp_state SET log_epoch=log_epoch+1", [])?;
        tx.execute("DELETE FROM session_logs", [])?;
        tx.commit()?;
        Ok(())
    }
}
