use crate::Vault;
use anyhow::Result;
use rusqlite::{Connection, params};
use std::collections::HashMap;
use terust_model::HostId;

pub(super) fn replace_tags(db: &Connection, host: HostId, tags: &[String]) -> Result<()> {
    db.execute("DELETE FROM host_tags WHERE host_id=?1", [host.0])?;
    for tag in tags
        .iter()
        .map(|tag| tag.trim())
        .filter(|tag| !tag.is_empty())
    {
        db.execute("INSERT OR IGNORE INTO tags(name) VALUES(?1)", [tag])?;
        db.execute(
            "INSERT OR IGNORE INTO host_tags(host_id,tag) SELECT ?1,name FROM tags WHERE name=?2",
            params![host.0, tag],
        )?;
    }
    Ok(())
}

impl Vault {
    pub fn tags(&self) -> Result<Vec<String>> {
        let db = self.db()?;
        let mut query = db.prepare("SELECT name FROM tags ORDER BY name")?;
        Ok(query
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn host_tags(&self) -> Result<HashMap<HostId, Vec<String>>> {
        let db = self.db()?;
        let mut query = db.prepare("SELECT host_id,tag FROM host_tags ORDER BY tag")?;
        let rows = query.query_map([], |row| {
            Ok((HostId(row.get(0)?), row.get::<_, String>(1)?))
        })?;
        let mut tags = HashMap::<HostId, Vec<String>>::new();
        for row in rows {
            let (host, name) = row?;
            tags.entry(host).or_default().push(name);
        }
        Ok(tags)
    }
}
