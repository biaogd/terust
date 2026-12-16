//! User-initiated installation only. Never overwrite another server entry or
//! include parser diagnostics (which could contain unrelated secrets) in UI errors.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use toml_edit::{Item, Table, value};

mod codex;
mod transport;
pub use codex::{ClientPlan, ClientStatus};
pub use codex::{ClientPlan as CodexPlan, ClientStatus as CodexStatus};
pub use transport::Transport;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Codex,
    Cursor,
    Claude,
}
impl Format {
    pub fn path(self) -> Result<PathBuf> {
        let home = std::env::home_dir().context("Home folder unavailable")?;
        Ok(match self {
            Self::Codex => std::env::var_os("CODEX_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".codex"))
                .join("config.toml"),
            Self::Cursor => home.join(".cursor/mcp.json"),
            Self::Claude => std::env::var_os("CLAUDE_CONFIG_DIR")
                .map(PathBuf::from)
                .unwrap_or(home)
                .join(".claude.json"),
        })
    }
    pub fn configuration(self, token: &str) -> Result<String> {
        merge(
            self,
            "",
            &std::env::current_exe()?,
            token,
            std::env::var_os("TERUST_DATA_DIR")
                .map(PathBuf::from)
                .as_deref(),
        )
    }
    pub fn install(self, path: &Path, token: &str) -> Result<()> {
        let old = read(path)?;
        let new = merge(
            self,
            old.as_deref().unwrap_or_default(),
            &std::env::current_exe()?,
            token,
            std::env::var_os("TERUST_DATA_DIR")
                .map(PathBuf::from)
                .as_deref(),
        )?;
        write_checked(path, old.as_deref(), &new)
    }
}

fn write_checked(path: &Path, old: Option<&str>, new: &str) -> Result<()> {
    let parent = path.parent().context("Invalid configuration path")?;
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    builder.mode(0o700);
    builder.recursive(true).create(parent)?;
    #[cfg(windows)]
    let mut file =
        tempfile::Builder::new().make_in(parent, terust_platform::windows::private_file)?;
    #[cfg(unix)]
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    #[cfg(unix)]
    file.as_file()
        .set_permissions(fs::Permissions::from_mode(0o600))?;
    file.write_all(new.as_bytes())?;
    file.as_file().sync_all()?;
    ensure!(
        old == read(path)?.as_deref(),
        "Configuration changed. Please retry."
    );
    if old.is_some() {
        file.persist(path)?;
    } else {
        file.persist_noclobber(path)?;
    }
    Ok(())
}
fn read(path: &Path) -> Result<Option<String>> {
    match fs::symlink_metadata(path) {
        Ok(m) => {
            ensure!(
                m.is_file(),
                "Only regular configuration files are supported."
            );
            Ok(Some(fs::read_to_string(path)?))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
fn merge(format: Format, old: &str, exe: &Path, token: &str, dir: Option<&Path>) -> Result<String> {
    let command = exe.to_str().context("Invalid executable path")?;
    let mut env = vec![("TERUST_MCP_TOKEN", token)];
    if let Some(path) = dir {
        env.push((
            "TERUST_DATA_DIR",
            path.to_str().context("Invalid data folder")?,
        ));
    }
    let conflict = "An entry named terust already exists. Review it in the client first.";
    if format == Format::Codex {
        let mut doc = codex::parse(old)?;
        if !doc.contains_key("mcp_servers") {
            let mut parent = Table::new();
            parent.set_implicit(true);
            doc["mcp_servers"] = Item::Table(parent);
        }
        let servers = doc["mcp_servers"]
            .as_table_like_mut()
            .context("Expected a table for mcp_servers.")?;
        ensure!(!servers.contains_key("terust"), conflict);
        let mut entry = Table::new();
        entry["command"] = value(command);
        let mut args = toml_edit::Array::new();
        args.push("mcp");
        entry["args"] = value(args);
        let mut vars = Table::new();
        for (k, v) in env {
            vars[k] = value(v);
        }
        entry["env"] = Item::Table(vars);
        servers.insert("terust", Item::Table(entry));
        Ok(doc.to_string())
    } else {
        let mut doc: Value = if old.trim().is_empty() {
            json!({})
        } else {
            serde_json::from_str(old).map_err(|_| anyhow::anyhow!("Invalid client JSON."))?
        };
        let servers = doc
            .as_object_mut()
            .context("Expected a JSON object.")?
            .entry("mcpServers")
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .context("Invalid mcpServers object.")?;
        ensure!(!servers.contains_key("terust"), conflict);
        let vars = env
            .into_iter()
            .collect::<std::collections::BTreeMap<_, _>>();
        servers.insert(
            "terust".into(),
            json!({"type":"stdio","command":command,"args":["mcp"],"env":vars}),
        );
        Ok(serde_json::to_string_pretty(&doc)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use toml_edit::DocumentMut;
    #[cfg(windows)]
    #[test]
    fn installed_config_has_only_the_current_user_in_its_acl() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("配置 文件.json");
        fs::write(&path, "{}")?;
        Format::Cursor.install(&path, "test-only")?;
        let status = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", r#"
                $ErrorActionPreference = 'Stop'
                $acl = Get-Acl -LiteralPath $env:TERUST_TEST_CONFIG
                $rules = $acl.GetAccessRules($true, $true, [System.Security.Principal.SecurityIdentifier])
                $sid = [System.Security.Principal.WindowsIdentity]::GetCurrent().User
                if (!$acl.AreAccessRulesProtected -or $rules.Count -ne 1 -or
                    $rules[0].IsInherited -or $rules[0].IdentityReference.Value -ne $sid.Value) { exit 1 }
            "#])
            .env("TERUST_TEST_CONFIG", &path)
            .status()?;
        assert!(status.success());
        Ok(())
    }

    #[test]
    fn client_configs_merge_and_never_clobber() -> Result<()> {
        let dir = tempfile::tempdir()?;
        for format in [Format::Codex, Format::Claude, Format::Cursor] {
            let path = dir.path().join(format!("{}", format as u8));
            let old = if format == Format::Codex {
                "# original\n[mcp_servers.other]\ncommand = 'other'\n"
            } else {
                r#"{"unrelated":true,"mcpServers":{"other":{"command":"other"}}}"#
            };
            fs::write(&path, old)?;
            format.install(&path, "temporary-test-value")?;
            let text = fs::read_to_string(&path)?;
            assert!(text.contains("other") && text.contains("TERUST_MCP_TOKEN"));
            if format == Format::Codex {
                assert!(text.contains("# original"));
                assert_eq!(
                    text.parse::<DocumentMut>()?["mcp_servers"]["terust"]["args"]
                        .as_array()
                        .unwrap()
                        .len(),
                    1
                );
            } else {
                assert_eq!(serde_json::from_str::<Value>(&text)?["unrelated"], true);
            }
            #[cfg(unix)]
            assert_eq!(fs::metadata(&path)?.permissions().mode() & 0o777, 0o600);
            assert!(format.install(&path, "conflict").is_err());
            assert_eq!(text, fs::read_to_string(&path)?);
        }
        Ok(())
    }
}
