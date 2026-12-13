use super::*;
use crate::SessionLog;

pub enum LogAction<'a> {
    Read,
    Bookmark(bool),
    Comment(&'a str),
}

const PAGE_SIZE: usize = 100;

impl Vault {
    // Check the live grant and the audit link in the same snapshot as the
    // read or edit. The activity feed is bounded independently of bookmarks.
    fn grant_logs(
        &self,
        db: &Connection,
        client: i64,
        grant: &Grant,
        id: Option<i64>,
        cursor: i64,
    ) -> Result<Vec<SessionLog>> {
        ensure!(grant.policy.logs, "logs_not_authorized");
        ensure!(
            Self::read_grants(db, client, Some(grant.id))?.contains(grant),
            "log_not_authorized"
        );
        let range = if id.is_some() {
            "s.id = ?4"
        } else {
            "s.id <= ?4"
        };
        let mut stmt = db.prepare(&format!(
            "SELECT s.id,s.created,s.ended,s.kind,s.event,s.metadata FROM session_logs s
             WHERE {range} AND s.kind='MCP' AND EXISTS (
                SELECT 1 FROM mcp_audit a WHERE a.log=s.id AND a.client=?1 AND a.host=?2 AND a.grant_id=?3
             ) ORDER BY s.id DESC LIMIT ?5"
        ))?;
        let upper = id.unwrap_or(if cursor == 0 { i64::MAX } else { cursor - 1 });
        let rows = stmt.query(params![
            client,
            grant.host.id.0,
            grant.id,
            upper,
            PAGE_SIZE as i64 + 1
        ])?;
        let logs = self.decode_logs(db, rows)?;
        let scope = format!("mcp:{}", grant.id);
        ensure!(
            logs.iter().all(|log| log.info.scope == scope),
            "log_not_authorized"
        );
        Ok(logs)
    }

    pub fn mcp_logs(
        &self,
        client: i64,
        grant: &Grant,
        cursor: i64,
    ) -> Result<(Vec<SessionLog>, Option<i64>)> {
        ensure!(cursor >= 0, "invalid_arguments");
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let mut logs = self.grant_logs(&tx, client, grant, None, cursor)?;
        let next = (logs.len() > PAGE_SIZE).then(|| logs[PAGE_SIZE - 1].id);
        logs.truncate(PAGE_SIZE);
        Ok((logs, next))
    }

    pub fn mcp_log(
        &self,
        client: i64,
        grant: &Grant,
        id: i64,
        action: LogAction<'_>,
    ) -> Result<Option<Zeroizing<String>>> {
        let mut db = self.db()?;
        let behavior = match action {
            LogAction::Read => TransactionBehavior::Deferred,
            _ => TransactionBehavior::Immediate,
        };
        let tx = db.transaction_with_behavior(behavior)?;
        let log = self
            .grant_logs(&tx, client, grant, Some(id), 0)?
            .pop()
            .context("log_not_authorized")?;
        match action {
            LogAction::Read => return self.read_output(&tx, id),
            LogAction::Bookmark(saved) => self.update_info(&tx, id, log.info, |info| {
                info.saved = saved;
                Ok(())
            })?,
            LogAction::Comment(comment) => self.update_info(&tx, id, log.info, |info| {
                ensure!(info.saved, "This log is no longer bookmarked.");
                info.comment = comment.to_owned();
                Ok(())
            })?,
        }
        tx.commit()?;
        Ok(None)
    }
}
