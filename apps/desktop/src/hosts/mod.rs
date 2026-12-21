mod advanced;
mod backspace;
mod chain;
mod confirmation;
mod context_menu;
mod credentials;
mod editor;
mod encoding;
mod forwarding;
mod groups;
mod import;
mod keychain;
mod known_hosts;
mod layout;
mod library;
mod logs;
mod options;
mod quick_connect;
mod style;
mod tags;
mod telnet;
#[cfg(test)]
mod tests;
mod themes;
use crate::snippets::SnippetLibrary;
use crate::theme::palette;
use editor::{Editor, field};
use gpui::{prelude::*, *};
use gpui_component::input::{InputEvent, InputState};
pub(crate) use known_hosts::Changed as KnownHostsChanged;
pub(crate) use layout::HostSort;
pub(crate) use style::outlined_field_in;
use terust_model::{
    Authentication, Endpoint, Host, HostGroup, HostId, HostProfile, KeyEntry, KnownHost, SshTarget,
};
use terust_vault::Vault;

pub(crate) fn init(cx: &mut App) {
    editor::init(cx);
    confirmation::init(cx);
}

#[derive(Clone)]
pub(crate) enum OpenSession {
    Local,
    Ssh(
        Box<HostProfile>,
        Box<terust_vault::LoginCredentials>,
        Option<HostId>,
    ),
}
impl EventEmitter<OpenSession> for HostsPage {}
#[derive(Clone, Copy)]
pub(crate) enum Destination {
    Mosh,
    Window,
    Workspace(Option<EntityId>),
    Telnet,
}
pub(crate) struct HostLaunch {
    pub hosts: Vec<(HostId, i64)>,
    pub destination: Destination,
}
impl EventEmitter<HostLaunch> for HostsPage {}
pub(crate) struct OpenFiles(pub(crate) HostId);
pub(crate) struct OpenMcp(pub(crate) HostId);
impl EventEmitter<OpenMcp> for HostsPage {}
impl EventEmitter<OpenFiles> for HostsPage {}
pub(crate) struct SessionEditorClosed(pub(crate) Option<SshTarget>);
impl EventEmitter<SessionEditorClosed> for HostsPage {}

pub(crate) struct HostCatalog {
    pub hosts: Vec<Host>,
    pub groups: Vec<HostGroup>,
    pub tags: Vec<String>,
    pub host_tags: std::collections::HashMap<HostId, Vec<String>>,
}

pub(crate) struct HostsPage {
    mosh_hosts: std::collections::HashSet<HostId>,
    pub(crate) workspace_targets: Vec<(EntityId, String)>,
    vault: Vault,
    hosts: Vec<Host>,
    groups: Vec<HostGroup>,
    group_editor: Option<groups::GroupEditor>,
    tags: tags::Tags,
    host_import: Option<import::HostImport>,
    keys: Vec<KeyEntry>,
    keychain_open: bool,
    forwarding: Option<Entity<forwarding::ForwardingPage>>,
    forwarding_open: bool,
    snippets_open: bool,
    snippets: Option<Entity<SnippetLibrary>>,
    terminal_snippets: Option<Entity<SnippetLibrary>>,
    key_draft: Option<keychain::KeyDraft>,
    key_search: Entity<InputState>,
    selected_key: Option<terust_model::KeyId>,
    search: Entity<InputState>,
    known_host_search: Entity<InputState>,
    quick_connection: Option<quick_connect::QuickConnection>,
    known_hosts: Option<Vec<KnownHost>>,
    known: known_hosts::ViewState,
    logs: Option<Entity<logs::LogsPage>>,
    pub(crate) results_focus: FocusHandle,
    card_focus: FocusHandle,
    group: Option<String>,
    selected: Option<HostId>,
    additional_selection: Vec<HostId>,
    range_anchor: Option<HostId>,
    // After insertion the focused element stays at the source's old position in the results.
    duplicate_focus_index: Option<usize>,
    editor: Option<Editor>,
    session_editor: bool,
    list: bool,
    sort: layout::HostSort,
    menu: Option<context_menu::HostMenu>,
    dialog: Option<confirmation::Dialog>,
    error: Option<String>,
}

impl HostsPage {
    pub(crate) fn launcher_path(&self, group: &str) -> String {
        if group.is_empty() {
            "Personal".into()
        } else {
            format!(
                "Personal / {}",
                groups::group_chain(&self.groups, group).join(" / ")
            )
        }
    }

    pub fn new(
        vault: Vault,
        hosts: Vec<Host>,
        groups: Vec<HostGroup>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = field("", "Find a host or ssh user@hostname...", w, cx);
        let tags = tags::Tags::new(&vault, w, cx);
        let known_host_search = field("", "Search", w, cx);
        let key_search = field("", "Search", w, cx);
        cx.subscribe_in(&search, w, |page, _, event, w, cx| match event {
            InputEvent::Change => {
                page.select(None);
                page.quick_connection = None;
                cx.notify();
            }
            InputEvent::PressEnter { .. } => page.quick_connect(w, cx),
            _ => {}
        })
        .detach();
        cx.subscribe(&known_host_search, |page, _, event: &InputEvent, cx| {
            match event {
                InputEvent::Change => {
                    page.known.selected.clear();
                    page.known.status = None;
                }
                InputEvent::Blur => page.known.searching = false,
                _ => {}
            }
            cx.notify();
        })
        .detach();
        cx.observe_global::<known_hosts::Changed>(|page, cx| page.refresh_library(cx))
            .detach();
        cx.subscribe(&key_search, |page, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                page.selected_key = None;
                cx.notify();
            }
        })
        .detach();
        cx.observe_window_activation(w, |page, w, cx| {
            if w.is_window_active() && page.editor.is_none() {
                page.refresh_library(cx);
            }
        })
        .detach();
        let results_focus = cx.focus_handle().tab_stop(true);
        results_focus.focus(w);
        let (keys, error) = match vault.keys() {
            Ok(keys) => (keys, None),
            Err(error) => (Vec::new(), Some(error.to_string())),
        };
        Self {
            workspace_targets: Vec::new(),
            mosh_hosts: vault.mosh_hosts().unwrap_or_default(),
            vault,
            hosts,
            groups,
            group_editor: None,
            tags,
            host_import: None,
            keys,
            keychain_open: false,
            forwarding: None,
            forwarding_open: false,
            snippets_open: false,
            snippets: None,
            terminal_snippets: None,
            key_draft: None,
            key_search,
            selected_key: None,
            search,
            known_host_search,
            quick_connection: None,
            known_hosts: None,
            known: Default::default(),
            logs: None,
            results_focus,
            card_focus: cx.focus_handle().tab_stop(true),
            group: None,
            selected: None,
            additional_selection: Vec::new(),
            range_anchor: None,
            duplicate_focus_index: None,
            editor: None,
            session_editor: false,
            list: false,
            sort: layout::HostSort::default(),
            menu: None,
            dialog: None,
            error,
        }
    }
    fn select(&mut self, host: Option<HostId>) {
        self.selected = host;
        self.additional_selection.clear();
        self.range_anchor = None;
        self.duplicate_focus_index = None;
    }

    fn is_selected(&self, id: HostId) -> bool {
        self.selected == Some(id) || self.additional_selection.contains(&id)
    }

    fn toggle_selection(&mut self, id: HostId) {
        self.duplicate_focus_index = None;
        self.range_anchor = None;
        if self.selected == Some(id) {
            self.selected = self.additional_selection.pop();
        } else if let Some(index) = self
            .additional_selection
            .iter()
            .position(|other| *other == id)
        {
            self.additional_selection.remove(index);
        } else if let Some(old_primary) = self.selected.replace(id) {
            self.additional_selection.push(old_primary);
        }
    }

    fn new_host(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.quick_connection = None;
        if self.editor.is_some() {
            self.close_editor(w, cx);
        }
        if self.editor.is_none() {
            self.select(None);
            self.edit(None, w, cx);
        }
    }

    fn edit(&mut self, host: Option<&Host>, w: &mut Window, cx: &mut Context<Self>) {
        let editor = match self.open_editor(host, w, cx) {
            Ok(editor) => editor,
            Err(error) => {
                self.report_error(error.to_string(), cx);
                return;
            }
        };
        if host.is_none() {
            editor.address.focus_handle(cx).focus(w);
        } else {
            editor.focus.focus(w);
        }
    }

    fn open_editor(
        &mut self,
        host: Option<&Host>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<&Editor> {
        anyhow::ensure!(
            self.finish_group(w, cx),
            "Finish editing the current group."
        );
        self.duplicate_focus_index = None;
        let password = host
            .map(|h| self.vault.password(h.id))
            .transpose()?
            .flatten()
            .unwrap_or_default();
        let telnet_password = host
            .filter(|h| h.profile.telnet.is_some())
            .map(|h| self.vault.telnet_password(h.id))
            .transpose()?
            .flatten()
            .unwrap_or_default();
        let port = match host {
            Some(host) if !self.vault.inherits_ssh_port(host.id)? => {
                Some(host.profile.target.endpoint.port)
            }
            _ => None,
        };
        let options = host
            .map(|h| self.vault.ssh_options(h.id))
            .transpose()?
            .unwrap_or_default();
        if let Some(host) = host {
            self.vault.check_host_revision(host.id, host.revision)?;
        }
        let editor = Editor::new(
            editor::EditorSeed {
                options,
                host,
                group: self.group.as_deref(),
                password: &password,
                telnet_password: &telnet_password,
                ssh_port: port,
                tags: host
                    .and_then(|host| self.tags.by_host.get(&host.id))
                    .cloned()
                    .unwrap_or_default(),
            },
            w,
            cx,
        );
        editor.set_port_hint(&self.vault, w, cx)?;
        self.error = None;
        cx.notify();
        Ok(self.editor.insert(editor))
    }
    fn persist(&mut self, cx: &App) -> anyhow::Result<Host> {
        let editor = self.editor.as_mut().expect("open host editor");
        let profile = editor.profile(cx)?;
        let inherits = editor.inherits_ssh_port(cx);
        if !editor.password_changed
            && !editor.options_changed
            && !editor.telnet.password_changed
            && let Some(existing) = self.hosts.iter().find(|h| {
                Some(h.id) == editor.id && h.revision == editor.revision && h.profile == profile
            })
            && self.vault.inherits_ssh_port(existing.id)? == inherits
            && !editor.tags.changed
        {
            self.vault
                .check_host_revision(existing.id, existing.revision)?;
            return Ok(existing.clone());
        }
        let password = editor.password.read(cx).value();
        let telnet_password = editor.telnet.password.read(cx).value();
        let saved = self.vault.save_reviewed_edit(
            editor.id.map(|id| (id, editor.revision)),
            &profile,
            terust_vault::HostEdits {
                inherit_ssh_port: inherits,
                options: editor.options_changed.then_some(&editor.options),
                password: editor.password_changed.then_some(password.as_ref()),
                telnet_password: editor
                    .telnet
                    .password_changed
                    .then_some(telnet_password.as_ref()),
                tags: editor.tags.changed.then_some(editor.tags.values.as_slice()),
            },
        )?;
        editor.options_changed = false;
        let id = saved.id;
        editor.revision = saved.revision;
        editor.password_changed = false;
        editor.telnet.password_changed = false;
        editor.tags.changed = false;
        if editor.options.mosh.is_some() {
            self.mosh_hosts.insert(id);
        } else {
            self.mosh_hosts.remove(&id);
        }
        if editor.id.replace(id).is_none() && !self.forwarding_open && editor.parent.is_none() {
            self.select(Some(id));
        }
        self.hosts = self.vault.hosts()?;
        self.groups = self.vault.host_groups()?;
        self.tags.reload(&self.vault)?;
        Ok(saved)
    }
    pub(crate) fn close_editor(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.cancel_enrollment(w, cx) {
            return;
        }
        if let Some(editor) = &self.editor
            && let Some(id) = editor.id
            && self.vault.check_host_revision(id, editor.revision).is_err()
        {
            self.confirm(confirmation::Confirmation::StaleHost, w, cx);
            return;
        }
        if self
            .editor
            .as_ref()
            .is_some_and(|e| e.id.is_some() && e.address_missing(cx))
        {
            self.confirm(confirmation::Confirmation::Discard, w, cx);
            return;
        }
        let target = if self
            .editor
            .as_ref()
            .is_some_and(|e| e.id.is_some() || !e.address.read(cx).value().trim().is_empty())
        {
            match self.persist(cx) {
                Ok(mut host) => match self.vault.ssh_port(host.id) {
                    Ok(port) => {
                        host.profile.target.endpoint.port = port;
                        Some(host.profile.target)
                    }
                    Err(error) => {
                        self.report_error(error.to_string(), cx);
                        return;
                    }
                },
                Err(error) => {
                    self.report_error(error.to_string(), cx);
                    return;
                }
            }
        } else {
            None
        };
        let saved_host = self.editor.as_ref().and_then(|e| e.id);
        if self.return_to_chain(saved_host, w, cx) {
            return;
        }
        self.editor = None;
        self.select(None);
        self.error = None;
        if std::mem::take(&mut self.session_editor) {
            cx.emit(SessionEditorClosed(target));
        } else if self.forwarding_open
            && let Some(page) = &self.forwarding
        {
            page.update(cx, |page, cx| page.return_from_host(saved_host, w, cx));
        } else {
            self.results_focus.focus(w);
        }
        cx.notify();
    }

    pub(crate) fn edit_session_host(
        &mut self,
        id: HostId,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        let host = self
            .vault
            .hosts()?
            .into_iter()
            .find(|host| host.id == id)
            .ok_or_else(|| anyhow::anyhow!("This host no longer exists."))?;
        self.open_editor(Some(&host), w, cx)?;
        self.session_editor = true;
        Ok(())
    }

    pub(crate) fn session_editor_open(&self) -> bool {
        self.session_editor
    }

    pub(crate) fn save_prompted_password(
        &self,
        id: HostId,
        target: &SshTarget,
        password: &str,
    ) -> anyhow::Result<()> {
        self.vault.save_prompted_password(id, target, password)
    }
    pub(crate) fn review_link(&mut self, link: &str, w: &mut Window, cx: &mut Context<Self>) {
        match self.vault.resolve_host_link(link) {
            Ok(id) => {
                if let Some(host) = self.hosts.iter().find(|h| h.id == id).cloned() {
                    self.select(Some(id));
                    self.edit(Some(&host), w, cx);
                } else {
                    self.report_error("This host is no longer available.".into(), cx);
                }
            }
            Err(e) => self.report_error(e.to_string(), cx),
        }
    }

    fn quick_connect(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.editor.is_some() {
            self.close_editor(w, cx);
            if self.editor.is_some() {
                return;
            }
        }
        let query = self.search.read(cx).value().trim().to_owned();
        if query.starts_with("terust:") {
            match self
                .vault
                .resolve_host_link(&query)
                .and_then(|id| self.saved_connection(id))
            {
                Ok(request) => self.open(request, cx),
                Err(e) => self.report_error(e.to_string(), cx),
            }
            return;
        }
        if query.is_empty() {
            return;
        }
        let mut matches = self
            .hosts
            .iter()
            .filter(|h| h.profile.label.eq_ignore_ascii_case(&query));
        if let Some(host) = matches.next() {
            if matches.next().is_some() {
                self.report_error(
                    "Select a host to connect. Multiple hosts have this name.".into(),
                    cx,
                );
                return;
            }
            self.connect_host(host.clone(), cx);
            return;
        }
        if let Some(command) = query.strip_prefix("ssh ") {
            self.prepare_quick_connection(command, w, cx);
            return;
        }
        let target = query.as_str();
        let user = terust_platform::local_user().unwrap_or_default();
        let (user, address) = target.rsplit_once('@').unwrap_or((&user, target));
        let target = SshTarget {
            endpoint: Endpoint {
                address: address.into(),
                port: 22,
            },
            username: user.into(),
            auth: Authentication::Password,
        };
        if let Err(error) = target.validate() {
            self.report_error(error.to_string(), cx);
            return;
        }
        self.open(
            OpenSession::Ssh(
                Box::new(HostProfile {
                    label: query,
                    agent_forwarding: false,
                    host_chain: Vec::new(),
                    ssh_theme: None,
                    backspace: Default::default(),
                    telnet: None,
                    group: String::new(),
                    target,
                }),
                Default::default(),
                None,
            ),
            cx,
        );
    }
    pub(crate) fn report_error(&mut self, message: String, cx: &mut Context<Self>) {
        self.error = Some(message);
        cx.notify();
    }
    fn selected_hosts(&self, cx: &App) -> Vec<(HostId, i64)> {
        let query = self.search.read(cx).value().to_lowercase();
        let mut hosts: Vec<_> = self
            .visible_hosts(query.trim())
            .filter(|h| self.is_selected(h.id))
            .collect();
        self.sort.order(&mut hosts);
        hosts.into_iter().map(|h| (h.id, h.revision)).collect()
    }
    fn connect_selected(&mut self, cx: &mut Context<Self>) {
        self.connect_selection(false, cx);
    }
    fn connect_selection(&mut self, ssh_only: bool, cx: &mut Context<Self>) {
        let requests = self
            .selected_hosts(cx)
            .into_iter()
            .map(|(id, _)| self.saved_connection(id))
            .collect::<anyhow::Result<Vec<_>>>();
        match requests {
            Ok(requests) => {
                for mut request in requests {
                    if ssh_only && let OpenSession::Ssh(_, credentials, _) = &mut request {
                        credentials.options.mosh = None;
                    }
                    self.open(request, cx);
                }
            }
            Err(error) => self.report_error(error.to_string(), cx),
        }
    }
    fn connect_host(&mut self, host: Host, cx: &mut Context<Self>) {
        match self.saved_connection(host.id) {
            Ok(request) => {
                self.select(Some(host.id));
                self.open(request, cx);
            }
            Err(error) => self.report_error(error.to_string(), cx),
        }
    }
    pub(crate) fn saved_connection(&self, id: HostId) -> anyhow::Result<OpenSession> {
        let login = self.vault.login(id)?;
        Ok(OpenSession::Ssh(
            Box::new(login.host.profile),
            Box::new(login.credentials),
            Some(id),
        ))
    }

    pub(crate) fn saved_hosts(&self) -> anyhow::Result<Vec<Host>> {
        self.vault.hosts()
    }

    pub(crate) fn log_tags(&self, id: HostId) -> Vec<String> {
        self.tags.by_host.get(&id).cloned().unwrap_or_default()
    }

    pub(crate) fn host_catalog(&self) -> anyhow::Result<HostCatalog> {
        Ok(HostCatalog {
            hosts: self.saved_hosts()?,
            groups: self.vault.host_groups()?,
            tags: self.vault.tags()?,
            host_tags: self.vault.host_tags()?,
        })
    }

    pub(crate) fn terminal_settings(&self) -> terust_model::TerminalSettings {
        self.vault.terminal_settings().unwrap_or_default()
    }

    pub(crate) fn vault(&self) -> Vault {
        self.vault.clone()
    }

    pub(crate) fn save_terminal_settings(
        &self,
        settings: &terust_model::TerminalSettings,
    ) -> anyhow::Result<()> {
        self.vault.save_terminal_settings(settings)
    }

    pub(crate) fn focus_navigation(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.editor.is_none() {
            self.refresh_library(cx);
        }
        self.results_focus.focus(w);
    }

    pub(crate) fn page_title(&self) -> &'static str {
        if self.logs.is_some() {
            "Logs"
        } else if self.known_hosts.is_some() {
            "Known Hosts"
        } else if self.keychain_open {
            "Keychain"
        } else if self.forwarding_open {
            "Port Forwarding"
        } else if self.snippets_open {
            "Snippets"
        } else {
            "Hosts"
        }
    }

    pub(crate) fn focus_search(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.logs.is_some()
            || self.menu.is_some()
            || self.dialog.is_some()
            || self.host_import.is_some()
        {
            return;
        }
        if self.known_hosts.is_some() {
            self.open_known_search(w, cx);
        } else if self.keychain_open {
            self.key_search.focus_handle(cx).focus(w);
        } else if self.forwarding_open {
            if let Some(page) = &self.forwarding {
                page.read(cx).search.focus_handle(cx).focus(w);
            }
        } else if self.snippets_open {
            if let Some(page) = &self.snippets {
                page.update(cx, |s, cx| s.focus_search(w, cx));
            }
        } else {
            self.search.focus_handle(cx).focus(w);
        }
    }

    pub(crate) fn install_snippets(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<SnippetLibrary>, Entity<SnippetLibrary>) {
        let library = cx.new(|cx| SnippetLibrary::new(self.vault.clone(), false, w, cx));
        let terminal = cx.new(|cx| SnippetLibrary::new(self.vault.clone(), true, w, cx));
        self.snippets = Some(library.clone());
        self.terminal_snippets = Some(terminal.clone());
        (library, terminal)
    }

    fn finish_snippets(&self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        !self.snippets_open
            || self
                .snippets
                .as_ref()
                .is_none_or(|s| s.update(cx, |s, cx| s.finish(w, cx)))
    }

    pub(crate) fn show_snippets(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.snippets_open {
            return;
        }
        self.navigate(None, w, cx);
        if self.forwarding_open
            || self.editor.is_some()
            || self.group_editor.is_some()
            || self.key_draft.is_some()
        {
            return;
        }
        if let Some(snippets) = &self.snippets {
            snippets.update(cx, |library, cx| library.open(w, cx));
            self.snippets_open = true;
            cx.notify();
        }
    }

    pub(crate) fn editing_for_sync(&self, cx: &App) -> bool {
        self.editor.is_some()
            || self.group_editor.is_some()
            || self.key_draft.is_some()
            || self.dialog.is_some()
            || self.host_import.is_some()
            || self
                .forwarding
                .as_ref()
                .is_some_and(|f| f.read(cx).editing())
            || self.snippets.as_ref().is_some_and(|s| s.read(cx).editing())
            || self
                .terminal_snippets
                .as_ref()
                .is_some_and(|s| s.read(cx).editing())
    }

    pub(crate) fn after_sync(&mut self, cx: &mut Context<Self>) {
        self.refresh_library(cx);
        if let Some(f) = &self.forwarding {
            f.update(cx, |f, cx| f.load(cx));
        }
        for s in self.snippets.iter().chain(&self.terminal_snippets) {
            s.update(cx, |s, cx| s.reload(cx));
        }
    }

    fn refresh_library(&mut self, cx: &mut Context<Self>) {
        if let Err(error) = self.tags.reload(&self.vault) {
            self.report_error(error.to_string(), cx);
        }
        self.reload_keys(cx);
        if self.known_hosts.is_some() {
            self.reload_known_hosts(cx);
        }
        match self
            .vault
            .hosts()
            .and_then(|hosts| Ok((hosts, self.vault.host_groups()?)))
        {
            Ok((hosts, groups)) => {
                self.mosh_hosts = self.vault.mosh_hosts().unwrap_or_default();
                if self.hosts != hosts && !self.additional_selection.is_empty() {
                    self.select(None);
                }
                self.hosts = hosts;
                self.groups = groups;
            }
            Err(error) => self.report_error(error.to_string(), cx),
        }
        cx.notify();
    }

    fn open(&mut self, request: OpenSession, cx: &mut Context<Self>) {
        self.duplicate_focus_index = None;
        self.editor = None;
        self.quick_connection = None;
        self.session_editor = false;
        self.error = None;
        cx.emit(request);
        cx.notify();
    }
}
impl Render for HostsPage {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.session_editor {
            return div()
                .relative()
                .w(px(style::DRAWER_WIDTH))
                .max_w(relative(style::HOST_DRAWER_MAX_RATIO))
                .flex_shrink_0()
                .h_full()
                .when_some(self.editor.as_ref(), |view, editor| {
                    view.child(editor.render(self, w, cx).max_w_full())
                })
                .when_some(self.dialog.as_ref(), |view, dialog| {
                    view.child(dialog.render(w, cx))
                })
                .into_any_element();
        }
        div()
            .size_full()
            .flex()
            .bg(rgb(palette().canvas))
            .text_color(rgb(palette().ink))
            .text_size(px(14.))
            .relative()
            .capture_key_down(cx.listener(|page, e: &KeyDownEvent, w, cx| {
                if page.logs.is_some() || page.menu.is_some() || page.dialog.is_some() {
                    return;
                }
                let key = &e.keystroke;
                if page.known_hosts.is_some() {
                    page.known_key_down(e, w, cx);
                    return;
                }
                if page.host_import.is_some()
                    && key.key == "escape"
                    && key.modifiers == Modifiers::default()
                {
                    page.close_import(w, cx);
                    w.prevent_default();
                    cx.stop_propagation();
                    return;
                }
                if page.tags.open && key.key == "escape" && key.modifiers == Modifiers::default() {
                    page.close_tag_menu(w, cx);
                    w.prevent_default();
                    cx.stop_propagation();
                    return;
                }
                if key.modifiers == Modifiers::secondary_key() {
                    if page.keychain_open || page.forwarding_open || page.snippets_open {
                        return;
                    }
                    match key.key.as_str() {
                        "f" => page.search.focus_handle(cx).focus(w),
                        "w" if page.editor.is_some() => page.close_editor(w, cx),
                        "w" if page.group_editor.is_some() => {
                            page.finish_group(w, cx);
                        }
                        _ => return,
                    }
                    w.prevent_default();
                    cx.stop_propagation();
                }
            }))
            .child(self.sidebar(cx))
            .map(|body| {
                if let Some(logs) = &self.logs {
                    body.child(logs.clone())
                } else if let Some(snippets) = self.snippets.as_ref().filter(|_| self.snippets_open)
                {
                    body.child(snippets.clone())
                } else if let Some(forwarding) =
                    self.forwarding.as_ref().filter(|_| self.forwarding_open)
                {
                    body.child(forwarding.clone())
                } else {
                    body.child(match &self.known_hosts {
                        Some(_) => self.known_hosts_view(w, cx),
                        None if self.keychain_open => self.keychain_view(w, cx),
                        None => self.library(w, cx),
                    })
                }
            })
            .when_some(self.editor.as_ref(), |s, e| s.child(e.render(self, w, cx)))
            .when_some(self.group_editor.as_ref(), |s, group| {
                s.child(group.render(&self.groups, self.error.as_deref(), cx))
            })
            .when_some(self.menu.as_ref(), |s, menu| s.child(menu.render()))
            .when_some(self.dialog.as_ref(), |s, d| s.child(d.render(w, cx)))
            .when_some(self.host_import.as_ref(), |s, import| {
                s.child(import.render(cx))
            })
            .into_any_element()
    }
}
