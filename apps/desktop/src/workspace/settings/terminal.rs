use super::*;
use crate::{
    preferences::Emulation,
    terminal::themes::{self, TerminalTheme},
};

impl Settings {
    pub(super) fn current(&self, cx: &App) -> TerminalSettings {
        self.owner
            .upgrade()
            .map(|v| v.read(cx).terminal_settings.clone())
            .unwrap_or_default()
    }
    fn edit(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut TerminalSettings)) {
        let mut next = self.current(cx);
        edit(&mut next);
        let next = next.normalized();
        if next != self.current(cx) {
            let _ = self
                .owner
                .update(cx, |ws, cx| ws.update_terminal_settings(next.clone(), cx));
            self.error =
                (self.current(cx) != next).then(|| "Could not save terminal settings.".into());
        }
        cx.notify();
    }
    pub(super) fn commit_size(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Ok(n) = self.size.read(cx).value().parse::<u16>() {
            self.edit(cx, |t| t.font_size = n);
        }
        let value = self.current(cx).font_size.to_string();
        self.size.update(cx, |i, cx| i.set_value(value, w, cx));
    }
    pub(super) fn restore_font(&self, w: &mut Window, cx: &mut Context<Self>) {
        let current = self.current(cx).font_family;
        self.font.update(cx, |i, cx| i.set_value(current, w, cx));
        cx.notify();
    }
    pub(super) fn commit_font(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let query = self.font.read(cx).value().trim().to_lowercase();
        let fonts = themes::available_fonts(cx);
        if !query.is_empty()
            && let Some(name) = fonts
                .iter()
                .find(|v| v.eq_ignore_ascii_case(&query))
                .or_else(|| fonts.iter().find(|v| v.to_lowercase().starts_with(&query)))
        {
            self.edit(cx, |t| t.font_family = name.clone());
        }
        self.font_picker = false;
        self.restore_font(w, cx);
        self.focus.focus(w);
    }

    fn fonts(&self, p: Colors, current: &TerminalSettings, cx: &Context<Self>) -> Div {
        let mut card = p.card().gap(px(15.)).child(
            row()
                .id("terminal-font")
                .debug_selector(|| "terminal-font".into())
                .h(px(36.))
                .flex_none()
                .border_1()
                .border_color(rgb(if self.font_picker { BLUE } else { p.edge }))
                .rounded(px(10.))
                .child(Input::new(&self.font).appearance(false)),
        );
        if self.font_picker {
            let query = self.font.read(cx).value().to_lowercase();
            let show_all = current.font_family.to_lowercase() == query;
            let mut list = col()
                .id("font-choices")
                .max_h(px(180.))
                .overflow_y_scroll()
                .bg(rgb(p.canvas))
                .rounded_md()
                .flex_none();
            for (index, name) in themes::available_fonts(cx)
                .into_iter()
                .filter(|s| show_all || s.to_lowercase().contains(&query))
                .enumerate()
            {
                list = list.child(
                    row()
                        .id(("settings-font", index))
                        .h(px(32.))
                        .flex_none()
                        .px_2()
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(p.selected)))
                        .font_family(name.clone())
                        .child(name.clone())
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |s, _, w, cx| {
                                w.prevent_default();
                                s.edit(cx, |t| t.font_family = name.clone());
                                s.font_picker = false;
                                s.restore_font(w, cx);
                                s.focus.focus(w);
                            }),
                        ),
                );
            }
            card = card.child(list);
        }
        let step = |id, label: &'static str, delta: i16| {
            p.pill(id, label)
                .size(px(36.))
                .px_0()
                .text_size(px(21.))
                .font_weight(FontWeight::SEMIBOLD)
                .on_click(cx.listener(move |s, _, w, cx| {
                    s.edit(cx, |t| {
                        t.font_size = t.font_size.saturating_add_signed(delta)
                    });
                    let value = s.current(cx).font_size.to_string();
                    s.size.update(cx, |input, cx| input.set_value(value, w, cx));
                }))
        };
        card.child(
            row()
                .h(px(36.))
                .gap(px(5.))
                .child(div().flex_1().child("Text Size"))
                .child(step("font-size-dec", "−", -1))
                .child(
                    row()
                        .w(px(51.))
                        .debug_selector(|| "settings-size".into())
                        .h(px(36.))
                        .pl(px(4.))
                        .border_1()
                        .border_color(rgb(p.edge))
                        .rounded(px(10.))
                        .child(Input::new(&self.size).appearance(false)),
                )
                .child(step("font-size-inc", "+", 1)),
        )
    }

    pub(super) fn terminal_page(&self, p: Colors, w: &Window, cx: &Context<Self>) -> Div {
        let prefs = preferences::get(cx);
        let current = self.current(cx);
        let mut settings = p
            .card()
            .debug_selector(|| "terminal-settings".into())
            .child(p.heading("Terminal settings"))
            .child(
                row()
                    .h(px(50.))
                    .mt(px(4.))
                    .gap(px(6.))
                    .text_size(px(12.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Autocomplete")
                    .child(
                        div()
                            .border_1()
                            .border_color(rgb(p.muted))
                            .rounded(px(4.))
                            .px(px(4.))
                            .text_color(rgb(p.muted))
                            .text_size(px(10.))
                            .child("BETA"),
                    )
                    .child(div().flex_1())
                    .child(choice(
                        "autocomplete",
                        prefs.autocomplete,
                        &[("Disabled", false), ("Enabled", true)],
                        p.ink,
                        |s, v, cx| s.change(cx, |p| p.autocomplete = v),
                        cx,
                    )),
            );
        for (id, label, value) in [
            ("auto-reconnect", "Autoreconnect", prefs.reconnect),
            ("shell-history", "Import shell history", prefs.history),
            (
                "toggle-right-click-paste",
                "Select text to copy & Right click to paste",
                current.right_click_to_paste,
            ),
            ("bell", "Bell sound", prefs.bell),
            (
                "toggle-option-meta",
                crate::terminal::themes::META_LABEL,
                current.option_is_meta,
            ),
            (
                "toggle-bright-bold",
                "Use bright colours for bold text",
                current.brighten_bold_text,
            ),
        ] {
            settings = settings.child(switch(p, id, label, value).on_click(cx.listener(
                move |s, _, _, cx| match id {
                    "auto-reconnect" => s.change(cx, |p| p.reconnect = !value),
                    "shell-history" => s.change(cx, |p| p.history = !value),
                    "toggle-right-click-paste" => s.edit(cx, |t| t.right_click_to_paste = !value),
                    "bell" => s.change(cx, |p| p.bell = !value),
                    "toggle-option-meta" => s.edit(cx, |t| t.option_is_meta = !value),
                    _ => s.edit(cx, |t| t.brighten_bold_text = !value),
                },
            )));
        }
        settings = settings.child(
            row()
                .h(px(36.))
                .justify_between()
                .text_size(px(12.5))
                .font_weight(FontWeight::SEMIBOLD)
                .child("Terminal emulation type")
                .child(choice(
                    "term",
                    prefs.term,
                    &[
                        ("xterm-256color", Emulation::Xterm256),
                        ("xterm", Emulation::Xterm),
                        ("linux", Emulation::Linux),
                        ("vt100", Emulation::Vt100),
                    ],
                    p.ink,
                    |s, v, cx| s.change(cx, |p| p.term = v),
                    cx,
                )),
        );
        let mut gallery = p
            .card()
            .gap(px(4.))
            .child(p.heading("Terminal theme").mb_2());
        let columns = if w.viewport_size().width < px(820.) {
            1
        } else {
            2
        };
        let selected_name = themes::lookup(&current.theme).name;
        for pair in themes::all().chunks(columns) {
            let mut line = row().h(px(60.)).flex_none();
            for theme in pair {
                let selected = theme.name == selected_name;
                line = line.child(
                    row()
                        .id(theme.name)
                        .debug_selector(move || format!("settings-theme-{}", theme.name))
                        .flex_1()
                        .min_w_0()
                        .gap_2()
                        .h_full()
                        .px(px(6.))
                        .cursor_pointer()
                        .rounded(px(8.))
                        .hover(|s| s.bg(rgb(p.hover)))
                        .when(selected, |s| s.bg(rgb(p.selected)))
                        .child(preview(theme))
                        .child(div().flex_1().truncate().child(theme.name))
                        .when(selected, |s| {
                            s.child(div().text_color(rgb(BLUE)).child("✓"))
                        })
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.edit(cx, |t| t.theme = theme.name.into())
                        })),
                );
            }
            gallery = gallery.child(line);
        }
        let mut keywords = row().gap_3().flex_wrap().mt_2();
        for (label, color) in [
            ("Error", 0xe64b50),
            ("Warning", 0xd98d16),
            ("OK", 0x1eac79),
            ("Info", 0x238cf5),
            ("Debug", 0x9e70d0),
            ("IP address & MAC", 0x258eac),
        ] {
            keywords = keywords.child(div().text_color(rgb(color)).child(label));
        }
        col()
            .w_full()
            .items_center()
            .flex_none()
            .p(px(30.))
            .gap(px(30.))
            .child(settings)
            .child(self.fonts(p, &current, cx))
            .child(gallery)
            .child(
                p.card()
                    .child(
                        switch(p, "highlight", "Keyword highlighting", prefs.highlight).on_click(
                            cx.listener(|s, _, _, cx| s.change(cx, |p| p.highlight = !p.highlight)),
                        ),
                    )
                    .when(prefs.highlight, |c| c.child(keywords)),
            )
    }
}

pub(super) fn switch(p: Colors, id: &'static str, label: &'static str, on: bool) -> Stateful<Div> {
    row()
        .id(id)
        .debug_selector(move || id.into())
        .h(px(38.))
        .flex_none()
        .justify_between()
        .cursor_pointer()
        .text_size(px(12.5))
        .font_weight(FontWeight::SEMIBOLD)
        .child(label)
        .child(
            row()
                .w(px(38.))
                .h(px(14.))
                .rounded_full()
                .bg(rgb(if on { 0x90c6fa } else { p.edge }))
                .when(on, |s| s.justify_end())
                .child(
                    div()
                        .size(px(20.))
                        .rounded_full()
                        .shadow_sm()
                        .bg(rgb(if on { BLUE } else { 0xffffff })),
                ),
        )
}

fn preview(t: &TerminalTheme) -> Div {
    let bar = |width: f32, color| div().w(px(width)).h(px(4.)).rounded_full().bg(rgb(color));
    col()
        .w(px(72.))
        .h(px(48.))
        .flex_none()
        .rounded(px(6.))
        .bg(rgb(t.background))
        .border_1()
        .border_color(rgb(t.selection))
        .p(px(5.))
        .gap(px(4.))
        .child(bar(60., t.foreground))
        .child(
            row()
                .bg(rgb(t.selection_background()))
                .gap(px(2.))
                .child(bar(36., t.foreground))
                .child(bar(22., t.foreground)),
        )
        .child(
            row()
                .gap(px(3.))
                .child(bar(16., t.palette[2]))
                .child(bar(16., t.foreground))
                .child(bar(10., t.foreground))
                .child(div().w(px(3.)).h(px(6.)).bg(rgb(t.cursor))),
        )
}
