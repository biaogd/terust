use super::{ClientStatus, Format, codex};
use crate::http::endpoint;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::path::Path;
use toml_edit::{Item, Table, value};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Transport {
    #[default]
    Stdio,
    Http,
}
impl Transport {
    pub fn label(self) -> &'static str {
        match self {
            Self::Stdio => "stdio",
            Self::Http => "HTTP",
        }
    }
}
impl Format {
    pub fn label(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::Claude => "Claude Code",
            Self::Cursor => "Cursor",
        }
    }
    pub fn configuration_for(self, mode: Transport, token: &str) -> Result<String> {
        match mode {
            Transport::Stdio => self.configuration(token),
            Transport::Http => render(self, mode, "", token),
        }
    }
}

const CONFLICT: &str = "The terust entry belongs to another server or has custom credentials. Review it in the client.";
fn parse(text: &str) -> Result<Value> {
    if text.trim().is_empty() {
        return Ok(json!({}));
    }
    let doc: Value =
        serde_json::from_str(text).map_err(|_| anyhow::anyhow!("Invalid client JSON."))?;
    ensure!(
        doc.is_object() && doc.get("mcpServers").is_none_or(Value::is_object),
        "Invalid mcpServers object."
    );
    Ok(doc)
}

pub(super) fn inspect(
    format: Format,
    text: &str,
    exe: &Path,
    dir: Option<&Path>,
    matches: impl FnOnce(&str) -> Result<bool>,
) -> Result<(Transport, ClientStatus)> {
    let mut issues = vec![];
    let (mode, token) = if format == Format::Codex {
        let doc = codex::parse(text)?;
        let entry = doc.get("mcp_servers").and_then(|s| s.get("terust"));
        let Some(entry) = entry.filter(|e| e.get("url").is_some()) else {
            return Ok((Transport::Stdio, codex::check(text, exe, dir, matches)?));
        };
        ensure!(
            entry.get("url").and_then(Item::as_str) == Some(&endpoint())
                && [
                    "command",
                    "args",
                    "env",
                    "bearer_token_env_var",
                    "env_http_headers",
                    "bearer_token"
                ]
                .iter()
                .all(|k| entry.get(k).is_none()),
            CONFLICT
        );
        if entry
            .get("enabled")
            .is_some_and(|v| v.as_bool() != Some(true))
        {
            issues.push("server disabled");
        }
        let headers = entry
            .get("http_headers")
            .map(|h| h.as_table_like().context(CONFLICT))
            .transpose()?;
        ensure!(
            headers.is_none_or(|h| h.iter().all(|(k, _)| k == "Authorization")),
            CONFLICT
        );
        let token = headers
            .and_then(|h| h.get("Authorization"))
            .and_then(Item::as_str)
            .and_then(|s| s.strip_prefix("Bearer "))
            .unwrap_or_default();
        (Transport::Http, token.to_owned())
    } else {
        let doc = parse(text)?;
        let Some(entry) = doc["mcpServers"].get("terust") else {
            return Ok((Transport::Stdio, ClientStatus::Missing));
        };
        if let Some(url) = entry.get("url") {
            ensure!(
                url == &endpoint()
                    && entry.get("command").is_none()
                    && entry.get("env").is_none()
                    && entry.get("args").is_none()
                    && entry.get("headers").is_none_or(|h| h
                        .as_object()
                        .is_some_and(|o| o.keys().all(|k| k == "Authorization"))),
                CONFLICT
            );
            if entry["type"] != "http" {
                issues.push("transport");
            }
            let token = entry["headers"]["Authorization"]
                .as_str()
                .and_then(|v| v.strip_prefix("Bearer "))
                .unwrap_or_default();
            (Transport::Http, token.to_owned())
        } else {
            let env = &entry["env"];
            let token = env["TERUST_MCP_TOKEN"].as_str().context(CONFLICT)?;
            ensure!(
                entry["command"].is_string() && entry.get("headers").is_none(),
                CONFLICT
            );
            if entry["command"].as_str() != exe.to_str() {
                issues.push("app path");
            }
            if entry["args"] != json!(["mcp"]) {
                issues.push("arguments");
            }
            if entry.get("type").is_some_and(|t| t != "stdio") {
                issues.push("transport");
            }
            if env["TERUST_DATA_DIR"].as_str() != dir.and_then(Path::to_str) {
                issues.push("data folder");
            }
            (Transport::Stdio, token.to_owned())
        }
    };
    if !matches(&token)? {
        issues.push("client token");
    }
    Ok((
        mode,
        if issues.is_empty() {
            ClientStatus::Ready
        } else {
            ClientStatus::Stale(issues)
        },
    ))
}

/// Called only for a reviewed entry (or an empty document). Only replace
/// transport fields. Do not silently drop custom environment variables.
pub(super) fn render(format: Format, mode: Transport, text: &str, token: &str) -> Result<String> {
    let bearer = format!("Bearer {token}");
    if format == Format::Codex {
        let mut doc = codex::parse(text)?;
        if !doc.contains_key("mcp_servers") {
            let mut parent = Table::new();
            parent.set_implicit(true);
            doc["mcp_servers"] = Item::Table(parent);
        }
        let servers = doc["mcp_servers"].as_table_like_mut().context(CONFLICT)?;
        if !servers.contains_key("terust") {
            servers.insert("terust", Item::Table(Table::new()));
        }
        let entry = servers
            .get_mut("terust")
            .and_then(Item::as_table_like_mut)
            .context(CONFLICT)?;
        ensure!(
            entry
                .get("env")
                .is_none_or(|e| e.as_table_like().is_some_and(|t| t
                    .iter()
                    .all(|(k, _)| matches!(k, "TERUST_MCP_TOKEN" | "TERUST_DATA_DIR")))),
            CONFLICT
        );
        for k in ["url", "command", "args", "env", "http_headers"] {
            entry.remove(k);
        }
        if entry.contains_key("enabled") {
            entry.insert("enabled", value(true));
        }
        if mode == Transport::Http {
            entry.insert("url", value(endpoint()));
            let mut headers = toml_edit::InlineTable::new();
            headers.insert("Authorization", bearer.into());
            entry.insert("http_headers", value(headers));
        } else {
            let generated = codex::parse(&format.configuration(token)?)?;
            for (k, v) in generated["mcp_servers"]["terust"]
                .as_table_like()
                .context(CONFLICT)?
                .iter()
            {
                entry.insert(k, v.clone());
            }
        }
        Ok(doc.to_string())
    } else {
        let mut doc = parse(text)?;
        let entry = &mut doc["mcpServers"]["terust"];
        if entry.is_null() {
            *entry = json!({});
        }
        let entry = entry.as_object_mut().context(CONFLICT)?;
        ensure!(
            entry
                .get("env")
                .is_none_or(|e| e.as_object().is_some_and(|t| t
                    .keys()
                    .all(|k| matches!(k.as_str(), "TERUST_MCP_TOKEN" | "TERUST_DATA_DIR")))),
            CONFLICT
        );
        for key in ["type", "url", "headers", "command", "args", "env"] {
            entry.remove(key);
        }
        let generated = if mode == Transport::Http {
            json!({"type":"http","url":endpoint(),"headers":{"Authorization":bearer}})
        } else {
            parse(&format.configuration(token)?)?["mcpServers"]["terust"].take()
        };
        entry.extend(generated.as_object().context(CONFLICT)?.clone());
        Ok(serde_json::to_string_pretty(&doc)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ClientPlan;
    use terust_vault::Vault;
    #[test]
    fn switching_is_explicit_transactional_and_keeps_identity() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let vault = Vault::open(Path::new(":memory:"))?;
        vault.enable_mcp(true)?;
        for format in [Format::Claude, Format::Cursor, Format::Codex] {
            let path = dir.path().join(format.label());
            let old = if format == Format::Codex {
                "# keep\n[other]\nkeep = true\n"
            } else {
                r#"{"keep":true}"#
            };
            std::fs::write(&path, old)?;
            let plan = || ClientPlan::prepare(format, &path, &vault, None);
            vault.enable_mcp_http(false)?;
            assert!(plan()?.apply_as(&vault, Transport::Http).is_err());
            assert_eq!(std::fs::read_to_string(&path)?, old);
            let c = plan()?.apply(&vault)?;
            let before = std::fs::read_to_string(&path)?;
            vault.enable_mcp_http(true)?;
            assert_eq!(plan()?.transport(), Transport::Stdio);
            assert_eq!(std::fs::read_to_string(&path)?, before);
            let pending = plan()?;
            std::fs::write(&path, format!("{before}\n"))?;
            assert!(pending.apply_as(&vault, Transport::Http).is_err());
            assert_eq!(plan()?.apply_as(&vault, Transport::Http)?, c);
            assert_eq!(plan()?.transport(), Transport::Http);
            assert_eq!(plan()?.status(), &ClientStatus::Ready);
            let text = std::fs::read_to_string(&path)?;
            assert!(
                text.contains("keep")
                    && text.contains(&endpoint())
                    && !text.contains("TERUST_MCP_TOKEN")
            );
            assert_eq!(plan()?.apply_as(&vault, Transport::Stdio)?, c);
            assert_eq!(plan()?.transport(), Transport::Stdio);
            assert_eq!(plan()?.status(), &ClientStatus::Ready);
            std::fs::write(
                &path,
                text.replace(&endpoint(), "https://example.invalid/mcp"),
            )?;
            assert!(plan().is_err());
        }
        assert_eq!(vault.mcp_clients()?.len(), 3);
        Ok(())
    }
}
