use super::{
    HostSort, HostsPage,
    confirmation::Confirmation,
    style::{NAV_WIDTH, action},
};
use crate::{
    icons::icon,
    theme::palette,
    ui::{col, row},
};
use gpui::{prelude::*, *};
use gpui_component::{
    Icon, Side,
    input::Input,
    menu::{ContextMenuExt, PopupMenuItem},
};
use std::collections::HashSet;
use terust_model::{Authentication, HostProfile, ImportedHost, KnownHost, SshTarget};

#[derive(Default)]
pub(super) struct ViewState {
    pub sort: HostSort,
    pub list: bool,
    pub selected: HashSet<KnownHost>,
    pub searching: bool,
    importing: Option<Task<()>>,
    pub status: Option<String>,
}
pub(crate) struct Changed;
impl Global for Changed {}

fn label(host: &KnownHost) -> String {
    let endpoint = &host.endpoint;
    if endpoint.port == 22 {
        endpoint.address.clone()
    } else {
        format!("[{}]:{}", endpoint.address, endpoint.port)
    }
}

impl HostsPage {
    pub(super) fn show_known_hosts(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.finish_snippets(w, cx)
            || !self.finish_group(w, cx)
            || !self.finish_key_edit(w, cx)
            || !self.finish_forward_edit(w, cx)
        {
            return;
        }
        if self.editor.is_some() {
            self.close_editor(w, cx);
            if self.editor.is_some() {
                return;
            }
        }
        self.error = None;
        self.keychain_open = false;
        self.forwarding_open = false;
        self.snippets_open = false;
        self.tags.open = false;
        self.known.status = None;
        self.logs = None;
        self.activity = None;
        self.known.searching = false;
        self.known.selected.clear();
        self.reload_known_hosts(cx);
        self.results_focus.focus(w);
        cx.notify();
    }

    pub(super) fn reload_known_hosts(&mut self, cx: &mut Context<Self>) {
        match self.vault.known_hosts() {
            Ok(entries) => {
                self.known.selected = entries
                    .iter()
                    .filter(|h| self.known.selected.contains(*h))
                    .cloned()
                    .collect();
                self.known_hosts = Some(entries);
            }
            Err(error) => self.report_error(error.to_string(), cx),
        }
    }

    pub(super) fn open_known_search(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.known.searching = true;
        self.known_host_search.focus_handle(cx).focus(w);
        cx.notify();
    }

    fn visible_known_hosts(&self, cx: &App) -> Vec<&KnownHost> {
        let query = self
            .known_host_search
            .read(cx)
            .value()
            .trim()
            .to_lowercase();
        let mut hosts: Vec<_> = self
            .known_hosts
            .iter()
            .flatten()
            .filter(|host| {
                query.is_empty()
                    || label(host).to_lowercase().contains(&query)
                    || host.endpoint.to_string().to_lowercase().contains(&query)
            })
            .collect();
        match self.known.sort {
            HostSort::Newest => (),
            HostSort::Oldest => hosts.reverse(),
            HostSort::LabelAscending | HostSort::LabelDescending => {
                hosts.sort_by_cached_key(|h| label(h).to_lowercase());
                if self.known.sort == HostSort::LabelDescending {
                    hosts.reverse();
                }
            }
        }
        hosts
    }

    pub(super) fn known_key_down(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = &e.keystroke;
        let command = key.modifiers
            == Modifiers {
                platform: true,
                ..Default::default()
            };
        let searching = self.known_host_search.focus_handle(cx).is_focused(w);
        if command && key.key == "f" {
            self.open_known_search(w, cx);
        } else if command && key.key == "a" && self.results_focus.is_focused(w) {
            self.known.selected = self.visible_known_hosts(cx).into_iter().cloned().collect();
        } else if key.modifiers == Modifiers::default() && key.key == "escape" {
            if searching {
                self.known_host_search
                    .update(cx, |s, cx| s.set_value("", w, cx));
            } else {
                self.known.selected.clear();
            }
        } else {
            return;
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }

    fn convert_known_hosts(
        &mut self,
        entries: &[KnownHost],
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let profiles: Vec<_> = entries
            .iter()
            .map(|entry| ImportedHost {
                profile: HostProfile {
                    label: entry.endpoint.address.clone(),
                    group: String::new(),
                    agent_forwarding: false,
                    ssh_theme: None,
                    backspace: Default::default(),
                    telnet: None,
                    target: SshTarget {
                        endpoint: entry.endpoint.clone(),
                        username: String::new(),
                        auth: Authentication::Password,
                    },
                },
                group_path: Vec::new(),
                tags: Vec::new(),
                password: None,
            })
            .collect();
        match self.vault.import_hosts(&profiles) {
            Ok(_) => {
                self.error = None;
                cx.set_global(Changed);
            }
            Err(error) => self.report_error(error.to_string(), cx),
        }
        self.results_focus.focus(w);
        cx.notify();
    }

    fn choose_known_file(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.known.importing.is_some() {
            return;
        }
        self.error = None;
        self.known.status = None;
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import".into()),
        });
        self.known.importing = Some(cx.spawn_in(w, async move |page, cx| {
            let result = async {
                let Some(path) = paths.await??.and_then(|paths| paths.into_iter().next()) else {
                    return anyhow::Ok(None);
                };
                cx.background_executor()
                    .spawn(async move {
                        anyhow::ensure!(path.is_file(), "Choose a known_hosts file.");
                        terust_import::known_hosts(std::fs::File::open(path)?).map(Some)
                    })
                    .await
            }
            .await;
            let _ = page.update_in(cx, |s, w, cx| {
                s.known.importing = None;
                if s.known_hosts.is_none() {
                    return;
                }
                match result {
                    Ok(Some(data)) => s.import_known_hosts(data, cx),
                    Ok(None) => (),
                    Err(e) => s.report_error(e.to_string(), cx),
                }
                s.results_focus.focus(w);
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn import_known_hosts(
        &mut self,
        data: terust_import::KnownHostsImport,
        cx: &mut Context<Self>,
    ) {
        match self.vault.import_known_hosts(&data.entries) {
            Ok(n) => {
                self.known.status = Some(format!(
                    "Imported {n} · Skipped {}",
                    data.entries.len() - n + data.skipped
                ));
                self.known.selected.clear();
                self.error = None;
                cx.set_global(Changed);
            }
            Err(e) => self.report_error(e.to_string(), cx),
        }
    }

    fn known_toolbar(&self, cx: &Context<Self>) -> Div {
        let p = palette();
        let expanded = self.known.searching || !self.known_host_search.read(cx).value().is_empty();
        row()
            .flex_none()
            .h(px(56.))
            .px(px(12.))
            .pt(px(12.))
            .gap(px(6.))
            .bg(rgb(p.surface))
            .child(
                action("known-import", "Import")
                    .px(px(10.))
                    .rounded(px(8.))
                    .bg(rgb(p.control))
                    .when(self.known.importing.is_some(), |s| s.opacity(0.6))
                    .on_click(cx.listener(|s, _, w, cx| s.choose_known_file(w, cx))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(rgb(p.muted))
                    .when_some(self.known.status.clone(), |s, t| s.child(t)),
            )
            .child(
                row()
                    .id("known-host-search")
                    .debug_selector(|| "known-host-search".into())
                    .flex_none()
                    .h(px(30.))
                    .px(px(6.))
                    .gap_1()
                    .rounded(px(8.))
                    .child(
                        row()
                            .id("open-known-search")
                            .size(px(22.))
                            .justify_center()
                            .cursor_pointer()
                            .child(icon("search", 16., p.ink))
                            .on_click(cx.listener(|s, _, w, cx| s.open_known_search(w, cx))),
                    )
                    .when(expanded, |s| {
                        s.child(
                            div().w(px(90.)).child(
                                Input::new(&self.known_host_search)
                                    .appearance(false)
                                    .bordered(false)
                                    .px_0()
                                    .text_size(px(12.)),
                            ),
                        )
                    }),
            )
            .child(self.layout_menu(cx))
            .child(self.sort_menu(cx))
    }

    fn known_card(&self, entry: &KnownHost, cx: &Context<Self>) -> impl IntoElement + use<> {
        let p = palette();
        let list = self.known.list;
        let selected = self.known.selected.contains(entry);
        let selector = format!("known-host-{}", entry.endpoint);
        let owner = cx.weak_entity();
        let target = entry.clone();
        let right = entry.clone();
        let clicked = entry.clone();
        let card = row()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector.clone())
            .w_full()
            .min_w_0()
            .flex_none()
            .cursor_pointer()
            .h(px(if list { 63. } else { 60. }))
            .text_size(px(13.))
            .gap(px(if list { 13. } else { 10. }))
            .when(list, |s| {
                s.px(px(30.)).when(selected, |s| s.bg(rgb(p.edge)))
            })
            .when(!list, |s| {
                s.rounded(px(14.))
                    .bg(rgb(p.card))
                    .border_2()
                    .px(px(10.))
                    .border_color(rgb(if selected { 0x2191f5 } else { p.card }))
            })
            .when(!selected, |s| s.hover(move |s| s.bg(rgb(p.hover))))
            .child(
                row()
                    .size(px(40.))
                    .flex_none()
                    .rounded(px(12.))
                    .justify_center()
                    .bg(rgb(p.badge))
                    .child(icon("fingerprint", 26., 0xffffff)),
            )
            .child(div().min_w_0().flex_1().truncate().child(label(entry)))
            .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                cx.stop_propagation();
                if !e.modifiers().platform && !e.modifiers().shift {
                    s.known.selected.clear();
                }
                if !s.known.selected.remove(&clicked) {
                    s.known.selected.insert(clicked.clone());
                }
                s.results_focus.focus(w);
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |s, _, w, cx| {
                    if !s.known.selected.contains(&right) {
                        s.known.selected.clear();
                        s.known.selected.insert(right.clone());
                    }
                    s.results_focus.focus(w);
                    cx.notify();
                }),
            );
        div()
            .id(SharedString::from(format!("menu-{}", entry.endpoint)))
            .flex_none()
            .w_full()
            .min_w_0()
            .child(card.context_menu(move |menu, w, cx| {
                let selected = owner
                    .upgrade()
                    .map(|page| {
                        let page = page.read(cx);
                        if page.known.selected.contains(&target) {
                            page.visible_known_hosts(cx)
                                .into_iter()
                                .filter(|h| page.known.selected.contains(*h))
                                .cloned()
                                .collect::<Vec<_>>()
                        } else {
                            vec![target.clone()]
                        }
                    })
                    .unwrap_or_default();
                let convert = owner.clone();
                let remove = owner.clone();
                let convert_entries = selected.clone();
                let team = owner.clone();
                let move_team = owner.clone();
                menu.min_w(166.)
                    .item(
                        menu_item("convert-known-host", "Convert to Host", "server").on_click(
                            move |_, w, cx| {
                                let _ = convert.update(cx, |s, cx| {
                                    s.convert_known_hosts(&convert_entries, w, cx)
                                });
                            },
                        ),
                    )
                    .item(
                        menu_item("known-collaborate", "Collaborate", "users").on_click(
                            move |_, w, cx| {
                                let _ =
                                    team.update(cx, |s, cx| s.confirm(Confirmation::Team, w, cx));
                            },
                        ),
                    )
                    .submenu_with_icon(
                        Some(Icon::empty().path("move-vault").text_color(rgb(p.muted))),
                        "Move to",
                        w,
                        cx,
                        move |menu, _, _| {
                            let move_team = move_team.clone();
                            menu.min_w(250.)
                                .check_side(Side::Right)
                                .item(
                                    menu_item("known-personal", "Personal", "vault-solid")
                                        .checked(true),
                                )
                                .item(menu_item("known-team", "Team", "vault-solid").on_click(
                                    move |_, w, cx| {
                                        let _ = move_team.update(cx, |s, cx| {
                                            s.confirm(Confirmation::Team, w, cx)
                                        });
                                    },
                                ))
                        },
                    )
                    .item(menu_item("remove-known-host", "Remove", "remove").on_click(
                        move |_, w, cx| {
                            let _ = remove.update(cx, |s, cx| {
                                s.confirm(Confirmation::Forget(selected.clone()), w, cx)
                            });
                        },
                    ))
            }))
    }

    pub(super) fn known_hosts_view(&self, w: &Window, cx: &mut Context<Self>) -> Div {
        let p = palette();
        let visible = self.visible_known_hosts(cx);
        let list = self.known.list;
        let mut body = col()
            .id("known-hosts-list")
            .debug_selector(|| "known-hosts-list".into())
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .when(list, |s| s.bg(rgb(p.card)))
            .on_click(cx.listener(|s, _, w, cx| {
                s.known.selected.clear();
                s.results_focus.focus(w);
                cx.notify();
            }));
        if visible.is_empty() {
            let searching = !self.known_host_search.read(cx).value().trim().is_empty();
            let (glyph, title, detail) = if searching {
                (
                    "search",
                    "No results found",
                    "Adjust your search and try again.",
                )
            } else {
                ("fingerprint", "Known Hosts", "No trusted SSH hosts yet.")
            };
            body = body.child(
                col()
                    .size_full()
                    .justify_center()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        row()
                            .size(px(60.))
                            .rounded(px(17.))
                            .justify_center()
                            .bg(rgb(p.control))
                            .mb(px(18.))
                            .child(icon(glyph, 24., p.ink)),
                    )
                    .child(
                        div()
                            .debug_selector(|| "known-empty".into())
                            .text_size(px(18.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(div().text_color(rgb(p.muted)).child(detail)),
            );
        } else {
            let width = f32::from(w.viewport_size().width) - NAV_WIDTH - 60.;
            let columns = if list {
                1
            } else {
                ((width + 10.) / 360.).floor().max(1.) as usize
            };
            body = body.child(
                row()
                    .flex_none()
                    .h(px(53.))
                    .pt(px(5.))
                    .px(px(30.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Known Hosts"),
            );
            for chunk in visible.chunks(columns) {
                let mut line = row()
                    .flex_none()
                    .when(!list, |s| s.gap(px(10.)).px(px(30.)).mb(px(10.)));
                for i in 0..columns {
                    let cell = div().flex_1().min_w_0().when(!list, |s| s.max_w(px(350.)));
                    line = line.child(if let Some(h) = chunk.get(i) {
                        cell.child(self.known_card(h, cx))
                    } else {
                        cell
                    });
                }
                body = body.child(line);
            }
        }
        col()
            .flex_1()
            .min_w_0()
            .track_focus(&self.results_focus)
            .child(self.known_toolbar(cx))
            .when_some(self.error.clone(), |v, error| {
                v.child(div().p_2().text_color(rgb(p.error)).child(error))
            })
            .child(body)
    }
}

fn menu_item(id: &'static str, label: &'static str, glyph: &'static str) -> PopupMenuItem {
    PopupMenuItem::element(move |_, _| {
        row()
            .id(id)
            .debug_selector(move || id.into())
            .h(px(40.))
            .flex_1()
            .pl(px(5.))
            .gap_2()
            .child(label)
            .when(id == "known-personal", |r| {
                r.child(icon("cloud", 14., palette().muted))
            })
            .when(id == "known-team", |r| {
                r.child(icon("users", 14., palette().muted))
            })
    })
    .icon(Icon::empty().path(glyph).text_color(rgb(palette().muted)))
}
