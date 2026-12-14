//! Desktop observes agents over authenticated local IPC. No terminal owns them.
use crate::{
    icons::icon,
    preferences,
    theme::palette,
    ui::{col, row},
};
use gpui::{prelude::*, *};
use std::{collections::BTreeMap, time::Duration};
use terust_automation::ipc::{self, Action as Control, Monitor, Report};
use terust_vault::{Vault, mcp::Audit};
use tokio::runtime::Handle;

mod details;
use details::Detail;

struct Hub {
    path: std::path::PathBuf,
    runtime: Handle,
    vault: Vault,
    monitor: Option<Monitor>,
    reports: Vec<(u64, Report)>,
    prompting: bool,
    reviewed: std::collections::BTreeSet<(u64, u64)>,
    error: Option<String>,
}
struct Shared(Entity<Hub>);
impl Global for Shared {}
pub(crate) struct Changed;
impl Global for Changed {}

pub(crate) fn install(vault: Vault, path: &std::path::Path, runtime: Handle, cx: &mut App) {
    let hub = cx.new(|cx: &mut Context<Hub>| {
        cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(400))
                    .await;
                if weak.update(cx, |s, cx| s.tick(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        Hub {
            path: ipc::socket_path(path),
            vault,
            runtime,
            monitor: None,
            reports: vec![],
            prompting: false,
            reviewed: Default::default(),
            error: None,
        }
    });
    cx.set_global(Shared(hub));
    refresh(cx);
}
pub(crate) fn refresh(cx: &mut App) {
    cx.set_global(preferences::LogsChanged);
    if let Some(shared) = cx.try_global::<Shared>() {
        shared.0.clone().update(cx, |s, cx| {
            s.error = None;
            if s.vault.mcp_enabled().unwrap_or(false) {
                if s.monitor.is_none() {
                    let start =
                        || Monitor::start(s.path.clone(), s.vault.mcp_control_key()?, &s.runtime);
                    match start() {
                        Ok(m) => s.monitor = Some(m),
                        Err(e) => s.error = Some(e.to_string()),
                    }
                }
            } else {
                s.monitor = None;
                s.reports.clear();
                s.reviewed.clear();
            }
            cx.set_global(Changed);
        });
    } else {
        cx.set_global(Changed);
    }
}
pub(crate) fn reports(cx: &App) -> &[(u64, Report)] {
    cx.try_global::<Shared>()
        .map(|s| s.0.read(cx).reports.as_slice())
        .unwrap_or_default()
}
pub(crate) fn error(cx: &App) -> Option<String> {
    cx.try_global::<Shared>()
        .and_then(|s| s.0.read(cx).error.clone())
}
fn send(peer: u64, action: Control, cx: &App) {
    if let Some(m) = cx
        .try_global::<Shared>()
        .and_then(|s| s.0.read(cx).monitor.as_ref())
    {
        m.send(peer, action);
    }
}

impl Hub {
    fn tick(&mut self, cx: &mut Context<Self>) {
        let Some(m) = &self.monitor else { return };
        let reports = m.reports();
        if self.reports != reports {
            let different = self.reports.len() != reports.len()
                || reports.iter().any(|(id, r)| {
                    !self
                        .reports
                        .iter()
                        .any(|(old, s)| old == id && r.revision == s.revision)
                });
            self.reports = reports;
            self.reviewed.retain(|(peer, id)| {
                self.reports.iter().any(|(p, r)| {
                    peer == p && r.jobs.iter().any(|j| j.id == *id && j.approval.is_some())
                })
            });
            if different {
                cx.set_global(preferences::LogsChanged);
            }
            cx.set_global(Changed);
        }
        if self.prompting {
            return;
        }
        let Some(window) = cx.active_window().or_else(|| cx.windows().first().copied()) else {
            return;
        };
        for (peer, r) in &self.reports {
            let peer = *peer;
            for job in &r.jobs {
                let Some(request) = &job.approval else {
                    continue;
                };
                if self.reviewed.contains(&(peer, job.id)) {
                    continue;
                }
                let id = job.id;
                let message = format!(
                    "Allow {} to execute on {}?",
                    visible(&r.label),
                    visible(&job.label)
                );
                let detail = visible(request);
                let Ok(answer) = window.update(cx, |_, w, cx| {
                    w.prompt(
                        PromptLevel::Warning,
                        &message,
                        Some(&detail),
                        &["Deny", "Allow Once"],
                        cx,
                    )
                }) else {
                    return;
                };
                self.reviewed.insert((peer, id));
                self.prompting = true;
                cx.spawn(async move |weak, cx| {
                    let allowed = answer.await == Ok(1);
                    let _ = weak.update(cx, |s, _| {
                        s.prompting = false;
                        if let Some(m) = &s.monitor
                            && s.reviewed.contains(&(peer, id))
                        {
                            m.send(
                                peer,
                                if allowed {
                                    Control::Allow(id)
                                } else {
                                    Control::Deny(id)
                                },
                            );
                        }
                    });
                })
                .detach();
                return;
            }
        }
    }
}
fn visible(text: &str) -> String {
    text.chars().flat_map(|c|if (c.is_control()&&c!='\n')||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{200b}'..='\u{200f}'){
    c.escape_unicode().collect::<Vec<_>>()
 }else{vec![c]}).collect()
}

pub(crate) struct ActivityPage {
    vault: Vault,
    history: Vec<Audit>,
    clients: BTreeMap<i64, String>,
    selected: Option<(u64, u64)>,
    detail: Option<Detail>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    error: Option<String>,
}
impl ActivityPage {
    pub fn new(vault: Vault, cx: &mut Context<Self>) -> Self {
        cx.observe_global::<Changed>(|_, cx| {
            cx.notify();
        })
        .detach();
        cx.observe_global::<preferences::LogsChanged>(|s, cx| {
            s.load();
            cx.notify();
        })
        .detach();
        let mut page = Self {
            vault,
            history: vec![],
            clients: Default::default(),
            selected: None,
            detail: None,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            error: None,
        };
        page.load();
        page
    }
    fn load(&mut self) {
        match self.vault.recent_activity() {
            Ok(entries) => {
                self.history = entries;
                self.refresh_detail();
            }
            Err(e) => {
                self.detail = None;
                self.history.clear();
                self.error = Some(e.to_string());
            }
        }
        self.clients = self
            .vault
            .mcp_clients()
            .unwrap_or_default()
            .into_iter()
            .map(|c| (c.id, c.label))
            .collect();
    }
    fn action(key: usize, text: &'static str, peer: u64, action: Control) -> Stateful<Div> {
        row()
            .id((text, key))
            .rounded(px(8.))
            .px_2()
            .h(px(28.))
            .cursor_pointer()
            .text_color(rgb(0x248ff2))
            .hover(|s| s.bg(rgb(palette().hover)))
            .child(text)
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                send(peer, action.clone(), cx);
            })
    }
    fn revoke(&self, client: i64, label: &str, w: &mut Window, cx: &mut Context<Self>) {
        let answer = w.prompt(
            PromptLevel::Warning,
            &format!("Revoke access for {label}?"),
            Some("This disconnects the client and removes its permissions."),
            &["Cancel", "Revoke"],
            cx,
        );
        cx.spawn(async move |weak, cx| {
            if answer.await == Ok(1) {
                let _ = weak.update(cx, |s, cx| {
                    if let Err(e) = s.vault.revoke_mcp_client(client) {
                        s.error = Some(e.to_string());
                    }
                    refresh(cx);
                });
            }
        })
        .detach();
    }
}
impl Render for ActivityPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette();
        let reports = reports(cx).to_vec();
        let panel = || {
            col()
                .w_full()
                .rounded(px(15.))
                .bg(rgb(p.surface))
                .p(px(16.))
                .gap(px(10.))
                .flex_none()
        };
        let action = Self::action;
        let mut body = col()
            .id("agent-activity")
            .debug_selector(|| "agent-activity".into())
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                if e.keystroke.key == "escape" && s.detail.is_some() {
                    s.back(w, cx);
                    cx.stop_propagation();
                    w.prevent_default();
                }
            }))
            .flex_1()
            .min_w_0()
            .h_full()
            .p(px(18.))
            .gap(px(16.));
        if let Some(detail) = &self.detail {
            return body.child(self.detail_view(detail, cx));
        }
        body = body
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(
                row()
                    .justify_between()
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(18.))
                            .child("Agent Activity"),
                    )
                    .child(
                        div()
                            .text_color(rgb(p.muted))
                            .child(format!("{} connected", reports.len())),
                    ),
            )
            .when_some(error(cx).or(self.error.clone()), |d, e| {
                d.child(div().text_color(rgb(p.error)).child(e))
            });
        if reports.is_empty() {
            body = body.child(panel().child(
                row().gap_3().child(icon("bolt", 18., p.muted)).child(
                    if self.vault.mcp_enabled().unwrap_or(false) {
                        "No connected agents"
                    } else {
                        "MCP is disabled. Enable it in Settings → MCP."
                    },
                ),
            ));
        }
        for (peer, r) in reports {
            let id = r.client;
            let name = r.label.clone();
            let mut card = panel().child(
                row()
                    .gap_2()
                    .child(icon("bolt", 16., p.success))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .flex_1()
                            .truncate()
                            .child(r.label.clone()),
                    )
                    .child(
                        div()
                            .text_color(rgb(p.muted))
                            .child(format!("{} active", r.jobs.len())),
                    )
                    .child(
                        row()
                            .id(("revoke", peer as usize))
                            .cursor_pointer()
                            .text_color(rgb(p.error))
                            .child("Revoke")
                            .on_click(cx.listener(move |s, _, w, cx| s.revoke(id, &name, w, cx))),
                    ),
            );
            for (host, label) in r.connections {
                card = card.child(
                    row()
                        .gap_2()
                        .child(icon("server", 14., p.muted))
                        .child(div().flex_1().truncate().child(label))
                        .child(action(
                            host as usize,
                            "Disconnect",
                            peer,
                            Control::Disconnect(host),
                        )),
                );
            }
            for j in r.jobs {
                let id = j.id;
                let selected = self.selected == Some((peer, id));
                card = card.child(
                    row()
                        .id(("job", id as usize))
                        .gap_2()
                        .cursor_pointer()
                        .border_t_1()
                        .border_color(rgb(p.line))
                        .pt_2()
                        .child(
                            div()
                                .flex_1()
                                .truncate()
                                .child(format!("{} · {}", j.label, j.operation)),
                        )
                        .child(div().text_color(rgb(p.muted)).child(format!(
                            "{}   {:.1}s",
                            j.status,
                            j.duration as f64 / 1000.
                        )))
                        .child(action(id as usize, "Cancel", peer, Control::Cancel(id)))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.selected = (!selected).then_some((peer, id));
                            cx.notify();
                        })),
                );
                if let Some(cmd) = j.approval {
                    card = card
                        .child(
                            div()
                                .font_family(crate::terminal::themes::UI_MONO)
                                .whitespace_normal()
                                .child(visible(&cmd)),
                        )
                        .child(
                            row()
                                .justify_end()
                                .gap_2()
                                .child(action(id as usize, "Deny", peer, Control::Deny(id)))
                                .child(action(id as usize, "Allow Once", peer, Control::Allow(id))),
                        );
                } else if selected {
                    card = card.child(
                        div()
                            .font_family(crate::terminal::themes::UI_MONO)
                            .whitespace_normal()
                            .text_color(rgb(p.muted))
                            .child(if j.preview.is_empty() {
                                "No recorded output".into()
                            } else {
                                j.preview
                            }),
                    );
                }
            }
            body = body.child(div().id(("peer", peer as usize)).flex_none().child(card));
        }
        let mut table = panel().child(div().font_weight(FontWeight::BOLD).child("Recent activity"));
        let line = |when: String,
                    client: String,
                    host: String,
                    op: String,
                    status: String,
                    audit: Option<&Audit>| {
            row()
                .gap_2()
                .h(px(40.))
                .flex_none()
                .border_t_1()
                .border_color(rgb(p.line))
                .child(
                    div()
                        .w(px(94.))
                        .text_size(px(12.))
                        .text_color(rgb(p.muted))
                        .child(when),
                )
                .children(
                    [client, host, op]
                        .into_iter()
                        .map(|t| div().flex_1().min_w_0().truncate().child(t)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .when_some(audit, |d, a| match a.outcome.as_str() {
                            "completed" => d,
                            "timed_out" | "cancelled" => d.text_color(rgb(p.warning)),
                            _ => d.text_color(rgb(p.error)),
                        })
                        .child(status),
                )
                .child(
                    row()
                        .w(px(38.))
                        .justify_end()
                        .gap_2()
                        .flex_none()
                        .when_some(audit, |d, a| {
                            d.when(a.log.is_some(), |d| d.child(icon("terminal", 16., p.info)))
                                .child(icon("chevron-right", 14., p.muted))
                        }),
                )
        };
        if self.history.is_empty() {
            table = table.child(div().text_color(rgb(p.muted)).child("No agent tasks yet"));
        } else {
            table = table.child(
                line(
                    "Date".into(),
                    "Agent".into(),
                    "Host".into(),
                    "Operation".into(),
                    "Result".into(),
                    None,
                )
                .font_weight(FontWeight::SEMIBOLD),
            );
        }
        for a in &self.history {
            let when = chrono::DateTime::from_timestamp(a.created, 0)
                .map(|t| {
                    t.with_timezone(&chrono::Local)
                        .format("%b %-d %H:%M")
                        .to_string()
                })
                .unwrap_or_default();
            let id = a.id;
            table = table.child(
                line(
                    when,
                    self.agent_label(a),
                    self.host_label(a),
                    a.operation.clone(),
                    format!("{} · {:.1}s", a.outcome, a.duration as f64 / 1000.),
                    Some(a),
                )
                .id(("audit", id as usize))
                .debug_selector(move || format!("activity-row-{id}"))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(p.hover)))
                .on_click(cx.listener(move |s, _, w, cx| s.open_detail(id, w, cx))),
            );
        }
        body.child(table)
    }
}
