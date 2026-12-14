use super::{HostsPage, OpenSession, style::*};
use crate::theme::palette;
use crate::{
    icons::icon,
    ui::{col, row},
};
use gpui::{prelude::*, *};
use gpui_component::input::Input;
use gpui_component::menu::{ContextMenuExt, PopupMenuItem};
use std::collections::BTreeMap;
use terust_model::Host;

pub(super) fn host_subtitle(host: &Host) -> String {
    connection_summary(
        &host.profile.target.username,
        host.profile
            .telnet
            .as_ref()
            .map(|telnet| telnet.username.as_str()),
        &[],
    )
}

fn connection_summary(ssh_user: &str, telnet_user: Option<&str>, tags: &[String]) -> String {
    let mut parts = vec!["ssh"];
    if telnet_user.is_some() {
        parts.push("telnet");
    }
    if !ssh_user.is_empty() {
        parts.push(ssh_user);
    }
    if let Some(user) = telnet_user.filter(|user| !user.is_empty() && *user != ssh_user) {
        parts.push(user);
    }
    parts.extend(tags.iter().map(String::as_str));
    parts.join(", ")
}

impl HostsPage {
    pub(super) fn sidebar(&self, cx: &mut Context<Self>) -> Div {
        let mut side = col()
            .w(px(NAV_WIDTH))
            .flex_shrink_0()
            .p(px(10.))
            .gap(px(8.))
            .bg(rgb(palette().surface))
            .border_r_1()
            .border_color(rgb(palette().line));
        for (glyph, label) in [
            ("server", "Hosts"),
            ("key", "Keychain"),
            ("forward", "Port Forwarding"),
            ("braces", "Snippets"),
            ("fingerprint", "Known Hosts"),
            ("log-time", "Logs"),
            ("bolt", "Agent Activity"),
        ] {
            let item = row()
                .gap_3()
                .px_3()
                .h(px(36.))
                .rounded(px(10.))
                .child(icon(glyph, 16., palette().ink))
                .child(label);
            side = match label {
                "Hosts" => side.child(
                    item.id("all-hosts")
                        .debug_selector(|| "all-hosts".into())
                        .when(
                            self.known_hosts.is_none()
                                && self.logs.is_none()
                                && self.activity.is_none()
                                && !self.keychain_open
                                && !self.forwarding_open
                                && !self.snippets_open,
                            |s| s.bg(rgb(palette().selected)),
                        )
                        .cursor_pointer()
                        .on_click(cx.listener(|s, _, w, cx| s.navigate(None, w, cx))),
                ),
                "Keychain" => side.child(
                    item.id("keychain")
                        .debug_selector(|| "keychain".into())
                        .when(self.keychain_open, |s| s.bg(rgb(palette().selected)))
                        .cursor_pointer()
                        .on_click(cx.listener(|s, _, w, cx| s.show_keychain(w, cx))),
                ),
                "Port Forwarding" if self.forwarding.is_some() => side.child(
                    item.id("port-forwarding")
                        .debug_selector(|| "port-forwarding".into())
                        .when(self.forwarding_open, |s| s.bg(rgb(palette().selected)))
                        .cursor_pointer()
                        .on_click(cx.listener(|s, _, w, cx| s.show_forwarding(w, cx))),
                ),
                "Agent Activity" => side.child(
                    item.id("vault-activity")
                        .debug_selector(|| "vault-activity".into())
                        .cursor_pointer()
                        .when(self.activity.is_some(), |s| s.bg(rgb(palette().selected)))
                        .on_click(cx.listener(|s, _, w, cx| s.show_activity(w, cx))),
                ),
                "Logs" => side.child(
                    item.id("vault-logs")
                        .debug_selector(|| "vault-logs".into())
                        .when(self.logs.is_some(), |s| s.bg(rgb(palette().selected)))
                        .cursor_pointer()
                        .on_click(cx.listener(|s, _, w, cx| s.show_logs(w, cx))),
                ),
                "Known Hosts" => side.child(
                    item.id("known-hosts")
                        .debug_selector(|| "known-hosts".into())
                        .when(self.known_hosts.is_some(), |s| {
                            s.bg(rgb(palette().selected))
                        })
                        .cursor_pointer()
                        .on_click(cx.listener(|s, _, w, cx| s.show_known_hosts(w, cx))),
                ),
                "Snippets" if self.snippets.is_some() => side.child(
                    item.id("vault-snippets")
                        .debug_selector(|| "vault-snippets".into())
                        .when(self.snippets_open, |s| s.bg(rgb(palette().selected)))
                        .cursor_pointer()
                        .on_click(cx.listener(|s, _, w, cx| s.show_snippets(w, cx))),
                ),
                _ => side.child(item),
            };
        }
        side
    }

    pub(crate) fn navigate(
        &mut self,
        group: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
        self.known_hosts = None;
        self.logs = None;
        self.activity = None;
        self.keychain_open = false;
        self.forwarding_open = false;
        self.snippets_open = false;
        self.tags.open = false;
        self.error = None;
        self.group = group;
        self.select(None);
        self.search.update(cx, |s, cx| s.set_value("", w, cx));
        self.results_focus.focus(w);
        cx.notify();
    }

    fn card(&self, glyph: &'static str, title: impl IntoElement, subtitle: String) -> Div {
        row()
            .min_w_0()
            .relative()
            .gap(px(10.))
            .bg(rgb(palette().card))
            .when(self.list, |s| s.w_full().h(px(62.)).px(px(32.)))
            .when(!self.list, |s| {
                s.h(px(60.))
                    .px(px(10.))
                    .rounded(px(14.))
                    .border_2()
                    .border_color(rgb(palette().card))
            })
            .child(
                row()
                    .justify_center()
                    .size(px(40.))
                    .flex_shrink_0()
                    .rounded(px(12.))
                    .bg(rgb(palette().badge))
                    .child(icon(glyph, 24., 0xffffff)),
            )
            .child(
                col()
                    .min_w_0()
                    .flex_1()
                    .line_height(px(17.))
                    .child(
                        div()
                            .line_clamp(1)
                            .text_ellipsis()
                            .font_weight(FontWeight::MEDIUM)
                            .child(title),
                    )
                    .child(
                        div()
                            .line_clamp(1)
                            .text_ellipsis()
                            .line_height(px(15.))
                            .text_size(px(11.))
                            .text_color(rgb(palette().muted))
                            .child(subtitle),
                    ),
            )
    }

    fn host_card(&self, index: usize, host: &Host, cx: &mut Context<Self>) -> Stateful<Div> {
        let selected = self.is_selected(host.id);
        let primary = self.selected == Some(host.id);
        let focused = self.duplicate_focus_index.map_or(primary, |i| i == index);
        let single = self.additional_selection.is_empty();
        let show_edit = primary && single && self.duplicate_focus_index.is_none();
        let host_id = host.id;
        let item = host.clone();
        let edit = host.clone();
        let id = host.id.0 as usize;
        let editing = self.editor.as_ref().filter(|e| e.id == Some(host.id));
        let card = if let Some(editor) = editing {
            self.editor_card(editor, cx)
        } else {
            let subtitle = match self.tags.by_host.get(&host.id) {
                Some(tags) => format!("{}, {}", host_subtitle(host), tags.join(", ")),
                None => host_subtitle(host),
            };
            let title = host.profile.label.clone();
            #[cfg(test)]
            let title = super::tests::observe_title(host.id, title, cx);
            self.card("server", title, subtitle)
        };
        card.id(("host", id))
            .group("host-item")
            .debug_selector(move || format!("host-{id}"))
            .cursor_pointer()
            .when(focused, |s| {
                s.track_focus(&self.card_focus)
                    .key_context(format!("HostCard host={id}").as_str())
            })
            .when(selected, |s| {
                s.when(self.list, |s| s.bg(rgb(palette().selected)))
                    .when(!self.list, |s| {
                        s.border_color(rgb(BLUE)).when(
                            show_edit && self.editor.is_none() && self.menu.is_none(),
                            |s| s.bg(rgb(palette().hover)),
                        )
                    })
            })
            .hover(move |s| {
                s.bg(rgb(if selected && self.list {
                    palette().selected
                } else {
                    palette().hover
                }))
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                    cx.stop_propagation();
                    s.show_host_menu(host_id, index, e.position, w, cx);
                }),
            )
            .on_click(cx.listener(move |s, event: &ClickEvent, w, cx| {
                if s.editor.is_some() {
                    s.close_editor(w, cx);
                    if s.editor.is_some() {
                        return;
                    }
                }
                if event.modifiers().secondary() {
                    s.toggle_selection(item.id);
                } else {
                    s.select(Some(item.id));
                    if event.click_count() >= 2 {
                        s.connect_host(item.clone(), cx);
                    }
                }
                if s.selected.is_some() {
                    s.card_focus.focus(w);
                } else {
                    s.results_focus.focus(w);
                }
                cx.notify();
            }))
            .when(
                self.editor.is_none() && self.menu.is_none() && single,
                |s| {
                    s.child(
                        row()
                            .id(("edit", id))
                            .absolute()
                            .right(px(if self.list { 25. } else { 6. }))
                            .top(px(if self.list { 16. } else { 13. }))
                            .rounded_md()
                            .bg(rgb(if self.list && selected {
                                palette().selected
                            } else {
                                palette().hover
                            }))
                            .px_2()
                            .h(px(30.))
                            .cursor_pointer()
                            .when(selected, |s| s.debug_selector(|| "edit".into()))
                            .when(!show_edit, |s| {
                                s.invisible().group_hover("host-item", |s| s.visible())
                            })
                            .child(icon("pencil", 15., palette().ink))
                            .on_click(cx.listener(move |s, _, w, cx| {
                                cx.stop_propagation();
                                s.select(Some(edit.id));
                                s.edit(Some(&edit), w, cx);
                            })),
                    )
                },
            )
    }

    fn editor_card(&self, editor: &super::editor::Editor, cx: &App) -> Div {
        let label = editor.label.read(cx).value();
        let address = editor.address.read(cx).value();
        let title = if label.trim().is_empty() {
            address.trim()
        } else {
            label.trim()
        };
        let user = editor.user.read(cx).value();
        let telnet_user = editor.telnet.user.read(cx).value();
        let subtitle = connection_summary(
            user.trim(),
            editor.telnet.enabled.then_some(telnet_user.trim()),
            &editor.tags.values,
        );
        self.card(
            "server",
            if title.is_empty() {
                "Enter IP or Hostname...".into()
            } else {
                title.to_owned()
            },
            subtitle,
        )
        .when(title.is_empty(), |s| s.text_color(rgb(palette().muted)))
    }

    fn group_card(
        &self,
        i: usize,
        name: &str,
        count: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let group = name.to_owned();
        let edit_group = group.clone();
        let menu_group = group.clone();
        let editing_this = self
            .group_editor
            .as_ref()
            .and_then(|editor| editor.existing_name())
            == Some(name);
        let subtitle = if count == 1 {
            String::from("1 Host")
        } else {
            format!("{count} Hosts")
        };
        let page = cx.weak_entity();
        self.card("groups", group.clone(), subtitle)
            .id(("group", i))
            .group("group-card")
            .debug_selector(move || format!("group-{i}"))
            .cursor_pointer()
            .when(editing_this && !self.list, |s| {
                s.border_color(rgb(BLUE)).bg(rgb(palette().hover))
            })
            .when(editing_this && self.list, |s| s.bg(rgb(palette().selected)))
            .hover(|s| s.bg(rgb(palette().hover)))
            .on_click(cx.listener(move |s, _, w, cx| s.navigate(Some(group.clone()), w, cx)))
            .when(self.menu.is_none(), |s| {
                s.child(
                    row()
                        .id(("edit-group", i))
                        .debug_selector(move || format!("edit-group-{i}"))
                        .px_2()
                        .h(px(30.))
                        .cursor_pointer()
                        .when(!editing_this, |s| {
                            s.invisible().group_hover("group-card", |s| s.visible())
                        })
                        .child(icon("pencil", 15., palette().ink))
                        .on_click(cx.listener(move |s, _, w, cx| {
                            cx.stop_propagation();
                            s.edit_group(Some(&edit_group), w, cx);
                        })),
                )
            })
            .context_menu(move |menu, _, _| {
                let open_name = menu_group.clone();
                let open_page = page.clone();
                let edit_name = menu_group.clone();
                let edit_page = page.clone();
                let sub_name = menu_group.clone();
                let sub_page = page.clone();
                let remove_name = menu_group.clone();
                let remove_page = page.clone();
                menu.item(PopupMenuItem::new("Open").on_click(move |_, w, cx| {
                    let _ = open_page
                        .update(cx, |page, cx| page.navigate(Some(open_name.clone()), w, cx));
                }))
                .item(
                    PopupMenuItem::new("Edit Group Details").on_click(move |_, w, cx| {
                        let _ = edit_page
                            .update(cx, |page, cx| page.edit_group(Some(&edit_name), w, cx));
                    }),
                )
                .item(
                    PopupMenuItem::new("New Subgroup").on_click(move |_, w, cx| {
                        let _ = sub_page.update(cx, |page, cx| page.new_subgroup(&sub_name, w, cx));
                    }),
                )
                .separator()
                .item(
                    PopupMenuItem::element(|_, _| {
                        div()
                            .id("group-menu-remove")
                            .debug_selector(|| "group-menu-remove".into())
                            .text_color(rgb(palette().error))
                            .child("Remove")
                    })
                    .on_click(move |_, w, cx| {
                        let _ = remove_page
                            .update(cx, |page, cx| page.prompt_remove_group(&remove_name, w, cx));
                    }),
                )
            })
    }

    fn toolbar(&self, query: &str, cx: &mut Context<Self>) -> Div {
        col()
            .bg(rgb(palette().surface))
            .flex_shrink_0()
            .child(
                row().h(px(52.)).px_2().child(
                    row()
                        .h(px(36.))
                        .w_full()
                        .px_2()
                        .rounded_lg()
                        .bg(rgb(palette().hover))
                        .child(
                            div()
                                .id("search")
                                .debug_selector(|| "search".into())
                                .flex_1()
                                .child(
                                    Input::new(&self.search)
                                        .appearance(false)
                                        .bordered(false)
                                        .text_size(px(14.))
                                        .px(px(3.)),
                                ),
                        )
                        .child(
                            action("quick-connect", "Connect")
                                .h(px(24.))
                                .when(query.is_empty(), |s| s.cursor_default())
                                .text_color(rgb(if query.is_empty() {
                                    palette().placeholder
                                } else {
                                    0xffffff
                                }))
                                .bg(rgb(if query.is_empty() {
                                    palette().selected
                                } else {
                                    BLUE
                                }))
                                .on_click(cx.listener(|s, _, w, cx| s.quick_connect(w, cx))),
                        ),
                ),
            )
            .child(
                row()
                    .h(px(50.))
                    .pt(px(4.))
                    .gap_2()
                    .px_3()
                    .child(
                        row()
                            .rounded_md()
                            .overflow_hidden()
                            .bg(rgb(palette().control))
                            .child(
                                action("new", "")
                                    .gap(px(5.))
                                    .child(icon("plus", 14., palette().ink))
                                    .child("New host")
                                    .rounded(px(0.))
                                    .on_click(cx.listener(|s, _, w, cx| s.new_host(w, cx))),
                            )
                            .child(div().w(px(1.)).h(px(18.)).bg(rgb(palette().separator)))
                            .child(self.create_group_menu(cx)),
                    )
                    .child(
                        action("terminal", "")
                            .gap_2()
                            .child(icon("terminal", 16., palette().ink))
                            .child("Terminal")
                            .on_click(cx.listener(|s, _, w, cx| {
                                if s.editor.is_some() {
                                    s.close_editor(w, cx);
                                }
                                if s.editor.is_none() {
                                    s.open(OpenSession::Local, cx);
                                }
                            })),
                    )
                    .child(
                        row()
                            .gap_2()
                            .px_2()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(icon("serial", 16., palette().muted))
                            .text_color(rgb(palette().muted))
                            .child("Serial"),
                    )
                    .child(div().flex_1())
                    .child(self.layout_menu(cx))
                    .child(self.tag_filter(cx))
                    .child(self.sort_menu(cx)),
            )
    }

    pub(super) fn library(&self, w: &Window, cx: &mut Context<Self>) -> Div {
        let query = self.search.read(cx).value().trim().to_lowercase();
        let parent_by_name: BTreeMap<_, _> = self
            .groups
            .iter()
            .map(|group| (group.name.as_str(), group.parent.as_deref()))
            .collect();
        let mut groups: BTreeMap<&str, usize> =
            self.groups.iter().map(|g| (g.name.as_str(), 0)).collect();
        for h in &self.hosts {
            let mut parent = Some(h.profile.group.as_str()).filter(|group| !group.is_empty());
            while let Some(group) = parent {
                *groups.entry(group).or_default() += 1;
                parent = parent_by_name.get(group).copied().flatten();
            }
        }
        let mut hosts: Vec<_> = self.visible_hosts(&query).collect();
        let draft = self.editor.as_ref().filter(|e| e.id.is_none());
        if let Some(id) = self.editor.as_ref().and_then(|e| e.id)
            && !hosts.iter().any(|host| host.id == id)
            && let Some(host) = self.hosts.iter().find(|h| h.id == id)
        {
            hosts.push(host);
        }
        self.sort.order(&mut hosts);
        groups.retain(|name, _| {
            parent_by_name.get(name).copied().flatten() == self.group.as_deref()
                && name.to_lowercase().contains(&query)
        });
        let window_width = f32::from(w.viewport_size().width);
        let drawer_width = if self.editor.is_some() {
            DRAWER_WIDTH.min(window_width * HOST_DRAWER_MAX_RATIO)
        } else if self.group_editor.is_some() {
            DRAWER_WIDTH
        } else {
            0.
        };
        let content_width = (window_width - NAV_WIDTH - drawer_width).max(0.);
        let available = content_width - 60.;
        let columns = if self.list {
            1
        } else {
            ((available + 10.) / 290.).floor().max(1.) as u16
        };
        let grid = |items: usize| {
            let tracks = items.min(columns as usize) as u16;
            div()
                .grid()
                .grid_cols(tracks)
                .gap(px(if self.list { 0. } else { 10. }))
                .when(!self.list && items < columns as usize, |s| {
                    s.w(px(f32::from(tracks) * 360. - 10.)).max_w_full()
                })
        };
        // GPUI can shorten text runs during the workspace's first layout pass.
        // Give the library its actual width before measuring the card labels.
        let mut content = col()
            .min_w(px(content_width))
            .flex_1()
            .child(self.toolbar(&query, cx));
        if let Some(quick) = &self.quick_connection {
            content = content.child(quick.render(cx));
        }
        if self.editor.is_none()
            && self.group_editor.is_none()
            && let Some(err) = &self.error
        {
            content = content.child(
                div()
                    .px_4()
                    .text_color(rgb(palette().error))
                    .child(err.clone()),
            );
        }
        let mut results = col()
            .id("results")
            .debug_selector(|| "results".into())
            .track_focus(&self.results_focus)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .when(!self.list, |s| s.px(px(30.)))
            .when(self.list, |s| s.bg(rgb(palette().card)))
            .py(px(20.))
            .gap(px(16.));
        if let Some(group) = &self.group {
            let ancestors = super::groups::group_ancestors(&self.groups, group);
            let current_group = group.clone();
            let root_is_parent = ancestors.is_empty();
            let mut crumbs = row()
                .when(self.list, |s| s.px(px(32.)))
                .flex_shrink_0()
                .gap_1()
                .child(
                    action(
                        if root_is_parent {
                            "back"
                        } else {
                            "breadcrumb-root"
                        },
                        "All hosts",
                    )
                    .text_color(rgb(BLUE))
                    .on_click(cx.listener(|s, _, w, cx| s.navigate(None, w, cx))),
                );
            for (idx, ancestor) in ancestors.iter().enumerate() {
                let target = ancestor.clone();
                let is_parent = idx + 1 == ancestors.len();
                let link = if is_parent {
                    row()
                        .id("back")
                        .debug_selector(|| "back".into())
                        .px_2()
                        .h(px(30.))
                        .rounded_md()
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(palette().hover)))
                        .child(ancestor.clone())
                } else {
                    row()
                        .id(("breadcrumb", idx))
                        .debug_selector(move || format!("breadcrumb-{idx}"))
                        .px_2()
                        .h(px(30.))
                        .rounded_md()
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(palette().hover)))
                        .child(ancestor.clone())
                };
                crumbs = crumbs
                    .child(div().text_color(rgb(palette().muted)).child("›"))
                    .child(link.text_color(rgb(BLUE)).on_click(
                        cx.listener(move |s, _, w, cx| s.navigate(Some(target.clone()), w, cx)),
                    ));
            }
            crumbs = crumbs
                .child(div().text_color(rgb(palette().muted)).child("›"))
                .child(
                    div()
                        .px_1()
                        .font_weight(FontWeight::MEDIUM)
                        .child(group.clone()),
                )
                .child(
                    row()
                        .id("edit-current-group")
                        .debug_selector(|| "edit-current-group".into())
                        .px_2()
                        .h(px(28.))
                        .rounded_md()
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(palette().hover)))
                        .child(icon("pencil", 14., palette().muted))
                        .on_click(cx.listener(move |s, _, w, cx| {
                            s.edit_group(Some(&current_group), w, cx);
                        })),
                );
            results = results.child(crumbs);
        }
        let has_groups = !groups.is_empty();
        let visible: Vec<_> = hosts.iter().map(|h| h.id).collect();
        results = results.on_key_down(cx.listener(move |s, key: &KeyDownEvent, w, cx| {
            if s.editor.is_some() || visible.is_empty() {
                return;
            }
            let current = visible.iter().position(|id| Some(*id) == s.selected);
            let offset = match key.keystroke.key.as_str() {
                "e" if key.keystroke.modifiers == Modifiers::default()
                    && current.is_some()
                    && s.additional_selection.is_empty() =>
                {
                    if let Some(host) = s.hosts.iter().find(|h| Some(h.id) == s.selected).cloned() {
                        s.edit(Some(&host), w, cx);
                    }
                    cx.stop_propagation();
                    return;
                }
                "right" => 1,
                "left" => -1,
                "down" => columns as isize,
                "up" => -(columns as isize),
                "tab" => {
                    s.search.focus_handle(cx).focus(w);
                    cx.stop_propagation();
                    return;
                }
                "enter" if current.is_some() && s.additional_selection.is_empty() => {
                    if let Some(h) = s.hosts.iter().find(|h| Some(h.id) == s.selected).cloned() {
                        s.connect_host(h, cx);
                    }
                    cx.stop_propagation();
                    return;
                }
                _ => return,
            };
            let next = current.map_or(0, |i| {
                i.saturating_add_signed(offset).min(visible.len() - 1)
            });
            if key.keystroke.modifiers.shift
                && let Some(current) = current
            {
                let anchor_id = *s.range_anchor.get_or_insert(visible[current]);
                let anchor = visible
                    .iter()
                    .position(|id| *id == anchor_id)
                    .unwrap_or(current);
                s.selected = Some(visible[next]);
                s.duplicate_focus_index = None;
                s.additional_selection = visible[anchor.min(next)..=anchor.max(next)]
                    .iter()
                    .copied()
                    .filter(|id| *id != visible[next])
                    .collect();
            } else if s.duplicate_focus_index.is_some() {
                // A duplicate keeps its existing virtual focus until the next explicit click.
                s.selected = Some(visible[next]);
            } else {
                s.select(Some(visible[next]));
            }
            s.card_focus.focus(w);
            cx.stop_propagation();
            cx.notify();
        }));
        if has_groups {
            results = results
                .child(
                    heading("Groups")
                        .line_height(px(17.))
                        .when(self.list, |s| s.px(px(32.))),
                )
                .child(
                    grid(groups.len()).children(
                        groups
                            .into_iter()
                            .enumerate()
                            .map(|(i, (name, count))| self.group_card(i, name, count, cx)),
                    ),
                );
        }
        if hosts.is_empty() && !has_groups && draft.is_none() {
            let (id, symbol, title, hint) = if !query.is_empty() {
                (
                    "no-results",
                    "search",
                    "No results found",
                    "Adjust your search and try again.",
                )
            } else if self.group.is_some() {
                (
                    "empty-group",
                    "server",
                    "Add hosts to this group",
                    "Manage hosts in a group by setting common parameters for the whole group.",
                )
            } else {
                (
                    "empty-vault",
                    "server",
                    "Add your first host",
                    "Save an SSH connection in your personal vault.",
                )
            };
            results = results.child(
                col()
                    .id(id)
                    .debug_selector(|| id.into())
                    .flex_1()
                    .justify_center()
                    .items_center()
                    .pb(px(if self.group.is_some() { 64. } else { 40. }))
                    .child(
                        row()
                            .size(px(60.))
                            .justify_center()
                            .rounded_xl()
                            .bg(rgb(palette().hover))
                            .child(icon(symbol, 24., palette().ink)),
                    )
                    .child(
                        div()
                            .mt(px(28.))
                            .text_size(px(18.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .mt_2()
                            .max_w(px(290.))
                            .text_center()
                            .text_color(rgb(palette().muted))
                            .child(hint),
                    ),
            );
        } else if !hosts.is_empty() || draft.is_some() {
            results = results
                .child(
                    heading("Hosts")
                        .line_height(px(17.))
                        .when(self.list, |s| s.px(px(32.))),
                )
                .child(
                    grid(hosts.len() + usize::from(draft.is_some()))
                        .when_some(draft, |s, draft| {
                            s.child(
                                self.editor_card(draft, cx)
                                    .debug_selector(|| "host-draft".into())
                                    .when(self.list, |s| s.bg(rgb(palette().selected)))
                                    .when(!self.list, |s| s.border_color(rgb(BLUE))),
                            )
                        })
                        .children(
                            hosts
                                .into_iter()
                                .enumerate()
                                .map(|(i, h)| self.host_card(i, h, cx)),
                        ),
                );
        }
        content.child(results)
    }

    pub(super) fn visible_hosts<'a>(&'a self, query: &'a str) -> impl Iterator<Item = &'a Host> {
        self.hosts
            .iter()
            .filter(|h| self.group.as_ref().is_none_or(|g| *g == h.profile.group))
            .filter(|h| self.tags.matches(h.id))
            .filter(move |h| {
                [
                    &h.profile.label,
                    &h.profile.target.endpoint.address,
                    &h.profile.target.username,
                    &h.profile.group,
                ]
                .iter()
                .any(|v| v.to_lowercase().contains(query))
                    || h.profile
                        .telnet
                        .as_ref()
                        .is_some_and(|t| t.username.to_lowercase().contains(query))
            })
    }
}
