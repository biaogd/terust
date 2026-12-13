use super::{HostsPage, editor::Editor, style::*};
use crate::theme::palette;
use crate::{
    terminal::themes::{self, TerminalTheme},
    ui::{col, row},
};
use gpui::{prelude::*, *};
use gpui_component::scroll::{Scrollbar, ScrollbarShow};

#[derive(Clone, Copy)]
pub(super) enum ThemeProtocol {
    Ssh,
    Telnet,
}

impl ThemeProtocol {
    fn selected(self, editor: &Editor) -> Option<&str> {
        match self {
            Self::Ssh => editor.ssh_theme.as_deref(),
            Self::Telnet => editor.telnet.theme.as_deref(),
        }
    }
}

fn thumbnail(theme: &TerminalTheme) -> Div {
    let [background, foreground, accent, text] = theme.preview_colors();
    let bar = |width, color| div().w(px(width)).h(px(4.)).rounded_sm().bg(rgb(color));
    col()
        .w(px(72.))
        .h(px(48.))
        .flex_shrink_0()
        .rounded_md()
        .border_1()
        .border_color(rgb(foreground))
        .p(px(5.))
        .gap(px(4.))
        .bg(rgb(background))
        .child(bar(60., foreground))
        .child(
            row()
                .gap(px(2.))
                .child(bar(37., foreground))
                .child(bar(21., foreground)),
        )
        .child(
            row()
                .gap(px(2.))
                .child(bar(16., accent))
                .child(bar(16., text))
                .child(bar(10., text))
                .child(bar(3., accent)),
        )
}

impl Editor {
    pub(super) fn theme_row(
        &self,
        protocol: ThemeProtocol,
        cx: &mut Context<HostsPage>,
    ) -> Stateful<Div> {
        let (id, clear_id) = match protocol {
            ThemeProtocol::Ssh => ("terminal-theme", "clear-ssh-theme"),
            ThemeProtocol::Telnet => ("telnet-theme", "clear-telnet-theme"),
        };
        let selected = protocol.selected(self);
        let swatch = themes::lookup(selected.unwrap_or_default());
        row()
            .id(id)
            .debug_selector(move || id.into())
            .group(id)
            .w_full()
            .h(px(60.))
            .px(px(6.))
            .gap_2()
            .rounded_lg()
            .cursor_pointer()
            .focusable()
            .tab_stop(true)
            .hover(|s| s.bg(rgb(palette().hover)).text_color(rgb(BLUE)))
            .child(thumbnail(swatch))
            .child(swatch.name)
            .child(div().flex_1())
            .when(selected.is_some(), |s| {
                s.child(
                    action(clear_id, "×")
                        .opacity(0.)
                        .group_hover(id, |s| s.opacity(1.))
                        .on_click(cx.listener(move |page, _, w, cx| {
                            cx.stop_propagation();
                            page.set_theme(protocol, None, w, cx);
                        })),
                )
            })
            .on_key_down(cx.listener(move |page, event: &KeyDownEvent, w, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    cx.stop_propagation();
                    page.open_theme_gallery(protocol, w, cx);
                }
            }))
            .on_click(cx.listener(move |page, _, w, cx| page.open_theme_gallery(protocol, w, cx)))
    }

    pub(super) fn theme_gallery(
        &self,
        protocol: ThemeProtocol,
        scroll: &ScrollHandle,
        cx: &mut Context<HostsPage>,
    ) -> Div {
        let current = themes::lookup(protocol.selected(self).unwrap_or_default()).name;
        let items = col()
            .flex_shrink_0()
            .p(px(15.))
            .gap_1()
            .rounded_lg()
            .bg(rgb(palette().surface))
            .children(themes::all().iter().map(|theme| {
                let name = theme.name;
                row()
                    .id(name)
                    .debug_selector(move || format!("theme-{name}"))
                    .h(px(60.))
                    .flex_shrink_0()
                    .px(px(6.))
                    .gap_2()
                    .rounded_lg()
                    .cursor_pointer()
                    .focusable()
                    .tab_stop(true)
                    .when(current == name, |s| {
                        s.bg(rgb(palette().hover)).text_color(rgb(BLUE))
                    })
                    .hover(|s| s.bg(rgb(palette().hover)).text_color(rgb(BLUE)))
                    .child(thumbnail(theme))
                    .child(name)
                    .on_key_down(cx.listener(move |page, event: &KeyDownEvent, w, cx| {
                        if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                            cx.stop_propagation();
                            page.set_theme(protocol, Some(name), w, cx);
                        }
                    }))
                    .on_click(cx.listener(move |page, _, w, cx| {
                        page.set_theme(protocol, Some(name), w, cx)
                    }))
            }))
            .child(
                row()
                    .h(px(60.))
                    .px(px(6.))
                    .gap_2()
                    .text_color(rgb(palette().muted))
                    .child(
                        row()
                            .w(px(72.))
                            .h(px(48.))
                            .justify_center()
                            .bg(rgb(palette().hover))
                            .rounded_md()
                            .child("+"),
                    )
                    .child("Suggest new ↗"),
            );
        col()
            .size_full()
            .child(
                row()
                    .h(px(56.))
                    .flex_shrink_0()
                    .px_2()
                    .gap_2()
                    .bg(rgb(palette().surface))
                    .child(action("theme-back", "←").on_click(
                        cx.listener(move |page, _, w, cx| page.close_theme_gallery(w, cx)),
                    ))
                    .child(heading("Select Color Theme")),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        col()
                            .id("theme-catalog")
                            .debug_selector(|| "theme-catalog".into())
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(scroll)
                            .p(px(10.))
                            .child(items),
                    )
                    .child(Scrollbar::vertical(scroll).scrollbar_show(ScrollbarShow::Always)),
            )
    }
}

impl HostsPage {
    fn open_theme_gallery(
        &mut self,
        protocol: ThemeProtocol,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(editor) = &mut self.editor {
            editor.gallery = Some((protocol, ScrollHandle::new()));
            editor.focus.focus(w);
            cx.notify();
        }
    }

    pub(super) fn close_theme_gallery(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(editor) = &mut self.editor {
            editor.gallery = None;
            editor.focus.focus(w);
            cx.notify();
        }
    }

    fn set_theme(
        &mut self,
        protocol: ThemeProtocol,
        name: Option<&str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let selected = name.map(str::to_owned);
        match protocol {
            ThemeProtocol::Ssh => editor.ssh_theme = selected,
            ThemeProtocol::Telnet => editor.telnet.theme = selected,
        }
        if editor.id.is_some() && !editor.address_missing(cx) {
            self.error = self.persist(cx).err().map(|e| e.to_string());
        }
        self.close_theme_gallery(w, cx);
    }
}
