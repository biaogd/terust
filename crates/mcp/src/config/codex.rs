use super::{Format, Transport, merge, read, transport, write_checked};
use anyhow::{Context, Result, ensure};
use std::path::{Path, PathBuf};
use terust_vault::{Vault, mcp::Client};
use toml_edit::{DocumentMut, Item, TableLike, value};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientStatus {
    Missing,
    Ready,
    Stale(Vec<&'static str>),
    OtherClient,
}

// Only hold the configuration while confirming a write. Never log this value.
pub struct ClientPlan {
    format: Format,
    transport: Transport,
    path: PathBuf,
    client: Option<Client>,
    enabled: bool,
    old: Option<String>,
    status: ClientStatus,
}
#[cfg(test)]
use ClientPlan as CodexPlan;
use ClientStatus as CodexStatus;

pub(super) fn parse(text: &str) -> Result<DocumentMut> {
    text.parse()
        .map_err(|_| anyhow::anyhow!("Invalid Codex TOML. Check config.toml before retrying."))
}

fn data_dir() -> Option<PathBuf> {
    std::env::var_os("TERUST_DATA_DIR").map(PathBuf::from)
}

impl ClientPlan {
    pub fn inspect(path: &Path, vault: &Vault, client: &Client) -> Result<Self> {
        ensure!(vault.mcp_enabled()?, "MCP is disabled.");
        Self::prepare(Format::Codex, path, vault, Some(client))
    }

    /// Prefer the identity already bound to Codex, including custom names.
    pub fn automatic(path: &Path, vault: &Vault) -> Result<Self> {
        Self::prepare(Format::Codex, path, vault, None)
    }

    pub fn prepare(
        format: Format,
        path: &Path,
        vault: &Vault,
        explicit: Option<&Client>,
    ) -> Result<Self> {
        let old = read(path)?;
        let mut owner = None;
        let (transport, mut status) = transport::inspect(
            format,
            old.as_deref().unwrap_or_default(),
            &std::env::current_exe()?,
            data_dir().as_deref(),
            |token| {
                owner = vault.mcp_config_owner(token)?;
                Ok(owner.is_some())
            },
        )?;
        let client = if let Some(c) = explicit {
            if owner.as_ref().is_some_and(|bound| bound != c) {
                status = CodexStatus::OtherClient;
            }
            Some(c.clone())
        } else if owner.is_some() {
            owner
        } else {
            let mut matches = vault
                .mcp_clients()?
                .into_iter()
                .filter(|c| c.label.eq_ignore_ascii_case(format.label()));
            let first = matches.next();
            ensure!(
                matches.next().is_none(),
                "Multiple matching clients. Choose a client first."
            );
            first
        };
        Ok(Self {
            format,
            transport,
            path: path.into(),
            client,
            enabled: vault.mcp_enabled()?,
            old,
            status,
        })
    }

    pub fn client(&self) -> Option<&Client> {
        self.client.as_ref()
    }

    pub fn status(&self) -> &CodexStatus {
        &self.status
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn apply(self, vault: &Vault) -> Result<Client> {
        let mode = self.transport;
        self.apply_as(vault, mode)
    }
    pub fn transport(&self) -> Transport {
        self.transport
    }
    pub fn apply_as(self, vault: &Vault, mode: Transport) -> Result<Client> {
        ensure!(
            mode != Transport::Http || vault.mcp_http_enabled()?,
            "Enable local HTTP first."
        );
        ensure!(
            self.status != CodexStatus::OtherClient,
            "This agent is linked to another client."
        );
        ensure!(
            read(&self.path)? == self.old,
            "Configuration changed. Please retry."
        );
        if self.status == CodexStatus::Ready && self.enabled && self.transport == mode {
            let current = Self::prepare(self.format, &self.path, vault, None)?;
            ensure!(
                current.enabled
                    && current.status == CodexStatus::Ready
                    && current.client == self.client,
                "MCP settings changed. Check again."
            );
            return self.client.context("Client unavailable.");
        }
        let exe = std::env::current_exe()?;
        let dir = data_dir();
        let old = self.old.as_deref().unwrap_or_default();
        vault.configure_mcp_client(
            self.client.as_ref(),
            self.format.label(),
            self.enabled,
            |token| {
                let new = if self.status == CodexStatus::Ready && self.transport == mode {
                    old.to_owned()
                } else if self.format != Format::Codex
                    || mode == Transport::Http
                    || self.transport == Transport::Http
                {
                    transport::render(self.format, mode, old, token)?
                } else {
                    match self.status {
                        CodexStatus::Missing => {
                            merge(Format::Codex, old, &exe, token, dir.as_deref())?
                        }
                        CodexStatus::Stale(_) => repair(old, &exe, token, dir.as_deref())?,
                        CodexStatus::Ready => old.to_owned(),
                        CodexStatus::OtherClient => unreachable!(),
                    }
                };
                ensure!(
                    transport::inspect(self.format, &new, &exe, dir.as_deref(), |configured| Ok(
                        configured == token
                    ))? == (mode, CodexStatus::Ready),
                    "Could not verify the updated configuration."
                );
                if new != old {
                    write_checked(&self.path, self.old.as_deref(), &new)?;
                }
                Ok(())
            },
        )
    }
}

const CONFLICT: &str = "Another server uses the name terust in Codex. Review config.toml.";
const TOKEN: &str = "TERUST_MCP_TOKEN";
const DATA: &str = "TERUST_DATA_DIR";

pub(super) fn check(
    text: &str,
    exe: &Path,
    dir: Option<&Path>,
    token_matches: impl FnOnce(&str) -> Result<bool>,
) -> Result<CodexStatus> {
    let doc = parse(text)?;
    let Some(servers) = doc.get("mcp_servers") else {
        return Ok(CodexStatus::Missing);
    };
    let Some(item) = servers
        .as_table_like()
        .context("Expected a table for mcp_servers.")?
        .get("terust")
    else {
        return Ok(CodexStatus::Missing);
    };
    let entry = item.as_table_like().context(CONFLICT)?;
    let env = entry
        .get("env")
        .map(|v| {
            v.as_table_like()
                .context("Invalid Codex environment table.")
        })
        .transpose()?;
    let var = |name| env.and_then(|t| t.get(name));
    let command = entry
        .get("command")
        .and_then(Item::as_str)
        .unwrap_or_default();
    let expected = exe.to_str().context("Invalid executable path")?;
    let token = var(TOKEN).and_then(Item::as_str).unwrap_or_default();
    let terust_binary = Path::new(command).file_name().is_some_and(|n| {
        n.eq_ignore_ascii_case("terust") || (cfg!(windows) && n.eq_ignore_ascii_case("terust.exe"))
    });
    ensure!(
        !entry.contains_key("url")
            && (command == expected || terust_binary || var(TOKEN).is_some()),
        CONFLICT
    );
    let mut issues = vec![];
    if command != expected {
        issues.push("app path")
    }
    if !entry
        .get("args")
        .and_then(Item::as_array)
        .is_some_and(|a| a.len() == 1 && a.get(0).and_then(|v| v.as_str()) == Some("mcp"))
    {
        issues.push("arguments")
    }
    if entry
        .get("enabled")
        .is_some_and(|v| v.as_bool() != Some(true))
    {
        issues.push("server disabled")
    }
    if var(DATA).map(Item::as_str) != dir.map(Path::to_str) {
        issues.push("data folder")
    }
    if !token_matches(token)? {
        issues.push("client token");
    }
    Ok(if issues.is_empty() {
        CodexStatus::Ready
    } else {
        CodexStatus::Stale(issues)
    })
}

fn replace(table: &mut dyn TableLike, key: &str, mut new: Item) {
    if let Some(old) = table.get_mut(key) {
        if let (Some(before), Some(after)) = (old.as_value(), new.as_value_mut()) {
            *after.decor_mut() = before.decor().clone();
        }
        *old = new;
    } else {
        table.insert(key, new);
    }
}

fn repair(text: &str, exe: &Path, token: &str, dir: Option<&Path>) -> Result<String> {
    let mut doc = parse(text)?;
    let entry = doc["mcp_servers"]["terust"]
        .as_table_like_mut()
        .context(CONFLICT)?;
    replace(
        entry,
        "command",
        value(exe.to_str().context("Invalid executable path")?),
    );
    let mut args = toml_edit::Array::new();
    args.push("mcp");
    replace(entry, "args", value(args));
    if entry.contains_key("enabled") {
        replace(entry, "enabled", value(true));
    }
    if !entry.contains_key("env") {
        entry.insert("env", value(toml_edit::InlineTable::new()));
    }
    let vars = entry
        .get_mut("env")
        .and_then(Item::as_table_like_mut)
        .context("Invalid Codex environment table.")?;
    replace(vars, TOKEN, value(token));
    if let Some(dir) = dir {
        replace(
            vars,
            DATA,
            value(dir.to_str().context("Invalid data folder")?),
        );
    } else {
        vars.remove(DATA);
    }
    Ok(doc.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[cfg(unix)]
    use std::os::unix::fs::{PermissionsExt, symlink};

    fn setup() -> Result<(Vault, Client)> {
        let vault = Vault::open(Path::new(":memory:"))?;
        vault.enable_mcp(true)?;
        let client = vault.add_mcp_client("Codex")?;
        Ok((vault, client))
    }

    #[test]
    fn automatic_setup_is_idempotent_and_reuses_a_disabled_binding() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("codex/config.toml");
        let v = Vault::open(Path::new(":memory:"))?;
        let first = CodexPlan::automatic(&path, &v)?;
        let duplicate = CodexPlan::automatic(&path, &v)?;
        assert!(!v.mcp_enabled()?);
        let client = first.apply(&v)?;
        assert!(duplicate.apply(&v).is_err());
        let original = fs::read(&path)?;
        let token = v.mcp_token(&client)?;
        assert_eq!(v.authenticate_mcp(&token)?, client);
        assert_eq!(CodexPlan::automatic(&path, &v)?.apply(&v)?, client);
        v.enable_mcp(false)?;
        assert!(v.authenticate_mcp(&token).is_err());
        let plan = CodexPlan::automatic(&path, &v)?;
        assert_eq!(plan.client(), Some(&client));
        assert_eq!(plan.status(), &CodexStatus::Ready);
        plan.apply(&v)?;
        assert_eq!(v.authenticate_mcp(&token)?, client);
        assert!(v.mcp_grants(client.id)?.is_empty());
        assert_eq!(v.mcp_clients()?, vec![client]);
        assert!(fs::read(path)? == original);
        Ok(())
    }

    #[test]
    fn automatic_setup_prefers_a_real_binding_over_the_label() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("config.toml");
        let (v, c) = setup()?;
        assert_eq!(CodexPlan::automatic(&path, &v)?.client(), Some(&c));
        let linked = v.add_mcp_client("Work laptop")?;
        CodexPlan::inspect(&path, &v, &linked)?.apply(&v)?;
        assert_eq!(CodexPlan::automatic(&path, &v)?.apply(&v)?, linked);
        assert_eq!(v.mcp_clients()?.len(), 2);
        Ok(())
    }

    #[test]
    fn failed_install_leaves_no_new_identity_or_enabled_service() -> Result<()> {
        let v = Vault::open(Path::new(":memory:"))?;
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("config.toml");
        let pending = CodexPlan::automatic(&path, &v)?;
        fs::write(&path, "# user edit")?;
        assert!(pending.apply(&v).is_err());
        assert_eq!(fs::read_to_string(&path)?, "# user edit");
        assert!(
            v.configure_mcp_client(None, "Codex", false, |_| anyhow::bail!("Cannot save"))
                .is_err()
        );
        assert!(v.mcp_clients()?.is_empty());
        assert!(!v.mcp_enabled()?);
        fs::write(
            &path,
            "[mcp_servers.terust]\ncommand='/old/Terust'\nargs=['mcp']\nenv={TERUST_MCP_TOKEN='old'}\n",
        )?;
        let repair = CodexPlan::automatic(&path, &v)?;
        assert!(matches!(repair.status(), CodexStatus::Stale(_)));
        let c = repair.apply(&v)?;
        assert_eq!(CodexPlan::automatic(&path, &v)?.client(), Some(&c));
        assert_eq!(
            CodexPlan::automatic(&path, &v)?.status(),
            &CodexStatus::Ready
        );
        Ok(())
    }

    #[test]
    fn reinstall_repairs_only_terust_and_keeps_comments_and_custom_fields() -> Result<()> {
        let (v, c) = setup()?;
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("config.toml");
        let other = "# keep me\n[mcp_servers.other]\ncommand = 'other'\n";
        fs::write(
            &path,
            format!(
                "{other}\n[mcp_servers.terust]\ncommand = '/old/Terust' # app\nargs = ['bad']\nenabled = false\nstartup_timeout_sec = 30\n[mcp_servers.terust.env]\nTERUST_MCP_TOKEN = 'expired'\nTERUST_DATA_DIR = '/old'\nEXTRA = 'keep'\n"
            ),
        )?;
        let plan = CodexPlan::inspect(&path, &v, &c)?;
        let CodexStatus::Stale(issues) = plan.status() else {
            panic!("expected stale settings")
        };
        assert!(
            issues.contains(&"app path")
                && issues.contains(&"client token")
                && issues.contains(&"server disabled")
                && issues.contains(&"arguments")
        );
        plan.apply(&v)?;
        let text = fs::read_to_string(&path)?;
        assert!(text.starts_with(other) && text.contains("# app") && !text.contains("expired"));
        let doc = parse(&text)?;
        let entry = &doc["mcp_servers"]["terust"];
        assert_eq!(entry["startup_timeout_sec"].as_integer(), Some(30));
        assert_eq!(entry["env"]["EXTRA"].as_str(), Some("keep"));
        assert_eq!(
            entry["env"].get(DATA).and_then(Item::as_str),
            data_dir().as_deref().and_then(Path::to_str)
        );
        #[cfg(unix)]
        assert_eq!(fs::metadata(&path)?.permissions().mode() & 0o777, 0o600);
        assert_eq!(
            CodexPlan::inspect(&path, &v, &c)?.status(),
            &CodexStatus::Ready
        );
        assert!(v.mcp_grants(c.id)?.is_empty());
        Ok(())
    }

    #[test]
    fn missing_or_inline_environment_and_custom_data_directory() -> Result<()> {
        let (v, c) = setup()?;
        let token = v.mcp_token(&c)?;
        let exe = Path::new("/Applications/Terust.app/Contents/MacOS/Terust");
        let dir = Some(Path::new("/tmp/with spaces"));
        for old in [
            "[mcp_servers.terust]\ncommand='terust'\n",
            "mcp_servers.terust = { command = 'terust', env = { USER_VAR = 'x' } }\n",
        ] {
            let new = repair(old, exe, &token, dir)?;
            assert_eq!(
                check(&new, exe, dir, |actual| Ok(actual == token.as_str()))?,
                CodexStatus::Ready
            );
            assert_eq!(
                check(&new, exe, None, |actual| Ok(actual == token.as_str()))?,
                CodexStatus::Stale(vec!["data folder"])
            );
            assert_eq!(old.contains("USER_VAR"), new.contains("USER_VAR"));
        }
        Ok(())
    }

    #[test]
    fn install_protects_other_clients_symlinks_and_concurrent_edits() -> Result<()> {
        let (v, c) = setup()?;
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("config.toml");
        let plan = CodexPlan::inspect(&path, &v, &c)?;
        assert_eq!(plan.status(), &CodexStatus::Missing);
        fs::write(&path, "# new\n")?;
        assert!(plan.apply(&v).is_err());
        assert_eq!(fs::read_to_string(&path)?, "# new\n");
        CodexPlan::inspect(&path, &v, &c)?.apply(&v)?;
        let other = v.add_mcp_client("Other")?;
        let linked = CodexPlan::inspect(&path, &v, &other)?;
        assert_eq!(linked.status(), &CodexStatus::OtherClient);
        assert!(linked.apply(&v).is_err());
        #[cfg(unix)]
        {
            let link = dir.path().join("link");
            symlink(&path, &link)?;
            assert!(CodexPlan::inspect(&link, &v, &c).is_err());
        }
        v.revoke_mcp_client(c.id)?;
        let plan = CodexPlan::inspect(&path, &v, &other)?;
        assert!(matches!(plan.status(), CodexStatus::Stale(_)));
        fs::write(&path, "# edited during confirmation")?;
        assert!(plan.apply(&v).is_err());
        assert_eq!(fs::read_to_string(path)?, "# edited during confirmation");
        Ok(())
    }

    #[test]
    fn unsafe_entries_are_left_untouched_and_diagnostics_are_redacted() -> Result<()> {
        let (v, c) = setup()?;
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("config.toml");
        for text in [
            "secret = 'hidden",
            "[mcp_servers.terust]\nurl='https://hidden'",
            "[mcp_servers.terust]\ncommand='hidden'",
            "[mcp_servers.terust]\ncommand='terust'\nenv='hidden'",
        ] {
            fs::write(&path, text)?;
            let e = CodexPlan::inspect(&path, &v, &c)
                .err()
                .expect("must refuse");
            assert!(!e.to_string().contains("hidden"));
            assert_eq!(fs::read_to_string(&path)?, text);
        }
        Ok(())
    }
}
