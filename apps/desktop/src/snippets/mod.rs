mod editor;
mod targets;
#[cfg(test)]
mod tests;
mod view;

use crate::{
    hosts::{HostSort, outlined_field_in},
    icons::icon,
    theme::{Palette, palette},
    ui::{col, row},
};
use gpui::{prelude::*, *};
use gpui_component::{
    Icon,
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
    menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem},
};
use std::{collections::HashSet, time::Duration};
use terust_model::{HostId, SavedSnippet, SnippetPackage};
use terust_vault::Vault;

const BLUE: u32 = 0x2191f5;
const DRAWER: f32 = 340.;

pub(crate) enum UseSnippet {
    Current { script: String, run: bool },
    Targets { script: String, hosts: Vec<HostId> },
    FocusTerminal,
}
impl EventEmitter<UseSnippet> for SnippetLibrary {}

struct LibraryChanged;
impl Global for LibraryChanged {}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Key {
    Package(i64),
    Snippet(i64),
}
impl Key {
    fn selector(self) -> String {
        match self {
            Self::Package(id) => format!("package-{id}"),
            Self::Snippet(id) => format!("snippet-{id}"),
        }
    }
}
enum Confirm {
    Discard,
    Remove { items: Vec<i64>, packages: Vec<i64> },
}

struct Draft {
    key: Option<Key>,
    package_form: bool,
    label: Entity<InputState>,
    script: Entity<InputState>,
    package: Option<i64>,
    package_query: Entity<InputState>,
    choosing: bool,
    choice: usize,
    targets: Vec<HostId>,
    target_hosts: Vec<terust_model::Host>,
    dirty: bool,
    saving: Option<Task<()>>,
}
impl Draft {
    fn valid(&self, cx: &App) -> bool {
        let field = if self.package_form {
            &self.label
        } else {
            &self.script
        };
        !field.read(cx).value().trim().is_empty()
    }
}

pub(crate) struct SnippetLibrary {
    vault: Vault,
    focus: FocusHandle,
    search: Entity<InputState>,
    items: Vec<SavedSnippet>,
    packages: Vec<SnippetPackage>,
    draft: Option<Draft>,
    terminal: bool,
    searching: bool,
    list: bool,
    sort: HostSort,
    group: Option<i64>,
    selected: Vec<Key>,
    expanded: HashSet<i64>,
    revealed: Option<i64>,
    confirm: Option<Confirm>,
    history: Option<Vec<String>>,
    picker: Option<targets::Picker>,
    error: Option<String>,
    terminal_colors: Option<&'static Palette>,
}

impl SnippetLibrary {
    pub(crate) fn new(
        vault: Vault,
        terminal: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = Self::search_field(w, cx);
        cx.observe_global::<LibraryChanged>(|s, cx| s.reload(cx))
            .detach();
        Self {
            vault,
            search,
            terminal,
            focus: cx.focus_handle(),
            items: vec![],
            packages: vec![],
            draft: None,
            searching: false,
            list: false,
            sort: HostSort::Newest,
            group: None,
            selected: vec![],
            expanded: HashSet::new(),
            revealed: None,
            confirm: None,
            history: None,
            picker: None,
            error: None,
            terminal_colors: None,
        }
    }

    fn search_field(w: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let field = cx.new(|cx| InputState::new(w, cx).placeholder("Search"));
        cx.subscribe(&field, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify()
            }
        })
        .detach();
        field
    }

    pub(crate) fn focus_search(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = &self.picker {
            p.search.focus_handle(cx).focus(w);
        } else {
            self.searching = true;
            self.search.focus_handle(cx).focus(w);
        }
        cx.notify();
    }

    pub(crate) fn editing(&self) -> bool {
        self.draft.as_ref().is_some_and(|d| d.dirty)
            || self.confirm.is_some()
            || self.picker.is_some()
    }

    pub(crate) fn reload(&mut self, cx: &mut Context<Self>) {
        match self
            .vault
            .snippets()
            .and_then(|items| Ok((items, self.vault.snippet_packages()?)))
        {
            Ok((items, packages)) => {
                // A clean editor must not later overwrite a newer synced script.
                if !self.editing()
                    && let Some(d) = &self.draft
                {
                    let stale = match d.key {
                        Some(Key::Snippet(id)) => {
                            items.iter().find(|s| s.id == id).is_none_or(|s| {
                                s.label != d.label.read(cx).value().trim()
                                    || s.script.as_str() != d.script.read(cx).value().as_str()
                                    || s.package != d.package
                                    || s.targets != d.targets
                            })
                        }
                        Some(Key::Package(id)) => packages
                            .iter()
                            .find(|p| p.id == id)
                            .is_none_or(|p| p.label != d.label.read(cx).value().trim()),
                        None => false,
                    };
                    if stale {
                        self.draft = None;
                    }
                }
                self.items = items;
                self.packages = packages;
                if self
                    .group
                    .is_some_and(|id| !self.packages.iter().any(|p| p.id == id))
                {
                    self.group = None;
                }
                self.selected.retain(|k| match k {
                    Key::Package(id) => self.packages.iter().any(|p| p.id == *id),
                    Key::Snippet(id) => self.items.iter().any(|s| s.id == *id),
                });
            }
            Err(e) => self.error = Some(e.to_string()),
        }
        cx.notify();
    }

    fn updated(&mut self, cx: &mut Context<Self>) {
        self.error = None;
        self.reload(cx);
        cx.set_global(LibraryChanged);
    }

    pub(crate) fn open(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        self.reload(cx);
        if let Some(d) = &self.draft {
            d.label.focus_handle(cx).focus(w);
        } else if self.searching {
            self.search.focus_handle(cx).focus(w);
        } else if !self.terminal {
            self.focus.focus(w);
        }
    }

    pub(crate) fn set_terminal_colors(&mut self, p: &'static Palette, cx: &mut Context<Self>) {
        if self.terminal_colors.is_none_or(|old| !std::ptr::eq(old, p)) {
            self.terminal_colors = Some(p);
            cx.notify();
        }
    }

    pub(crate) fn report_error(&mut self, error: String, cx: &mut Context<Self>) {
        self.error = Some(error);
        cx.notify();
    }

    fn edit(
        &mut self,
        key: Option<Key>,
        package_form: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.finish(w, cx) {
            return;
        }
        let mut label = String::new();
        let mut script = String::new();
        let mut package = self.group;
        let mut targets = vec![];
        match key {
            Some(Key::Package(id)) => {
                let Some(p) = self.packages.iter().find(|p| p.id == id) else {
                    return;
                };
                label = p.label.clone();
            }
            Some(Key::Snippet(id)) => {
                let Some(s) = self.items.iter().find(|s| s.id == id) else {
                    return;
                };
                label = s.label.clone();
                script = s.script.clone();
                package = s.package;
                targets = s.targets.clone();
            }
            None => {}
        }
        let target_hosts = if self.terminal || targets.is_empty() {
            vec![]
        } else {
            match self.vault.hosts() {
                Ok(hosts) => hosts
                    .into_iter()
                    .filter(|h| targets.contains(&h.id))
                    .collect(),
                Err(error) => {
                    self.report_error(error.to_string(), cx);
                    return;
                }
            }
        };
        let label = cx.new(|cx| InputState::new(w, cx).default_value(label));
        if !package_form {
            cx.subscribe_in(&label, w, |_, field, event: &InputEvent, w, cx| {
                let hint = match event {
                    InputEvent::Focus => "Example: check network load",
                    InputEvent::Blur => "",
                    _ => return,
                };
                field.update(cx, |s, cx| s.set_placeholder(hint, w, cx));
            })
            .detach();
        }
        let script = cx.new(|cx| {
            InputState::new(w, cx)
                .multi_line(true)
                .default_value(script)
        });
        for field in [&label, &script] {
            cx.subscribe(field, |s, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    s.changed(cx)
                } else {
                    cx.notify()
                }
            })
            .detach();
        }
        let package_query = cx.new(|cx| InputState::new(w, cx).placeholder("Add a Package"));
        cx.subscribe(&package_query, |s, _, e: &InputEvent, cx| {
            if let Some(d) = &mut s.draft {
                match e {
                    InputEvent::Focus => d.choosing = true,
                    InputEvent::Blur => d.choosing = false,
                    InputEvent::Change => {
                        d.choosing = d.package.is_none();
                        d.choice = 0;
                    }
                    _ => {}
                }
                cx.notify()
            }
        })
        .detach();
        label.focus_handle(cx).focus(w);
        self.selected = key.into_iter().collect();
        self.draft = Some(Draft {
            key,
            package_form,
            label,
            script,
            package,
            targets,
            target_hosts,
            package_query,
            choosing: false,
            choice: 0,
            dirty: false,
            saving: None,
        });
        self.error = None;
        cx.notify();
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        let Some(d) = &mut self.draft else { return };
        self.error = None;
        d.dirty = true;
        d.saving = None;
        if !self.terminal && d.valid(cx) {
            let delay = cx.background_executor().timer(Duration::from_millis(500));
            d.saving = Some(cx.spawn(async move |page, cx| {
                delay.await;
                let _ = page.update(cx, |s, cx| s.save(cx));
            }));
        }
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(d) = &mut self.draft else {
            return false;
        };
        if !d.valid(cx) {
            return false;
        }
        if !d.dirty && d.key.is_some() {
            return true;
        }
        let label = d.label.read(cx).value();
        let result = if d.package_form {
            let id = match d.key {
                Some(Key::Package(id)) => Some(id),
                _ => None,
            };
            self.vault
                .save_snippet_package(id, &label)
                .map(Key::Package)
        } else {
            let id = match d.key {
                Some(Key::Snippet(id)) => Some(id),
                _ => None,
            };
            self.vault
                .save_snippet_details(
                    id,
                    &label,
                    &d.script.read(cx).value(),
                    d.package,
                    &d.targets,
                )
                .map(Key::Snippet)
        };
        match result {
            Ok(key) => {
                d.key = Some(key);
                d.dirty = false;
                self.selected = vec![key];
                self.updated(cx);
                true
            }
            Err(e) => {
                self.report_error(e.to_string(), cx);
                false
            }
        }
    }

    fn close(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.draft = None;
        self.picker = None;
        self.history = None;
        self.confirm = None;
        self.error = None;
        self.focus.focus(w);
        if self.terminal {
            cx.emit(UseSnippet::FocusTerminal);
        }
        cx.notify()
    }

    pub(crate) fn finish(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.confirm.is_some() {
            return false;
        }
        if let Some(d) = &self.draft
            && d.dirty
            && !self.terminal
        {
            if !d.valid(cx) {
                self.confirm = Some(Confirm::Discard);
                self.focus.focus(w);
                cx.notify();
                return false;
            }
            if !self.save(cx) {
                return false;
            }
        }
        if self.draft.is_some() || self.picker.is_some() || self.history.is_some() {
            self.close(w, cx);
        }
        true
    }

    fn confirm_remove(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.selected.is_empty() {
            let (items, packages) = self.ids();
            self.confirm = Some(Confirm::Remove { items, packages });
            self.focus.focus(w);
            cx.notify();
        }
    }

    fn ids(&self) -> (Vec<i64>, Vec<i64>) {
        let mut items = vec![];
        let mut packages = vec![];
        for key in &self.selected {
            match *key {
                Key::Snippet(id) => items.push(id),
                Key::Package(id) => packages.push(id),
            }
        }
        for s in &self.items {
            if s.package.is_some_and(|id| packages.contains(&id)) && !items.contains(&s.id) {
                items.push(s.id);
            }
        }
        (items, packages)
    }

    fn accept(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(Confirm::Remove { items, packages }) = self.confirm.take() {
            if let Err(e) = self.vault.remove_snippets(&items, &packages) {
                self.reload(cx);
                self.report_error(e.to_string(), cx);
                return;
            }
            self.selected.clear();
            self.updated(cx);
        }
        self.close(w, cx);
    }

    fn duplicate(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let keys = self.selected.clone();
        if !self.finish(w, cx) {
            return;
        }
        let mut copies = vec![];
        for key in keys {
            let result = match key {
                Key::Snippet(id) => {
                    let Some(s) = self.items.iter().find(|s| s.id == id) else {
                        continue;
                    };
                    let name = if s.label.is_empty() {
                        s.script.lines().next().unwrap_or("")
                    } else {
                        &s.label
                    };
                    self.vault
                        .save_snippet_details(
                            None,
                            &format!("{name} copy"),
                            &s.script,
                            s.package,
                            &s.targets,
                        )
                        .map(Key::Snippet)
                }
                Key::Package(id) => {
                    let Some(p) = self.packages.iter().find(|p| p.id == id) else {
                        continue;
                    };
                    self.vault
                        .save_snippet_package(None, &format!("{} copy", p.label))
                        .and_then(|new_id| {
                            for s in self.items.iter().filter(|s| s.package == Some(id)) {
                                self.vault.save_snippet_details(
                                    None,
                                    &s.label,
                                    &s.script,
                                    Some(new_id),
                                    &s.targets,
                                )?;
                            }
                            Ok(Key::Package(new_id))
                        })
                }
            };
            match result {
                Ok(k) => copies.push(k),
                Err(e) => {
                    self.report_error(e.to_string(), cx);
                    self.reload(cx);
                    return;
                }
            }
        }
        self.selected = copies;
        self.focus.focus(w);
        self.updated(cx)
    }

    fn apply(&mut self, id: i64, run: bool, cx: &mut Context<Self>) {
        if self.terminal
            && let Some(item) = self.items.iter().find(|s| s.id == id)
        {
            self.error = None;
            cx.emit(UseSnippet::Current {
                script: item.script.clone(),
                run,
            });
            cx.notify();
        }
    }

    fn escape(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.confirm.take().is_some() {
            self.focus.focus(w);
        } else if self.picker.is_some() {
            self.back_from_targets(w, cx);
        } else if let Some(d) = &mut self.draft
            && d.choosing
        {
            d.choosing = false;
            d.label.focus_handle(cx).focus(w);
        } else if self.draft.is_some() || self.history.is_some() {
            self.finish(w, cx);
        } else if self.searching {
            if self.search.read(cx).value().is_empty() {
                self.searching = false;
                self.focus.focus(w);
            } else {
                self.search.update(cx, |s, cx| s.set_value("", w, cx));
            }
        } else {
            self.selected.clear();
            self.revealed = None;
        }
        cx.notify();
    }

    fn key_down(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        if k.modifiers != Modifiers::default() {
            return;
        }
        if k.key == "escape" {
            self.escape(w, cx);
        } else if self.confirm.is_some() {
            if k.key == "enter" {
                self.accept(w, cx);
            }
        } else if self
            .draft
            .as_ref()
            .is_some_and(|d| d.choosing && d.package_query.focus_handle(cx).is_focused(w))
        {
            if !self.package_key(&k.key, w, cx) {
                return;
            }
        } else if self.focus.is_focused(w)
            && self.picker.is_none()
            && self.draft.is_none()
            && self.selected.len() == 1
        {
            let key = self.selected[0];
            match k.key.as_str() {
                "e" => self.edit(Some(key), matches!(key, Key::Package(_)), w, cx),
                "enter" => self.activate(key, w, cx),
                _ => return,
            }
        } else {
            return;
        }
        w.prevent_default();
        cx.stop_propagation();
    }
}
