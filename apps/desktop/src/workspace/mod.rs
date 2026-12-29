mod appearance;
mod host_launch;
mod launcher;
mod mosh;
mod settings;
pub(crate) use settings::refresh_shortcuts;
mod sftp;
mod split;
mod tab_bar;
mod tools;
use crate::theme::palette;
use crate::{
    hosts::{HostsPage, OpenFiles, OpenSession, SessionEditorClosed},
    menus,
    snippets::{SnippetLibrary, UseSnippet},
    terminal::{SessionAction, SessionKind, Terminal},
    ui::*,
};
use gpui::{prelude::*, *};
use std::collections::HashMap;
use terust_model::{HostId, HostProfile, SavedSession, SshTarget, TerminalSettings};
use terust_ssh::SshClient;
use terust_vault::Vault;
pub(crate) use tools::TerminalInput;

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum SidePanel {
    Search,
    Snippets,
    Appearance,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pinned {
    Sftp,
    Agents,
}

/// Owns navigation and session lifetimes. The hosts feature emits connection requests.
pub(crate) struct Workspace {
    approvals: Entity<crate::agents::approval::Overlay>,
    hosts: Entity<HostsPage>,
    ssh: SshClient,
    tabs: Vec<(String, Entity<Terminal>)>,
    launcher: launcher::Launcher,
    tab_strip: tab_bar::Strip,
    active: Option<Entity<Terminal>>,
    editing_host: Option<Entity<Terminal>>,
    session_page_focus: FocusHandle,
    sftp: Option<Entity<sftp::FileBrowser>>,
    sftp_state: sftp::FileBrowserState,
    pinned: Option<Pinned>,
    agents: Option<Entity<crate::agents::ActivityPage>>,
    splits: HashMap<EntityId, split::Split>,
    session_sources: HashMap<EntityId, SavedSession>,
    layout_vault: Option<Vault>,
    saved_split: Option<EntityId>,
    snippets: Entity<SnippetLibrary>,
    side_panel: Option<SidePanel>,
    last_panel: SidePanel,
    select_search: bool,
    terminal_settings: TerminalSettings,
    font_expanded: bool,
    font_menu_open: bool,
}

impl Workspace {
    pub(crate) fn update_activity(&self, cx: &App) -> [bool; 3] {
        [
            self.tabs.iter().any(|(_, t)| t.read(cx).has_live_session()),
            self.sftp
                .as_ref()
                .is_some_and(|page| page.read(cx).transferring()),
            self.hosts.read(cx).has_forwarding(cx),
        ]
    }

    // A connected session owns the frame around its terminal. Connection
    // forms, Vaults and SFTP still use the application's appearance.
    fn session_colors(&self, cx: &App) -> (&'static crate::theme::Palette, u32) {
        if self.pinned.is_none()
            && let Some(active) = &self.active
            && active.read(cx).is_active()
        {
            let bg = active.read(cx).active_theme().background;
            return (crate::theme::for_terminal(bg), bg);
        }
        (palette(), palette().terminal_frame)
    }

    pub(crate) fn show_vaults(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.activate(None, w, cx);
    }

    pub(crate) fn open_local(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.open(&OpenSession::Local, w, cx);
    }

    pub(crate) fn open_serial(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.close_session_editor(w, cx) {
            return;
        }
        let terminal = cx.new(|cx| Terminal::new_serial(w, cx));
        terminal.update(cx, |t, cx| t.apply_settings(&self.terminal_settings, cx));
        cx.subscribe_in(&terminal, w, |s, t, a: &SessionAction, w, cx| {
            s.session_action(t, a, None, w, cx)
        })
        .detach();
        self.open_tab(("Serial".into(), terminal), w, cx);
    }

    fn find(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.editing_host.is_some() {
            return;
        }
        if self.new_tab_visible() {
            self.show_palette(false, w, cx);
        } else if self.pinned == Some(Pinned::Agents) {
            if let Some(page) = &self.agents {
                page.update(cx, |page, cx| page.search(w, cx));
            }
        } else if self.pinned == Some(Pinned::Sftp) {
            if let Some(page) = &self.sftp {
                page.read(cx).focus_filter(w, cx);
            }
        } else if let Some(view) = &self.active {
            if view.read(cx).is_active() {
                self.set_side_panel(Some(SidePanel::Search), w, cx);
            }
        } else {
            self.hosts.update(cx, |page, cx| page.focus_search(w, cx));
        }
    }

    fn toggle_tools(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.set_side_panel(self.side_panel.is_none().then_some(self.last_panel), w, cx);
    }

    fn change_size(&self, delta: i16, cx: &mut Context<Self>) {
        if let Some(active) = &self.active {
            active.update(cx, |t, cx| {
                if delta == 0 {
                    t.reset_font_size(cx)
                } else {
                    t.adjust_font_size(delta, cx)
                }
            });
            cx.notify();
        }
    }
    pub(crate) fn new(
        hosts: Entity<HostsPage>,
        ssh: SshClient,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let terminal_settings = hosts.read(cx).terminal_settings();
        settings::install_shortcuts(w, cx);
        #[cfg(feature = "plugins")]
        crate::plugins::observe_shortcuts(cx);
        crate::preferences::observe_appearance(w);
        cx.observe_global::<appearance::Defaults>(|workspace, cx| {
            let defaults = cx.global::<appearance::Defaults>().0.clone();
            workspace.apply_defaults(&defaults, cx);
        })
        .detach();
        let mut title = hosts.read(cx).page_title();
        cx.observe(&hosts, move |_, hosts, cx| {
            let next = hosts.read(cx).page_title();
            if title != next {
                title = next;
                cx.notify();
            }
        })
        .detach();
        let (library, snippets) = hosts.update(cx, |page, cx| {
            page.set_ssh_client(ssh.clone(), w, cx);
            page.install_snippets(w, cx)
        });
        cx.observe(&snippets, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(&library, w, |ws, source, action: &UseSnippet, w, cx| {
            if let UseSnippet::Targets { script, hosts } = action {
                let requests = hosts
                    .iter()
                    .map(|id| ws.hosts.read(cx).saved_connection(*id))
                    .collect::<anyhow::Result<Vec<_>>>();
                match requests {
                    Ok(requests) => {
                        source.update(cx, |s, cx| s.finish(w, cx));
                        for request in requests {
                            if let Some((title, view)) = ws.start_session(&request, w, cx) {
                                ws.run_when_connected(&view, script.clone(), w, cx);
                                ws.tabs.push((title, view.clone()));
                                ws.activate(Some(view), w, cx);
                            }
                        }
                    }
                    Err(e) => source.update(cx, |s, cx| s.report_error(e.to_string(), cx)),
                }
            }
        })
        .detach();
        cx.subscribe_in(
            &snippets,
            w,
            |workspace, library, action: &UseSnippet, w, cx| {
                let Some(terminal) = workspace.active.as_ref().filter(|_| {
                    workspace.side_panel == Some(SidePanel::Snippets) && workspace.pinned.is_none()
                }) else {
                    return;
                };
                let UseSnippet::Current { script, run } = action else {
                    if matches!(action, UseSnippet::FocusTerminal) {
                        terminal.read(cx).take_focus(w, cx);
                    }
                    return;
                };
                if let Err(error) =
                    terminal.update(cx, |terminal, cx| terminal.use_snippet(script, *run, w, cx))
                {
                    library.update(cx, |library, cx| {
                        library.report_error(error.to_string(), cx)
                    });
                }
            },
        )
        .detach();
        cx.subscribe_in(&hosts, w, |this, _, request: &OpenSession, w, cx| {
            if let Some(terminal) = this.editing_host.take() {
                this.reconnect(&terminal, Ok(request.clone()), false, w, cx);
            } else {
                this.open(request, w, cx);
            }
        })
        .detach();
        cx.subscribe_in(
            &hosts,
            w,
            |ws, _, request: &crate::hosts::HostLaunch, w, cx| {
                if let Err(e) = ws.launch_hosts(request, w, cx) {
                    ws.hosts
                        .update(cx, |h, cx| h.report_error(e.to_string(), cx));
                }
            },
        )
        .detach();
        cx.subscribe(&hosts, |this, _, request: &crate::hosts::OpenMcp, cx| {
            let host = request.0;
            let workspace = cx.entity();
            let hosts = this.hosts.clone();
            cx.defer(move |cx| {
                if let Err(e) = Self::settings_for_host(workspace, host, cx) {
                    hosts.update(cx, |h, cx| h.report_error(e.to_string(), cx));
                }
            });
        })
        .detach();
        cx.subscribe_in(&hosts, w, |this, _, request: &OpenFiles, w, cx| {
            this.show_sftp(w, cx);
            if let Some(page) = this
                .sftp
                .as_ref()
                .filter(|_| this.pinned == Some(Pinned::Sftp))
            {
                page.update(cx, |page, cx| page.connect(request.0, w, cx));
            }
        })
        .detach();
        cx.subscribe_in(&hosts, w, |this, _, closed: &SessionEditorClosed, w, cx| {
            if let Some(terminal) = this.editing_host.take() {
                terminal.update(cx, |view, _| view.set_edited_target(closed.0.clone()));
                if this.active.as_ref() == Some(&terminal) {
                    this.session_page_focus.focus(w);
                }
            }
            cx.notify();
        })
        .detach();
        Self {
            approvals: crate::agents::approval::Overlay::mount(cx),
            hosts,
            ssh,
            tabs: Vec::new(),
            launcher: launcher::Launcher::new(w, cx),
            tab_strip: tab_bar::Strip::default(),
            active: None,
            editing_host: None,
            session_page_focus: cx.focus_handle(),
            sftp: None,
            sftp_state: sftp::FileBrowserState::default(),
            pinned: None,
            agents: None,
            splits: HashMap::new(),
            session_sources: HashMap::new(),
            layout_vault: None,
            saved_split: None,
            snippets,
            side_panel: None,
            last_panel: SidePanel::Search,
            select_search: false,
            terminal_settings,
            font_expanded: false,
            font_menu_open: false,
        }
    }

    fn run_when_connected(
        &self,
        view: &Entity<Terminal>,
        script: String,
        w: &Window,
        cx: &mut Context<Self>,
    ) {
        // Only the first successful connection may consume this explicit Run.
        // A failed login, restart or edit cancels it, including auto-reconnect.
        let mut pending = Some(script);
        cx.subscribe_in(
            view,
            w,
            move |ws, terminal, action: &SessionAction, _, cx| match action {
                SessionAction::SavePassword(_) | SessionAction::UbuntuGreeting => (),
                SessionAction::Connected => {
                    if let Some(script) = pending.take()
                        && let Err(e) =
                            terminal.update(cx, |t, cx| t.send_snippet(&script, true, cx))
                    {
                        ws.hosts
                            .update(cx, |h, cx| h.report_error(e.to_string(), cx));
                    }
                }
                _ => pending = None,
            },
        )
        .detach();
    }

    pub(crate) fn open(&mut self, request: &OpenSession, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.start_session(request, w, cx) {
            self.open_tab(tab, w, cx);
        }
    }

    fn start_session(
        &mut self,
        request: &OpenSession,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(String, Entity<Terminal>)> {
        let (title, detail, session, probe, kind) = match request {
            OpenSession::Ssh(profile, credentials, _) => {
                let client = self
                    .ssh
                    .for_login(credentials.keys.clone())
                    .proxy(credentials.options.proxy.clone())
                    .terminal_encoding(credentials.options.encoding.clone())
                    .interactive_options(
                        credentials.options.environment.clone(),
                        profile.agent_forwarding,
                    )
                    .via(credentials.jumps.clone());
                let term = crate::preferences::get(cx).term.name();
                let (session, probe, kind) = if let Some(command) = &credentials.options.mosh {
                    (
                        mosh::open(
                            client,
                            profile.target.clone(),
                            credentials,
                            command.clone(),
                            term,
                        ),
                        None,
                        SessionKind::Mosh,
                    )
                } else {
                    let (session, probe) = client.open_interactive(
                        profile.target.clone(),
                        credentials.password.clone(),
                        term,
                    );
                    (session, Some(probe), SessionKind::Ssh)
                };
                (
                    profile.label.clone(),
                    profile.target.to_string(),
                    session,
                    probe,
                    kind,
                )
            }
            OpenSession::Local => {
                match terust_pty::open_with_term(crate::preferences::get(cx).term.name()) {
                    Ok(session) => (
                        "Local Terminal".into(),
                        "Local Terminal".into(),
                        session,
                        None,
                        SessionKind::Local,
                    ),
                    Err(err) => {
                        self.hosts
                            .update(cx, |page, cx| page.report_error(format!("{err:#}"), cx));
                        return None;
                    }
                }
            }
        };
        let settings = self.terminal_settings.clone();
        let display_title = title.clone();
        let view = cx.new(|cx| {
            let mut terminal = Terminal::new(session, detail, kind, w, cx);
            if let Some(probe) = probe {
                terminal.watch_network(probe, cx);
            }
            terminal.set_title(display_title);
            terminal.apply_settings(&settings, cx);
            terminal
        });
        if let OpenSession::Ssh(profile, credentials, host_id) = request {
            if let Some(startup) = &credentials.options.startup {
                self.run_when_connected(&view, startup.script.clone(), w, cx);
            }
            let tags = host_id
                .map(|id| self.hosts.read(cx).log_tags(id))
                .unwrap_or_default();
            view.update(cx, |view, cx| {
                view.set_log_host(profile, tags);
                view.set_backspace(profile.backspace);
                view.set_theme_override(profile.ssh_theme.clone(), cx);
                if host_id.is_some() {
                    view.enable_host_actions(!profile.target.username.is_empty());
                }
            });
        }
        let connection = match request {
            OpenSession::Ssh(profile, _, host_id) => Some((profile.clone(), *host_id)),
            OpenSession::Local => None,
        };
        cx.subscribe_in(
            &view,
            w,
            move |this, terminal, action: &SessionAction, w, cx| {
                this.session_action(terminal, action, connection.as_ref(), w, cx);
            },
        )
        .detach();
        match request {
            OpenSession::Local => {
                self.session_sources
                    .insert(view.entity_id(), SavedSession::Local);
            }
            OpenSession::Ssh(_, _, Some(host)) => {
                self.session_sources
                    .insert(view.entity_id(), SavedSession::Host(*host));
            }
            OpenSession::Ssh(_, _, None) => {}
        }
        Some((title, view))
    }

    fn session_action(
        &mut self,
        terminal: &Entity<Terminal>,
        action: &SessionAction,
        connection: Option<&(Box<HostProfile>, Option<HostId>)>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(action, SessionAction::Close) {
            self.close(terminal.entity_id(), w, cx);
            return;
        }
        let Some((profile, host_id)) = connection else {
            return;
        };
        if !self.tabs.iter().any(|(_, view)| view == terminal) {
            return;
        }
        match action {
            SessionAction::EditHost => {
                if let Some(id) = host_id {
                    self.edit_session_host(terminal, *id, w, cx);
                }
            }
            SessionAction::Restart { automatic } => {
                if self.editing_host.as_ref() == Some(terminal) {
                    self.hosts
                        .update(cx, |page, cx| page.connect_from_editor(cx));
                    return;
                }
                let edited_target = if *automatic {
                    None
                } else {
                    terminal.read(cx).edited_target()
                };
                let mut request = match host_id {
                    Some(id) => self.reload_connection(*id, profile, edited_target, cx),
                    None => Ok(OpenSession::Ssh(profile.clone(), Default::default(), None)),
                };
                if !terminal.read(cx).uses_mosh()
                    && let Ok(OpenSession::Ssh(_, credentials, _)) = &mut request
                {
                    credentials.options.mosh = None;
                }
                if *automatic && let Ok(OpenSession::Ssh(_, credentials, _)) = &mut request {
                    credentials.options.startup = None;
                }
                let keep_password = !automatic
                    && matches!(
                        &request, Ok(OpenSession::Ssh(edited, credentials, _)) if credentials.password.is_none() && edited.target == profile.target && edited.host_chain == profile.host_chain
                    );
                self.reconnect(terminal, request, keep_password, w, cx);
            }
            SessionAction::SavePassword(password) => {
                if let Some(id) = host_id
                    && let Err(error) =
                        self.hosts
                            .read(cx)
                            .save_prompted_password(*id, &profile.target, password)
                {
                    terminal.update(cx, |view, cx| {
                        view.report_password_save_error(error.to_string(), cx)
                    });
                }
            }
            SessionAction::Connected | SessionAction::UbuntuGreeting => {
                if let Some(id) = host_id {
                    let vault = self.hosts.read(cx).vault();
                    let result = if matches!(action, SessionAction::Connected) {
                        vault.record_connection(*id)
                    } else {
                        vault.mark_ubuntu(*id)
                    };
                    if let Err(error) = result {
                        self.hosts
                            .update(cx, |h, cx| h.report_error(error.to_string(), cx));
                    } else if self.new_tab_visible() {
                        self.refresh_launcher(cx);
                    }
                }
                cx.notify();
            }
            SessionAction::Ended | SessionAction::NetworkChanged => cx.notify(),
            SessionAction::Close => {}
        }
    }

    fn reload_connection(
        &self,
        id: HostId,
        previous: &HostProfile,
        edited_target: Option<&SshTarget>,
        cx: &App,
    ) -> anyhow::Result<OpenSession> {
        let request = self.hosts.read(cx).saved_connection(id)?;
        anyhow::ensure!(
            matches!(&request, OpenSession::Ssh(profile, _, _)
                if (profile.target == previous.target && profile.host_chain == previous.host_chain)
                    || edited_target == Some(&profile.target)),
            "Host settings changed. Open the host from Hosts to connect."
        );
        Ok(request)
    }

    fn reconnect(
        &mut self,
        terminal: &Entity<Terminal>,
        request: anyhow::Result<OpenSession>,
        keep_password: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.tabs.iter().position(|(_, view)| view == terminal) else {
            return;
        };
        match request {
            Ok(request) => {
                if let Some(tab) = self.start_session(&request, w, cx) {
                    let view = tab.1.clone();
                    view.update(cx, |next, cx| {
                        terminal.update(cx, |old, _| next.inherit_history(old, keep_password));
                    });
                    self.tabs[index] = tab;
                    self.replace_split_session(terminal.entity_id(), view.entity_id());
                    self.session_sources.remove(&terminal.entity_id());
                    if self.active.as_ref() == Some(terminal) {
                        self.activate(Some(view), w, cx);
                    }
                }
            }
            Err(error) => terminal.update(cx, |view, cx| {
                view.report_reconnect_error(error.to_string(), cx)
            }),
        }
    }

    fn edit_session_host(
        &mut self,
        terminal: &Entity<Terminal>,
        id: HostId,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editing_host.is_some() || self.active.as_ref() != Some(terminal) {
            return;
        }
        match self
            .hosts
            .update(cx, |page, cx| page.edit_session_host(id, w, cx))
        {
            Ok(()) => {
                self.editing_host = Some(terminal.clone());
                cx.notify();
            }
            Err(error) => terminal.update(cx, |view, cx| {
                view.report_reconnect_error(error.to_string(), cx)
            }),
        }
    }

    fn close_session_editor(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.editing_host.is_none() {
            return true;
        }
        self.hosts.update(cx, |page, cx| {
            if page.session_editor_open() {
                page.close_editor(w, cx);
            }
            !page.session_editor_open()
        })
    }

    fn activate(
        &mut self,
        view: Option<Entity<Terminal>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.active != view && !self.close_session_editor(window, cx) {
            return;
        }
        self.dismiss_palette(window, cx);
        self.launcher.active = None;
        self.pinned = None;
        if let Some(page) = &self.sftp {
            page.update(cx, |page, _| page.hide());
        }
        self.tab_strip.reveal_active();
        if let Some(terminal) = &view {
            terminal.read(cx).take_focus(window, cx);
        } else {
            let targets = self
                .tabs
                .iter()
                .filter_map(|(label, t)| {
                    let id = t.entity_id();
                    self.splits
                        .get(&id)
                        .filter(|s| s.companion.is_none())
                        .map(|_| (id, label.clone()))
                })
                .collect();
            self.hosts.update(cx, |page, cx| {
                page.workspace_targets = targets;
                page.focus_navigation(window, cx);
            });
        }
        self.active = view;
        if self.active.is_none() {
            self.side_panel = None;
            self.font_menu_open = false;
        }
        self.persist_active_split(cx);
        cx.notify();
    }

    fn show_agents(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.close_session_editor(w, cx) {
            return;
        }
        self.dismiss_palette(w, cx);
        if let Some(page) = &self.sftp {
            page.update(cx, |page, _| page.hide());
        }
        if let Some(page) = &self.agents {
            page.update(cx, |p, cx| p.refresh_data(cx));
        }
        let page = self.agents.get_or_insert_with(|| {
            let vault = self.hosts.read(cx).vault();
            let page = cx.new(|cx| crate::agents::ActivityPage::new(vault, w, cx));
            cx.subscribe(&page, |_, page, &request: &crate::agents::Manage, cx| {
                let owner = cx.entity();
                cx.defer(move |cx| {
                    if let Err(error) = Self::mcp_settings_window(owner, request, cx) {
                        page.update(cx, |s, cx| {
                            s.error = Some(error.to_string());
                            cx.notify()
                        });
                    }
                });
            })
            .detach();
            page
        });
        page.read(cx).take_focus(w);
        self.pinned = Some(Pinned::Agents);
        cx.notify();
    }

    pub(crate) fn show_sftp(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.close_session_editor(w, cx) {
            return;
        }
        self.dismiss_palette(w, cx);
        let page = self.sftp.get_or_insert_with(|| {
            cx.new(|cx| {
                sftp::FileBrowser::new(
                    self.hosts.clone(),
                    self.ssh.clone(),
                    &self.sftp_state,
                    w,
                    cx,
                )
            })
        });
        page.update(cx, |page, cx| page.take_focus(w, cx));
        self.pinned = Some(Pinned::Sftp);
        cx.notify();
    }

    fn close(&mut self, id: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self
            .tabs
            .iter()
            .position(|(_, view)| view.entity_id() == id)
        else {
            return;
        };
        let is_active = self.active.as_ref().is_some_and(|v| v.entity_id() == id);
        if is_active && !self.close_session_editor(window, cx) {
            return;
        }
        let position = self
            .visible_tabs()
            .iter()
            .position(|t| *t == launcher::Tab::Session(id));
        let partner = self.remove_split(id);
        self.session_sources.remove(&id);
        self.clear_saved_split(id, partner, cx);
        self.tabs.remove(index);
        for page in &mut self.launcher.pages {
            if page.slot > index {
                page.slot -= 1;
            }
        }
        if is_active && self.pinned.is_some() {
            self.active = partner.and_then(|id| self.tab_view(id));
            cx.notify();
            return;
        }
        if is_active {
            if let Some(view) = partner.and_then(|id| self.tab_view(id)) {
                self.activate(Some(view), window, cx);
            } else {
                self.activate_neighbor(position.unwrap_or(index), window, cx);
            }
        } else {
            cx.notify();
        }
    }
}

impl Render for Workspace {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match (&self.sftp, &self.active) {
            _ if self.pinned == Some(Pinned::Agents) => {
                self.agents.as_ref().unwrap().clone().into_any_element()
            }
            (Some(view), _) if self.pinned == Some(Pinned::Sftp) => view.clone().into_any_element(),
            _ if self.new_tab_visible() => self.new_tab_page(w, cx).into_any_element(),
            (_, Some(view)) => self
                .split_view(view, w, cx)
                .unwrap_or_else(|| view.clone().into_any_element()),
            _ => self.hosts.clone().into_any_element(),
        };
        let show_side =
            self.active.is_some() && self.pinned.is_none() && self.editing_host.is_none();
        menus::terminal_visible(show_side, w, cx);
        let label = if self.pinned == Some(Pinned::Agents) {
            "Agents"
        } else if self.pinned == Some(Pinned::Sftp) {
            "SFTP"
        } else if self.new_tab_visible() {
            "New Tab"
        } else if let Some(active) = &self.active {
            self.tabs
                .iter()
                .find(|(_, t)| t == active)
                .map(|(name, _)| name.as_str())
                .unwrap_or("Terminal")
        } else {
            self.hosts.read(cx).page_title()
        };
        let title = format!("Terust - {label}");
        if w.window_title() != title {
            w.set_window_title(&title);
        }
        // Dispatch only after the newly mounted input is in the focus tree.
        if std::mem::take(&mut self.select_search)
            && show_side
            && let Some(active) = &self.active
        {
            let focus = active.read(cx).search.focus_handle(cx);
            w.defer(cx, move |w, cx| {
                if focus.is_focused(w) {
                    focus.dispatch_action(&gpui_component::input::SelectAll, w, cx);
                }
            });
        }
        col()
            .size_full()
            .relative()
            .when(self.active.is_some(), |page| {
                page.track_focus(&self.session_page_focus)
            })
            .on_action(cx.listener(|s, _: &menus::Find, w, cx| s.find(w, cx)))
            .on_action(cx.listener(|s, _: &crate::NewLocalTerminal, w, cx| s.open_local(w, cx)))
            .on_action(cx.listener(|s, _: &menus::NewSerial, w, cx| s.open_serial(w, cx)))
            .on_action(cx.listener(|s, _: &menus::Sftp, w, cx| s.show_sftp(w, cx)))
            .on_action(cx.listener(|s, _: &menus::Vaults, w, cx| s.show_vaults(w, cx)))
            .when(show_side, |page| {
                page.on_action(cx.listener(|s, _: &menus::SidePanel, w, cx| s.toggle_tools(w, cx)))
                    .on_action(cx.listener(|s, _: &menus::Increase, _, cx| s.change_size(1, cx)))
                    .on_action(cx.listener(|s, _: &menus::Decrease, _, cx| s.change_size(-1, cx)))
                    .on_action(cx.listener(|s, _: &menus::Reset, _, cx| s.change_size(0, cx)))
            })
            .capture_key_down(cx.listener(|workspace, event: &KeyDownEvent, w, cx| {
                let key = &event.keystroke;
                if workspace.palette_key(key, w, cx) {
                    w.prevent_default();
                    cx.stop_propagation();
                    return;
                }
                if workspace.pinned.is_none()
                    && workspace.editing_host.is_none()
                    && let Some(active) = &workspace.active
                    && active.read(cx).is_active()
                    && key.key == "escape"
                    && workspace.side_panel == Some(SidePanel::Search)
                    && active.read(cx).search.focus_handle(cx).is_focused(w)
                {
                    active.read(cx).take_focus(w, cx);
                    w.prevent_default();
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .bg(rgb(palette().canvas))
            .text_color(rgb(palette().ink))
            .text_size(px(14.))
            .child(self.tabbar(cx))
            .child(
                row()
                    .items_start()
                    .flex_1()
                    .min_h_0()
                    .size_full()
                    .child(div().flex_1().min_w_0().h_full().child(content))
                    .when_some(self.side_panel.filter(|_| show_side), |view, panel| {
                        view.child(self.terminal_tools(panel, cx))
                    })
                    .when(self.editing_host.is_some(), |view| {
                        view.child(self.hosts.clone())
                    }),
            )
            .when(self.launcher.open, |view| {
                view.child(self.palette_overlay(cx))
            })
            .child(self.approvals.clone())
    }
}

#[cfg(test)]
mod tests;
