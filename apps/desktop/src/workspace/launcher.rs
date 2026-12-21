//! New Tab pages share the tab strip with sessions but never own a PTY.
#[cfg(test)]
mod tests;
mod view;
use super::*;
use gpui_component::input::{InputEvent, InputState};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Tab {
    Vaults,
    Sftp,
    Agents,
    Session(EntityId),
    New(usize),
}

pub(super) struct Blank {
    id: usize,
    // Number of session entries preceding this page, including split companions.
    pub(super) slot: usize,
    scroll: ScrollHandle,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Tab(Tab),
    Host(HostId),
    Quick,
    Local,
    Serial,
}

struct Destination {
    id: HostId,
    revision: i64,
    label: String,
    search: String,
    path: String,
    ubuntu: bool,
}

struct Choice {
    section: &'static str,
    label: String,
    target: Target,
}

pub(super) struct Launcher {
    pub(super) pages: Vec<Blank>,
    pub(super) active: Option<usize>,
    next: usize,
    input: Entity<InputState>,
    destinations: Vec<Destination>,
    recent: usize,
    pub(super) open: bool,
    jump: bool,
    choices: Vec<Choice>,
    selected: usize,
    scroll: ScrollHandle,
    previous: Option<FocusHandle>,
    error: Option<String>,
}

impl Launcher {
    pub(super) fn new(w: &mut Window, cx: &mut Context<Workspace>) -> Self {
        let input = cx.new(|cx| {
            InputState::new(w, cx)
                .placeholder("Search hosts or tabs")
                .validate(|text, _| !text.contains(['\n', '\r']))
        });
        cx.subscribe_in(
            &input,
            w,
            |ws, input, event: &InputEvent, w, cx| match event {
                InputEvent::Change => {
                    if ws.launcher.open {
                        ws.launcher.error = None;
                        ws.filter_palette(cx);
                    } else if ws.new_tab_visible() && !input.read(cx).value().is_empty() {
                        ws.show_palette(false, w, cx);
                    }
                }
                InputEvent::PressEnter { .. } if ws.launcher.open => {
                    ws.choose(ws.launcher.selected, w, cx)
                }
                _ => {}
            },
        )
        .detach();
        Self {
            pages: vec![],
            active: None,
            next: 0,
            input,
            destinations: vec![],
            recent: 0,
            open: false,
            jump: false,
            choices: vec![],
            selected: 0,
            scroll: ScrollHandle::new(),
            previous: None,
            error: None,
        }
    }
}

impl Workspace {
    pub(super) fn new_tab_visible(&self) -> bool {
        self.launcher.active.is_some() && self.pinned.is_none()
    }

    pub(super) fn visible_tabs(&self) -> Vec<Tab> {
        let mut tabs = Vec::new();
        let mut pages = self.launcher.pages.iter().peekable();
        for (i, (_, session)) in self.tabs.iter().enumerate() {
            while pages.peek().is_some_and(|p| p.slot == i) {
                tabs.push(Tab::New(pages.next().unwrap().id));
            }
            if !self.is_split_companion(session.entity_id()) {
                tabs.push(Tab::Session(session.entity_id()));
            }
        }
        tabs.extend(pages.map(|p| Tab::New(p.id)));
        tabs
    }

    pub(super) fn current_tab(&self) -> Tab {
        if self.pinned == Some(super::Pinned::Agents) {
            Tab::Agents
        } else if self.pinned == Some(super::Pinned::Sftp) {
            Tab::Sftp
        } else if let Some(id) = self.launcher.active {
            Tab::New(id)
        } else if let Some(view) = &self.active {
            let id = view.entity_id();
            Tab::Session(self.split_owner(id).unwrap_or(id))
        } else {
            Tab::Vaults
        }
    }

    pub(super) fn navigate_tab(&mut self, tab: Tab, w: &mut Window, cx: &mut Context<Self>) {
        match tab {
            Tab::Vaults => self.show_vaults(w, cx),
            Tab::Agents => self.show_agents(w, cx),
            Tab::Sftp => self.show_sftp(w, cx),
            Tab::Session(id) => {
                if let Some(view) = self.tab_view(id) {
                    self.activate_tab(view, w, cx)
                }
            }
            Tab::New(id) => {
                if !self.launcher.pages.iter().any(|page| page.id == id) {
                    return;
                }
                if !self.close_session_editor(w, cx) {
                    return;
                }
                self.dismiss_palette(w, cx);
                if let Some(files) = &self.sftp {
                    files.update(cx, |p, _| p.hide());
                }
                self.pinned = None;
                self.active = None;
                self.launcher.active = Some(id);
                self.refresh_launcher(cx);
                self.tab_strip.reveal_active();
                self.launcher.input.focus_handle(cx).focus(w);
                cx.notify();
            }
        }
    }

    pub(super) fn new_tab(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.close_session_editor(w, cx) {
            return;
        }
        let id = self.launcher.next;
        self.launcher.next += 1;
        self.launcher.pages.push(Blank {
            id,
            slot: self.tabs.len(),
            scroll: ScrollHandle::new(),
        });
        self.navigate_tab(Tab::New(id), w, cx);
    }

    pub(super) fn open_tab(
        &mut self,
        tab: (String, Entity<Terminal>),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = tab.1.clone();
        if self.new_tab_visible()
            && let Some(index) = self
                .launcher
                .pages
                .iter()
                .position(|page| Some(page.id) == self.launcher.active)
        {
            let page = self.launcher.pages.remove(index);
            self.tabs.insert(page.slot, tab);
            for later in &mut self.launcher.pages[index..] {
                later.slot += 1;
            }
        } else {
            self.tabs.push(tab);
        }
        self.activate(Some(view), w, cx);
    }

    pub(super) fn close_blank(&mut self, id: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.visible_tabs().iter().position(|t| *t == Tab::New(id)) else {
            return;
        };
        self.launcher.pages.retain(|p| p.id != id);
        if self.launcher.active == Some(id) {
            self.launcher.active = None;
            if self.pinned.is_none() {
                self.activate_neighbor(index, w, cx);
            }
        }
        cx.notify();
    }

    pub(super) fn activate_neighbor(
        &mut self,
        index: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tabs = self.visible_tabs();
        self.navigate_tab(
            tabs.get(index)
                .or(tabs.last())
                .copied()
                .unwrap_or(Tab::Vaults),
            w,
            cx,
        );
    }

    pub(super) fn refresh_launcher(&mut self, cx: &mut Context<Self>) {
        let page = self.hosts.read(cx);
        self.launcher.error = None;
        let result = page
            .saved_hosts()
            .and_then(|hosts| Ok((hosts, page.vault().recent_connections()?)));
        self.launcher.destinations.clear();
        self.launcher.recent = 0;
        match result {
            Ok((mut hosts, recent)) => {
                let ranks: HashMap<_, _> = recent
                    .iter()
                    .enumerate()
                    .map(|(i, (id, ubuntu))| (*id, (i, *ubuntu)))
                    .collect();
                hosts.sort_by_key(|h| ranks.get(&h.id).map_or(usize::MAX, |r| r.0));
                for host in hosts {
                    let rank = ranks.get(&host.id);
                    let profile = host.profile;
                    let search = format!(
                        "{}\n{}\n{}\n{}",
                        profile.label,
                        profile.target.endpoint.address,
                        profile.target.username,
                        profile.group
                    )
                    .to_lowercase();
                    let path = if rank.is_some() {
                        page.launcher_path(&profile.group)
                    } else {
                        String::new()
                    };
                    self.launcher.recent += usize::from(rank.is_some());
                    self.launcher.destinations.push(Destination {
                        id: host.id,
                        revision: host.revision,
                        label: profile.label,
                        search,
                        path,
                        ubuntu: rank.is_some_and(|r| r.1),
                    });
                }
            }
            Err(e) => self.launcher.error = Some(e.to_string()),
        }
        if self.launcher.open {
            self.filter_palette(cx);
        }
    }

    pub(super) fn show_palette(&mut self, jump: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.editing_host.is_some() {
            return;
        }
        if !self.launcher.open {
            self.launcher.previous = w.focused(cx);
            self.launcher.jump = jump;
            self.launcher.open = true;
            self.refresh_launcher(cx);
        } else if jump {
            self.launcher.jump = !self.launcher.jump;
            self.filter_palette(cx);
        }
        self.launcher.input.focus_handle(cx).focus(w);
        cx.notify();
    }

    pub(super) fn dismiss_palette(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.launcher.open {
            return;
        }
        self.launcher.open = false;
        self.launcher.error = None;
        self.launcher.choices.clear();
        self.launcher
            .input
            .update(cx, |input, cx| input.set_value("", w, cx));
        if let Some(focus) = self.launcher.previous.take() {
            focus.focus(w);
        }
        cx.notify();
    }

    fn filter_palette(&mut self, cx: &mut Context<Self>) {
        let value = self.launcher.input.read(cx).value();
        let query = value.trim().to_lowercase();
        let mut choices = Vec::new();
        if !self.launcher.jump {
            for dest in &self.launcher.destinations {
                if dest.search.contains(&query) {
                    choices.push(Choice {
                        section: "Hosts",
                        label: dest.label.clone(),
                        target: Target::Host(dest.id),
                    });
                    if query.is_empty() && choices.len() == 12 {
                        break;
                    }
                }
            }
        }
        if self.launcher.jump || !query.is_empty() || choices.is_empty() {
            for tab in [Tab::Vaults, Tab::Sftp, Tab::Agents]
                .into_iter()
                .chain(self.visible_tabs())
            {
                let label = match tab {
                    Tab::Vaults => "Vaults",
                    Tab::Sftp => "SFTP",
                    Tab::Agents => "Agents",
                    Tab::New(_) => "New Tab",
                    Tab::Session(id) => {
                        let Some((label, _)) = self.tabs.iter().find(|(_, t)| t.entity_id() == id)
                        else {
                            continue;
                        };
                        label.as_str()
                    }
                };
                if label.to_lowercase().contains(&query) {
                    choices.push(Choice {
                        section: "Tabs",
                        label: label.to_owned(),
                        target: Target::Tab(tab),
                    });
                }
            }
            if !query.is_empty() && !self.launcher.jump {
                choices.push(Choice {
                    section: "Quick connect",
                    label: value.trim().into(),
                    target: Target::Quick,
                });
            }
            for (label, target) in [
                ("Local Terminal", Target::Local),
                ("Serial", Target::Serial),
            ] {
                choices.push(Choice {
                    section: "Quick connect",
                    label: label.into(),
                    target,
                });
            }
        }
        self.launcher.choices = choices;
        self.launcher.selected = 0;
        self.launcher.scroll.scroll_to_item(0);
        cx.notify();
    }

    fn connect_from_page(&mut self, id: HostId, w: &mut Window, cx: &mut Context<Self>) {
        let request = self.hosts.read(cx).vault().login(id).and_then(|login| {
            anyhow::ensure!(
                self.launcher
                    .destinations
                    .iter()
                    .any(|d| d.id == id && d.revision == login.host.revision),
                "Host settings changed. Search again."
            );
            Ok(OpenSession::Ssh(
                Box::new(login.host.profile),
                Box::new(login.credentials),
                Some(id),
            ))
        });
        self.launch_request(request, w, cx);
    }

    fn launch_request(
        &mut self,
        request: anyhow::Result<OpenSession>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match request {
            Ok(request) => {
                self.dismiss_palette(w, cx);
                self.open(&request, w, cx);
            }
            Err(e) => {
                self.refresh_launcher(cx);
                self.launcher.error = Some(e.to_string());
                cx.notify();
            }
        }
    }

    fn choose(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(choice) = self.launcher.choices.get(index) else {
            return;
        };
        match choice.target {
            Target::Host(id) => self.connect_from_page(id, w, cx),
            Target::Quick => self.launch_request(HostsPage::quick_request(&choice.label), w, cx),
            target => {
                self.dismiss_palette(w, cx);
                match target {
                    Target::Tab(tab) => self.navigate_tab(tab, w, cx),
                    Target::Local => self.open_local(w, cx),
                    Target::Serial => self.open_serial(w, cx),
                    _ => unreachable!(),
                }
            }
        }
    }

    pub(super) fn palette_key(
        &mut self,
        key: &Keystroke,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.launcher.open {
            return false;
        }
        match key.key.as_str() {
            "escape" => self.dismiss_palette(w, cx),
            "up" | "down" if !self.launcher.choices.is_empty() => {
                let n = self.launcher.choices.len();
                self.launcher.selected =
                    (self.launcher.selected + if key.key == "up" { n - 1 } else { 1 }) % n;
                self.launcher.scroll.scroll_to_item(self.launcher.selected);
                cx.notify();
            }
            _ => return false,
        }
        true
    }
}
