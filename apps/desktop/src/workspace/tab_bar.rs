use super::Workspace;
use crate::{icons::icon, ui::*};
use gpui::{prelude::*, *};
use gpui_component::menu::{ContextMenuExt, PopupMenuItem};

impl Workspace {
    pub(super) fn tabbar(&self, cx: &mut Context<Self>) -> Div {
        let in_terminal = (self.active.is_some() && !self.sftp_visible) || self.new_tab_visible();
        let (p, frame) = self.session_colors(cx);
        let chrome = if in_terminal { p.muted } else { 0xffffff };
        let secondary = if in_terminal { p.muted } else { 0xabb1c5 };
        let mut tabs = row()
            .id("tabs")
            .track_scroll(&self.tab_scroll)
            .min_w_0()
            .gap(px(if in_terminal { 5. } else { 4. }))
            .overflow_x_scroll()
            .items_center()
            .h_full()
            .child(
                row()
                    .id("vault-tab")
                    .bg(rgb(p.tab))
                    .flex_none()
                    .debug_selector(|| "vault-tab".into())
                    .rounded_md()
                    .px_4()
                    .when(in_terminal, |s| {
                        s.w(px(80.))
                            .justify_center()
                            .px_0()
                            .rounded(px(10.))
                            .bg(rgb(p.terminal_tab))
                            .text_color(rgb(chrome))
                    })
                    .h(px(if in_terminal { 30. } else { 29. }))
                    .gap_2()
                    .cursor_pointer()
                    .when(!in_terminal && !self.sftp_visible, |s| {
                        s.bg(rgb(p.active_tab))
                    })
                    .child(icon("vault", 16., chrome).flex_shrink_0())
                    .child("Vaults")
                    .when(!in_terminal, |s| {
                        s.child(icon("chevron-down", 12., chrome).flex_shrink_0())
                    })
                    .on_click(cx.listener(|s, _, w, cx| s.activate(None, w, cx))),
            )
            .child(
                row()
                    .id("sftp-tab")
                    .bg(rgb(p.tab))
                    .flex_none()
                    .debug_selector(|| "sftp-tab".into())
                    .rounded_md()
                    .px_3()
                    .when(in_terminal, |s| {
                        s.w(px(80.))
                            .justify_center()
                            .px_0()
                            .rounded(px(10.))
                            .bg(rgb(p.terminal_tab))
                            .text_color(rgb(chrome))
                    })
                    .h(px(if in_terminal { 30. } else { 29. }))
                    .gap_2()
                    .cursor_pointer()
                    .when(self.sftp_visible, |tab| tab.bg(rgb(p.active_tab)))
                    .child(icon("folder", 16., chrome).flex_shrink_0())
                    .child("SFTP")
                    .on_click(cx.listener(|workspace, _, w, cx| workspace.show_sftp(w, cx))),
            );
        if in_terminal {
            tabs = tabs.child(div().flex_none().w(px(1.)).h(px(20.)).bg(rgb(p.line)));
        }
        let mut sessions = self.tabs.iter().enumerate();
        for tab in self.visible_tabs() {
            if let super::launcher::Tab::New(id) = tab {
                let selected = self.current_tab() == tab;
                let fg = if in_terminal { p.ink } else { 0xffffff };
                tabs = tabs.child(
                    row()
                        .id(("new-page", id))
                        .group("blank-tab")
                        .debug_selector(move || format!("new-page-{id}"))
                        .flex_none()
                        .gap_1()
                        .h(px(30.))
                        .w(px(if selected { 240. } else { 168. }))
                        .px(px(8.))
                        .rounded(px(10.))
                        .cursor_pointer()
                        .bg(rgb(if selected {
                            p.selected
                        } else if in_terminal {
                            p.terminal_tab
                        } else {
                            p.tab
                        }))
                        .text_color(rgb(fg))
                        .child(
                            row()
                                .relative()
                                .id(("close-new", id))
                                .debug_selector(move || format!("close-new-{id}"))
                                .size(px(18.))
                                .justify_center()
                                .rounded(px(4.))
                                .hover(move |s| s.bg(rgb(p.control)))
                                .when(!selected, |s| {
                                    s.child(
                                        row()
                                            .absolute()
                                            .size(px(14.))
                                            .rounded(px(3.))
                                            .bg(rgb(fg))
                                            .group_hover("blank-tab", |s| s.invisible())
                                            .child(icon("plus", 14., p.titlebar)),
                                    )
                                })
                                .child(
                                    div()
                                        .when(!selected, |s| {
                                            s.invisible().group_hover("blank-tab", |s| s.visible())
                                        })
                                        .child(icon("close", 18., fg)),
                                )
                                .on_click(cx.listener(move |ws, _, w, cx| {
                                    cx.stop_propagation();
                                    ws.close_blank(id, w, cx);
                                })),
                        )
                        .child("New Tab")
                        .on_click(cx.listener(move |ws, _, w, cx| ws.navigate_tab(tab, w, cx))),
                );
                continue;
            }
            let Some((index, (title, terminal))) =
                sessions.find(|(_, (_, view))| !self.is_split_companion(view.entity_id()))
            else {
                break;
            };
            let id = terminal.entity_id();
            let view = terminal.clone();
            let workspace = cx.weak_entity();
            let tab_drag = super::split::DraggedSession {
                id,
                title: title.clone(),
            };
            let selected = self.active.as_ref().is_some_and(|active| {
                self.split_owner(active.entity_id())
                    .unwrap_or(active.entity_id())
                    == id
            });
            let is_connected = terminal.read(cx).is_active();
            let compact = self.new_tab_visible();
            let (tab_bg, title_color) = if !self.sftp_visible && selected {
                if is_connected {
                    (p.connected_tab, p.connected)
                } else {
                    (p.selected, p.ink)
                }
            } else {
                (p.terminal_tab, if compact { p.ink } else { chrome })
            };
            tabs = tabs.child(
                row()
                    .group("session-tab")
                    .flex_shrink_0()
                    .gap_1()
                    .px(px(if compact { 5. } else { 10. }))
                    .h(px(30.))
                    .when(in_terminal, |s| s.w(px(if compact { 168. } else { 240. })))
                    .rounded(px(10.))
                    .when(in_terminal, |s| s.bg(rgb(tab_bg)))
                    .child(
                        div()
                            .id(("close", id))
                            .debug_selector(|| "close-session".into())
                            .w(px(if compact { 20. } else { 16. }))
                            .text_size(px(18.))
                            .cursor_pointer()
                            .text_color(rgb(if !self.sftp_visible && selected && is_connected {
                                title_color
                            } else {
                                secondary
                            }))
                            .hover(move |s| {
                                s.text_color(rgb(if in_terminal { p.ink } else { 0xffffff }))
                            })
                            .when(!compact, |s| s.child("×"))
                            .when(compact, |s| {
                                s.relative()
                                    .h(px(20.))
                                    .child(
                                        self.session_badge(id, is_connected, p.ink)
                                            .group_hover("session-tab", |s| s.invisible()),
                                    )
                                    .child(
                                        div()
                                            .absolute()
                                            .inset_0()
                                            .invisible()
                                            .group_hover("session-tab", |s| s.visible())
                                            .child(icon("close", 20., p.ink)),
                                    )
                            })
                            .on_click(cx.listener(move |s, _, w, cx| s.close(id, w, cx))),
                    )
                    .child(
                        div()
                            .id(("session", id))
                            .debug_selector(move || format!("session-tab-{index}"))
                            .when(in_terminal, |s| s.flex_1())
                            .when(!in_terminal, |s| s.max_w(px(165.)))
                            .min_w_0()
                            .truncate()
                            .cursor_pointer()
                            .text_color(rgb(title_color))
                            .child(title.clone())
                            .on_drag(tab_drag, |drag, _, _, cx| cx.new(|_| drag.clone()))
                            .on_click(
                                cx.listener(move |s, _, w, cx| s.activate_tab(view.clone(), w, cx)),
                            )
                            .context_menu(move |menu, _, _| {
                                let workspace = workspace.clone();
                                menu.item(
                                    PopupMenuItem::element(|_, _| {
                                        div()
                                            .id("split-horizontally")
                                            .debug_selector(|| "split-horizontally".into())
                                            .child("Split horizontally")
                                    })
                                    .on_click(
                                        move |_, w, cx| {
                                            let _ = workspace.update(cx, |workspace, cx| {
                                                workspace.split_horizontal(id, w, cx)
                                            });
                                        },
                                    ),
                                )
                            }),
                    )
                    .when(terminal.read(cx).can_restart(), |tab| {
                        let terminal = terminal.clone();
                        tab.child(
                            div()
                                .id(("restart", id))
                                .debug_selector(|| "restart-tab".into())
                                .px_1()
                                .cursor_pointer()
                                .text_color(rgb(secondary))
                                .hover(move |s| {
                                    s.text_color(rgb(if in_terminal { p.ink } else { 0xffffff }))
                                })
                                .child("↻")
                                .on_click(cx.listener(move |workspace, _, w, cx| {
                                    workspace.activate(Some(terminal.clone()), w, cx);
                                    if workspace.active.as_ref() == Some(&terminal) {
                                        terminal.update(cx, |view, cx| view.start_over(cx));
                                    }
                                })),
                        )
                    })
                    .when(!compact, |s| {
                        s.child(icon(
                            if matches!(
                                self.session_sources.get(&id),
                                Some(terust_model::SavedSession::Local)
                            ) {
                                "local-session"
                            } else {
                                "terminal"
                            },
                            18.,
                            if !self.sftp_visible && selected && is_connected {
                                title_color
                            } else {
                                secondary
                            },
                        ))
                    }),
            );
        }
        row()
            .h(px(50.))
            .flex_shrink_0()
            .bg(rgb(if in_terminal { frame } else { p.titlebar }))
            .when(!in_terminal, |s| s.text_color(rgb(chrome)))
            .pr_2()
            .child(
                div()
                    .w(px(if !cfg!(target_os = "macos") {
                        10.
                    } else if in_terminal {
                        83.
                    } else {
                        82.
                    }))
                    .h_full()
                    .flex_shrink_0()
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move()),
            )
            .child(tabs)
            .child(
                row()
                    .id("new-tab")
                    .debug_selector(|| "new-tab".into())
                    .ml(px(5.))
                    .size(px(30.))
                    .flex_none()
                    .justify_center()
                    .rounded(px(10.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgb(if in_terminal { p.hover } else { p.active_tab })))
                    .child(icon("plus", 18., secondary))
                    .on_click(cx.listener(|ws, _, w, cx| ws.new_tab(w, cx))),
            )
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .on_mouse_down(MouseButton::Left, |_, w, _| w.start_window_move()),
            )
            .children(crate::agents::approval::badge(cx))
            .when(crate::update::available(cx), |bar| {
                bar.child(
                    button("update-available", "Update", true)
                        .flex_none()
                        .mr_2()
                        .h(px(28.))
                        .on_click(|_, w, cx| {
                            w.dispatch_action(Box::new(crate::menus::CheckUpdate), cx)
                        }),
                )
            })
            .when_some(crate::sync::indicator(cx), |bar, indicator| {
                bar.child(indicator)
            })
            .when(!cfg!(target_os = "macos"), |bar| {
                bar.child(
                    row()
                        .id("open-settings")
                        .debug_selector(|| "open-settings".into())
                        .h(px(30.))
                        .px_3()
                        .flex_none()
                        .cursor_pointer()
                        .rounded_md()
                        .text_color(rgb(chrome))
                        .hover(move |s| s.bg(rgb(if in_terminal { p.hover } else { p.active_tab })))
                        .child("Settings")
                        .on_click(|_, w, cx| {
                            w.dispatch_action(Box::new(crate::menus::Settings), cx)
                        }),
                )
            })
            .when(self.active.is_some() && !self.sftp_visible, |bar| {
                bar.child(
                    row()
                        .id("terminal-tools-toggle")
                        .debug_selector(|| "terminal-tools-toggle".into())
                        .size(px(34.))
                        .justify_center()
                        .flex_none()
                        .cursor_pointer()
                        .rounded_md()
                        .hover(move |s| s.bg(rgb(p.hover)))
                        .child(icon("tools-panel", 20., p.muted))
                        .on_click(cx.listener(|workspace, _, w, cx| {
                            workspace.toggle_tools(w, cx);
                        })),
                )
            })
    }
}
