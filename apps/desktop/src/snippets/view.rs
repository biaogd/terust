use super::*;

pub(super) fn control(id: &'static str) -> Stateful<Div> {
    row()
        .id(id)
        .debug_selector(move || id.into())
        .flex_none()
        .h(px(30.))
        .px(px(10.))
        .gap(px(6.))
        .cursor_pointer()
        .rounded(px(8.))
        .justify_center()
        .font_weight(FontWeight::SEMIBOLD)
        .hover(|s| s.opacity(0.8))
}

pub(super) fn item(id: &'static str, label: &'static str) -> PopupMenuItem {
    PopupMenuItem::element(move |_, _| {
        div()
            .id(id)
            .py(px(5.))
            .debug_selector(move || id.into())
            .child(label)
    })
}

pub(super) fn sort_button(
    id: &'static str,
    sort: HostSort,
    color: u32,
    cx: &Context<SnippetLibrary>,
    apply: fn(&mut SnippetLibrary, HostSort),
) -> impl IntoElement + use<> {
    let page = cx.weak_entity();
    div().debug_selector(move || id.into()).child(
        Button::new(id)
            .ghost()
            .child(icon("sort-card", 16., color))
            .dropdown_menu_with_anchor(Corner::TopRight, move |mut menu, _, _| {
                for (name, value) in HostSort::OPTIONS {
                    let page = page.clone();
                    if value == HostSort::Newest {
                        menu = menu.separator();
                    }
                    menu = menu.item(item(name, name).checked(value == sort).on_click(
                        move |_, _, cx| {
                            let _ = page.update(cx, |s, cx| {
                                apply(s, value);
                                cx.notify()
                            });
                        },
                    ));
                }
                menu
            }),
    )
}

pub(super) fn empty(
    p: &Palette,
    glyph: &'static str,
    title: &'static str,
    detail: &'static str,
) -> Div {
    col()
        .size_full()
        .items_center()
        .justify_center()
        .text_center()
        .gap(px(10.))
        .child(
            row()
                .size(px(60.))
                .justify_center()
                .rounded(px(17.))
                .bg(rgb(p.control))
                .mb(px(18.))
                .child(icon(glyph, 24., p.ink)),
        )
        .child(
            div()
                .text_size(px(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(div().max_w(px(540.)).text_color(rgb(p.muted)).child(detail))
}

pub(super) fn plural(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

#[derive(Clone)]
pub(super) struct Card {
    key: Key,
    title: String,
    detail: String,
}

impl SnippetLibrary {
    fn toolbar(&self, cx: &Context<Self>) -> Div {
        let p = self.terminal_colors.unwrap_or_else(|| palette());
        let page = cx.weak_entity();
        let layout = page.clone();
        let list = self.list;
        let side = self.terminal;
        let search = self.searching;
        row()
            .w_full()
            .flex_none()
            .gap(px(8.))
            .when(!side, |s| {
                s.h(px(56.))
                    .px(px(12.))
                    .pt(px(12.))
                    .bg(rgb(p.surface))
                    .border_b_1()
                    .border_color(rgb(p.line))
            })
            .when(side, |s| {
                s.h(px(53.))
                    .border_b_1()
                    .border_color(rgb(p.line))
                    .pb(px(3.))
                    .text_color(rgb(p.muted))
            })
            .when(!side || !search, |s| {
                s.child(
                    row()
                        .flex_none()
                        .rounded(px(8.))
                        .bg(rgb(if side { p.tool_card } else { p.control }))
                        .child(
                            control("new-snippet")
                                .child(icon(
                                    if side { "braces" } else { "plus" },
                                    15.,
                                    if side { p.muted } else { p.ink },
                                ))
                                .child(if side { "New Snippet" } else { "New snippet" })
                                .on_click(cx.listener(|s, _, w, cx| s.edit(None, false, w, cx))),
                        )
                        .when(!side, |s| {
                            s.child(div().w(px(1.)).h(px(20.)).bg(rgb(p.separator)))
                                .child(
                                    div().debug_selector(|| "snippet-add-menu".into()).child(
                                        Button::new("snippet-add-menu")
                                            .ghost()
                                            .icon(Icon::empty().path("chevron-down"))
                                            .dropdown_menu_with_anchor(
                                                Corner::TopLeft,
                                                move |menu, _, _| {
                                                    let page = page.clone();
                                                    menu.item(
                                                        item("new-package", "New snippet package")
                                                            .icon(Icon::empty().path("package"))
                                                            .on_click(move |_, w, cx| {
                                                                let _ = page.update(cx, |s, cx| {
                                                                    s.edit(None, true, w, cx)
                                                                });
                                                            }),
                                                    )
                                                },
                                            ),
                                    ),
                                )
                        }),
                )
            })
            .when(!side, |s| {
                s.child(
                    control("shell-history")
                        .child(icon("clock", 16., p.ink))
                        .child("Shell History")
                        .on_click(cx.listener(|s, _, w, cx| s.open_history(w, cx))),
                )
            })
            .when(!side || !search, |s| s.child(div().flex_1().min_w_0()))
            .when(search, |s| {
                s.child(
                    row()
                        .min_w_0()
                        .flex_1()
                        .when(!side, |s| s.max_w(px(202.)))
                        .h(px(30.))
                        .rounded_md()
                        .when(side, |s| s.bg(rgb(p.tool_card)).px_1())
                        .child(icon("search", 16., p.muted))
                        .child(
                            div()
                                .debug_selector(|| "snippet-search".into())
                                .min_w_0()
                                .flex_1()
                                .child({
                                    let input = Input::new(&self.search)
                                        .appearance(false)
                                        .bordered(false)
                                        .text_size(px(13.))
                                        .into_any_element();
                                    if side {
                                        crate::workspace::TerminalInput(input, p, p.connected)
                                            .into_any_element()
                                    } else {
                                        input
                                    }
                                }),
                        )
                        .child(
                            control("close-snippet-search")
                                .px_1()
                                .child(icon("close", 12., p.muted))
                                .on_click(cx.listener(|s, _, w, cx| {
                                    s.search.update(cx, |f, cx| f.set_value("", w, cx));
                                    s.searching = false;
                                    s.focus.focus(w);
                                    cx.notify();
                                })),
                        ),
                )
            })
            .when(!search, |s| {
                s.child(
                    control("show-snippet-search")
                        .px_1()
                        .child(icon("search", 17., if side { p.muted } else { p.ink }))
                        .on_click(cx.listener(|s, _, w, cx| s.focus_search(w, cx))),
                )
            })
            .when(!side, |s| {
                s.child(
                    div().debug_selector(|| "snippet-layout".into()).child(
                        Button::new("snippet-layout")
                            .ghost()
                            .icon(Icon::empty().path(if list { "list" } else { "grid" }))
                            .dropdown_menu_with_anchor(Corner::TopRight, move |mut menu, _, _| {
                                for (value, id, label, glyph) in [
                                    (false, "snippet-grid", "Grid", "grid"),
                                    (true, "snippet-list-mode", "List", "list"),
                                ] {
                                    let view = layout.clone();
                                    menu = menu.item(
                                        item(id, label)
                                            .icon(Icon::empty().path(glyph))
                                            .checked(list == value)
                                            .on_click(move |_, _, cx| {
                                                let _ = view.update(cx, |s, cx| {
                                                    s.list = value;
                                                    cx.notify()
                                                });
                                            }),
                                    );
                                }
                                menu
                            }),
                    ),
                )
            })
            .child(sort_button(
                "snippet-sort",
                self.sort,
                if side { p.muted } else { p.ink },
                cx,
                |s, v| s.sort = v,
            ))
    }

    pub(super) fn cards(&self, cx: &App) -> (Vec<Card>, Vec<Card>) {
        let q = self.search.read(cx).value().trim().to_lowercase();
        let mut packages = vec![];
        let mut items = vec![];
        if self.group.is_none() {
            for p in &self.packages {
                if p.label.to_lowercase().contains(&q) {
                    let n = self
                        .items
                        .iter()
                        .filter(|s| s.package == Some(p.id))
                        .count();
                    packages.push(Card {
                        key: Key::Package(p.id),
                        title: p.label.clone(),
                        detail: plural(n, "snippet"),
                    });
                }
            }
        }
        for s in &self.items {
            if (self.group.is_some() || q.is_empty()) && s.package != self.group && !self.terminal {
                continue;
            }
            if self.terminal && q.is_empty() && s.package.is_some() {
                continue;
            }
            if !s.label.to_lowercase().contains(&q) && !s.script.to_lowercase().contains(&q) {
                continue;
            }
            items.push(self.snippet_card(s));
        }
        for section in [&mut packages, &mut items] {
            self.sort_cards(section);
        }
        if let Some(d) = self.draft.as_ref().filter(|_| !self.terminal) {
            let label = d.label.read(cx).value();
            let script = d.script.read(cx).value();
            let section = if d.package_form {
                &mut packages
            } else {
                &mut items
            };
            let key = d.key.unwrap_or(if d.package_form {
                Key::Package(0)
            } else {
                Key::Snippet(0)
            });
            let original = section.iter().position(|c| c.key == key);
            let mut card = if d.package_form {
                Card {
                    key,
                    title: if label.is_empty() {
                        "Set a package name...".into()
                    } else {
                        label.to_string()
                    },
                    detail: plural(
                        self.items
                            .iter()
                            .filter(|s| s.package.map(Key::Package) == Some(key))
                            .count(),
                        "snippet",
                    ),
                }
            } else {
                Card::script(key, &label, &script)
            };
            if let Some(i) = original {
                section[i] = card;
            } else if self.group == d.package || d.key.is_none() || d.dirty {
                if d.package_form {
                    card.detail = plural(0, "snippet")
                }
                section.insert(0, card);
            }
        }
        (packages, items)
    }

    fn snippet_card(&self, s: &SavedSnippet) -> Card {
        let mut card = Card::script(Key::Snippet(s.id), &s.label, &s.script);
        if self.terminal {
            card.detail = if s.label.is_empty() {
                s.script
                    .split_once('\n')
                    .map_or("", |(_, rest)| rest)
                    .to_owned()
            } else {
                s.script.clone()
            };
        }
        card
    }

    fn sort_cards(&self, cards: &mut [Card]) {
        match self.sort {
            HostSort::Newest => {}
            HostSort::Oldest => cards.reverse(),
            HostSort::LabelAscending | HostSort::LabelDescending => {
                cards.sort_by_cached_key(|c| c.title.to_lowercase());
                if self.sort == HostSort::LabelDescending {
                    cards.reverse();
                }
            }
        }
    }

    pub(super) fn activate(&mut self, key: Key, w: &mut Window, cx: &mut Context<Self>) {
        match key {
            Key::Package(id) => self.enter_group(Some(id), w, cx),
            Key::Snippet(id) => {
                if self.finish(w, cx) {
                    self.edit(Some(key), false, w, cx);
                    if self.draft.is_some() {
                        self.run(id, w, cx);
                    }
                }
            }
        }
    }

    fn enter_group(&mut self, group: Option<i64>, w: &mut Window, cx: &mut Context<Self>) {
        if !self.finish(w, cx) {
            return;
        }
        self.search.update(cx, |i, cx| i.set_value("", w, cx));
        self.searching = false;
        self.group = group;
        self.selected.clear();
        self.focus.focus(w);
        cx.notify();
    }

    fn select(&mut self, key: Key, multi: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.draft.as_ref().is_some_and(|d| d.key == Some(key)) {
            return;
        }
        if !self.finish(w, cx) {
            return;
        }
        if !multi {
            self.selected.clear();
        }
        if self.selected.contains(&key) {
            self.selected.retain(|k| *k != key)
        } else {
            self.selected.push(key)
        }
        self.focus.focus(w);
        cx.notify();
    }

    pub(super) fn menu(
        mut menu: PopupMenu,
        page: WeakEntity<Self>,
        key: Key,
        side: bool,
        multi: bool,
        editor: bool,
    ) -> PopupMenu {
        let mut entries = vec![];
        let package = matches!(key, Key::Package(_));
        if side {
            entries.extend([
                ("run-snippet", "Run"),
                ("edit-snippet", "Edit"),
                ("snippet-all", "Run in all tabs ↑"),
                ("paste-snippet", "Paste"),
                ("copy-snippet", "Copy"),
                ("view-snippet", "View more"),
            ]);
        } else {
            if !multi && !package {
                entries.push(("run-snippet", "Run"))
            }
            if !multi && !editor {
                entries.push(("edit-snippet", "Edit"))
            }
            if !editor {
                entries.push(("collaborate", "Collaborate"))
            }
            // These destinations require another vault. Personal is the only local vault.
            if editor {
                entries.extend([("move-to", "Move to"), ("copy-to", "Copy to")])
            } else {
                entries.extend([("copy-to", "Copy to"), ("move-to", "Move to")])
            }
            if !package || multi {
                entries.push(("duplicate-snippet", "Duplicate"))
            }
        }
        entries.push(("remove-snippet", "Remove"));
        for (id, label) in entries {
            let page = page.clone();
            menu = menu.item(
                item(id, label)
                    .disabled(matches!(
                        id,
                        "collaborate" | "copy-to" | "move-to" | "snippet-all"
                    ))
                    .on_click(move |_, w, cx| {
                        let _ = page.update(cx, |s, cx| {
                            if s.confirm.is_some() {
                                return;
                            }
                            if !s.selected.contains(&key) {
                                s.selected = vec![key];
                            }
                            match id {
                                "edit-snippet" => s.edit(Some(key), package, w, cx),
                                "duplicate-snippet" => s.duplicate(w, cx),
                                "remove-snippet" => s.confirm_remove(w, cx),
                                _ => {
                                    if let Key::Snippet(n) = key {
                                        match id {
                                            "run-snippet" if !side => s.activate(key, w, cx),
                                            "run-snippet" | "paste-snippet" => {
                                                s.apply(n, id == "run-snippet", cx)
                                            }
                                            "copy-snippet" => {
                                                if let Some(t) = s.items.iter().find(|s| s.id == n)
                                                {
                                                    cx.write_to_clipboard(
                                                        ClipboardItem::new_string(t.script.clone()),
                                                    );
                                                }
                                            }
                                            "view-snippet" => {
                                                s.revealed = Some(n);
                                                cx.notify();
                                            }
                                            _ => {}
                                        }
                                    }
                                }
                            }
                        });
                    }),
            );
        }
        menu
    }

    fn card(&self, c: Card, cx: &Context<Self>) -> impl IntoElement + use<> {
        let p = palette();
        let key = c.key;
        let package = matches!(key, Key::Package(_));
        let selected =
            self.selected.contains(&key) || matches!(key, Key::Package(0) | Key::Snippet(0));
        let multi = selected && self.selected.len() > 1;
        let list = self.list;
        let owner = cx.weak_entity();
        let preview = matches!(key, Key::Package(0) | Key::Snippet(0));
        let selector = key.selector();
        row()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector.clone())
            .w_full()
            .min_w_0()
            .h(px(if list { 63. } else { 60. }))
            .flex_none()
            .gap(px(10.))
            .when(list, |r| {
                r.px(px(30.)).when(selected, |r| r.bg(rgb(p.selected)))
            })
            .when(!list, |r| {
                r.rounded(px(14.))
                    .border_2()
                    .border_color(rgb(if selected { BLUE } else { p.card }))
                    .bg(rgb(p.card))
                    .px(px(10.))
            })
            .when(!selected, |r| r.hover(|r| r.bg(rgb(p.hover))))
            .child(
                row()
                    .size(px(40.))
                    .flex_none()
                    .rounded(px(12.))
                    .bg(rgb(p.badge))
                    .justify_center()
                    .child(icon(
                        if package { "package" } else { "braces" },
                        24.,
                        0xffffff,
                    )),
            )
            .child(
                col()
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .truncate()
                            .when(preview, |s| s.text_color(rgb(p.placeholder)))
                            .child(c.title),
                    )
                    .when(!c.detail.is_empty(), |s| {
                        s.child(
                            div()
                                .truncate()
                                .text_size(px(11.))
                                .text_color(rgb(p.muted))
                                .child(c.detail),
                        )
                    }),
            )
            .when(
                selected && !multi && !preview && self.draft.is_none(),
                |r| {
                    r.child(
                        control("snippet-pencil")
                            .px_1()
                            .child(icon("pencil", 15., p.ink))
                            .on_click(cx.listener(move |s, _, w, cx| {
                                cx.stop_propagation();
                                s.edit(Some(key), package, w, cx);
                            })),
                    )
                },
            )
            .when(!preview, |r| {
                r.cursor_pointer()
                    .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                        if e.click_count() == 2 {
                            s.activate(key, w, cx)
                        } else {
                            s.select(key, e.modifiers().secondary() || e.modifiers().shift, w, cx)
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |s, _, w, cx| {
                            if !s.selected.contains(&key) {
                                s.select(key, false, w, cx);
                            }
                        }),
                    )
            })
            .context_menu(move |menu, _, _| {
                if preview {
                    menu
                } else {
                    Self::menu(menu, owner.clone(), key, false, multi, false)
                }
            })
    }

    fn library(&self, w: &Window, cx: &Context<Self>) -> AnyElement {
        let p = palette();
        let (packages, items) = self.cards(cx);
        let mut content = col()
            .id("snippet-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .when(self.list, |s| s.bg(rgb(p.card)));
        if let Some(group) = self.packages.iter().find(|p| Some(p.id) == self.group) {
            content = content.child(
                row()
                    .h(px(50.))
                    .flex_none()
                    .px(px(30.))
                    .gap(px(8.))
                    .child(
                        control("all-snippets")
                            .px_0()
                            .text_color(rgb(BLUE))
                            .child("All snippets")
                            .on_click(cx.listener(|s, _, w, cx| s.enter_group(None, w, cx))),
                    )
                    .child(icon("chevron-right", 12., p.ink))
                    .child(group.label.clone()),
            );
        }
        if packages.is_empty() && items.is_empty() {
            let (glyph, title, detail) = if !self.search.read(cx).value().is_empty() {
                (
                    "search",
                    "No results found",
                    "Adjust your search and try again.",
                )
            } else if self.group.is_some() {
                (
                    "package",
                    "Add snippets to this package",
                    "Organize your snippets by grouping related commands into packages to make them easier to find and manage.",
                )
            } else {
                (
                    "braces",
                    "Create snippet",
                    "Save your most used commands as snippets to reuse them in one click.",
                )
            };
            return content
                .child(empty(p, glyph, title, detail))
                .into_any_element();
        }
        let width = f32::from(w.viewport_size().width)
            - 184.
            - 60.
            - if self.drawer_open() { DRAWER } else { 0. };
        let columns = if self.list {
            1
        } else {
            ((width + 10.) / 360.).floor().max(1.) as usize
        };
        for (name, cards) in [("Packages", packages), ("Snippets", items)] {
            if cards.is_empty() {
                continue;
            }
            content = content.child(
                div()
                    .px(px(30.))
                    .mt(px(18.))
                    .mb(px(13.))
                    .flex_none()
                    .font_weight(FontWeight::BOLD)
                    .child(name),
            );
            let mut cards = cards.into_iter();
            while cards.len() > 0 {
                let mut line = row()
                    .flex_none()
                    .when(!self.list, |r| r.gap(px(10.)).px(px(30.)).mb(px(10.)));
                for _ in 0..columns {
                    let mut cell = div()
                        .flex_1()
                        .min_w_0()
                        .when(!self.list, |s| s.max_w(px(350.)));
                    if let Some(c) = cards.next() {
                        cell = cell.child(self.card(c, cx));
                    }
                    line = line.child(cell);
                }
                content = content.child(line);
            }
        }
        content.into_any_element()
    }

    fn side_item(&self, c: Card, p: &'static Palette, cx: &Context<Self>) -> AnyElement {
        let Key::Snippet(id) = c.key else {
            unreachable!()
        };
        let key = c.key;
        let owner = cx.weak_entity();
        let open = self.revealed == Some(id);
        col()
            .id(("snippet", id as usize))
            .debug_selector(move || key.selector())
            .flex_none()
            .rounded(px(9.))
            .w_full()
            .min_w_0()
            .p(px(10.))
            .gap(px(6.))
            .cursor_pointer()
            .when(open, |s| s.bg(rgb(p.tool_card)))
            .hover(move |s| s.bg(rgb(p.tool_card)))
            .child(
                row()
                    .gap_1()
                    .child(icon("braces", 14., p.muted))
                    .child(div().flex_1().min_w_0().truncate().child(c.title))
                    .when(open, |r| {
                        r.child(
                            control("run-snippet")
                                .px_1()
                                .text_color(rgb(p.connected))
                                .child("Run")
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    cx.stop_propagation();
                                    s.apply(id, true, cx)
                                })),
                        )
                        .child(
                            control("paste-snippet")
                                .px_1()
                                .child("Paste")
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    cx.stop_propagation();
                                    s.apply(id, false, cx)
                                })),
                        )
                    }),
            )
            .when(!c.detail.is_empty(), |s| {
                let preview = if open {
                    c.detail
                } else {
                    c.detail.lines().next().unwrap_or_default().to_owned()
                };
                s.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .text_size(px(12.))
                        .font_family(crate::terminal::themes::UI_MONO)
                        .overflow_hidden()
                        .when(!open, |s| s.whitespace_nowrap())
                        .child(preview),
                )
            })
            .on_click(cx.listener(move |s, _, _, cx| {
                s.revealed = (!open).then_some(id);
                cx.notify()
            }))
            .context_menu(move |menu, _, _| {
                Self::menu(menu, owner.clone(), key, true, false, false)
            })
            .into_any_element()
    }

    fn side_list(&self, cx: &Context<Self>) -> AnyElement {
        let p = self.terminal_colors.unwrap_or_else(|| palette());
        let (packages, items) = self.cards(cx);
        let mut body = col()
            .id("terminal-snippet-list")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .text_color(rgb(p.muted))
            .pt(px(6.));
        if packages.is_empty() && items.is_empty() {
            let msg = if self.search.read(cx).value().is_empty() {
                empty(
                    p,
                    "braces",
                    "Create snippets from your commands",
                    "Store your most used commands to reuse them in one click.",
                )
            } else {
                empty(
                    p,
                    "search",
                    "No results found",
                    "Adjust your search and try again.",
                )
            };
            return body
                .child(msg.px_5().text_color(rgb(p.muted)))
                .into_any_element();
        }
        for c in packages {
            let Key::Package(id) = c.key else {
                unreachable!()
            };
            let expanded = self.expanded.contains(&id);
            body = body.child(
                row()
                    .id(("side-package", id as usize))
                    .debug_selector(move || format!("side-package-{id}"))
                    .cursor_pointer()
                    .flex_none()
                    .h(px(43.))
                    .gap_2()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(div().flex_1().min_w_0().truncate().child(c.title))
                    .child(div().text_size(px(13.)).child(c.detail))
                    .child(icon(
                        if expanded {
                            "chevron-down"
                        } else {
                            "chevron-right"
                        },
                        14.,
                        p.muted,
                    ))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if !s.expanded.remove(&id) {
                            s.expanded.insert(id);
                        }
                        cx.notify()
                    })),
            );
            if expanded && self.search.read(cx).value().is_empty() {
                let mut members = self
                    .items
                    .iter()
                    .filter(|s| s.package == Some(id))
                    .map(|s| self.snippet_card(s))
                    .collect::<Vec<_>>();
                self.sort_cards(&mut members);
                body = body.children(members.into_iter().map(|c| self.side_item(c, p, cx)));
            }
        }
        body.children(items.into_iter().map(|c| self.side_item(c, p, cx)))
            .into_any_element()
    }
}

impl Card {
    fn script(key: Key, label: &str, script: &str) -> Self {
        let line = script.lines().next().unwrap_or("");
        let (title, detail) = if !label.is_empty() {
            (label, line)
        } else if !line.is_empty() {
            (line, "")
        } else {
            ("Set a Label or Script...", "")
        };
        Self {
            key,
            title: title.into(),
            detail: detail.into(),
        }
    }
}

impl Render for SnippetLibrary {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let side = self.terminal;
        let p = self.terminal_colors.unwrap_or_else(|| palette());
        row()
            .id("snippets")
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::key_down))
            .flex_1()
            .h_full()
            .min_w_0()
            .bg(rgb(if side { p.tools } else { p.canvas }))
            .text_color(rgb(p.ink))
            .text_size(px(14.))
            .when(side, |s| s.w_full())
            .when(!side || self.draft.is_none(), |s| {
                s.child(
                    col()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .when(side, |s| s.px(px(10.)).pb(px(10.)))
                        .child(self.toolbar(cx))
                        .when_some(self.error.as_ref(), |r, e| {
                            r.child(div().p_2().text_color(rgb(p.error)).child(e.clone()))
                        })
                        .child(if side {
                            self.side_list(cx)
                        } else {
                            self.library(w, cx)
                        }),
                )
            })
            .when(self.drawer_open(), |r| r.child(self.drawer(w, cx)))
            .when_some(self.confirm.as_ref(), |r, c| r.child(self.dialog(c, w, cx)))
    }
}
