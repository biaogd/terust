use super::*;
use crate::icons::icon;
use gpui_component::input::Input;

fn badge(ubuntu: bool) -> Div {
    let (glyph, color) = if ubuntu {
        ("terminal", 0xc35924)
    } else {
        ("server", 0x004575)
    };
    row()
        .flex_none()
        .size(px(20.))
        .rounded(px(6.))
        .justify_center()
        .bg(rgb(color))
        .child(icon(glyph, if ubuntu { 14. } else { 13. }, 0xffffff))
}

fn disabled(label: &'static str) -> Div {
    let p = palette();
    row()
        .flex_none()
        .px(px(10.))
        .h(px(24.))
        .rounded(px(6.))
        .bg(rgb(p.hover))
        .text_color(rgb(p.disabled))
        .child(label)
}

impl Workspace {
    pub(in crate::workspace) fn session_badge(
        &self,
        id: EntityId,
        connected: bool,
        fg: u32,
    ) -> Div {
        match self.session_sources.get(&id) {
            Some(SavedSession::Host(host)) => {
                let ubuntu = self
                    .launcher
                    .destinations
                    .iter()
                    .take(self.launcher.recent)
                    .any(|d| d.id == *host && d.ubuntu);
                badge(ubuntu).relative().when(connected, |s| {
                    s.child(
                        div()
                            .absolute()
                            .right(px(-2.))
                            .top(px(-2.))
                            .size(px(6.))
                            .rounded_full()
                            .bg(rgb(0x1bbb87)),
                    )
                })
            }
            Some(SavedSession::Local) => row().child(icon("local-session", 16., fg)),
            None => row().child(icon("terminal", 16., fg)),
        }
    }

    fn search_field(&self, overlay: bool, cx: &App) -> Div {
        let p = palette();
        row()
            .on_action(|_: &gpui_component::input::Enter, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
            })
            .flex_none()
            .h(px(36.))
            .w_full()
            .px(px(10.))
            .gap(px(8.))
            .rounded(px(10.))
            .when(overlay, |s| {
                s.bg(rgb(p.control))
                    .text_color(rgb(0x268ff5))
                    .child(icon("search", 16., 0x268ff5))
            })
            .when(!overlay, |s| s.bg(rgb(p.terminal_frame)))
            .when(!overlay && self.launcher.open, |s| {
                s.child(
                    div()
                        .flex_1()
                        .text_color(rgb(p.placeholder))
                        .child("Search hosts or tabs"),
                )
            })
            .when(overlay || !self.launcher.open, |s| {
                s.child(
                    Input::new(&self.launcher.input)
                        .appearance(false)
                        .bordered(false)
                        .px_0()
                        .min_w_0()
                        .flex_1()
                        .text_size(px(14.)),
                )
            })
            .child(
                div()
                    .text_color(rgb(p.placeholder))
                    .child(settings::shortcut_hint("palette", cx)),
            )
    }

    pub(in crate::workspace) fn new_tab_page(
        &self,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = palette();
        let active = self
            .launcher
            .pages
            .iter()
            .find(|b| Some(b.id) == self.launcher.active)
            .unwrap();
        let focused = self.launcher.input.focus_handle(cx).is_focused(w) && !self.launcher.open;
        let mut recent = col()
            .w_full()
            .flex_none()
            .p(px(15.))
            .gap(px(5.))
            .bg(rgb(p.surface))
            .rounded(px(20.))
            .child(
                row()
                    .gap(px(10.))
                    .mb(px(5.))
                    .font_weight(FontWeight::BOLD)
                    .child(div().flex_1().child("Recent connections"))
                    .child(disabled("Create a workspace"))
                    .child(disabled("Restore")),
            );
        for (i, dest) in self
            .launcher
            .destinations
            .iter()
            .take(self.launcher.recent)
            .enumerate()
        {
            let id = dest.id;
            recent = recent.child(
                row()
                    .id(("recent-host", id.0 as u64))
                    .debug_selector(move || format!("recent-host-{i}"))
                    .flex_none()
                    .w_full()
                    .h(px(42.))
                    .gap(px(10.))
                    .px(px(11.))
                    .rounded(px(10.))
                    .when(i % 2 == 1, |s| s.bg(rgb(p.hover)))
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgb(p.selected)))
                    .child(badge(dest.ubuntu))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .truncate()
                            .child(dest.label.clone()),
                    )
                    .child(
                        div()
                            .max_w(relative(0.5))
                            .truncate()
                            .text_size(px(12.))
                            .text_color(rgb(p.placeholder))
                            .child(dest.path.clone()),
                    )
                    .on_click(cx.listener(move |ws, _, w, cx| ws.connect_from_page(id, w, cx))),
            );
        }
        if self.launcher.recent == 0 {
            recent = recent.child(
                div()
                    .py_3()
                    .px_2()
                    .text_color(rgb(p.muted))
                    .child("No recent connections"),
            );
        }
        col()
            .id(("new-tab-page", active.id))
            .debug_selector(|| "new-tab-page".into())
            .track_scroll(&active.scroll)
            .overflow_y_scroll()
            .size_full()
            .items_center()
            .px(px(10.))
            .bg(rgb(p.canvas))
            .child(
                col()
                    .flex_none()
                    .w_full()
                    .max_w(px(720.))
                    .py(px(40.))
                    .gap(px(20.))
                    .child(
                        div()
                            .id("new-tab-search")
                            .debug_selector(|| "new-tab-search".into())
                            .w_full()
                            .p(px(1.))
                            .rounded(px(11.))
                            .bg(rgb(if focused { 0x268ff5 } else { p.edge }))
                            .child(self.search_field(false, cx))
                            .on_click(cx.listener(|ws, _, w, cx| ws.show_palette(false, w, cx))),
                    )
                    .when_some(
                        self.launcher.error.clone().filter(|_| !self.launcher.open),
                        |v, e| v.child(div().text_color(rgb(p.error)).child(e)),
                    )
                    .child(recent),
            )
    }

    pub(in crate::workspace) fn palette_overlay(&self, cx: &mut Context<Self>) -> Div {
        let p = palette();
        let mut list = col()
            .id("palette-results")
            .min_h_0()
            .track_scroll(&self.launcher.scroll)
            .overflow_y_scroll();
        let mut section = "";
        for (i, item) in self.launcher.choices.iter().enumerate() {
            let header = section != item.section;
            section = item.section;
            let selected = i == self.launcher.selected;
            let color = if selected { 0x268ff5 } else { p.muted };
            let glyph = match item.target {
                Target::Tab(Tab::Vaults) => "vault",
                Target::Tab(Tab::Sftp) => "folder",
                Target::Tab(Tab::Agents) => "bolt",
                Target::Tab(Tab::New(_)) => "plus",
                Target::Tab(Tab::Session(_)) | Target::Local => "local-session",
                Target::Host(_) => "server",
                Target::Quick => "terminal",
                Target::Serial => "serial",
            };
            list = list.child(
                col()
                    .flex_none()
                    .when(header, |v| {
                        v.child(
                            div()
                                .px(px(10.))
                                .py(px(4.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .when(i != 0, |s| {
                                    s.mt(px(10.))
                                        .pt(px(12.))
                                        .border_t_1()
                                        .border_color(rgb(p.line))
                                })
                                .text_color(rgb(p.muted))
                                .child(item.section),
                        )
                    })
                    .child(
                        row()
                            .id(("palette-choice", i))
                            .debug_selector(move || format!("palette-choice-{i}"))
                            .px(px(12.))
                            .h(px(33.))
                            .gap(px(12.))
                            .rounded(px(10.))
                            .cursor_pointer()
                            .when(selected, |s| s.bg(rgb(p.control)))
                            .hover(move |s| s.bg(rgb(p.selected)))
                            .text_color(rgb(color))
                            .child(icon(glyph, 16., color).flex_none())
                            .child(
                                div()
                                    .min_w_0()
                                    .flex_1()
                                    .truncate()
                                    .child(item.label.clone()),
                            )
                            .on_click(cx.listener(move |ws, _, w, cx| ws.choose(i, w, cx))),
                    ),
            );
        }
        col()
            .absolute()
            .inset_0()
            .items_center()
            .pt(px(86.))
            .px(px(10.))
            .pb(px(20.))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .bg(rgba(0x11132522))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|ws, _, w, cx| {
                            cx.stop_propagation();
                            ws.dismiss_palette(w, cx);
                        }),
                    ),
            )
            .child(
                col()
                    .id("command-palette")
                    .debug_selector(|| "command-palette".into())
                    .occlude()
                    .w_full()
                    .max_w(px(720.))
                    .min_h_0()
                    .max_h_full()
                    .bg(rgb(p.surface))
                    .rounded(px(15.))
                    .shadow_lg()
                    .p(px(10.))
                    .child(self.search_field(true, cx))
                    .child(
                        row().flex_none().my(px(10.)).child(
                            row()
                                .id("palette-jump")
                                .debug_selector(|| "palette-jump".into())
                                .h(px(30.))
                                .px(px(10.))
                                .rounded(px(15.))
                                .cursor_pointer()
                                .bg(rgb(p.control))
                                .text_size(px(12.))
                                .text_color(rgb(if self.launcher.jump {
                                    0x268ff5
                                } else {
                                    p.muted
                                }))
                                .child(if self.launcher.jump {
                                    "Jump to   ×".to_owned()
                                } else {
                                    format!("Jump To   {}", settings::shortcut_hint("jump", cx))
                                })
                                .on_click(cx.listener(|ws, _, w, cx| ws.show_palette(true, w, cx))),
                        ),
                    )
                    .when_some(self.launcher.error.clone(), |v, e| {
                        v.child(div().text_color(rgb(p.error)).child(e))
                    })
                    .child(list),
            )
    }
}
