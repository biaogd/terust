use super::{SessionKind, Terminal};
use crate::preferences::{self, LogError, LogsChanged, LogsCleared, Store};
use gpui::{App, Context, Task};
use std::time::Duration;
use terust_model::HostProfile;
use terust_terminal::Transcript;
use terust_vault::LogInfo;
use zeroize::Zeroizing;

#[derive(Default)]
pub(super) struct Activity {
    capture: Option<(i64, Box<Transcript>)>,
    timer: Option<Task<()>>,
    dirty: bool,
    endpoint: String,
    pub(super) host: String,
    pub(super) username: String,
    tags: Vec<String>,
}

impl Terminal {
    pub(crate) fn set_log_host(&mut self, profile: &HostProfile, tags: Vec<String>) {
        self.activity.host = if profile.label.is_empty() {
            profile.target.endpoint.address.clone()
        } else {
            profile.label.clone()
        };
        self.activity.username = profile.target.username.clone();
        self.activity.endpoint = profile.target.endpoint.to_string();
        self.activity.tags = tags;
    }

    pub(super) fn install_logging(&mut self, cx: &mut Context<Self>) {
        cx.on_release(|terminal, cx| terminal.finish_log("Closed", cx))
            .detach();
        cx.observe_global::<LogsCleared>(|terminal, _| {
            terminal.activity.timer = None;
            terminal.activity.capture = None;
            terminal.activity.dirty = false;
        })
        .detach();
        cx.on_app_quit(|terminal, cx| {
            terminal.finish_log("Closed", cx);
            std::future::ready(())
        })
        .detach();
        cx.observe_global::<Store>(|terminal, cx| {
            if !preferences::get(cx).logs {
                terminal.finish_log("Stopped", cx);
            }
        })
        .detach();
        if matches!(self.kind, SessionKind::Local) {
            self.start_log(cx);
        }
    }

    pub(super) fn start_log(&mut self, cx: &mut App) {
        if !preferences::get(cx).logs
            || self.activity.capture.is_some()
            || self.forwarding
            || self.file_destination.is_some()
        {
            return;
        }
        let kind = self.kind.label();
        let mut detail = vec![kind.to_ascii_lowercase()];
        let scope = match self.kind {
            // A Telnet server can echo the login password before the terminal
            // has any reliable indication that input is private.
            SessionKind::Telnet | SessionKind::Command => return,
            SessionKind::Local => {
                if let Some(shell) = std::env::var_os("SHELL")
                    && let Some(name) = std::path::Path::new(&shell).file_name()
                {
                    detail[0] = name.to_string_lossy().into_owned();
                }
                "local".into()
            }
            SessionKind::Serial => format!("serial:{}", self.activity.host),
            SessionKind::Ssh | SessionKind::Mosh => {
                format!("ssh:{}@{}", self.activity.username, self.activity.endpoint)
            }
        };
        if !self.activity.username.is_empty() {
            detail.push(self.activity.username.clone());
        }
        detail.extend(self.activity.tags.iter().cloned());
        let info = LogInfo {
            scope,
            account: terust_platform::local_user().unwrap_or_else(|| "Personal".into()),
            device: std::env::var("HOSTNAME")
                .or_else(|_| std::env::var("HOST"))
                .or_else(|_| std::env::var("COMPUTERNAME"))
                .unwrap_or_else(|_| "This device".into()),
            host: if self.activity.host.is_empty() {
                self.title.clone()
            } else {
                self.activity.host.clone()
            },
            detail: detail.join(", "),
            ..Default::default()
        };
        match cx.global::<Store>().vault.begin_session_log(kind, &info) {
            Ok(id) => {
                if cx.has_global::<LogError>() {
                    cx.remove_global::<LogError>();
                }
                self.activity.capture = Some((id, Box::default()));
                cx.set_global(LogsChanged);
            }
            Err(e) => cx.set_global(LogError(e.to_string())),
        }
    }

    pub(super) fn log_output(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        let Some((_, text)) = &mut self.activity.capture else {
            return;
        };
        text.feed(bytes);
        self.activity.dirty = true;
        if self.activity.timer.is_some() {
            return;
        }
        let vault = cx.global::<Store>().vault.clone();
        let executor = cx.background_executor().clone();
        self.activity.timer = Some(cx.spawn(async move |weak, cx| {
            loop {
                executor.timer(Duration::from_secs(3)).await;
                let Ok(Some((id, output))) = weak.update(cx, |terminal, _| {
                    let (id, text) = terminal.activity.capture.as_ref()?;
                    terminal.activity.dirty = false;
                    Some((*id, Zeroizing::new(text.snapshot())))
                }) else {
                    return;
                };
                let db = vault.clone();
                let result = executor
                    .spawn(async move { db.write_session_output(id, &output) })
                    .await;
                if !weak
                    .update(cx, |terminal, cx| {
                        if let Err(e) = result {
                            cx.set_global(LogError(e.to_string()));
                            terminal.activity.dirty = true;
                            terminal.activity.timer = None;
                            return false;
                        }
                        cx.set_global(preferences::LogCheckpoint(id));
                        if !terminal.activity.dirty {
                            terminal.activity.timer = None;
                        }
                        terminal.activity.dirty
                    })
                    .unwrap_or(false)
                {
                    return;
                }
            }
        }));
    }

    pub(super) fn finish_log(&mut self, event: &str, cx: &mut App) {
        let pending = self.activity.timer.take().is_some() || self.activity.dirty;
        self.activity.dirty = false;
        let Some(store) = cx.try_global::<Store>() else {
            return;
        };
        let result = if let Some((id, text)) = self.activity.capture.take() {
            let output = pending.then(|| Zeroizing::new(text.snapshot()));
            store
                .vault
                .finish_session_log(id, event, output.as_ref().map(|s| s.as_str()))
        } else if event == "Failed"
            && !self.was_active
            && !self.forwarding
            && self.file_destination.is_none()
            && preferences::get(cx).logs
        {
            store
                .vault
                .record_connection_event(self.kind.label(), event)
        } else {
            return;
        };
        match result {
            Ok(()) => cx.set_global(LogsChanged),
            Err(e) => cx.set_global(LogError(e.to_string())),
        }
    }
}
