use super::Workspace;
use crate::{icons::icon, ui::*};
use gpui::{prelude::*, *};
use gpui_component::menu::{ContextMenuExt, PopupMenuItem};

const GAP: f32 = 5.;
const ACTIVE: f32 = 240.;
const INACTIVE: f32 = 180.;
const MIN_INACTIVE: f32 = 140.;
const FADE: f32 = 28.;
const ACTION: f32 = 30.;

fn drag_titlebar(event: &MouseDownEvent, w: &mut Window, _: &mut App) {
    #[cfg(target_os = "macos")]
    {
        use objc2::MainThreadMarker;
        use objc2_app_kit::{NSApplication, NSEventType};
        if event.click_count == 2 {
            w.titlebar_double_click();
        } else if let Some(main) = MainThreadMarker::new()
            && let Some(mouse) = NSApplication::sharedApplication(main).currentEvent()
            && mouse.r#type() == NSEventType::LeftMouseDown
            && let Some(window) = mouse.window(main)
        {
            // Give AppKit the original mouse-down only for the drag surface.
            window.performWindowDragWithEvent(&mouse);
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = event;
        w.start_window_move();
    }
}

#[derive(Default)]
pub(super) struct Strip {
    scroll: ScrollHandle,
    last: Option<(Option<usize>, usize, Pixels)>,
}

impl Strip {
    pub(super) fn reveal_active(&mut self) {
        self.last = None;
    }

    // ScrollHandle::scroll_to_item uses the previous frame's viewport. Use this
    // frame's geometry instead, and leave manual scrolling alone between changes.
    fn position(&mut self, selected: Option<usize>, count: usize, width: Pixels) {
        if self.last.replace((selected, count, width)) == Some((selected, count, width)) {
            return;
        }
        let Some(index) = selected else { return };
        // Only minimum-width tabs can overflow. Keep the selected tab clear
        // of the fades. GPUI clamps the offset at the first and last tabs.
        let left = px(index as f32 * (MIN_INACTIVE + GAP));
        let spare = (width - px(ACTIVE)).max(px(0.));
        let margin = px(FADE).min(spare / 2.);
        let x = (-self.scroll.offset().x).clamp(left - spare + margin, left - margin);
        self.scroll.set_offset(point(-x, px(0.)));
    }

    fn fades(&self, bg: Rgba) -> impl IntoElement {
        let scroll = self.scroll.clone();
        canvas(
            |_, _, _| (),
            move |bounds, _, w, _| {
                let x = -scroll.offset().x;
                let right = bounds.right() - px(FADE);
                for (hidden, left, angle) in [
                    (x, bounds.left(), 90.),
                    (scroll.max_offset().width - x, right, 270.),
                ] {
                    if hidden > px(0.5) {
                        w.paint_quad(fill(
                            Bounds::new(
                                point(left, bounds.top()),
                                size(px(FADE), bounds.size.height),
                            ),
                            linear_gradient(
                                angle,
                                linear_color_stop(bg, 0.),
                                linear_color_stop(bg, 1.).opacity(0.),
                            ),
                        ));
                    }
                }
            },
        )
        .absolute()
        .inset_0()
        .size_full()
    }
}

impl Workspace {
    fn strip_contents(&mut self, width: Pixels, cx: &mut Context<Self>) -> Div {
        let in_terminal =
            (self.active.is_some() && self.pinned.is_none()) || self.new_tab_visible();
        let (p, frame) = self.session_colors(cx);
        let chrome = if in_terminal { p.muted } else { 0xffffff };
        let secondary = if in_terminal { p.muted } else { 0xabb1c5 };
        let visible = self.visible_tabs();
        let current = self.current_tab();
        let selected = visible.iter().position(|t| *t == current);
        let count = visible.len();
        let others = (count - usize::from(selected.is_some())) as f32;
        let gaps = count.saturating_sub(1) as f32 * GAP;
        let active = if selected.is_some() { ACTIVE } else { 0. };
        let desired = others * INACTIVE + gaps + active;
        // Reserve the trailing action and keep navigation shortcuts pinned.
        let wide_nav = if in_terminal { 272. } else { 320. };
        let usable = f32::from(width) - ACTION - GAP;
        let compact_nav = count > 0 && (width < px(800.) || usable < wide_nav + desired);
        let nav = if compact_nav { 114. } else { wide_nav };
        let available = (usable - nav).max(0.);
        let viewport = available.min(desired);
        let active_width = viewport.min(active);
        let inactive_width =
            ((viewport - gaps - active_width) / others.max(1.)).clamp(MIN_INACTIVE, INACTIVE);
        let jump = count > 0 && desired + GAP > available;
        self.tab_strip.position(selected, count, px(viewport));
        let navigation = row()
            .flex_none()
            .gap(px(GAP))
            .when(count > 0, |s| s.w(px(nav)))
            .child(
                row()
                    .id("vault-tab")
                    .bg(rgb(p.tab))
                    .flex_none()
                    .debug_selector(|| "vault-tab".into())
                    .rounded_md()
                    .px_4()
                    .when(in_terminal || compact_nav, |s| {
                        s.w(px(if compact_nav { 30. } else { 80. }))
                            .justify_center()
                            .px_0()
                            .rounded(px(10.))
                            .bg(rgb(p.terminal_tab))
                            .text_color(rgb(chrome))
                    })
                    .h(px(if in_terminal { 30. } else { 29. }))
                    .gap_2()
                    .cursor_pointer()
                    .when(!in_terminal && self.pinned.is_none(), |s| {
                        s.bg(rgb(p.active_tab))
                    })
                    .child(icon("vault", 16., chrome).flex_shrink_0())
                    .when(!compact_nav, |s| s.child("Vaults"))
                    .when(!in_terminal && !compact_nav, |s| {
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
                    .when(in_terminal || compact_nav, |s| {
                        s.w(px(if compact_nav { 30. } else { 80. }))
                            .justify_center()
                            .px_0()
                            .rounded(px(10.))
                            .bg(rgb(p.terminal_tab))
                            .text_color(rgb(chrome))
                    })
                    .h(px(if in_terminal { 30. } else { 29. }))
                    .gap_2()
                    .cursor_pointer()
                    .when(self.pinned == Some(super::Pinned::Sftp), |tab| {
                        tab.bg(rgb(p.active_tab))
                    })
                    .child(icon("folder", 16., chrome).flex_shrink_0())
                    .when(!compact_nav, |s| s.child("SFTP"))
                    .on_click(cx.listener(|workspace, _, w, cx| workspace.show_sftp(w, cx))),
            )
            .child(
                row()
                    .id("agents-tab")
                    .bg(rgb(p.tab))
                    .flex_none()
                    .debug_selector(|| "agents-tab".into())
                    .rounded_md()
                    .px_3()
                    .when(in_terminal || compact_nav, |s| {
                        s.w(px(if compact_nav { 30. } else { 88. }))
                            .justify_center()
                            .px_0()
                            .rounded(px(10.))
                            .bg(rgb(p.terminal_tab))
                            .text_color(rgb(chrome))
                    })
                    .h(px(if in_terminal { 30. } else { 29. }))
                    .gap_2()
                    .cursor_pointer()
                    .when(self.pinned == Some(super::Pinned::Agents), |tab| {
                        tab.bg(rgb(p.active_tab))
                    })
                    .child(icon("bolt", 16., chrome).flex_shrink_0())
                    .when(!compact_nav, |s| s.child("Agents"))
                    .on_click(cx.listener(|workspace, _, w, cx| workspace.show_agents(w, cx))),
            )
            .when(in_terminal, |s| {
                s.child(div().flex_none().w(px(1.)).h(px(20.)).bg(rgb(p.line)))
            });
        let mut tabs = row()
            .id("tabs")
            .debug_selector(|| "tab-viewport".into())
            .track_scroll(&self.tab_strip.scroll)
            .gap(px(GAP))
            .overflow_x_scroll()
            .size_full();
        let mut sessions = self.tabs.iter().enumerate();
        for tab in visible {
            let selected = current == tab;
            let tab_width = px(if selected {
                active_width
            } else {
                inactive_width
            });
            if let super::launcher::Tab::New(id) = tab {
                let fg = if in_terminal { p.ink } else { 0xffffff };
                tabs = tabs.child(
                    row()
                        .id(("new-page", id))
                        .group("blank-tab")
                        .debug_selector(move || format!("new-page-{id}"))
                        .flex_none()
                        .gap_1()
                        .h(px(30.))
                        .w(tab_width)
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
                        .child(div().min_w_0().truncate().child("New Tab"))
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
            let is_connected = terminal.read(cx).is_active();
            let compact = !selected;
            let (tab_bg, title_color) = if selected {
                if is_connected {
                    (p.connected_tab, p.connected)
                } else {
                    (p.selected, p.ink)
                }
            } else {
                let fg = if self.new_tab_visible() {
                    p.ink
                } else {
                    chrome
                };
                (p.terminal_tab, fg)
            };
            tabs = tabs.child(
                row()
                    .group("session-tab")
                    .debug_selector(move || format!("session-frame-{index}"))
                    .flex_shrink_0()
                    .gap_1()
                    .px(px(if compact { 5. } else { 10. }))
                    .h(px(30.))
                    .w(tab_width)
                    .rounded(px(10.))
                    .bg(rgb(if in_terminal { tab_bg } else { p.tab }))
                    .child(
                        div()
                            .id(("close", id))
                            .debug_selector(|| "close-session".into())
                            .flex_none()
                            .w(px(if compact { 20. } else { 16. }))
                            .text_size(px(18.))
                            .cursor_pointer()
                            .text_color(rgb(if self.pinned.is_none() && selected && is_connected {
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
                                        self.session_badge(id, is_connected, title_color)
                                            .group_hover("session-tab", |s| s.invisible()),
                                    )
                                    .child(
                                        div()
                                            .absolute()
                                            .inset_0()
                                            .invisible()
                                            .group_hover("session-tab", |s| s.visible())
                                            .child(icon("close", 20., title_color)),
                                    )
                            })
                            .on_click(cx.listener(move |s, _, w, cx| s.close(id, w, cx))),
                    )
                    .child(
                        div()
                            .id(("session", id))
                            .debug_selector(move || format!("session-tab-{index}"))
                            .flex_1()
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
                                .flex_none()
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
                            if self.pinned.is_none() && selected && is_connected {
                                title_color
                            } else {
                                secondary
                            },
                        ))
                    }),
            );
        }
        let bg = rgb(if in_terminal { frame } else { p.titlebar });
        let action = if jump { "jump-tabs" } else { "new-tab" };
        row()
            .size_full()
            .child(navigation)
            .when(count > 0, |s| {
                s.child(
                    div()
                        .relative()
                        .flex_none()
                        .w(px(viewport))
                        .h_full()
                        .child(tabs)
                        .child(self.tab_strip.fades(bg)),
                )
            })
            .child(
                row()
                    .id(action)
                    .debug_selector(move || action.into())
                    .ml(px(GAP))
                    .size(px(ACTION))
                    .flex_none()
                    .justify_center()
                    .rounded(px(10.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgb(if in_terminal { p.hover } else { p.active_tab })))
                    .child(icon(
                        if jump { "more-horizontal" } else { "plus" },
                        18.,
                        secondary,
                    ))
                    .on_click(cx.listener(move |ws, _, w, cx| {
                        if jump {
                            ws.show_palette(true, w, cx);
                        } else {
                            ws.new_tab(w, cx);
                        }
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .on_mouse_down(MouseButton::Left, drag_titlebar),
            )
    }

    pub(super) fn tabbar(&self, cx: &mut Context<Self>) -> Div {
        let in_terminal =
            (self.active.is_some() && self.pinned.is_none()) || self.new_tab_visible();
        let (p, frame) = self.session_colors(cx);
        let background = if in_terminal { frame } else { p.titlebar };
        let chrome = if in_terminal { p.muted } else { 0xffffff };
        let workspace = cx.entity();
        row()
            .h(px(50.))
            .flex_shrink_0()
            .bg(rgb(background))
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
                    .on_mouse_down(MouseButton::Left, drag_titlebar),
            )
            // Lay out against the remaining width after the trailing controls.
            .child(
                canvas(
                    move |bounds, w, cx| {
                        let mut strip = workspace
                            .update(cx, |ws, cx| ws.strip_contents(bounds.size.width, cx))
                            .into_any_element();
                        strip.prepaint_as_root(bounds.origin, bounds.size.into(), w, cx);
                        strip
                    },
                    |_, mut strip, w, cx| strip.paint(w, cx),
                )
                .flex_1()
                .min_w_0()
                .h_full(),
            )
            .children(crate::agents::approval::badge(cx))
            .children({
                #[cfg(feature = "plugins")]
                let entry = self
                    .active
                    .as_ref()
                    .filter(|_| self.pinned.is_none() && !self.new_tab_visible())
                    .and_then(|active| active.read(cx).plugin_session())
                    .map(|lease| crate::plugins::entry(lease, p.muted, p.hover, cx));
                #[cfg(not(feature = "plugins"))]
                let entry: Option<AnyElement> = None;
                entry
            })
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
            .when_some(crate::sync::indicator(cx, background), |bar, indicator| {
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
            .when(self.active.is_some() && self.pinned.is_none(), |bar| {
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
