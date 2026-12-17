use super::*;
use gpui_component::input;
use preferences::Profile;

const PLATFORM: &str = if cfg!(windows) {
    "Win"
} else if cfg!(target_os = "linux") {
    "Super"
} else {
    "⌘"
};
const ALT: &str = if cfg!(target_os = "macos") {
    "⌥"
} else {
    "Alt"
};
const SHIFT: &str = if cfg!(target_os = "macos") {
    "⇧"
} else {
    "Shift"
};

// IDs remain stable when display labels change.
const KEYS: &[(&str, &str, &str, &str)] = &[
    ("copy", "Copy from Terminal", "cmd-c", "ctrl-shift-c"),
    ("paste", "Paste to Terminal", "cmd-v", "ctrl-shift-v"),
    ("select", "Select All in Terminal", "cmd-a", "ctrl-shift-a"),
    ("hosts", "Open Hosts Page", "", ""),
    ("new-tab", "New Tab", "cmd-t", "ctrl-shift-t"),
    ("palette", "Command Palette", "cmd-k", "ctrl-shift-k"),
    ("jump", "Jump To", "cmd-j", "ctrl-shift-j"),
    ("local", "Open Local Terminal", "cmd-l", "ctrl-shift-l"),
    (
        "serial",
        "Open Serial Connection",
        "cmd-alt-s",
        "ctrl-alt-s",
    ),
    ("close", "Close Tab", "cmd-w", "ctrl-shift-w"),
    ("next", "Next Tab", "cmd-shift-]", "ctrl-tab"),
    ("previous", "Previous Tab", "cmd-shift-[", "ctrl-shift-tab"),
    ("forward", "Open Port Forwarding", "cmd-p", "ctrl-shift-p"),
    ("find", "Open Terminal Search", "cmd-f", "ctrl-shift-f"),
    ("side", "Show Terminal Side-panel", "cmd-.", "ctrl-."),
    ("snippets", "Open Snippets", "cmd-shift-s", "ctrl-shift-s"),
];

fn binding<'a>(p: &'a Preferences, id: &str) -> &'a str {
    if p.profile == Profile::Disabled {
        return "";
    }
    if let Some(custom) = p.bindings.get(&format!("{:?}/{id}", p.profile)) {
        return custom;
    }
    let default = KEYS
        .iter()
        .find(|entry| entry.0 == id)
        .map(|entry| {
            if p.profile == Profile::Mac {
                entry.2
            } else {
                entry.3
            }
        })
        .unwrap_or("");
    // An existing PC user may already have assigned one of the new defaults.
    if p.profile == Profile::Pc
        && p.bindings
            .iter()
            .any(|(name, key)| name.starts_with("Pc/") && key == default)
    {
        return "";
    }
    default
}
fn stroke(s: &str) -> Option<Keystroke> {
    if s.is_empty() {
        None
    } else {
        Keystroke::parse(s).ok()
    }
}

pub(crate) fn refresh_shortcuts(_cx: &App) {
    #[cfg(target_os = "macos")]
    for (menu, title, id) in [
        ("File", "New Local Terminal", "local"),
        ("File", "New Serial Connection", "serial"),
        ("View", "Show terminal side-panel", "side"),
        ("Edit", "Find", "find"),
    ] {
        menus::set_shortcut(menu, title, binding(preferences::get(_cx), id));
    }
}
fn matches_key(event: &Keystroke, s: &str) -> bool {
    stroke(s).is_some_and(|key| event.modifiers == key.modifiers && event.key == key.key)
}
pub(in crate::workspace) fn shortcut_hint(id: &str, cx: &App) -> String {
    let Some(key) = stroke(binding(preferences::get(cx), id)) else {
        return String::new();
    };
    let m = key.modifiers;
    [
        (m.platform, PLATFORM),
        (m.control, "Ctrl"),
        (m.alt, ALT),
        (m.shift, SHIFT),
        (true, key.key.as_str()),
    ]
    .into_iter()
    .filter(|(show, _)| *show)
    .map(|(_, s)| s.to_uppercase())
    .collect::<Vec<_>>()
    .join("+")
}
fn keycaps(p: Colors, key: &str) -> Div {
    let Some(k) = stroke(key) else {
        return p.note("Disabled");
    };
    let mut caps = row().gap(px(9.));
    for (show, label) in [
        (k.modifiers.platform, PLATFORM),
        (k.modifiers.control, "CTRL"),
        (k.modifiers.alt, ALT),
        (k.modifiers.shift, "SHIFT"),
        (true, k.key.as_str()),
    ] {
        if show {
            caps = caps.child(
                row()
                    .min_w(px(22.))
                    .h(px(22.))
                    .px_1()
                    .justify_center()
                    .rounded(px(4.))
                    .bg(rgb(p.key))
                    .text_color(rgb(p.muted))
                    .text_size(px(if label.len() > 3 { 9. } else { 14. }))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(label.to_uppercase()),
            );
        }
    }
    caps
}
impl Settings {
    pub(super) fn shortcuts(&self, p: Colors, cx: &Context<Self>) -> Div {
        let prefs = preferences::get(cx);
        let mut body = col()
            .debug_selector(|| "settings-shortcuts".into())
            .w_full()
            .flex_none()
            .px(px(20.))
            .py(px(30.))
            .child(
                row()
                    .h(px(34.))
                    .w(px(210.))
                    .border_b_1()
                    .border_color(rgb(p.ink))
                    .child(choice(
                        "key-profile",
                        prefs.profile,
                        &[
                            ("Disabled", Profile::Disabled),
                            ("Mac hotkeys", Profile::Mac),
                            ("PC hotkeys", Profile::Pc),
                        ],
                        p.ink,
                        |s, v, cx| {
                            s.recording = None;
                            s.change(cx, |p| p.profile = v);
                            refresh_shortcuts(cx);
                        },
                        cx,
                    )),
            )
            .child(
                row()
                    .h(px(40.))
                    .mt(px(10.))
                    .font_weight(FontWeight::BOLD)
                    .child(div().w(px(210.)).child("Shortcut"))
                    .child("Action"),
            );
        if prefs.profile != Profile::Disabled {
            for (keys, action) in [
                ("1…9", "Switch to specific Tab [1…9]"),
                ("arrows", "Move focus between Workspace terminals"),
            ] {
                let mut key = row().gap_2().w(px(210.));
                for label in [
                    if prefs.profile == Profile::Mac {
                        PLATFORM
                    } else {
                        "CTRL"
                    },
                    ALT,
                ] {
                    if label == ALT && keys != "arrows" {
                        continue;
                    }
                    key = key.child(
                        row()
                            .px_1()
                            .min_w(px(22.))
                            .h(px(22.))
                            .justify_center()
                            .bg(rgb(p.key))
                            .rounded(px(4.))
                            .child(label),
                    );
                }
                body = body.child(
                    row()
                        .h(px(40.))
                        .text_color(rgb(p.muted))
                        .text_size(px(12.))
                        .child(key.child("+").child(keys))
                        .child(action),
                );
            }
        }
        for &(id, label, _, _) in KEYS {
            let editing = self.recording == Some(id);
            let key = if editing {
                div()
                    .text_color(rgb(BLUE))
                    .text_size(px(13.))
                    .child("Press shortcut…")
            } else {
                keycaps(p, binding(prefs, id))
            };
            body = body.child(
                row()
                    .id(id)
                    .debug_selector(move || format!("binding-{id}"))
                    .h(px(40.))
                    .text_size(px(12.))
                    .text_color(rgb(p.muted))
                    .rounded_md()
                    .child(div().w(px(210.)).child(key))
                    .child(label)
                    .when(prefs.profile != Profile::Disabled, |r| {
                        r.cursor_pointer()
                            .hover(|r| r.bg(rgb(p.selected)))
                            .on_click(cx.listener(move |s, _, w, cx| {
                                s.recording = Some(id);
                                s.error = None;
                                s.focus.focus(w);
                                cx.notify();
                            }))
                    }),
            );
        }
        body
    }

    pub(super) fn capture_shortcuts(w: &Window, cx: &mut Context<Self>) {
        let handle = w.window_handle();
        let view = cx.weak_entity();
        let listener = cx.intercept_keystrokes(move |e, w, cx| {
            if w.window_handle() == handle {
                let _ = view.update(cx, |s, cx| s.record(&e.keystroke, w, cx));
            }
        });
        cx.on_release(move |_, _| drop(listener)).detach();
    }

    fn record(&mut self, k: &Keystroke, w: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.recording else {
            return;
        };
        w.prevent_default();
        cx.stop_propagation();
        if k.key == "escape" {
            self.recording = None;
            self.error = None;
            cx.notify();
            return;
        }
        let disabled = matches!(k.key.as_str(), "backspace" | "delete");
        let prefs = preferences::get(cx);
        #[cfg(not(target_os = "macos"))]
        let reserved = [
            "ctrl-,",
            "ctrl-shift-n",
            "ctrl-0",
            "ctrl-=",
            "ctrl-+",
            "ctrl--",
        ];
        #[cfg(target_os = "macos")]
        let reserved = [
            "cmd-,",
            "cmd-n",
            "cmd-q",
            "cmd-h",
            "cmd-alt-h",
            "cmd-m",
            "cmd-alt-m",
            "cmd-0",
            "cmd-=",
            "cmd--",
            "ctrl-cmd-f",
        ];
        let conflict = reserved.iter().any(|v| matches_key(k, v))
            || KEYS
                .iter()
                .any(|(other, ..)| *other != id && matches_key(k, binding(prefs, other)))
            || (k.key.parse::<usize>().is_ok_and(|n| (1..=9).contains(&n))
                && !k.modifiers.shift
                && !k.modifiers.alt)
            || (k.modifiers.alt && matches!(k.key.as_str(), "up" | "down" | "left" | "right"));
        if !disabled && ((!k.modifiers.platform && !k.modifiers.control) || conflict) {
            self.error = Some(format!(
                "Use a free shortcut with {PLATFORM} or Ctrl. Delete disables it. Esc cancels."
            ));
            cx.notify();
            return;
        }
        let value = if disabled { String::new() } else { k.unparse() };
        self.change(cx, |p| {
            p.bindings.insert(format!("{:?}/{id}", p.profile), value);
        });
        refresh_shortcuts(cx);
        self.recording = None;
    }
}

pub(in crate::workspace) fn install_shortcuts(w: &Window, cx: &mut Context<Workspace>) {
    let handle = w.window_handle();
    let owner = cx.weak_entity();
    let listener = cx.intercept_keystrokes(move |event, w, cx| {
        if w.window_handle() != handle || !event.keystroke.modifiers.modified() {
            return;
        }
        let _ = owner.update(cx, |ws, cx| {
            if ws.shortcut(event, w, cx) {
                cx.stop_propagation();
                w.prevent_default();
            }
        });
    });
    cx.on_release(move |_, _| drop(listener)).detach();
}

impl Workspace {
    fn shortcut(&mut self, e: &KeystrokeEvent, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = &e.keystroke;
        let prefs = preferences::get(cx);
        let input = e
            .context_stack
            .iter()
            .any(|context| context.contains("Input"));
        let terminal = self.active.is_some()
            && self.pinned.is_none()
            && self.editing_host.is_none()
            && !self.new_tab_visible();
        let primary = if prefs.profile == Profile::Pc {
            Modifiers {
                control: true,
                ..Default::default()
            }
        } else {
            Modifiers::command()
        };
        if prefs.profile != Profile::Disabled
            && key.modifiers == primary
            && let Ok(n @ 1..=9) = key.key.parse::<usize>()
        {
            self.switch_tab(Some(n - 1), false, w, cx);
            return true;
        }
        if prefs.profile != Profile::Disabled
            && terminal
            && key.modifiers
                == (Modifiers {
                    alt: true,
                    ..primary
                })
            && matches!(key.key.as_str(), "left" | "right" | "up" | "down")
            && let Some(owner) = self
                .active
                .as_ref()
                .and_then(|t| self.split_owner(t.entity_id()))
        {
            let id = if matches!(key.key.as_str(), "up" | "left") {
                Some(owner)
            } else {
                self.splits.get(&owner).and_then(|v| v.companion)
            };
            if let Some(t) = id.and_then(|id| self.tab_view(id)) {
                self.activate(Some(t), w, cx);
            }
            return true;
        }
        let permitted = |id: &str| match id {
            "copy" | "paste" | "select" => {
                terminal && !input && self.active.as_ref().is_some_and(|t| t.read(cx).is_active())
            }
            "side" => terminal,
            "find" => terminal || self.pinned == Some(crate::workspace::Pinned::Agents),
            "close" => terminal || self.pinned.is_some() || self.new_tab_visible(),
            _ => true,
        };
        let Some(&(id, ..)) = KEYS
            .iter()
            .find(|(id, ..)| permitted(id) && matches_key(key, binding(prefs, id)))
        else {
            if !cfg!(target_os = "macos")
                && !terminal
                && self.editing_host.is_none()
                && matches_key(key, "ctrl-f")
            {
                self.find(w, cx);
                return true;
            }
            // Only macOS installs menu equivalents that need suppressing.
            return cfg!(target_os = "macos")
                && KEYS
                    .iter()
                    .any(|(id, _, mac, _)| permitted(id) && matches_key(key, mac));
        };
        match id {
            "new-tab" => self.new_tab(w, cx),
            "palette" => self.show_palette(false, w, cx),
            "jump" => self.show_palette(true, w, cx),
            "copy" => w.dispatch_action(Box::new(input::Copy), cx),
            "paste" => w.dispatch_action(Box::new(input::Paste), cx),
            "select" => w.dispatch_action(Box::new(input::SelectAll), cx),
            "local" => self.open_local(w, cx),
            "serial" => self.open_serial(w, cx),
            "close" => return self.close_current(w, cx),
            "next" | "previous" => self.switch_tab(None, id == "previous", w, cx),
            "side" => self.toggle_tools(w, cx),
            "find" => self.find(w, cx),
            "hosts" | "forward" | "snippets" => {
                self.show_vaults(w, cx);
                if self.active.is_none() {
                    self.hosts.update(cx, |page, cx| match id {
                        "forward" => page.show_forwarding(w, cx),
                        "snippets" => page.show_snippets(w, cx),
                        _ => page.navigate(None, w, cx),
                    });
                }
            }
            _ => return false,
        }
        true
    }
    pub(in crate::workspace) fn close_current(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(tab) = self.pinned {
            if tab == crate::workspace::Pinned::Sftp
                && let Some(page) = self.sftp.take()
            {
                self.sftp_state = page.read(cx).state();
            }
            if let Some(id) = self.launcher.active {
                self.navigate_tab(launcher::Tab::New(id), w, cx);
            } else {
                self.activate(self.active.clone(), w, cx);
            }
        } else if let Some(id) = self.launcher.active {
            self.close_blank(id, w, cx);
        } else if let Some(active) = &self.active {
            self.close(active.entity_id(), w, cx);
        } else {
            return false;
        }
        true
    }
    fn switch_tab(
        &mut self,
        absolute: Option<usize>,
        backward: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tabs: Vec<_> = [
            launcher::Tab::Vaults,
            launcher::Tab::Sftp,
            launcher::Tab::Agents,
        ]
        .into_iter()
        .chain(self.visible_tabs())
        .collect();
        let count = tabs.len();
        let active = self.current_tab();
        let current = tabs
            .iter()
            .position(|tab| *tab == active)
            .unwrap_or_default();
        let index =
            absolute.unwrap_or_else(|| (current + if backward { count - 1 } else { 1 }) % count);
        if let Some(tab) = tabs.get(index) {
            self.navigate_tab(*tab, w, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Preferences, Profile, binding};

    #[test]
    fn native_defaults_do_not_override_saved_profiles_or_keys() {
        let fresh: Preferences = serde_json::from_str("{}").unwrap();
        assert_eq!(
            fresh.profile,
            if cfg!(target_os = "macos") {
                Profile::Mac
            } else {
                Profile::Pc
            }
        );
        for (name, expected) in [("Disabled", ""), ("Mac", "cmd-t"), ("Pc", "ctrl-shift-t")] {
            let p: Preferences =
                serde_json::from_value(serde_json::json!({"profile":name})).unwrap();
            assert_eq!(binding(&p, "new-tab"), expected);
        }
        let old: Preferences = serde_json::from_str(r#"{"profile":"Pc","bindings":{"Pc/local":"ctrl-shift-t","Pc/jump":"","Mac/local":"cmd-k"}}"#).unwrap();
        assert_eq!(binding(&old, "new-tab"), "");
        assert_eq!(binding(&old, "local"), "ctrl-shift-t");
        assert_eq!(binding(&old, "jump"), "");
        assert_eq!(binding(&old, "palette"), "ctrl-shift-k");
    }
}
