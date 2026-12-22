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

pub(crate) mod approval;
mod details;
mod groups;
mod view;
use gpui_component::input::{InputEvent, InputState};
use groups::{Key, Status};
use std::collections::BTreeSet;

#[derive(Clone, Copy)]
pub(crate) enum Manage {
    Settings,
    Access {
        client: i64,
        host: terust_model::HostId,
    },
}
impl EventEmitter<Manage> for ActivityPage {}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Page {
    #[default]
    Overview,
    Activity,
    Access,
}

#[derive(Default)]
struct Filters {
    agent: Option<i64>,
    host: Option<i64>,
    result: Option<ResultFilter>,
    hours: Option<i64>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum ResultFilter {
    Attention,
    Status(Status),
}
struct Permission {
    access: &'static str,
    files: &'static str,
}
use details::Detail;

struct Hub {
    path: std::path::PathBuf,
    runtime: Handle,
    vault: Vault,
    monitor: Option<Monitor>,
    http: Option<terust_mcp::http::Listener>,
    reports: Vec<(u64, Report)>,
    approvals: approval::Queue,
    error: Option<String>,
}
struct Shared(Entity<Hub>);
impl Global for Shared {}
struct ClientsChanged;
impl Global for ClientsChanged {}
pub(crate) struct Changed;
impl Global for Changed {}

pub(crate) fn install(vault: Vault, path: &std::path::Path, runtime: Handle, cx: &mut App) {
    let hub = cx.new(|cx: &mut Context<Hub>| {
        cx.on_app_quit(|hub, _| {
            let listener = hub.http.take();
            async move {
                if let Some(listener) = listener {
                    listener.shutdown().await;
                }
            }
        })
        .detach();
        cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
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
            http: None,
            reports: vec![],
            approvals: Default::default(),
            error: None,
        }
    });
    cx.set_global(Shared(hub));
    refresh(cx);
}
pub(crate) fn refresh(cx: &mut App) {
    cx.set_global(preferences::LogsChanged);
    cx.set_global(ClientsChanged);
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
                s.approvals = Default::default();
            }
            if let Some(monitor) = &s.monitor
                && s.vault.mcp_http_enabled().unwrap_or(false)
            {
                if !s.http.as_ref().is_some_and(|h| h.running()) {
                    match terust_mcp::http::Listener::start(
                        s.vault.clone(),
                        monitor.local_control(),
                        if cfg!(test) {
                            0
                        } else {
                            terust_mcp::http::PORT
                        },
                        &s.runtime,
                    ) {
                        Ok(listener) => s.http = Some(listener),
                        Err(_) => {
                            s.error = Some(format!(
                                "Cannot listen on {}. Check for a port conflict and retry.",
                                terust_mcp::http::endpoint()
                            ));
                        }
                    }
                }
            } else {
                s.http = None;
            }
            cx.set_global(Changed);
        });
    } else {
        cx.set_global(Changed);
    }
}
pub(crate) fn http_running(cx: &App) -> bool {
    cx.try_global::<Shared>()
        .and_then(|s| s.0.read(cx).http.as_ref())
        .is_some_and(|h| h.running())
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
        if self.http.as_ref().is_some_and(|h| !h.running()) {
            self.http = None;
            self.error = Some("Local HTTP stopped. Check the listener and retry.".into());
            cx.set_global(Changed);
        }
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
            self.approvals.sync(&reports);
            self.reports = reports;
            if different {
                cx.set_global(preferences::LogsChanged);
            }
            cx.set_global(Changed);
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
    hosts: BTreeMap<i64, String>,
    grants: BTreeMap<i64, BTreeMap<i64, Permission>>,
    page: Page,
    filters: Filters,
    input: Entity<InputState>,
    expanded: BTreeSet<Key>,
    collapsed: BTreeSet<(Key, i64)>,
    clients: BTreeMap<i64, String>,
    selected: Option<(u64, u64)>,
    detail: Option<Detail>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    pub(crate) error: Option<String>,
}
impl ActivityPage {
    pub fn new(vault: Vault, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(w, cx).placeholder("Search activity"));
        cx.subscribe(&input, |s, _, e: &InputEvent, cx| {
            if matches!(e, InputEvent::Change) {
                s.scroll.set_offset(Point::default());
                cx.notify()
            }
        })
        .detach();
        cx.observe_global::<ClientsChanged>(|s, cx| {
            s.load_clients();
            cx.notify()
        })
        .detach();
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
            hosts: Default::default(),
            grants: Default::default(),
            page: Page::Overview,
            filters: Default::default(),
            expanded: Default::default(),
            collapsed: Default::default(),
            input,
            clients: Default::default(),
            selected: None,
            detail: None,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            error: None,
        };
        page.load();
        page.load_clients();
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
    }
    fn load_clients(&mut self) {
        use terust_vault::mcp::{Access, Files};
        // The local directory includes hosts that no client may access.
        // Keep the grant maps sparse so Overview still counts actual grants.
        self.hosts = self
            .vault
            .hosts()
            .unwrap_or_else(|e| {
                self.error = Some(e.to_string());
                Vec::new()
            })
            .into_iter()
            .map(|h| {
                let label = if h.profile.label.is_empty() {
                    h.profile.target.endpoint.address
                } else {
                    h.profile.label
                };
                (h.id.0, visible(&label))
            })
            .collect();
        self.clients = self
            .vault
            .mcp_clients()
            .unwrap_or_else(|e| {
                self.error = Some(e.to_string());
                Vec::new()
            })
            .into_iter()
            .map(|c| (c.id, c.label))
            .collect();
        self.grants.clear();
        for id in self.clients.keys() {
            match self.vault.mcp_grants(*id) {
                Ok(grants) => {
                    self.grants.insert(
                        *id,
                        grants
                            .into_iter()
                            .map(|g| {
                                let permission = Permission {
                                    access: match g.policy.access {
                                        Access::Full => "Full access",
                                        Access::ReadOnly => "Read only",
                                        Access::AskBeforeChanges => "Ask before changes",
                                        Access::Ask => "Ask every time",
                                        Access::SnippetsOnly => "Snippets only",
                                        Access::Disabled => "Disabled",
                                    },
                                    files: match g.policy.files {
                                        Files::Disabled => "SFTP off",
                                        Files::Read => "SFTP read",
                                        Files::Write if g.policy.access == Access::Full => {
                                            "SFTP write"
                                        }
                                        Files::Write => "SFTP ask to write",
                                    },
                                };
                                (g.host.id.0, permission)
                            })
                            .collect(),
                    );
                }
                Err(e) => self.error = Some(e.to_string()),
            }
        }
        // Activity can still show records for a revoked client or deleted host.
        if self.page == Page::Access {
            self.filters.agent = self
                .filters
                .agent
                .filter(|id| self.clients.contains_key(id));
            self.filters.host = self.filters.host.filter(|id| self.hosts.contains_key(id));
        }
    }
    pub(crate) fn refresh_data(&mut self, cx: &mut Context<Self>) {
        // A short-lived helper can finish between two monitor snapshots. Host
        // edits may also have invalidated a grant since leaving this page.
        self.error = None;
        self.load();
        self.load_clients();
        cx.notify()
    }
    pub(crate) fn take_focus(&self, w: &mut Window) {
        self.focus.focus(w)
    }
    pub(crate) fn search(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.page != Page::Activity {
            self.navigate(Page::Activity, Filters::default(), w, cx);
        }
        self.detail = None;
        self.scroll.set_offset(Point::default());
        self.input.focus_handle(cx).focus(w);
        cx.notify();
    }
    fn navigate(&mut self, page: Page, filters: Filters, w: &mut Window, cx: &mut Context<Self>) {
        self.page = page;
        self.filters = filters;
        self.scroll.set_offset(Point::default());
        self.input.update(cx, |s, cx| s.set_value("", w, cx));
        self.detail = None;
        self.selected = None;
        self.take_focus(w);
        cx.notify();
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
