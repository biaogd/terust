use crate::theme::palette;
use crate::{
    hosts::HostsPage,
    icons::icon,
    ui::{col, row, settings_controls as controls},
};
use gpui::{prelude::*, *};
use gpui_component::input::InputState;
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use terust_platform::setup_path;
use terust_sync::{Action as Request, Choice, Engine, Output, Status};
use terust_vault::Vault;

struct Shared(Entity<Coordinator>);
impl Global for Shared {}
pub(crate) struct Coordinator {
    vault: Vault,
    pages: Vec<WeakEntity<HostsPage>>,
    engine: Arc<Mutex<Engine>>,
    busy: bool,
    inspecting: bool,
    deferred: bool,
    next_check: Instant,
    status: Status,
    result: Output,
    conflict: bool,
    error: Option<String>,
}

pub fn install(vault: Vault, cx: &mut App) {
    let sync = cx.new(|cx| {
        let mut sync = Coordinator {
            vault,
            pages: vec![],
            engine: Default::default(),
            busy: false,
            inspecting: false,
            deferred: false,
            next_check: Instant::now(),
            status: Status::default(),
            result: Output::default(),
            conflict: false,
            error: None,
        };
        sync.start(Request::Status, cx);
        cx.spawn(async move |sync, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if sync.update(cx, |sync, cx| sync.tick(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        sync
    });
    cx.set_global(Shared(sync));
}

pub fn register(page: &Entity<HostsPage>, cx: &mut App) {
    cx.global::<Shared>()
        .0
        .clone()
        .update(cx, |s, _| s.pages.push(page.downgrade()));
}

pub(crate) fn coordinator(cx: &App) -> Option<Entity<Coordinator>> {
    cx.try_global::<Shared>().map(|shared| shared.0.clone())
}

impl Coordinator {
    pub(crate) fn summary(&self) -> (&Status, bool, String, String) {
        (
            &self.status,
            self.busy,
            self.description(),
            self.last_success(false),
        )
    }

    pub(crate) fn sync_now(&mut self, cx: &mut Context<Self>) {
        if self.status.connected && !self.busy {
            self.start(Request::Sync(Choice::Ask), cx);
        }
    }
}

impl Coordinator {
    fn tick(&mut self, cx: &mut Context<Self>) {
        if !self.status.connected || self.busy || self.inspecting {
            return;
        }
        if !self.status.paused && Instant::now() >= self.next_check {
            self.start(Request::Auto, cx);
            if self.busy {
                return;
            }
        }
        if self
            .vault
            .local_revision()
            .is_some_and(|rev| rev != self.status.local_revision)
        {
            // Check the portable snapshot only after a local write. This is
            // independent of the network timer and does not change last success.
            self.inspecting = true;
            let vault = self.vault.clone();
            let engine = self.engine.clone();
            let task = cx.background_executor().spawn(async move {
                engine
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .status(&vault)
            });
            cx.spawn(async move |sync, cx| {
                let result = task.await;
                let _ = sync.update(cx, |s, cx| {
                    if !s.inspecting {
                        return;
                    }
                    s.inspecting = false;
                    match result {
                        Ok(status) => s.status = status,
                        Err(error) => {
                            s.conflict = false;
                            s.error = Some(error.to_string());
                            // Avoid repeatedly prompting if the keychain is locked.
                            if let Some(rev) = s.vault.local_revision() {
                                s.status.local_revision = rev;
                            }
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
        }
    }

    fn start(&mut self, action: Request, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let auto = matches!(action, Request::Auto);
        self.pages.retain(|p| p.upgrade().is_some());
        if matches!(
            action,
            Request::Auto | Request::Sync(_) | Request::Confirm | Request::Authorize(_)
        ) && self
            .pages
            .iter()
            .filter_map(|p| p.upgrade())
            .any(|p| p.read(cx).editing_for_sync(cx))
        {
            if (auto || matches!(action, Request::Sync(Choice::Ask)))
                && self.status.connected
                && !self.status.paused
            {
                if !self.deferred {
                    self.deferred = true;
                    self.next_check = Instant::now();
                    cx.notify();
                }
            } else if !auto {
                self.conflict = false;
                self.error = Some("Finish editing the current item before syncing.".into());
                cx.notify();
            }
            return;
        }
        self.deferred = false;
        self.inspecting = false;
        let initial = matches!(action, Request::Status);
        self.busy = true;
        self.error = None;
        let engine = self.engine.clone();
        let vault = self.vault.clone();
        let task = cx.background_executor().spawn(async move {
            let mut engine = engine.lock().unwrap_or_else(|p| p.into_inner());
            let result = engine.run(&vault, action);
            (result, engine.status(&vault), engine.applied_changes())
        });
        cx.spawn(async move |sync, cx| {
            let (result, status, applied) = task.await;
            let _ = sync.update(cx, |s, cx| {
                s.busy = false;
                if !initial {
                    s.next_check = Instant::now() + Duration::from_secs(60);
                }
                match status {
                    Ok(state) => s.status = state,
                    Err(e) => s.error = Some(e.to_string()),
                }
                if applied {
                    for page in s.pages.iter().filter_map(|p| p.upgrade()) {
                        page.update(cx, |p, cx| p.after_sync(cx));
                    }
                }
                s.conflict = s.status.connected
                    && result
                        .as_ref()
                        .is_err_and(|e| e.is::<terust_sync::Conflict>());
                match result {
                    Ok(mut result) => {
                        if auto && s.result.copy.is_some() {
                            result.copy = s.result.copy.take();
                            result.message = s.result.message.clone();
                        }
                        s.result = result;
                    }
                    Err(e) => s.error = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

pub(crate) fn indicator(cx: &App, background: u32) -> Option<Stateful<Div>> {
    let sync = cx.try_global::<Shared>()?.0.read(cx);
    // The title bar can be dark even with a light application theme.
    let phase = sync.phase();
    let (title, glyph, color, hover) = phase.style(crate::theme::for_terminal(background));
    let tooltip = match phase {
        Phase::Synced => format!("{title} · {}", sync.last_success(true)),
        Phase::Pending => format!("{title} · {}", sync.status.pending),
        _ => title.to_owned(),
    };
    Some(
        row()
            .id("sync-indicator")
            .debug_selector(|| "sync-indicator".into())
            .flex_none()
            .mr_2()
            .size(px(30.))
            .justify_center()
            .rounded_md()
            .cursor_pointer()
            .hover(move |s| s.bg(rgb(hover)))
            .child(icon(glyph, 20., color).debug_selector(move || format!("sync-icon-{glyph}")))
            .tooltip(move |w, cx| {
                gpui_component::tooltip::Tooltip::new(tooltip.clone()).build(w, cx)
            })
            .on_click(|_, w, cx| w.dispatch_action(Box::new(crate::Synchronization), cx)),
    )
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    Off,
    Setup,
    Checking,
    Waiting,
    Pending,
    Synced,
    Paused,
    Conflict,
    Failed,
}

impl Phase {
    fn style(self, p: &crate::theme::Palette) -> (&'static str, &'static str, u32, u32) {
        match self {
            Self::Off => ("Set up sync", "cloud", p.muted, p.hover),
            Self::Setup => ("Finish setup", "cloud", p.info, p.info_bg),
            Self::Checking => ("Syncing…", "sync-arrows", p.info, p.info_bg),
            Self::Waiting => ("Finish editing", "clock", p.warning, p.warning_bg),
            Self::Pending => ("Pending", "cloud", p.warning, p.warning_bg),
            Self::Synced => ("Synced", "cloud-sync", p.success, p.success_bg),
            Self::Paused => ("Sync paused", "clock", p.warning, p.warning_bg),
            Self::Conflict => ("Sync conflict", "cloud-error", p.error, p.error_bg),
            Self::Failed => ("Sync failed", "cloud-error", p.error, p.error_bg),
        }
    }
}

impl Coordinator {
    fn phase(&self) -> Phase {
        if self.busy {
            return Phase::Checking;
        }
        if self.error.is_some() {
            return if self.conflict {
                Phase::Conflict
            } else {
                Phase::Failed
            };
        }
        if !self.status.connected {
            return if self.result.confirm || self.result.copy.is_some() {
                Phase::Setup
            } else {
                Phase::Off
            };
        }
        if self.status.paused {
            return Phase::Paused;
        }
        if self.deferred {
            return Phase::Waiting;
        }
        if self.status.pending > 0 {
            return Phase::Pending;
        }
        if self.status.last == 0 {
            return Phase::Checking;
        }
        Phase::Synced
    }
    fn last_success(&self, compact: bool) -> String {
        let Some(date) = chrono::DateTime::from_timestamp(self.status.last as i64, 0)
            .filter(|_| self.status.last != 0)
        else {
            return "Never".into();
        };
        let date = date.with_timezone(&chrono::Local);
        let fmt = if !compact {
            "%b %d, %Y at %H:%M:%S"
        } else if date.date_naive() == chrono::Local::now().date_naive() {
            "%H:%M"
        } else {
            "%b %d"
        };
        date.format(fmt).to_string()
    }
    fn description(&self) -> String {
        match self.phase() {
            Phase::Off => "Connect your Personal Vault".into(),
            Phase::Setup => "Complete device pairing or Vault setup".into(),
            Phase::Checking => "Checking Personal Vault…".into(),
            Phase::Waiting => "Sync will resume when you finish editing.".into(),
            Phase::Pending => "Local changes waiting for upload".into(),
            Phase::Synced => "Synced with server".into(),
            Phase::Paused => "Automatic sync paused".into(),
            Phase::Conflict => "Resolve conflicting changes before syncing".into(),
            Phase::Failed => "Sync needs attention".into(),
        }
    }
}

fn button(id: &'static str, label: &'static str, primary: bool) -> Stateful<Div> {
    if matches!(id, "disconnect" | "revoke") {
        controls::button(id, label).text_color(rgb(palette().error))
    } else if primary {
        controls::primary(id, label)
    } else {
        controls::button(id, label)
    }
}

fn note(s: impl Into<SharedString>) -> Div {
    palette().note(s)
}

fn card() -> Div {
    palette().card().gap(px(15.))
}

pub(crate) struct Panel {
    sync: Entity<Coordinator>,
    input: Entity<InputState>,
    credentials: bool,
    confirm: Option<Request>,
    copied: bool,
}
impl Panel {
    pub(crate) fn new(sync: Entity<Coordinator>, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            InputState::new(w, cx)
                .placeholder("Paste invitation, device request, approval or recovery code")
                .validate(|text, _| !text.contains(['\r', '\n']))
                .masked(true)
        });
        cx.observe(&sync, |_, _, cx| cx.notify()).detach();
        Self {
            sync,
            input,
            credentials: false,
            confirm: None,
            copied: false,
        }
    }
    fn send(&mut self, action: Request, w: &mut Window, cx: &mut Context<Self>) {
        self.confirm = None;
        self.copied = false;
        self.input.update(cx, |i, cx| i.set_value("", w, cx));
        self.sync.update(cx, |s, cx| s.start(action, cx));
    }
    fn command(
        id: &'static str,
        label: &'static str,
        primary: bool,
        make: fn(&Self, String) -> Request,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        button(id, label, primary).on_click(cx.listener(move |panel, _, w, cx| {
            let code = panel.input.read(cx).value().trim().to_owned();
            panel.send(make(panel, code), w, cx);
        }))
    }

    fn confirmation(message: impl Into<SharedString>, cx: &Context<Self>) -> Div {
        col().gap_2().child(note(message)).child(
            row()
                .gap_2()
                .child(
                    button("confirm-device", "Confirm", true).on_click(cx.listener(
                        |panel, _, w, cx| {
                            if let Some(action) = panel.confirm.take() {
                                panel.send(action, w, cx);
                            }
                        },
                    )),
                )
                .child(
                    button("cancel-device", "Cancel", false).on_click(cx.listener(
                        |panel, _, _, cx| {
                            panel.confirm = None;
                            cx.notify();
                        },
                    )),
                ),
        )
    }
}
impl Render for Panel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.sync.read(cx);
        let status = &s.status;
        let p = palette();
        let mut body = col()
            .id("sync-body")
            .debug_selector(|| "sync-body".into())
            .w_full()
            .flex_none()
            .gap(px(controls::CARD_GAP))
            .on_action(|_: &gpui_component::input::Enter, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
            });
        if status.connected || s.busy {
            let (_, glyph, color, _) = s.phase().style(p);
            body = body.child(
                card()
                    .debug_selector(|| "sync-status".into())
                    .child(p.heading("Sync"))
                    .child(
                        row()
                            .gap_2()
                            .text_color(rgb(color))
                            .child(icon(glyph, 18., color).flex_none())
                            .child(s.description()),
                    )
                    .when(status.connected, |c| {
                        c.child(note(format!(
                            "Last successful sync · {}",
                            s.last_success(false)
                        )))
                        .child(note(format!(
                            "Server v{} · Records {} · Hosts {} · Pending {}",
                            status.version, status.records, status.hosts, status.pending
                        )))
                    }),
            );
        }
        if s.busy {
            return body;
        }
        if let Some(e) = &s.error {
            body = body.child(
                card()
                    .text_color(rgb(palette().error))
                    .child(e.clone())
                    .when(s.conflict, |b| {
                        b.child(
                            row()
                                .gap_2()
                                .child(Self::command(
                                    "keep-local",
                                    "Keep local conflicts",
                                    false,
                                    |_, _| Request::Sync(Choice::Local),
                                    cx,
                                ))
                                .child(Self::command(
                                    "keep-remote",
                                    "Keep remote conflicts",
                                    false,
                                    |_, _| Request::Sync(Choice::Remote),
                                    cx,
                                )),
                        )
                    }),
            );
        }
        if status.recovering {
            return body.child(
                card()
                    .child(note(
                        "Recovery is pending. Retry to check the server and finish connecting.",
                    ))
                    .child(Self::command(
                        "retry-recovery",
                        "Retry recovery",
                        true,
                        |_, _| Request::Confirm,
                        cx,
                    )),
            );
        }
        if !s.result.message.is_empty()
            && (s.error.is_none() || s.result.confirm)
            && (!status.connected
                || s.result.copy.is_some()
                || s.result.message.starts_with("Device revoked"))
        {
            body = body.child(card().child(s.result.message.clone()).when(
                s.result.copy.is_some(),
                |b| {
                    b.child(
                        row().child(
                            button(
                                "copy-code",
                                if self.copied {
                                    "Copied"
                                } else if s.result.confirm {
                                    "Copy recovery code"
                                } else if status.connected {
                                    "Copy approval"
                                } else {
                                    "Copy device request"
                                },
                                false,
                            )
                            .on_click(cx.listener(|p, _, _, cx| {
                                if let Some(code) = &p.sync.read(cx).result.copy {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        code.to_string(),
                                    ));
                                    p.copied = true;
                                    cx.notify();
                                }
                            })),
                        ),
                    )
                },
            ));
        }
        if s.result.confirm && !status.connected {
            return body.child(
                row()
                    .flex_wrap()
                    .gap_2()
                    .when(s.result.copy.is_none() || self.copied, |r| {
                        r.child(Self::command(
                            "confirm-sync",
                            if s.result.copy.is_some() {
                                "I saved it · Create Vault"
                            } else {
                                "Confirm and merge"
                            },
                            true,
                            |_, _| Request::Confirm,
                            cx,
                        ))
                    })
                    .child(Self::command(
                        "cancel",
                        "Cancel",
                        false,
                        |_, _| Request::Cancel,
                        cx,
                    )),
            );
        }
        if !status.connected {
            let local = setup_path().is_some_and(|p| p.is_file());
            let check = controls::checkbox("credentials")
                .checked(self.credentials)
                .label("Sync keys and identities (new Vault only)")
                .on_click(cx.listener(|p, v: &bool, _, cx| {
                    p.credentials = *v;
                    cx.notify();
                }));
            let create = row()
                .flex_wrap()
                .gap_2()
                .child(Self::command(
                    "prepare",
                    "Create Vault",
                    true,
                    |p, invitation| Request::Prepare {
                        invitation,
                        credentials: p.credentials,
                    },
                    cx,
                ))
                .when(local, |r| {
                    r.child(
                        button("load-invite", "Use local invitation", false).on_click(cx.listener(
                            |p, _, w, cx| {
                                match setup_path()
                                    .and_then(|path| std::fs::read_to_string(path).ok())
                                {
                                    Some(invitation) => p.send(
                                        Request::Prepare {
                                            invitation,
                                            credentials: p.credentials,
                                        },
                                        w,
                                        cx,
                                    ),
                                    None => p.sync.update(cx, |s, cx| {
                                        s.error = Some(
                                            "Cannot read the local invitation. Paste it manually."
                                                .into(),
                                        );
                                        cx.notify();
                                    }),
                                }
                            },
                        )),
                    )
                });
            let join = row()
                .flex_wrap()
                .gap_2()
                .child(Self::command(
                    "request",
                    "Create device request",
                    false,
                    |_, _| Request::Request,
                    cx,
                ))
                .child(Self::command(
                    "join",
                    "Join with approval",
                    false,
                    |_, c| Request::Join(c),
                    cx,
                ))
                .child(Self::command(
                    "recover",
                    "Recover",
                    false,
                    |_, c| Request::Recover(c),
                    cx,
                ));
            return body.child(
                card()
                    .debug_selector(|| "sync-setup".into())
                    .child(p.heading("Personal Vault"))
                    .child(note(if !cfg!(target_os = "macos") {
                        "Paste a setup invitation to create a Vault, or an approval or recovery code to connect this device."
                    } else {
                        "Paste a setup invitation to create a Vault, or an approval or recovery code to connect this Mac."
                    }))
                    .child(controls::field(&self.input))
                    .child(check)
                    .child(note("Syncing keys includes managed private keys and saved SSH and Telnet passwords. Snippets always sync and may contain secrets."))
                    .child(create)
                    .child(div().h(px(1.)).bg(rgb(p.line)))
                    .child(p.heading("Connect to an existing Vault"))
                    .child(note("Create a device request, send it to your management device, then paste the approval above."))
                    .child(join),
            );
        }

        body = body.child(
            card()
                .debug_selector(|| "sync-server".into())
                .child(p.heading("Personal Vault"))
                .child(note(status.server.clone()).w_full())
                .child(row().justify_between().child("Automatic sync").child(note(
                    if status.paused {
                        "Paused"
                    } else {
                        "Every 60 seconds"
                    },
                )))
                .child(
                    row()
                        .justify_between()
                        .child("Sync keys and identities")
                        .child(note(if status.credentials {
                            "Enabled"
                        } else {
                            "Disabled"
                        })),
                )
                .child(if matches!(self.confirm, Some(Request::Disconnect)) {
                    Self::confirmation(
                        "Keep local records and disconnect? Reconnecting requires a new approval or recovery code.",
                        cx,
                    )
                } else {
                    row()
                        .flex_wrap()
                        .gap_2()
                        .child(Self::command(
                            "sync-now",
                            "Sync now",
                            true,
                            |_, _| Request::Sync(Choice::Ask),
                            cx,
                        ))
                        .child(
                            button(
                                "pause",
                                if status.paused { "Resume" } else { "Pause" },
                                false,
                            )
                            .on_click(cx.listener(|p, _, w, cx| {
                                let paused = p.sync.read(cx).status.paused;
                                p.send(Request::Pause(!paused), w, cx)
                            })),
                        )
                        .child(
                            button("disconnect", "Disconnect", false).on_click(cx.listener(
                                |p, _, _, cx| {
                                    p.confirm = Some(Request::Disconnect);
                                    cx.notify();
                                },
                            )),
                        )
                }),
        );
        let mut devices = card()
            .debug_selector(|| "sync-devices".into())
            .child(p.heading("Devices"));
        for id in &status.devices {
            let this = id == &status.id;
            let key = id.clone();
            devices = devices.child(
                row()
                    .justify_between()
                    .child(note(format!(
                        "{}  {}",
                        id.chars().take(12).collect::<String>(),
                        if this { "This device" } else { "" }
                    )))
                    .when(!this && status.owner, |r| {
                        r.child(
                            button("revoke", "Revoke", false)
                                .id(SharedString::from(id.clone()))
                                .on_click(cx.listener(move |p, _, _, cx| {
                                    p.confirm = Some(Request::Revoke(key.clone()));
                                    cx.notify();
                                })),
                        )
                    }),
            );
            if matches!(&self.confirm, Some(Request::Revoke(key)) if key==id) {
                devices=devices.child(Self::confirmation(format!(
                    "Revoke {} and rotate the encryption key? Previously downloaded data remains on that device.",
                    id.chars().take(12).collect::<String>()
                ),cx));
            }
        }
        if let Some(Request::Authorize(code)) = &self.confirm
            && status.owner
        {
            devices = devices.child(Self::confirmation(
                format!(
                    "Verify device ID {} on the other screen. Allow access to this entire Vault?",
                    &code[10..22]
                ),
                cx,
            ));
        } else if status.owner {
            devices = devices
                .child(controls::field(&self.input))
                .child(
                    row().child(button("approve", "Approve device request", true).on_click(
                        cx.listener(|p, _, _, cx| {
                            let code = p.input.read(cx).value().trim().to_string();
                            if code.starts_with("device-v1.") && code.is_ascii() && code.len() >= 22
                            {
                                p.confirm = Some(Request::Authorize(code));
                            } else {
                                p.sync.update(cx, |s, cx| {
                                    s.error = Some("Paste the request from the new device.".into());
                                    cx.notify();
                                });
                            }
                            cx.notify();
                        }),
                    )),
                );
        }
        body.child(devices)
    }
}

#[cfg(test)]
mod tests {
    use super::{Phase, Shared, Vault, install};
    use crate::{Synchronization, hosts::HostsPage, menus, workspace::Workspace};
    use gpui::{AppContext, Modifiers, TestAppContext, VisualTestContext, px, size};
    use gpui_component::Root;
    use std::sync::Arc;
    use terust_ssh::SshClient;

    fn click(w: &mut VisualTestContext, id: &'static str) {
        let bounds = w.debug_bounds(id).expect(id);
        w.simulate_click(bounds.center(), Modifiers::default());
        w.run_until_parked();
    }

    #[gpui::test]
    fn synchronization_uses_one_settings_window_and_preserves_pairing(cx: &mut TestAppContext) {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
        let ssh = SshClient::new(runtime.handle().clone(), Arc::new(vault.clone()));
        cx.update(|cx| {
            gpui_component::init(cx);
            install(vault.clone(), cx);
            menus::install(cx);
        });
        let main = cx.add_window(|w, cx| {
            let hosts = cx.new(|cx| HostsPage::new(vault, vec![], vec![], w, cx));
            let workspace = cx.new(|cx| Workspace::new(hosts, ssh, w, cx));
            menus::register(&workspace, w, cx);
            Root::new(workspace, w, cx)
        });
        let mut w = VisualTestContext::from_window(main.into(), cx);
        w.simulate_resize(size(px(1100.), px(680.)));
        w.run_until_parked();
        let sync = w.update(|_, cx| cx.global::<Shared>().0.clone());
        click(&mut w, "sync-indicator");
        let handle = cx
            .windows()
            .into_iter()
            .find(|h| *h != main.into())
            .unwrap();
        let mut settings = VisualTestContext::from_window(handle, cx);
        settings.simulate_resize(size(px(1100.), px(680.)));
        settings.run_until_parked();
        assert_eq!(cx.windows().len(), 2);
        let card = settings.debug_bounds("sync-setup").unwrap();
        assert_eq!(card.size.width, px(600.));
        for id in ["prepare", "request", "join", "recover"] {
            let control = settings.debug_bounds(id).expect(id);
            assert_eq!(control.size.height, px(28.), "{id}");
            assert!(control.right() <= card.right() - px(20.), "{id}");
        }
        let header = settings.debug_bounds("settings-header").unwrap();
        assert_eq!(header.top(), px(0.));
        assert_eq!(
            header.size.height,
            px(if cfg!(target_os = "macos") { 80. } else { 52. })
        );
        assert_eq!(card.top() - header.bottom(), px(30.));
        assert!(settings.debug_bounds("Sync").is_some());
        click(&mut settings, "Account");
        for width in [720., 1100.] {
            settings.simulate_resize(size(px(width), px(680.)));
            settings.run_until_parked();
            let card = settings.debug_bounds("account-sync-card").unwrap();
            let description = settings.debug_bounds("settings-sync-description").unwrap();
            let setup = settings.debug_bounds("settings-sync").unwrap();
            assert_eq!(setup.size.height, px(28.));
            assert!((description.center().y - setup.center().y).abs() < px(1.));
            assert!(description.right() + px(8.) <= setup.left());
            assert_eq!(setup.right(), card.right() - px(20.));
        }
        click(&mut settings, "settings-sync");
        click(&mut settings, "request");
        settings.update(|_, cx| assert!(sync.read(cx).result.copy.is_some()));
        assert!(settings.debug_bounds("copy-code").is_some());
        click(&mut settings, "Terminal");
        w.dispatch_action(Synchronization);
        w.run_until_parked();
        settings.run_until_parked();
        assert_eq!(cx.windows().len(), 2);
        assert!(cx.windows().contains(&handle));
        settings.update(|_, cx| {
            sync.update(cx, |s, cx| {
                s.result = Default::default();
                s.status.connected = true;
                s.status.paused = true;
                s.status.owner = true;
                s.status.server = "https://example.invalid".into();
                s.status.id = "fixture-device".into();
                s.status.devices = vec![s.status.id.clone(), "fixture-peer".into()];
                cx.notify();
            });
        });
        settings.run_until_parked();
        assert!(settings.debug_bounds("sync-status").is_some());
        assert!(settings.debug_bounds("sync-devices").is_some());
        click(&mut settings, "disconnect");
        assert!(
            settings.debug_bounds("confirm-device").unwrap().bottom()
                <= settings.debug_bounds("sync-server").unwrap().bottom()
        );
        click(&mut settings, "cancel-device");
        settings.update(|_, cx| assert!(sync.read(cx).status.connected));
        click(&mut settings, "disconnect");
        click(&mut settings, "Account");
        click(&mut settings, "Sync");
        // GPUI caches old selector bounds. The server card is shorter when
        // switching away has cleared the unfinished disconnect confirmation.
        let normal_height = settings.debug_bounds("sync-server").unwrap().size.height;
        click(&mut settings, "disconnect");
        assert!(settings.debug_bounds("sync-server").unwrap().size.height > normal_height);
        click(&mut settings, "cancel-device");
        settings.update(|_, cx| assert!(sync.read(cx).status.connected));
        settings.simulate_resize(size(px(720.), px(460.)));
        settings.run_until_parked();
        let server = settings.debug_bounds("sync-server").unwrap();
        assert!(server.right() <= px(720.));
        assert!(settings.debug_bounds("disconnect").unwrap().right() <= server.right());
        settings.simulate_keystrokes("escape");
        settings.run_until_parked();
        assert_eq!(cx.windows().len(), 2);
        settings.simulate_keystrokes("secondary-w");
        settings.run_until_parked();
        assert_eq!(cx.windows().len(), 1);
        w.dispatch_action(menus::Settings);
        w.run_until_parked();
        let reopened = cx
            .windows()
            .into_iter()
            .find(|h| *h != main.into())
            .unwrap();
        let mut settings = VisualTestContext::from_window(reopened, cx);
        settings.run_until_parked();
        assert!(settings.debug_bounds("settings-sync").is_some());
        assert!(settings.debug_bounds("sync-body").is_none());
    }

    #[gpui::test]
    fn badge_only_shows_success_for_a_clean_vault(cx: &mut TestAppContext) {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
        let ssh = SshClient::new(runtime.handle().clone(), Arc::new(vault.clone()));
        cx.update(|cx| {
            gpui_component::init(cx);
            install(vault.clone(), cx);
        });
        let (_, w) = cx.add_window_view(|w, cx| {
            let hosts = cx.new(|cx| HostsPage::new(vault, vec![], vec![], w, cx));
            let workspace = cx.new(|cx| Workspace::new(hosts, ssh, w, cx));
            Root::new(workspace, w, cx)
        });
        w.run_until_parked();
        let sync = w.update(|_, cx| cx.global::<Shared>().0.clone());
        w.update(|_, cx| assert_eq!(sync.read(cx).phase(), Phase::Off));
        let button = w.debug_bounds("sync-indicator").unwrap();
        assert_eq!(button.size, size(px(30.), px(30.)));
        for (busy, failed, icon) in [
            (false, false, "sync-icon-cloud-sync"),
            (true, false, "sync-icon-sync-arrows"),
            (false, true, "sync-icon-cloud-error"),
        ] {
            w.update(|_, cx| {
                sync.update(cx, |s, cx| {
                    s.status.connected = true;
                    s.status.last = 100;
                    s.busy = busy;
                    s.error = failed.then(|| "Network unavailable".into());
                    cx.notify();
                });
            });
            w.run_until_parked();
            assert_eq!(w.debug_bounds("sync-indicator"), Some(button));
            let glyph = w.debug_bounds(icon).expect(icon);
            assert_eq!(glyph.size, size(px(20.), px(20.)));
            assert_eq!(glyph.center(), button.center());
        }
        w.update(|_, cx| {
            sync.update(cx, |s, _| {
                s.error = None;
                s.status.last = 0;
                assert_eq!(s.phase(), Phase::Checking);
                s.status.last = 100;
                assert_eq!(s.phase(), Phase::Synced);
                s.status.pending = 1;
                assert_eq!(s.phase(), Phase::Pending);
                s.deferred = true;
                assert_eq!(s.phase(), Phase::Waiting);
                s.status.paused = true;
                assert_eq!(s.phase(), Phase::Paused);
                s.error = Some("Network unavailable".into());
                assert_eq!(s.phase(), Phase::Failed);
                s.error = Some("2 conflicting records".into());
                s.conflict = true;
                assert_eq!(s.phase(), Phase::Conflict);
                s.busy = true;
                assert_eq!(s.phase(), Phase::Checking);
            })
        });
    }
}
