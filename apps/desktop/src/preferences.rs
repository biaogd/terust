//! Device-local choices. Host credentials, device paths and keyboard profiles
//! must never be mixed into shared terminal theme data.
use gpui::{App, Global, WindowAppearance};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf, sync::LazyLock};
use terust_vault::Vault;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Appearance {
    #[default]
    Auto,
    Light,
    Dark,
}

impl Appearance {
    pub fn dark(self, system: WindowAppearance) -> bool {
        match self {
            Self::Auto => matches!(
                system,
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            ),
            Self::Dark => true,
            Self::Light => false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Emulation {
    #[default]
    Xterm256,
    Xterm,
    Linux,
    Vt100,
}
impl Emulation {
    pub fn name(self) -> &'static str {
        match self {
            Self::Xterm256 => "xterm-256color",
            Self::Xterm => "xterm",
            Self::Linux => "linux",
            Self::Vt100 => "vt100",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Profile {
    Disabled,
    #[cfg_attr(target_os = "macos", default)]
    Mac,
    #[cfg_attr(not(target_os = "macos"), default)]
    Pc,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub theme: Appearance,
    pub term: Emulation,
    pub reconnect: bool,
    pub bell: bool,
    pub highlight: bool,
    pub autocomplete: bool,
    pub history: bool,
    pub automatic_updates: bool,
    pub update_checked_at: i64,
    pub skipped_update: Option<String>,
    pub available_update: Option<String>,
    // The old "logs" toggle only covered connection events. Require fresh opt-in.
    #[serde(rename = "session_logs")]
    pub logs: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mcp_jev: Option<terust_vault::mcp::JevSettings>,
    pub profile: Profile,
    pub bindings: BTreeMap<String, String>,
    pub associations: BTreeMap<String, PathBuf>,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: Appearance::Auto,
            term: Emulation::Xterm256,
            reconnect: true,
            bell: false,
            highlight: true,
            autocomplete: false,
            history: false,
            automatic_updates: option_env!("TERUST_DISTRIBUTION").is_some(),
            update_checked_at: 0,
            skipped_update: None,
            available_update: None,
            logs: false,
            mcp_jev: None,
            profile: Profile::default(),
            bindings: BTreeMap::new(),
            associations: BTreeMap::new(),
        }
    }
}

pub struct Store {
    pub vault: Vault,
    values: Preferences,
    pub error: Option<String>,
}
impl Global for Store {}

pub fn get(cx: &App) -> &Preferences {
    static DEFAULT: LazyLock<Preferences> = LazyLock::new(Preferences::default);
    cx.try_global::<Store>()
        .map(|s| &s.values)
        .unwrap_or(&DEFAULT)
}

pub fn install(vault: Vault, cx: &mut App) {
    if !cx.has_global::<Store>()
        && let Err(e) = vault.interrupt_open_logs()
    {
        cx.set_global(LogError(e.to_string()));
    }
    let loaded = vault.desktop_preferences().and_then(|s| {
        Ok(serde_json::from_str::<Preferences>(
            s.as_deref().unwrap_or("{}"),
        )?)
    });
    let error = loaded.as_ref().err().map(ToString::to_string);
    cx.set_global(Store {
        vault,
        values: loaded.unwrap_or_default(),
        error,
    });
    apply_theme(cx);
    if get(cx).history {
        refresh_history(cx);
    }
}

pub fn observe_appearance(w: &gpui::Window) {
    w.observe_window_appearance(|w, cx| {
        if get(cx).theme == Appearance::Auto {
            crate::theme::apply(Appearance::Auto.dark(w.appearance()), cx);
        }
    })
    .detach();
}

fn apply_theme(cx: &mut App) {
    let appearance = get(cx).theme;
    #[cfg(target_os = "macos")]
    crate::theme::set_native_appearance(appearance);
    let dark = appearance.dark(cx.window_appearance());
    crate::theme::apply(dark, cx);
}

pub fn change(cx: &mut App, f: impl FnOnce(&mut Preferences)) -> anyhow::Result<()> {
    let store = cx.global::<Store>();
    if let Some(error) = &store.error {
        anyhow::bail!("Unable to read preferences: {error}");
    }
    let mut values = store.values.clone();
    f(&mut values);
    store
        .vault
        .save_desktop_preferences(&serde_json::to_string(&values)?)?;
    let theme = values.theme != store.values.theme;
    let history = values.history != store.values.history;
    cx.global_mut::<Store>().values = values;
    if history {
        refresh_history(cx);
    }
    if theme {
        apply_theme(cx);
    } else {
        cx.refresh_windows();
    }
    Ok(())
}

#[derive(Default)]
pub struct CommandNames(pub Vec<String>);
impl Global for CommandNames {}

fn refresh_history(cx: &mut App) {
    cx.set_global(CommandNames::default());
    if !get(cx).history {
        return;
    }
    cx.spawn(async |cx| {
        let names = cx
            .background_executor()
            .spawn(async {
                let Some(home) = std::env::home_dir() else {
                    return vec![];
                };
                let mut names = Vec::new();
                for file in [".zsh_history", ".bash_history"] {
                    use std::io::{Read, Seek, SeekFrom};
                    let Ok(mut input) = std::fs::File::open(home.join(file)) else {
                        continue;
                    };
                    let Ok(metadata) = input.metadata() else {
                        continue;
                    };
                    if !metadata.is_file() {
                        continue;
                    }
                    let start = metadata.len().saturating_sub(256 * 1024);
                    if input.seek(SeekFrom::Start(start)).is_err() {
                        continue;
                    }
                    let mut data = zeroize::Zeroizing::new(Vec::new());
                    if input.take(256 * 1024).read_to_end(&mut data).is_ok() {
                        names.extend(command_names(&data, start != 0));
                    }
                }
                names
            })
            .await;
        let _ = cx.update(|cx| {
            if get(cx).history {
                cx.set_global(CommandNames(names));
                cx.refresh_windows();
            }
        });
    })
    .detach();
}

fn command_names(data: &[u8], skip_first: bool) -> Vec<String> {
    let mut names = Vec::new();
    let mut lines = data.split(|&c| c == b'\n');
    if skip_first {
        lines.next();
    }
    for line in lines.rev() {
        let Ok(line) = std::str::from_utf8(line) else {
            continue;
        };
        let cmd = if line.starts_with(": ") {
            line.split_once(';').map(|p| p.1).unwrap_or("")
        } else {
            line
        };
        if let Some(word) = cmd.split_whitespace().next()
            && (2..=40).contains(&word.len())
            && word
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            && !names.iter().any(|item| item == word)
        {
            names.push(word.to_owned());
            if names.len() >= 256 {
                break;
            }
        }
    }
    names
}

pub struct LogsChanged;
impl Global for LogsChanged {}
pub struct LogCheckpoint(pub i64);
impl Global for LogCheckpoint {}
pub struct LogsCleared;
impl Global for LogsCleared {}
pub struct LogError(pub String);
impl Global for LogError {}

#[cfg(test)]
mod tests {
    #[test]
    fn shell_history_retains_command_names_without_arguments() {
        let input = b": 123:0;cargo build\nprintf example\nKEY=foo ls\ncargo check\n";
        assert_eq!(super::command_names(input, false), ["cargo", "printf"]);
    }
}
