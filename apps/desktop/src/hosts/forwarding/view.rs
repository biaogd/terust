use super::*;
use crate::theme::palette;
use gpui_component::{
    Icon,
    button::{Button, ButtonVariants},
    input::{Enter as InputEnter, Escape as InputEscape, IndentInline, OutdentInline},
    menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem},
};

fn menu_item(id: &'static str, label: &'static str) -> PopupMenuItem {
    PopupMenuItem::element(move |_, _| row().id(id).debug_selector(move || id.into()).child(label))
}

pub(super) fn sort_menu(
    mut menu: PopupMenu,
    sort: Sort,
    page: &WeakEntity<ForwardingPage>,
    apply: fn(&mut ForwardingPage, Sort),
) -> PopupMenu {
    for (value, id, label) in [
        (Sort::Ascending, "forward-az", "A-z"),
        (Sort::Descending, "forward-za", "Z-a"),
        (Sort::Newest, "forward-newest", "Newest to oldest"),
        (Sort::Oldest, "forward-oldest", "Oldest to newest"),
    ] {
        let page = page.clone();
        menu = menu.item(
            menu_item(id, label)
                .checked(value == sort)
                .on_click(move |_, _, cx| {
                    let _ = page.update(cx, |p, cx| {
                        apply(p, value);
                        cx.notify()
                    });
                }),
        );
    }
    menu
}

pub(super) fn badge(kind: Kind, size: f32, running: bool) -> Div {
    row()
        .flex_none()
        .size(px(size))
        .rounded(px(size * 0.25))
        .justify_center()
        .bg(rgb(if running { BLUE } else { STEEL }))
        .text_color(rgb(0xffffff))
        .text_size(px(size * 0.6))
        .font_weight(FontWeight::MEDIUM)
        .child(&kind.name()[..1])
}

fn caption(title: String, subtitle: String) -> Div {
    col()
        .min_w_0()
        .flex_1()
        .line_height(px(17.))
        .child(
            div()
                .line_clamp(1)
                .text_ellipsis()
                .text_size(px(14.))
                .font_weight(FontWeight::MEDIUM)
                .child(title),
        )
        .when(!subtitle.is_empty(), |s| {
            s.child(
                div()
                    .line_clamp(1)
                    .text_ellipsis()
                    .text_size(px(11.))
                    .line_height(px(15.))
                    .text_color(rgb(palette().muted))
                    .child(subtitle),
            )
        })
}

impl ForwardingPage {
    fn toolbar(&self, w: &Window, cx: &Context<Self>) -> Div {
        let add = cx.weak_entity();
        let page = add.clone();
        let sort = self.sort;
        row()
            .h(px(56.))
            .flex_none()
            .gap_2()
            .px(px(12.))
            .pt(px(12.))
            .bg(rgb(palette().surface))
            .border_b_1()
            .border_color(rgb(palette().line))
            .child(
                row()
                    .flex_none()
                    .bg(rgb(palette().control))
                    .rounded_md()
                    .child(
                        action("new-forward", "＋ New forwarding").on_click(cx.listener(
                            |p, _, w, cx| {
                                p.edit(None, Kind::Local, w, cx);
                                if p.wizard
                                    && p.draft.as_ref().is_some_and(|d| !d.dirty && d.id.is_none())
                                {
                                    p.step(Step::Type, w, cx);
                                }
                            },
                        )),
                    )
                    .child(div().w(px(1.)).h(px(18.)).bg(rgb(palette().separator)))
                    .child(
                        div().debug_selector(|| "forward-types".into()).child(
                            Button::new("forward-types")
                                .ghost()
                                .icon(Icon::empty().path("chevron-down"))
                                .dropdown_menu_with_anchor(
                                    Corner::TopLeft,
                                    move |mut menu, _, _| {
                                        for (kind, id, text) in [
                                            (Kind::Local, "add-local", "Local Forwarding"),
                                            (Kind::Remote, "add-remote", "Remote Forwarding"),
                                            (Kind::Dynamic, "add-dynamic", "Dynamic Forwarding"),
                                        ] {
                                            let page = add.clone();
                                            menu = menu.item(menu_item(id, text).on_click(
                                                move |_, w, cx| {
                                                    let _ = page.update(cx, |p, cx| {
                                                        p.edit(None, kind, w, cx)
                                                    });
                                                },
                                            ));
                                        }
                                        menu
                                    },
                                ),
                        ),
                    ),
            )
            .child(div().flex_1())
            .map(|s| {
                if self.search.focus_handle(cx).is_focused(w)
                    || !self.search.read(cx).value().is_empty()
                {
                    s.child(
                        row()
                            .debug_selector(|| "forward-search".into())
                            .w(px(124.))
                            .max_w(relative(0.42))
                            .gap_1()
                            .px_2()
                            .rounded_md()
                            .child(icon("search", 16., palette().muted))
                            .child(
                                Input::new(&self.search)
                                    .appearance(false)
                                    .bordered(false)
                                    .text_size(px(12.))
                                    .px_0()
                                    .min_w_0()
                                    .flex_1()
                                    .cleanable(true),
                            ),
                    )
                } else {
                    s.child(
                        action("forward-search", "")
                            .child(icon("search", 16., palette().ink))
                            .on_click(cx.listener(|p, _, w, cx| {
                                p.search.focus_handle(cx).focus(w);
                                cx.notify();
                            })),
                    )
                }
            })
            .child(
                action("forward-layout", "")
                    .child(icon(
                        if self.list { "list" } else { "grid" },
                        17.,
                        palette().ink,
                    ))
                    .on_click(cx.listener(|p, _, _, cx| {
                        p.list = !p.list;
                        cx.notify()
                    })),
            )
            .child(
                div().debug_selector(|| "forward-sort".into()).child(
                    Button::new("forward-sort")
                        .ghost()
                        .icon(Icon::empty().path("sort-card"))
                        .dropdown_menu_with_anchor(Corner::TopRight, move |menu, _, _| {
                            sort_menu(menu, sort, &page, |page, value| page.sort = value)
                        }),
                ),
            )
    }

    pub(super) fn menu(
        page: &WeakEntity<Self>,
        id: i64,
        running: bool,
        drawer: bool,
        mut menu: PopupMenu,
    ) -> PopupMenu {
        for (key, label) in [
            (
                "forward-connect",
                if running { "Disconnect" } else { "Connect" },
            ),
            ("forward-edit", "Edit"),
            ("forward-duplicate", "Duplicate"),
            ("forward-remove", "Remove"),
        ] {
            if key == "forward-edit" && drawer {
                continue;
            }
            let page = page.clone();
            menu = menu.item(menu_item(key, label).on_click(move |_, w, cx| {
                let _ = page.update(cx, |p, cx| match key {
                    "forward-connect" if running => p.stop(id),
                    "forward-connect" => p.start(id, None, w, cx),
                    "forward-edit" => p.edit(Some(id), Kind::Local, w, cx),
                    "forward-duplicate" => p.duplicate(id, w, cx),
                    _ => cx.emit(ForwardAction::Confirm(Some(id))),
                });
            }));
        }
        menu
    }

    fn stop(&self, id: i64) {
        if let Some(active) = self.active.get(&id) {
            active.listener.stop()
        }
    }

    fn card(
        &self,
        id: i64,
        kind: Kind,
        title: String,
        summary: String,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let page = cx.weak_entity();
        let running = self.active.contains_key(&id);
        let selected = self.selected == Some(id);
        row()
            .id(("forward", id as usize))
            .group("forward-card")
            .relative()
            .debug_selector(move || format!("forward-{id}"))
            .flex_1()
            .min_w_0()
            .h(px(60.))
            .px(px(10.))
            .gap(px(10.))
            .cursor_pointer()
            .bg(rgb(palette().card))
            .border_2()
            .border_color(rgb(if selected { BLUE } else { palette().card }))
            .hover(|s| s.bg(rgb(palette().hover)))
            .when(!self.list, |s| s.rounded(px(14.)).max_w(px(350.)))
            .child(badge(kind, 40., running))
            .child(caption(title, summary))
            .child(
                row()
                    .id(("forward-action", id as usize))
                    .debug_selector(move || format!("forward-action-{id}"))
                    .absolute()
                    .right(px(6.))
                    .top(px(13.))
                    .bg(rgb(palette().hover))
                    .h(px(30.))
                    .px_2()
                    .flex_none()
                    .justify_center()
                    .rounded_md()
                    .hover(|s| s.bg(rgb(palette().selected)))
                    .invisible()
                    .group_hover("forward-card", |s| s.visible())
                    .child(icon("pencil", 14., palette().ink))
                    .on_click(cx.listener(move |p, _, w, cx| {
                        cx.stop_propagation();
                        p.edit(Some(id), kind, w, cx)
                    })),
            )
            .on_click(cx.listener(move |p, event: &ClickEvent, w, cx| {
                if event.click_count() == 2 {
                    if running {
                        p.stop(id)
                    } else {
                        p.start(id, None, w, cx)
                    }
                } else if p.finish(w, cx) {
                    p.selected = Some(id);
                    cx.notify()
                }
            }))
            .context_menu(move |menu, _, _| Self::menu(&page, id, running, false, menu))
    }

    fn library(&self, w: &Window, cx: &Context<Self>) -> Div {
        let query = self.search.read(cx).value().trim().to_lowercase();
        let preview = |draft: &Draft| {
            if let Ok(profile) = draft.profile(cx) {
                return self.profile_title(&profile);
            }
            let label = draft.label.read(cx).value();
            let title = if label.is_empty() {
                "Enter IP or Hostname...".into()
            } else {
                label.to_string()
            };
            (title, String::new())
        };
        let mut rules = self
            .rules
            .iter()
            .map(|rule| {
                if let Some(draft) = self
                    .draft
                    .as_ref()
                    .filter(|d| d.dirty && d.id == Some(rule.id))
                {
                    let (title, summary) = preview(draft);
                    return (rule.id, draft.kind, title, summary);
                }
                let (title, summary) = self.title(rule);
                (rule.id, Kind::of(&rule.profile.target), title, summary)
            })
            .filter(|(id, _, title, _)| {
                self.draft.as_ref().is_some_and(|d| d.id == Some(*id))
                    || title.to_lowercase().contains(&query)
            })
            .collect::<Vec<_>>();
        match self.sort {
            Sort::Newest => {}
            Sort::Oldest => rules.reverse(),
            Sort::Ascending | Sort::Descending => {
                rules.sort_by_cached_key(|item| item.2.to_lowercase());
                if self.sort == Sort::Descending {
                    rules.reverse()
                }
            }
        }
        let width = f32::from(w.viewport_size().width)
            - NAV_WIDTH
            - 60.
            - if self.draft.is_some() || self.login.is_some() || self.username.is_some() {
                DRAWER_WIDTH
            } else {
                0.
            };
        let columns = if self.list {
            1
        } else {
            ((width + 10.) / 360.).ceil().max(1.) as usize
        };
        let mut cards = Vec::new();
        if let Some(draft) = self.draft.as_ref().filter(|d| d.id.is_none()) {
            let (title, summary) = preview(draft);
            cards.push(
                row()
                    .flex_1()
                    .min_w_0()
                    .h(px(60.))
                    .px(px(10.))
                    .gap(px(10.))
                    .bg(rgb(palette().card))
                    .when(!self.list, |s| s.rounded(px(14.)).max_w(px(350.)))
                    .border_2()
                    .border_color(rgb(BLUE))
                    .child(badge(draft.kind, 40., false))
                    .when(
                        summary.is_empty() && draft.label.read(cx).value().is_empty(),
                        |s| s.text_color(rgb(palette().muted)),
                    )
                    .child(caption(title, summary))
                    .into_any_element(),
            );
        }
        cards.extend(rules.into_iter().map(|(id, kind, title, summary)| {
            self.card(id, kind, title, summary, cx).into_any_element()
        }));
        let mut content = col()
            .id("forward-rules")
            .min_h_0()
            .flex_1()
            .overflow_y_scroll()
            .px(px(30.))
            .py(px(20.))
            .gap(px(6.))
            .when(!cards.is_empty() || query.is_empty(), |s| {
                s.child(
                    heading("Port Forwarding")
                        .mb(px(10.))
                        .line_height(px(17.))
                        .text_size(px(14.)),
                )
            });
        if cards.is_empty() && !query.is_empty() {
            content = content.child(
                col()
                    .debug_selector(|| "forward-no-results".into())
                    .items_center()
                    .pt_16()
                    .gap_2()
                    .child(heading("No results found"))
                    .child("Adjust your search and try again."),
            );
        }
        let mut cards = cards.into_iter();
        while !cards.as_slice().is_empty() {
            let count = columns.min(cards.len());
            content = content.child(
                row()
                    .flex_none()
                    .gap(px(10.))
                    .children(cards.by_ref().take(count))
                    .children((count..columns).map(|_| div().flex_1())),
            );
        }
        col()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(self.toolbar(w, cx))
            .when_some(
                self.error.clone().filter(|_| self.username.is_none()),
                |s, error| {
                    s.child(
                        div()
                            .px_5()
                            .py_2()
                            .text_color(rgb(palette().error))
                            .child(error),
                    )
                },
            )
            .child(content)
    }

    fn signing_in(&self, id: i64, w: &Window, cx: &Context<Self>) -> Div {
        let title = self
            .rules
            .iter()
            .find(|r| r.id == id)
            .map(|r| self.title(r).0)
            .unwrap_or_default();
        let drawer = col()
            .debug_selector(|| "forward-login".into())
            .w(px(DRAWER_WIDTH))
            .max_w(relative(0.48))
            .h_full()
            .flex_none()
            .bg(rgb(palette().canvas))
            .border_l_1()
            .border_color(rgb(palette().line))
            .child(
                row()
                    .h(px(56.))
                    .px(px(15.))
                    .flex_none()
                    .bg(rgb(palette().surface))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .child(format!("Starting forwarding: {title}")),
                    ),
            )
            .when_some(self.login.as_ref(), |s, (_, login, _)| {
                s.child(div().flex_1().min_h_0().child(login.clone()))
            })
            .when_some(self.username.as_ref(), |s, (.., input)| {
                s.child(self.username_form(input, cx))
            });
        row()
            .track_focus(&self.focus)
            .flex_1()
            .h_full()
            .min_w_0()
            .text_color(rgb(palette().ink))
            .child(
                self.library(w, cx)
                    .relative()
                    .child(div().absolute().inset_0().occlude()),
            )
            .child(drawer)
    }

    fn username_form(&self, input: &Entity<InputState>, cx: &Context<Self>) -> Div {
        let enabled = !input.read(cx).value().trim().is_empty();
        let page = cx.weak_entity();
        col().w_full().p_3().child(
            col()
                .w_full()
                .gap_3()
                .p_3()
                .rounded_xl()
                .bg(rgb(palette().surface))
                .on_action(cx.listener(|p, _: &InputEnter, w, cx| {
                    p.continue_login(true, w, cx);
                    cx.stop_propagation()
                }))
                .child(Input::new(input))
                .when_some(self.error.clone(), |s, e| {
                    s.child(div().text_color(rgb(palette().error)).child(e))
                })
                .child(
                    row()
                        .justify_between()
                        .child(action("forward-login-close", "Close").on_click(cx.listener(
                            |p, _, w, cx| {
                                p.username = None;
                                p.focus.focus(w);
                                cx.notify()
                            },
                        )))
                        .child(
                            row()
                                .bg(rgb(BLUE))
                                .rounded_md()
                                .when(!enabled, |s| s.opacity(0.45))
                                .child(
                                    action("save-forward-username", "Continue & Save")
                                        .text_color(rgb(0xffffff))
                                        .on_click(
                                            cx.listener(|p, _, w, cx| {
                                                p.continue_login(true, w, cx)
                                            }),
                                        ),
                                )
                                .child(
                                    Button::new("forward-continue-menu")
                                        .ghost()
                                        .icon(Icon::empty().path("chevron-down"))
                                        .dropdown_menu_with_anchor(
                                            Corner::TopRight,
                                            move |menu, _, _| {
                                                let page = page.clone();
                                                menu.item(
                                                    menu_item(
                                                        "forward-continue-only",
                                                        "Continue only",
                                                    )
                                                    .on_click(move |_, w, cx| {
                                                        let _ = page.update(cx, |p, cx| {
                                                            p.continue_login(false, w, cx)
                                                        });
                                                    }),
                                                )
                                            },
                                        ),
                                ),
                        ),
                ),
        )
    }

    pub(super) fn escape(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.picker.as_ref().is_some_and(|p| p.group.is_some()) {
            self.parent_group(w, cx);
            return;
        }
        if self.picker.take().is_some() {
            self.restore_focus(w, cx);
            cx.notify();
        } else {
            self.finish(w, cx);
        }
    }
}

impl Render for ForwardingPage {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some((id, ..)) = &self.login {
            return self.signing_in(*id, w, cx).into_any_element();
        }
        if let Some((id, ..)) = &self.username {
            return self.signing_in(*id, w, cx).into_any_element();
        }
        row()
            .track_focus(&self.focus)
            .items_start()
            .flex_1()
            .min_w_0()
            .h_full()
            .text_color(rgb(palette().ink))
            .capture_action(cx.listener(|p, _: &InputEscape, w, cx| {
                if p.draft.is_some() {
                    p.escape(w, cx);
                    cx.stop_propagation()
                }
            }))
            .capture_action(|_: &IndentInline, w, cx| {
                w.focus_next();
                cx.stop_propagation()
            })
            .capture_action(|_: &OutdentInline, w, cx| {
                w.focus_prev();
                cx.stop_propagation()
            })
            .on_action(cx.listener(|p, _: &InputEnter, w, cx| {
                if p.picker.is_none() {
                    p.advance(false, w, cx)
                }
                cx.stop_propagation();
            }))
            .capture_key_down(cx.listener(|p, e: &KeyDownEvent, w, cx| {
                let key = &e.keystroke;
                if key.key == "escape" && p.draft.is_some() {
                    p.escape(w, cx)
                } else if key.key == "e"
                    && key.modifiers == Modifiers::default()
                    && p.focus.is_focused(w)
                    && let Some(id) = p.selected
                {
                    p.edit(Some(id), Kind::Local, w, cx);
                } else if key.key == "enter" && p.next.is_focused(w) {
                    if p.draft
                        .as_ref()
                        .is_some_and(|d| d.step == Step::Host && d.host.is_none())
                    {
                        p.choose_host(w, cx)
                    } else {
                        p.advance(false, w, cx)
                    }
                } else {
                    return;
                }
                w.prevent_default();
                cx.stop_propagation();
            }))
            .child(self.library(w, cx))
            .map(|s| match (&self.picker, &self.draft) {
                (Some(picker), _) if picker.creating => {
                    s.relative().child(div().absolute().inset_0().occlude())
                }
                (Some(picker), _) => s.child(self.host_picker(picker, cx)),
                (None, Some(d)) => s.child(self.form(d, w, cx)),
                _ => s,
            })
            .into_any_element()
    }
}
