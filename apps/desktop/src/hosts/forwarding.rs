mod editor;
mod form;
pub(super) mod picker;
#[cfg(test)]
mod tests;
mod view;

use super::{HostsPage, confirmation::Confirmation, editor::field, style::*};
use crate::{
    icons::icon,
    terminal::{SessionAction, SessionKind, Terminal},
    ui::{col, row},
};
use anyhow::{Context as _, Result};
use editor::{Draft, Kind, Step};
use gpui::{prelude::*, *};
use gpui_component::input::{Input, InputState};
use std::collections::BTreeMap;
use terust_model::{Endpoint, ForwardProfile, ForwardTarget, Host, HostId, SavedForward};
use terust_ssh::{
    SshClient,
    forwarding::{Forward, ForwardState},
};
use terust_vault::Vault;

const STEEL: u32 = 0x5a6076;

struct Active {
    listener: Forward,
    _observe: Task<()>,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
enum Sort {
    #[default]
    Newest,
    Oldest,
    Ascending,
    Descending,
}

enum ForwardAction {
    Confirm(Option<i64>),
    EditHost(HostId),
    NewHost,
}

impl EventEmitter<ForwardAction> for ForwardingPage {}

pub(super) struct ForwardingPage {
    vault: Vault,
    ssh: SshClient,
    hosts: Vec<Host>,
    rules: Vec<SavedForward>,
    draft: Option<Draft>,
    picker: Option<picker::Picker>,
    pub(super) search: Entity<InputState>,
    focus: FocusHandle,
    next: FocusHandle,
    selected: Option<i64>,
    sort: Sort,
    list: bool,
    wizard: bool,
    username: Option<(i64, ForwardProfile, Host, Entity<InputState>)>,
    login: Option<(i64, Entity<Terminal>, Task<()>)>,
    active: BTreeMap<i64, Active>,
    error: Option<String>,
}

impl HostsPage {
    pub(crate) fn has_forwarding(&self, cx: &gpui::App) -> bool {
        self.forwarding.as_ref().is_some_and(|page| {
            let page = page.read(cx);
            page.login.is_some() || !page.active.is_empty()
        })
    }

    pub(crate) fn set_ssh_client(
        &mut self,
        ssh: SshClient,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let page = cx.new(|cx| ForwardingPage::new(self.vault.clone(), ssh, w, cx));
        cx.subscribe_in(&page, w, |parent, forwarding, action, w, cx| match action {
            ForwardAction::NewHost => {
                let group = forwarding
                    .read(cx)
                    .picker
                    .as_ref()
                    .and_then(|p| p.group.clone());
                let previous = std::mem::replace(&mut parent.group, group);
                parent.new_host(w, cx);
                parent.group = previous;
                if parent.editor.is_some() {
                    forwarding.update(cx, |page, cx| {
                        if let Some(picker) = &mut page.picker {
                            picker.creating = true;
                        }
                        cx.notify();
                    });
                }
            }
            ForwardAction::Confirm(id) => parent.confirm(Confirmation::Forward(*id), w, cx),
            ForwardAction::EditHost(id) => {
                parent.navigate(None, w, cx);
                if let Some(host) = parent.hosts.iter().find(|host| host.id == *id).cloned() {
                    parent.edit(Some(&host), w, cx);
                }
            }
        })
        .detach();
        self.forwarding = Some(page);
    }

    pub(super) fn finish_forward_edit(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.forwarding_open && self.editor.is_some() {
            self.close_editor(w, cx);
            if self.editor.is_some() {
                return false;
            }
        }
        !self.forwarding_open
            || self
                .forwarding
                .as_ref()
                .is_none_or(|page| page.update(cx, |page, cx| page.finish(w, cx)))
    }

    pub(crate) fn show_forwarding(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.finish_snippets(w, cx) || !self.finish_group(w, cx) || !self.finish_key_edit(w, cx)
        {
            return;
        }
        if self.editor.is_some() {
            self.close_editor(w, cx);
            if self.editor.is_some() {
                return;
            }
        }
        let Some(page) = &self.forwarding else { return };
        page.update(cx, |page, cx| {
            page.load(cx);
            page.restore_focus(w, cx);
        });
        self.known_hosts = None;
        self.logs = None;
        self.keychain_open = false;
        self.forwarding_open = true;
        self.snippets_open = false;
        cx.notify();
    }
}

impl ForwardingPage {
    pub(super) fn new(
        vault: Vault,
        ssh: SshClient,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = field("", "Search", w, cx);
        cx.observe(&search, |_, _, cx| cx.notify()).detach();
        Self {
            search,
            focus: cx.focus_handle(),
            next: cx.focus_handle(),
            selected: None,
            picker: None,
            username: None,
            sort: Sort::default(),
            list: false,
            wizard: false,
            vault,
            ssh,
            hosts: Vec::new(),
            rules: Vec::new(),
            draft: None,
            login: None,
            active: BTreeMap::new(),
            error: None,
        }
    }

    pub(super) fn editing(&self) -> bool {
        self.draft.is_some()
            || self.picker.is_some()
            || self.login.is_some()
            || self.username.is_some()
    }

    pub(super) fn load(&mut self, cx: &mut Context<Self>) {
        match self
            .vault
            .hosts()
            .and_then(|hosts| Ok((hosts, self.vault.forwards()?)))
        {
            Ok((hosts, rules)) => {
                self.hosts = hosts;
                let has_host = |id| {
                    rules
                        .iter()
                        .any(|rule| rule.id == id && rule.profile.host.is_some())
                };
                self.active.retain(|id, _| has_host(*id));
                if self.login.as_ref().is_some_and(|(id, _, _)| !has_host(*id)) {
                    self.login = None;
                }
                if self
                    .username
                    .as_ref()
                    .is_some_and(|(id, ..)| !has_host(*id))
                {
                    self.username = None;
                }
                self.rules = rules;
            }
            Err(error) => self.error = Some(error.to_string()),
        }
        cx.notify();
    }

    fn host_label(&self, id: HostId) -> &str {
        self.hosts
            .iter()
            .find(|host| host.id == id)
            .map_or("Select a host", |host| host.profile.label.as_str())
    }

    fn title(&self, rule: &SavedForward) -> (String, String) {
        self.profile_title(&rule.profile)
    }

    fn profile_title(&self, profile: &ForwardProfile) -> (String, String) {
        let host = profile
            .host
            .map_or("Select a host", |id| self.host_label(id));
        let summary = profile.target.summary(profile.bind.port(), host);
        let label = if profile.label.is_empty() {
            summary.clone()
        } else {
            profile.label.clone()
        };
        (label, summary)
    }

    fn duplicate(&mut self, id: i64, w: &mut Window, cx: &mut Context<Self>) {
        if !self.finish(w, cx) {
            return;
        }
        match self.vault.duplicate_forward(id) {
            Ok(copy) => {
                self.selected = Some(copy);
                self.load(cx);
            }
            Err(e) => self.error = Some(e.to_string()),
        }
        cx.notify();
    }

    pub(super) fn confirmed(
        &mut self,
        id: Option<i64>,
        accept: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if accept {
            if let Some(id) = id {
                if let Err(e) = self.vault.remove_forward(id) {
                    self.error = Some(e.to_string());
                    cx.notify();
                    return;
                }
                self.selected = None;
                self.load(cx);
            }
            if self
                .draft
                .as_ref()
                .is_some_and(|draft| id.is_none() || draft.id == id)
            {
                self.draft = None;
                self.picker = None;
                self.error = None;
            }
        }
        self.restore_focus(w, cx);
        cx.notify();
    }

    fn continue_login(&mut self, save: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some((id, _, _, input)) = &self.username else {
            return;
        };
        let name = input.read(cx).value().trim().to_owned();
        if name.is_empty() {
            input.focus_handle(cx).focus(w);
            return;
        }
        let id = *id;
        self.start(id, Some((name, save)), w, cx);
    }

    fn start(
        &mut self,
        id: i64,
        username: Option<(String, bool)>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.active.contains_key(&id) || self.login.is_some() || !self.finish(w, cx) {
            return;
        }
        self.selected = Some(id);
        let (rule, login) = match self.vault.forwarding_login(id) {
            Ok(target) => target,
            Err(error) => {
                self.error = Some(error.to_string());
                cx.notify();
                return;
            }
        };
        let host_id = login.host.id;
        let mut target = login.host.profile.target.clone();
        let password = login.credentials.password;
        if let Some((name, save)) = username {
            if !self
                .username
                .as_ref()
                .is_some_and(|(old_id, old_rule, old_host, _)| {
                    *old_id == id && old_rule == &rule && old_host == &login.host
                })
            {
                self.error = Some("Forwarding rule or host changed. Start again.".into());
                cx.notify();
                return;
            }
            if save && let Err(err) = self.vault.save_prompted_username(host_id, &target, &name) {
                self.error = Some(err.to_string());
                cx.notify();
                return;
            }
            target.username = name;
            self.username = None;
        } else if target.username.trim().is_empty() {
            let input = field("", "Username", w, cx);
            cx.observe(&input, |_, _, cx| cx.notify()).detach();
            input.focus_handle(cx).focus(w);
            self.username = Some((id, rule, login.host, input));
            self.error = None;
            cx.notify();
            return;
        }
        let can_save_password = !login.host.profile.target.username.trim().is_empty()
            && password.is_none()
            && matches!(target.auth, terust_model::Authentication::Password);
        let ssh = self
            .ssh
            .for_login(login.credentials.keys)
            .proxy(login.credentials.options.proxy)
            .via(login.credentials.jumps);
        let (session, backend) = terust_session::channel();
        let login = cx.new(|cx| {
            Terminal::new(
                session,
                target.endpoint.to_string(),
                SessionKind::Ssh,
                w,
                cx,
            )
            .for_forwarding(self.host_label(host_id).to_owned())
        });
        login.update(cx, |view, _| {
            view.enable_host_actions(can_save_password);
        });
        let expected = target.clone();
        cx.subscribe_in(
            &login,
            w,
            move |page, terminal, action, w, cx| match action {
                SessionAction::EditHost => {
                    page.login = None;
                    cx.emit(ForwardAction::EditHost(host_id));
                    cx.notify();
                }
                SessionAction::SavePassword(secret) => {
                    if let Err(err) = page
                        .vault
                        .save_prompted_password(host_id, &expected, secret)
                    {
                        terminal.update(cx, |view, cx| {
                            view.report_password_save_error(err.to_string(), cx)
                        });
                    }
                }
                SessionAction::Close => {
                    page.login = None;
                    page.focus.focus(w);
                    cx.notify();
                }
                SessionAction::Restart { .. } => {
                    page.login = None;
                    page.start(id, None, w, cx);
                }
                _ => {}
            },
        )
        .detach();
        login.read(cx).take_focus(w, cx);
        let task = self.ssh.executor().spawn(async move {
            tokio::select! {
                _ = backend.events.closed() => Ok(None),
                result = async {
                    let connection = ssh.connect(target, password, &backend.events).await?;
                    Ok::<_, anyhow::Error>(Some(connection.forward(rule.bind, rule.target).await?))
                } => result,
            }
        });
        let prompt = login.clone();
        let observe = cx.spawn_in(w, async move |page, cx| {
            let result = task
                .await
                .context("SSH executor stopped")
                .and_then(|result| result);
            let _ = page.update_in(cx, |page, w, cx| {
                match result {
                    Ok(listener) => {
                        page.login = None;
                        if let Some(listener) = listener {
                            page.watch(id, listener, w, cx);
                            if page.focus.contains_focused(w, cx) {
                                page.focus.focus(w);
                            }
                        }
                    }
                    Err(error) => prompt.update(cx, |view, cx| {
                        view.report_reconnect_error(format!("{error:#}"), cx)
                    }),
                }
                cx.notify();
            });
        });
        self.login = Some((id, login, observe));
        self.error = None;
        cx.notify();
    }

    fn watch(&mut self, id: i64, listener: Forward, w: &mut Window, cx: &mut Context<Self>) {
        let mut state = listener.state().clone();
        let observe = cx.spawn_in(w, async move |page, cx| {
            loop {
                let current = state.borrow_and_update().clone();
                let ended = !matches!(current, ForwardState::Listening { .. });
                let _ = page.update(cx, |page, cx| {
                    if ended {
                        page.active.remove(&id);
                    }
                    match current {
                        ForwardState::Listening {
                            last_connection_error: Some(error),
                        }
                        | ForwardState::Failed(error) => page.error = Some(error),
                        ForwardState::Disconnected => {
                            page.error = Some(
                                "SSH connection closed. Reconnect to start forwarding again."
                                    .into(),
                            )
                        }
                        _ => {}
                    }
                    cx.notify();
                });
                if ended || state.changed().await.is_err() {
                    break;
                }
            }
        });
        self.active.insert(
            id,
            Active {
                listener,
                _observe: observe,
            },
        );
    }
}
