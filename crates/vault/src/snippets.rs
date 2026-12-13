use crate::Vault;
use anyhow::{Result, ensure};
use rusqlite::{Connection, params};
use terust_model::{HostId, SavedSnippet, SnippetPackage};

pub(super) fn validate(script: &str) -> Result<()> {
    ensure!(!script.trim().is_empty(), "Enter a script.");
    ensure!(
        !script
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\t'),
        "The script contains an unsupported control character."
    );
    Ok(())
}

pub(super) fn set_links(
    db: &Connection,
    id: i64,
    package: Option<i64>,
    targets: &[HostId],
) -> Result<()> {
    db.execute("DELETE FROM snippet_membership WHERE snippet=?", [id])?;
    if let Some(package) = package {
        db.execute("INSERT INTO snippet_membership VALUES(?,?)", [id, package])?;
    }
    db.execute("DELETE FROM snippet_targets WHERE snippet=?", [id])?;
    for host in targets {
        db.execute("INSERT INTO snippet_targets VALUES(?,?)", [id, host.0])?;
    }
    Ok(())
}

fn store(db: &Connection, id: Option<i64>, label: &str, script: &str) -> Result<i64> {
    let script = script.replace("\r\n", "\n");
    validate(&script)?;
    let label = label.trim();
    if let Some(id) = id {
        ensure!(
            db.execute(
                "UPDATE snippets SET label=?, script=? WHERE id=?",
                params![label, script, id]
            )? == 1,
            "This snippet no longer exists."
        );
        Ok(id)
    } else {
        db.execute(
            "INSERT INTO snippets(label,script) VALUES(?,?)",
            params![label, script],
        )?;
        Ok(db.last_insert_rowid())
    }
}

impl Vault {
    pub fn snippets(&self) -> Result<Vec<SavedSnippet>> {
        let db = self.db()?;
        let mut query = db.prepare(
            "SELECT s.id,s.label,s.script,m.package,t.host FROM snippets s
             LEFT JOIN snippet_membership m ON m.snippet=s.id
             LEFT JOIN snippet_targets t ON t.snippet=s.id
             ORDER BY s.id DESC,t.host",
        )?;
        let mut rows = query.query([])?;
        let mut items: Vec<SavedSnippet> = Vec::new();
        while let Some(r) = rows.next()? {
            let id = r.get(0)?;
            if items.last().is_none_or(|s| s.id != id) {
                items.push(SavedSnippet {
                    id,
                    label: r.get(1)?,
                    script: r.get(2)?,
                    package: r.get(3)?,
                    targets: Vec::new(),
                });
            }
            if let Some(host) = r.get::<_, Option<i64>>(4)? {
                items.last_mut().unwrap().targets.push(HostId(host));
            }
        }
        Ok(items)
    }

    pub fn snippet_packages(&self) -> Result<Vec<SnippetPackage>> {
        let db = self.db()?;
        let mut query = db.prepare("SELECT id,label FROM snippet_packages ORDER BY id DESC")?;
        Ok(query
            .query_map([], |r| {
                Ok(SnippetPackage {
                    id: r.get(0)?,
                    label: r.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn save_snippet_package(&self, id: Option<i64>, label: &str) -> Result<i64> {
        let label = label.trim();
        ensure!(!label.is_empty(), "Enter a package name.");
        let db = self.db()?;
        if let Some(id) = id {
            ensure!(
                db.execute(
                    "UPDATE snippet_packages SET label=? WHERE id=?",
                    params![label, id]
                )? == 1,
                "This package no longer exists."
            );
            Ok(id)
        } else {
            db.execute("INSERT INTO snippet_packages(label) VALUES(?)", [label])?;
            Ok(db.last_insert_rowid())
        }
    }

    pub fn save_snippet(&self, id: Option<i64>, label: &str, script: &str) -> Result<i64> {
        store(&*self.db()?, id, label, script)
    }

    pub fn save_snippet_details(
        &self,
        id: Option<i64>,
        label: &str,
        script: &str,
        package: Option<i64>,
        targets: &[HostId],
    ) -> Result<i64> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let id = store(&tx, id, label, script)?;
        set_links(&tx, id, package, targets)?;
        tx.commit()?;
        Ok(id)
    }

    pub fn remove_snippets(&self, snippets: &[i64], packages: &[i64]) -> Result<()> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        for id in snippets {
            tx.execute("DELETE FROM snippets WHERE id=?", [id])?;
        }
        for id in packages {
            ensure!(
                !tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM snippet_membership WHERE package=?)",
                    [id],
                    |row| row.get::<_, bool>(0)
                )?,
                "The package contents changed. Review them before removing it."
            );
            tx.execute("DELETE FROM snippet_packages WHERE id=?", [id])?;
        }
        tx.commit()?;
        Ok(())
    }
}
