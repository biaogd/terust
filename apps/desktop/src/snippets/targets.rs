use super::view::{control, empty, item, sort_button};
use super::*;
use crate::hosts::HostCatalog;
use terust_model::Host;

pub(super) struct Picker {
    pub search: Entity<InputState>,
    catalog: HostCatalog,
    checked: Vec<HostId>,
    tags: HashSet<String>,
    group: Option<String>,
    sort: HostSort,
    run: bool,
    remember: bool,
}

impl Picker {
    fn in_group(&self, h: &Host, filtering: bool) -> bool {
        let mut current = h.profile.group.as_str();
        if !filtering {
            return current == self.group.as_deref().unwrap_or_default();
        }
        let Some(group) = &self.group else {
            return true;
        };
        for _ in 0..=self.catalog.groups.len() {
            if current == group {
                return true;
            }
            let Some(parent) = self
                .catalog
                .groups
                .iter()
                .find(|g| g.name == current)
                .and_then(|g| g.parent.as_deref())
            else {
                break;
            };
            current = parent;
        }
        false
    }
    fn hosts(&self, q: &str) -> Vec<&Host> {
        let mut hosts = self
            .catalog
            .hosts
            .iter()
            .filter(|h| {
                let profile = &h.profile;
                self.in_group(h, !q.is_empty() || !self.tags.is_empty())
                    && self.tags.iter().all(|tag| {
                        self.catalog
                            .host_tags
                            .get(&h.id)
                            .is_some_and(|tags| tags.contains(tag))
                    })
                    && [
                        &profile.label,
                        &profile.target.endpoint.address,
                        &profile.target.username,
                    ]
                    .iter()
                    .any(|t| t.to_lowercase().contains(q))
            })
            .collect::<Vec<_>>();
        self.sort.order(&mut hosts);
        hosts
    }
}

impl SnippetLibrary {
    pub(super) fn run(&mut self, id: i64, w: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.items.iter().find(|s| s.id == id) else {
            return;
        };
        if s.targets.is_empty() {
            self.pick_targets(true, w, cx);
        } else {
            cx.emit(UseSnippet::Targets {
                script: s.script.clone(),
                hosts: s.targets.clone(),
            });
        }
    }

    fn pick_targets(&mut self, run: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = &self.draft else { return };
        let load = || -> anyhow::Result<_> {
            Ok(HostCatalog {
                hosts: self.vault.hosts()?,
                groups: self.vault.host_groups_by_creation()?,
                tags: self.vault.tags()?,
                host_tags: self.vault.host_tags()?,
            })
        };
        let catalog = match load() {
            Ok(c) => c,
            Err(e) => {
                self.report_error(e.to_string(), cx);
                return;
            }
        };
        self.picker = Some(Picker {
            search: Self::search_field(w, cx),
            catalog,
            checked: d.targets.clone(),
            tags: HashSet::new(),
            group: None,
            sort: HostSort::Newest,
            run,
            remember: true,
        });
        self.focus.focus(w);
        cx.notify();
    }

    pub(super) fn back_from_targets(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(t) = &mut self.picker
            && let Some(group) = &t.group
        {
            t.group = t
                .catalog
                .groups
                .iter()
                .find(|g| &g.name == group)
                .and_then(|g| g.parent.clone());
            t.search.update(cx, |i, cx| i.set_value("", w, cx));
        } else {
            self.picker = None;
            if let Some(d) = &self.draft {
                d.label.focus_handle(cx).focus(w);
            }
        }
        cx.notify()
    }

    fn accept_targets(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(picker) = self.picker.take() else {
            return;
        };
        let Some(d) = &mut self.draft else { return };
        let script = d.script.read(cx).value().to_string();
        if !picker.run || picker.remember {
            d.targets = picker.checked.clone();
            d.targets.sort_by_key(|id| id.0);
            d.target_hosts = picker
                .catalog
                .hosts
                .into_iter()
                .filter(|h| d.targets.contains(&h.id))
                .collect();
            self.changed(cx);
            if self.draft.as_ref().is_some_and(|d| d.valid(cx)) && !self.save(cx) {
                return;
            }
        }
        self.focus.focus(w);
        cx.notify();
        if picker.run && !picker.checked.is_empty() && !script.trim().is_empty() {
            cx.emit(UseSnippet::Targets {
                script,
                hosts: picker.checked,
            });
        }
    }

    pub(super) fn target_summary(&self, d: &Draft, cx: &Context<Self>) -> Div {
        let p = palette();
        let mut body = col()
            .flex_none()
            .p(px(15.))
            .gap(px(10.))
            .bg(rgb(p.surface))
            .rounded(px(12.))
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .child("Targets for execution"),
            );
        if d.targets.is_empty() {
            body = body.child(div().text_size(px(13.)).line_height(px(17.)).text_color(rgb(p.muted))
                .child("Automate work with snippets. Add target hosts and automatically run the snippet on them in one click!"));
            for _ in 0..2 {
                body = body.child(
                    target_row("IP or Hostname".into(), "SSH".into())
                        .rounded(px(12.))
                        .bg(rgb(p.canvas))
                        .opacity(0.62),
                );
            }
        } else {
            for id in &d.targets {
                if let Some(h) = d.target_hosts.iter().find(|h| h.id == *id) {
                    body = body.child(host_row(h));
                }
            }
        }
        body.child(
            control("add-snippet-targets")
                .h(px(36.))
                .text_color(rgb(BLUE))
                .child("Add targets")
                .on_click(cx.listener(|s, _, w, cx| s.pick_targets(false, w, cx))),
        )
    }

    pub(super) fn target_picker(&self, t: &Picker, cx: &Context<Self>) -> Div {
        let p = palette();
        let query = t.search.read(cx).value().trim().to_lowercase();
        let hosts = t.hosts(&query);
        let mut groups = t
            .catalog
            .groups
            .iter()
            .filter(|g| {
                g.parent == t.group && t.tags.is_empty() && g.name.to_lowercase().contains(&query)
            })
            .collect::<Vec<_>>();
        if matches!(t.sort, HostSort::LabelAscending | HostSort::LabelDescending) {
            groups.sort_by_cached_key(|g| g.name.to_lowercase());
        }
        if matches!(t.sort, HostSort::LabelDescending | HostSort::Newest) {
            groups.reverse();
        }
        let mut content = col()
            .id("snippet-target-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p_3();
        if groups.is_empty() && hosts.is_empty() {
            content = content.child(empty(
                p,
                "search",
                "No results found",
                "Adjust your search and try again.",
            ));
        }
        if !groups.is_empty() {
            content = content.child(div().font_weight(FontWeight::BOLD).child("Groups"));
        }
        for g in groups {
            let name = g.name.clone();
            content = content.child(
                row()
                    .id(SharedString::from(format!("target-group-{name}")))
                    .h(px(44.))
                    .flex_none()
                    .gap_2()
                    .px_2()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(palette().hover)))
                    .child(icon("groups", 18., p.muted))
                    .child(div().flex_1().truncate().child(name.clone()))
                    .child(icon("chevron-right", 14., p.muted))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        if let Some(t) = &mut s.picker {
                            t.group = Some(name.clone());
                            t.search.update(cx, |i, cx| i.set_value("", w, cx));
                            cx.notify();
                        }
                    })),
            );
        }
        if !hosts.is_empty() {
            content = content.child(div().font_weight(FontWeight::BOLD).child("Hosts"));
        }
        for h in hosts {
            let id = h.id;
            let checked = t.checked.contains(&id);
            content = content.child(
                row()
                    .id(("target", id.0 as usize))
                    .debug_selector(move || format!("snippet-target-{}", id.0))
                    .flex_none()
                    .cursor_pointer()
                    .rounded_md()
                    .when(checked, |s| s.bg(rgb(p.highlight)))
                    .hover(|s| s.bg(rgb(palette().hover)))
                    .child(
                        row()
                            .size(px(18.))
                            .rounded(px(5.))
                            .justify_center()
                            .border_1()
                            .border_color(rgb(p.edge))
                            .when(checked, |s| {
                                s.bg(rgb(BLUE)).text_color(rgb(0xffffff)).child("✓")
                            }),
                    )
                    .child(host_row(h))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if let Some(t) = &mut s.picker {
                            if t.checked.contains(&id) {
                                t.checked.retain(|h| *h != id)
                            } else {
                                t.checked.push(id)
                            }
                            cx.notify()
                        }
                    })),
            );
        }
        let names = t.catalog.tags.clone();
        let tags = t.tags.clone();
        let page = cx.weak_entity();
        let enabled = !t.run || !t.checked.is_empty();
        col()
            .size_full()
            .bg(rgb(p.surface))
            .child(
                row()
                    .h(px(56.))
                    .px_2()
                    .gap_2()
                    .flex_none()
                    .child(
                        control("target-back")
                            .child(icon("arrow-left", 18., p.ink))
                            .on_click(cx.listener(|s, _, w, cx| s.back_from_targets(w, cx))),
                    )
                    .child(
                        col()
                            .min_w_0()
                            .child(div().truncate().font_weight(FontWeight::BOLD).child(
                                t.group.clone().unwrap_or_else(|| {
                                    if t.run {
                                        "Select targets".into()
                                    } else {
                                        "Add targets".into()
                                    }
                                }),
                            ))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(rgb(p.muted))
                                    .child("Personal vault"),
                            ),
                    ),
            )
            .child(
                row()
                    .h(px(44.))
                    .flex_none()
                    .px_4()
                    .gap_1()
                    .bg(rgb(p.control))
                    .child(icon("search", 17., p.ink))
                    .child(
                        div()
                            .debug_selector(|| "target-search".into())
                            .flex_1()
                            .min_w_0()
                            .child(
                                Input::new(&t.search)
                                    .appearance(false)
                                    .bordered(false)
                                    .cleanable(true),
                            ),
                    )
                    .child(
                        Button::new("target-tags")
                            .ghost()
                            .icon(Icon::empty().path("tag"))
                            .when(!tags.is_empty(), |b| b.text_color(rgb(BLUE)))
                            .dropdown_menu_with_anchor(Corner::TopRight, move |mut menu, _, _| {
                                for name in &names {
                                    let tag = name.clone();
                                    let page = page.clone();
                                    menu = menu.item(
                                        PopupMenuItem::new(name.clone())
                                            .checked(tags.contains(name))
                                            .on_click(move |_, _, cx| {
                                                let _ = page.update(cx, |s, cx| {
                                                    if let Some(t) = &mut s.picker {
                                                        if !t.tags.remove(&tag) {
                                                            t.tags.insert(tag.clone());
                                                        }
                                                        cx.notify()
                                                    }
                                                });
                                            }),
                                    );
                                }
                                if names.is_empty() {
                                    menu = menu.item(item("no-tags", "No tags").disabled(true));
                                }
                                menu
                            }),
                    )
                    .child(sort_button("target-sort", t.sort, p.ink, cx, |s, v| {
                        if let Some(t) = &mut s.picker {
                            t.sort = v
                        }
                    })),
            )
            .child(content)
            .child(
                col()
                    .flex_none()
                    .border_t_1()
                    .border_color(rgb(p.line))
                    .p(px(16.))
                    .gap(px(14.))
                    .when(t.run, |s| {
                        s.child(
                            row()
                                .id("remember-targets")
                                .debug_selector(|| "remember-targets".into())
                                .cursor_pointer()
                                .justify_between()
                                .child("Save targets")
                                .child(
                                    row()
                                        .w(px(36.))
                                        .h(px(16.))
                                        .rounded_full()
                                        .bg(rgb(p.edge))
                                        .when(t.remember, |s| {
                                            s.bg(rgb(p.highlight_hover)).justify_end()
                                        })
                                        .child(
                                            div()
                                                .size(px(18.))
                                                .rounded_full()
                                                .bg(rgb(if t.remember { BLUE } else { p.muted })),
                                        ),
                                )
                                .on_click(cx.listener(|s, _, _, cx| {
                                    if let Some(t) = &mut s.picker {
                                        t.remember = !t.remember;
                                        cx.notify()
                                    }
                                })),
                        )
                    })
                    .child(
                        control("accept-targets")
                            .h(px(36.))
                            .w_full()
                            .bg(rgb(p.control))
                            .text_color(rgb(p.disabled))
                            .child(if t.run { "Run" } else { "Save" })
                            .when(enabled, |s| {
                                s.bg(rgb(BLUE))
                                    .text_color(rgb(0xffffff))
                                    .on_click(cx.listener(|s, _, w, cx| s.accept_targets(w, cx)))
                            }),
                    ),
            )
    }
}

fn host_row(h: &Host) -> Div {
    let target = &h.profile.target;
    let title = if h.profile.label.is_empty() {
        target.endpoint.address.clone()
    } else {
        h.profile.label.clone()
    };
    target_row(title, format!("ssh, {}", target.username))
}
fn target_row(title: String, detail: String) -> Div {
    let p = palette();
    row()
        .h(px(60.))
        .min_w_0()
        .flex_1()
        .px_2()
        .gap_2()
        .child(
            row()
                .size(px(40.))
                .flex_none()
                .justify_center()
                .rounded(px(11.))
                .bg(rgb(p.badge))
                .child(icon("server", 21., 0xffffff)),
        )
        .child(
            col().min_w_0().child(div().truncate().child(title)).child(
                div()
                    .text_color(rgb(p.muted))
                    .text_size(px(11.))
                    .truncate()
                    .child(detail),
            ),
        )
}
