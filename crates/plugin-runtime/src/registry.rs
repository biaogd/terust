//! A separate local database. Installation commits the reviewed bytes and
//! manifest together. A running window never resolves its package by name.
#[cfg(test)]
mod tests;
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use semver::Version;
use std::{fs, io::Read, path::Path};
use terust_plugin_protocol::{
    ABI,
    host::{Op, PERMISSIONS, Reply, TerminalOptions},
};
use toml_edit::DocumentMut;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub abi: u32,
    pub javascript: bool,
    pub id: String,
    pub name: String,
    pub version: Version,
    pub permissions: Vec<String>,
    pub toolbar: bool,
    pub titlebar_actions: bool,
    pub icon: Option<String>,
    commands: Option<Rules>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Rules {
    reuse: Vec<String>,
    click: Vec<String>,
}

fn printable(command: &str) -> bool {
    !command.trim().is_empty()
        && command.len() <= 1024
        && command.bytes().all(|c| c == b' ' || c.is_ascii_graphic())
}

fn matches_command(pattern: &str, command: &str) -> bool {
    if let Some((prefix, suffix)) = pattern.split_once("{hex}") {
        command
            .strip_prefix(prefix)
            .and_then(|s| s.strip_suffix(suffix))
            .is_some_and(|s| {
                (1..=128).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_hexdigit())
            })
    } else {
        command == pattern
    }
}

impl Manifest {
    pub fn review_terminal(&self, options: &TerminalOptions, pressed: bool) -> Result<()> {
        ensure!(
            self.permissions.iter().any(|p| p == "terminal.open"),
            "Permission denied: terminal.open"
        );
        ensure!(pressed, "Opening a terminal requires a click");
        ensure!(
            !options.title.trim().is_empty()
                && options.title.len() <= 96
                && options
                    .title
                    .chars()
                    .all(|c| c.is_alphanumeric() || " -_.:@/·".contains(c)),
            "Invalid terminal title"
        );
        self.review(&options.command, true)
    }

    /// The manifest is the entire command boundary, including for older packages.
    pub fn review(&self, command: &str, pressed: bool) -> Result<()> {
        ensure!(
            printable(command),
            "Expected a single printable SSH command of at most 1024 bytes"
        );
        let rules = self
            .commands
            .as_ref()
            .context("SSH requires a [commands] declaration")?;
        if rules.click.iter().any(|p| matches_command(p, command)) {
            ensure!(pressed, "A click is required");
            return Ok(());
        }
        ensure!(
            rules.reuse.iter().any(|p| matches_command(p, command)),
            "Command outside declared scope"
        );
        Ok(())
    }

    pub fn parse(src: &str) -> Result<Self> {
        ensure!(src.len() <= 8192, "Manifest too large");
        let doc = src.parse::<DocumentMut>()?;
        let abi = doc
            .get("abi")
            .and_then(|v| v.as_integer())
            .and_then(|v| u32::try_from(v).ok())
            .unwrap_or_default();
        ensure!(
            doc.iter().all(|(key, _)| matches!(
                key,
                "id" | "name"
                    | "version"
                    | "permissions"
                    | "abi"
                    | "toolbar"
                    | "titlebar_actions"
                    | "icon"
                    | "commands"
                    | "runtime"
            )) && (ABI..=terust_plugin_protocol::LATEST_ABI).contains(&abi),
            "Unsupported plugin ABI or manifest fields"
        );
        let field = |key: &str| {
            doc.get(key)
                .and_then(|v| v.as_str())
                .with_context(|| format!("Missing {key}"))
        };
        let javascript = match doc.get("runtime").map(|_| field("runtime")).transpose()? {
            None | Some("wasm") => false,
            Some("javascript") if matches!(abi, 8 | 9) => true,
            _ => anyhow::bail!("Expected wasm or javascript (ABI 8 or 9)"),
        };
        let id = field("id")?;
        ensure!(
            (1..=48).contains(&id.len())
                && id.starts_with(|c: char| c.is_ascii_lowercase())
                && id
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-'),
            "Invalid plugin id"
        );
        let name = field("name")?;
        ensure!(
            !name.trim().is_empty()
                && name.len() <= 64
                && name
                    .chars()
                    .all(|c| c.is_alphanumeric() || " _-.".contains(c)),
            "Invalid plugin name"
        );
        let version = Version::parse(field("version")?)?;
        ensure!(version.to_string().len() <= 48, "Version too long");
        let mut permissions = Vec::new();
        for p in doc
            .get("permissions")
            .and_then(|v| v.as_array())
            .context("Expected permissions array")?
        {
            let p = p.as_str().context("Invalid permission")?;
            ensure!(
                p != "terminal.open" || abi >= 7,
                "terminal.open requires ABI 7"
            );
            ensure!(
                PERMISSIONS.contains(&p) && !permissions.iter().any(|s| s == p),
                "Unknown or duplicate permission: {p}"
            );
            permissions.push(p.to_string());
        }
        let toolbar = doc
            .get("toolbar")
            .map(|v| v.as_bool().context("Expected boolean toolbar"))
            .transpose()?
            .unwrap_or(false);
        let titlebar_actions = doc
            .get("titlebar_actions")
            .map(|v| v.as_bool().context("Expected boolean titlebar_actions"))
            .transpose()?
            .unwrap_or(false);
        let icon = doc
            .get("icon")
            .map(|v| v.as_str().context("Invalid icon"))
            .transpose()?;
        if let Some(icon) = icon {
            ensure!(
                icon.strip_prefix("path:").map_or_else(
                    || (1..=64).contains(&icon.len())
                        && icon.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'),
                    terust_plugin_protocol::ui::valid_icon_path
                ),
                "Invalid icon name"
            );
        }
        let commands = if let Some(table) = doc.get("commands") {
            ensure!(
                permissions
                    .iter()
                    .any(|p| matches!(p.as_str(), "ssh.exec" | "ssh.stream" | "terminal.open")),
                "Commands require SSH permissions"
            );
            let table = table.as_table().context("Expected commands table")?;
            ensure!(
                table.iter().all(|(k, _)| matches!(k, "reuse" | "click")),
                "Unknown command rule"
            );
            let patterns = |key: &str| -> Result<Vec<String>> {
                let Some(value) = table.get(key) else {
                    return Ok(vec![]);
                };
                value
                    .as_array()
                    .context("Expected an array of command templates")?
                    .iter()
                    .map(|v| {
                        let pattern = v.as_str().context("Invalid command template")?;
                        ensure!(
                            printable(pattern) && pattern.matches("{hex}").count() <= 1,
                            "Invalid command template"
                        );
                        Ok(pattern.to_string())
                    })
                    .collect()
            };
            let rules = Rules {
                reuse: patterns("reuse")?,
                click: patterns("click")?,
            };
            ensure!(
                (1..=64).contains(&(rules.reuse.len() + rules.click.len())),
                "Expected 1 to 64 command templates"
            );
            Some(rules)
        } else {
            None
        };
        Ok(Self {
            abi,
            javascript,
            toolbar,
            titlebar_actions,
            icon: icon.map(str::to_owned),
            commands,
            id: id.into(),
            name: name.into(),
            version,
            permissions,
        })
    }
    pub fn allows(&self, op: &Op) -> bool {
        op.permission()
            .is_none_or(|p| self.permissions.iter().any(|s| s == p))
    }
}

pub struct Package {
    info: Manifest,
    source: String,
    payload: Vec<u8>,
}
impl Package {
    pub fn read(dir: &Path) -> Result<Self> {
        fn read(path: &Path, limit: u64) -> Result<Vec<u8>> {
            ensure!(path.symlink_metadata()?.is_file(), "Expected regular file");
            let mut buf = vec![];
            fs::File::open(path)?
                .take(limit + 1)
                .read_to_end(&mut buf)?;
            ensure!(buf.len() as u64 <= limit, "Package file too large");
            Ok(buf)
        }
        let source =
            String::from_utf8(read(&dir.join("plugin.toml"), 8192).context("Read plugin.toml")?)?;
        let info = Manifest::parse(&source)?;
        let (file, limit) = if info.javascript {
            ("plugin.js", 1024 * 1024)
        } else {
            ("plugin.wasm", 4 * 1024 * 1024)
        };
        let payload = read(&dir.join(file), limit).with_context(|| format!("Read {file}"))?;
        super::Guest::from_package(&info, &payload, true)?;
        Ok(Self {
            info,
            source,
            payload,
        })
    }
    pub fn manifest(&self) -> &Manifest {
        &self.info
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub info: Manifest,
    pub generation: i64,
    pub enabled: bool,
}

/// Only the trusted release bundle can declare a previous ID.
#[cfg(feature = "quickjs")]
#[derive(Clone, serde::Deserialize)]
pub struct BundledPlugin {
    pub manifest: String,
    pub script: String,
    pub previous_id: Option<String>,
}

pub struct Registry(Connection);
impl Registry {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.execute_batch("PRAGMA foreign_keys=ON;
            CREATE TABLE IF NOT EXISTS plugins(
            generation INTEGER PRIMARY KEY AUTOINCREMENT, id TEXT UNIQUE NOT NULL,
            manifest TEXT NOT NULL, wasm BLOB, enabled INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS kv(plugin TEXT NOT NULL, key TEXT NOT NULL, value TEXT NOT NULL, PRIMARY KEY(plugin,key));")?;
        // Older hosts registered built-in placeholders without any module.
        // Remove only those rows. Keep locally installed modules and their data.
        db.execute_batch(
            "BEGIN IMMEDIATE;
            DELETE FROM kv WHERE plugin IN (SELECT id FROM plugins WHERE wasm IS NULL);
            DELETE FROM plugins WHERE wasm IS NULL;
            COMMIT;",
        )?;
        Ok(Self(db))
    }
    pub fn list(&self) -> Result<Vec<Installed>> {
        let mut stmt = self
            .0
            .prepare("SELECT generation,manifest,enabled FROM plugins ORDER BY id")?;
        let mut rows = stmt.query([])?;
        let mut result = vec![];
        while let Some(row) = rows.next()? {
            result.push(Installed {
                generation: row.get(0)?,
                info: Manifest::parse(&row.get::<_, String>(1)?)?,
                enabled: row.get(2)?,
            });
        }
        Ok(result)
    }
    /// Seed each bundled package once. Only a generation installed by this
    /// method may be upgraded. Uninstall leaves the marker behind, and a
    /// manual install gets a different AUTOINCREMENT generation.
    #[cfg(feature = "quickjs")]
    pub fn sync_bundled(&mut self, packages: &[BundledPlugin]) -> Result<()> {
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS bundled_plugins(
                id TEXT PRIMARY KEY NOT NULL, generation INTEGER);",
        )?;
        let installed = |id: &str| -> rusqlite::Result<Option<(String, bool, bool)>> {
            tx.query_row(
                "SELECT p.manifest,p.enabled,p.generation IS b.generation
                 FROM plugins p LEFT JOIN bundled_plugins b USING(id) WHERE p.id=?",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
        };
        for package in packages {
            let source = &package.manifest;
            let script = &package.script;
            let info = Manifest::parse(source)?;
            ensure!(info.javascript, "Expected a JavaScript plugin");
            let id = &info.id;
            let first =
                tx.execute("INSERT OR IGNORE INTO bundled_plugins(id) VALUES(?)", [id])? == 1;
            let mut current = installed(id)?;
            let mut prior_id = id;
            if first
                && current.is_none()
                && let Some(old) = &package.previous_id
            {
                current = installed(old)?;
                if current.is_none()
                    && tx
                        .prepare("SELECT 1 FROM bundled_plugins WHERE id=?")?
                        .exists([old])?
                {
                    continue; // Uninstalled under the previous ID.
                }
                prior_id = old;
            }
            let enabled = match current {
                None if first => true,
                Some((previous, enabled, true)) => {
                    let version = Manifest::parse(&previous)?.version;
                    let order = info.version.cmp_precedence(&version);
                    if order.is_lt() || (order.is_eq() && prior_id == id) {
                        continue;
                    }
                    if prior_id != id {
                        // Keep the old marker to prevent duplicates on downgrade.
                        tx.execute("DELETE FROM plugins WHERE id=?", [prior_id])?;
                        tx.execute("UPDATE kv SET plugin=? WHERE plugin=?", [id, prior_id])?;
                    }
                    enabled
                }
                _ => continue,
            };
            super::Guest::from_package(&info, script.as_bytes(), true)?;
            tx.execute(
                "INSERT OR REPLACE INTO plugins(id,manifest,wasm,enabled) VALUES(?,?,?,?)",
                params![id, source, script.as_bytes(), enabled],
            )?;
            tx.execute(
                "UPDATE bundled_plugins SET generation=? WHERE id=?",
                params![tx.last_insert_rowid(), id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
    pub fn install(&mut self, p: Package) -> Result<()> {
        let tx = self.0.transaction()?;
        let id = &p.info.id;
        let old: Option<(String, bool)> = tx
            .query_row(
                "SELECT manifest,enabled FROM plugins WHERE id=?",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let mut enabled = true;
        if let Some((source, state)) = old {
            ensure!(
                p.info
                    .version
                    .cmp_precedence(&Manifest::parse(&source)?.version)
                    .is_gt(),
                "Install a newer version"
            );
            enabled = state;
        }
        // Keep the original blob column for compatibility. The reviewed
        // manifest selects the interpreter, never the payload's contents.
        tx.execute(
            "INSERT OR REPLACE INTO plugins(id,manifest,wasm,enabled) VALUES(?,?,?,?)",
            params![id, p.source, p.payload, enabled],
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn set_enabled(&self, p: &Installed, enabled: bool) -> Result<()> {
        ensure!(
            self.0.execute(
                "UPDATE plugins SET enabled=? WHERE generation=? AND enabled=?",
                params![enabled, p.generation, p.enabled]
            )? == 1,
            "Plugin changed"
        );
        Ok(())
    }
    pub fn uninstall(&mut self, p: &Installed) -> Result<()> {
        let tx = self.0.transaction()?;
        ensure!(
            tx.execute(
                "DELETE FROM plugins WHERE generation=? AND id=?",
                params![p.generation, p.info.id]
            )? == 1,
            "Cannot remove stale plugin"
        );
        tx.execute("DELETE FROM kv WHERE plugin=?", [&p.info.id])?;
        tx.commit()?;
        Ok(())
    }
    pub fn module(&self, p: &Installed) -> Result<Vec<u8>> {
        Ok(self.0.query_row(
            "SELECT wasm FROM plugins WHERE generation=? AND enabled AND id=?",
            params![p.generation, p.info.id],
            |r| r.get(0),
        )?)
    }
    pub fn storage(&mut self, p: &Installed, op: &Op) -> Result<Reply> {
        let key = match op {
            Op::Get(k) | Op::Put(k, _) | Op::Delete(k) => k,
            _ => anyhow::bail!("Not a storage request"),
        };
        ensure!(
            p.info.allows(op) && (1..=128).contains(&key.len()),
            "Storage denied or invalid key"
        );
        let tx = self.0.transaction()?;
        let id = &p.info.id;
        tx.query_row(
            "SELECT 1 FROM plugins WHERE generation=? AND enabled AND id=?",
            params![p.generation, id],
            |_| Ok(()),
        )?;
        match op {
            Op::Get(_) => {
                return Ok(Reply::Value(
                    tx.query_row(
                        "SELECT value FROM kv WHERE plugin=? AND key=?",
                        params![id, key],
                        |r| r.get(0),
                    )
                    .optional()?,
                ));
            }
            Op::Put(_, v) => {
                ensure!(v.len() <= 65536, "Value exceeds 64 KiB");
                tx.execute(
                    "INSERT OR REPLACE INTO kv VALUES(?,?,?)",
                    params![id, key, v],
                )?;
                let ok:bool=tx.query_row("SELECT count(*)<=256 AND sum(length(CAST(value AS BLOB)))<=1048576 FROM kv WHERE plugin=?",[id],|r|r.get(0))?;
                ensure!(ok, "Plugin storage quota exceeded");
            }
            _ => {
                tx.execute("DELETE FROM kv WHERE plugin=? AND key=?", params![id, key])?;
            }
        }
        tx.commit()?;
        Ok(Reply::Done)
    }
}
