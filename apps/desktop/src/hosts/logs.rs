use super::{
    HostsPage, field,
    style::{BLUE, NAV_WIDTH},
};
use crate::{
    icons::icon,
    preferences::{self, LogError, LogsChanged, Store},
    theme::palette,
    ui::{col, row},
};
use chrono::{DateTime, Local};
use gpui::{prelude::*, *};
use gpui_component::{
    input::{Input, InputEvent, InputState},
    scroll::{Scrollbar, ScrollbarShow},
};
use std::ops::Range;
use terust_vault::{SessionLog, Vault};

impl HostsPage {
    pub(super) fn show_logs(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.show_history(false, w, cx);
    }
    pub(super) fn show_activity(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.show_history(true, w, cx);
    }
    fn show_history(&mut self, activity: bool, w: &mut Window, cx: &mut Context<Self>) {
        if (activity && self.activity.is_some()) || (!activity && self.logs.is_some()) {
            return;
        }
        self.navigate(None, w, cx);
        if self.forwarding_open
            || self.editor.is_some()
            || self.group_editor.is_some()
            || self.key_draft.is_some()
            || self.snippets_open
            || self.dialog.is_some()
        {
            return;
        }
        if activity {
            self.activity =
                Some(cx.new(|cx| crate::agents::ActivityPage::new(self.vault.clone(), cx)));
        } else {
            self.logs = Some(cx.new(|cx| LogsPage::new(self.vault.clone(), w, cx)));
        }
        cx.notify();
    }
}

pub(super) struct LogsPage {
    vault: Vault,
    focus: FocusHandle,
    rows: Vec<SessionLog>,
    ascending: bool,
    dismissed: bool,
    scroll: UniformListScrollHandle,
    comment: Option<(i64, Entity<InputState>)>,
    viewer: Option<(i64, Entity<InputState>)>,
    error: Option<String>,
}

fn dates(log: &SessionLog) -> (String, String) {
    let local = |t| DateTime::from_timestamp(t, 0).map(|d| d.with_timezone(&Local));
    let Some(start) = local(log.created) else {
        return ("—".into(), log.event.clone());
    };
    let date = start.format("%b %-d, %Y").to_string();
    let time = start.format("%H:%M");
    let range = match log.ended.and_then(local) {
        None => format!("{time} - Now"),
        Some(_) if log.info.scope.is_empty() => format!("{time} · {}", log.event),
        Some(end) => {
            let days = (end.date_naive() - start.date_naive()).num_days();
            let suffix = if days > 0 {
                format!(" (+{days}d)")
            } else {
                String::new()
            };
            format!("{time} - {}{suffix}", end.format("%H:%M"))
        }
    };
    (date, range)
}

fn lines(top: String, bottom: String) -> Div {
    col()
        .min_w_0()
        .overflow_hidden()
        .child(div().truncate().line_height(px(19.)).child(top))
        .child(
            div()
                .truncate()
                .line_height(px(16.))
                .text_size(px(12.))
                .text_color(rgb(palette().muted))
                .child(bottom),
        )
}

fn widths(w: &Window) -> [f32; 3] {
    let available = f32::from(w.viewport_size().width) - NAV_WIDTH - 70.;
    let factor = ((available - 482.) / 543.).clamp(0., 1.);
    [
        116. + 14. * factor,
        122. + 178. * factor,
        122. + 58. * factor,
    ]
}

impl LogsPage {
    fn new(vault: Vault, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(w);
        cx.observe_global::<Store>(|s, cx| {
            s.dismissed = false;
            cx.notify();
        })
        .detach();
        cx.observe_global::<LogError>(|_, cx| cx.notify()).detach();
        // A session opened before its first checkpoint would otherwise look empty.
        // Leave later snapshots alone while the user is reading or selecting text.
        cx.observe_global_in::<preferences::LogCheckpoint>(w, |s, w, cx| {
            if let Some((id, input)) = &s.viewer
                && cx.global::<preferences::LogCheckpoint>().0 == *id
                && input.read(cx).text().len() == 0
            {
                s.view(*id, w, cx);
            }
        })
        .detach();
        cx.observe_global_in::<LogsChanged>(w, |s, w, cx| {
            let open = s.viewer.as_ref().map(|(id, _)| *id);
            let running = s
                .rows
                .iter()
                .any(|l| Some(l.id) == open && l.ended.is_none());
            s.reload();
            if let Some(id) = open {
                if let Some(log) = s.rows.iter().find(|l| l.id == id) {
                    if running && log.ended.is_some() {
                        s.view(id, w, cx);
                    }
                } else {
                    s.viewer = None;
                }
            }
            if let Some((id, _)) = &s.comment
                && !s.rows.iter().any(|l| l.id == *id && l.info.saved)
            {
                s.comment = None;
            }
            cx.notify();
        })
        .detach();
        let mut page = Self {
            vault,
            focus,
            rows: vec![],
            ascending: false,
            dismissed: false,
            scroll: UniformListScrollHandle::new(),
            comment: None,
            viewer: None,
            error: None,
        };
        page.reload();
        page
    }

    fn reload(&mut self) {
        match self.vault.session_logs() {
            Ok(mut logs) => {
                if self.ascending {
                    logs.reverse();
                }
                self.rows = logs;
                self.error = None;
            }
            Err(e) => {
                self.rows.clear();
                self.error = Some(e.to_string());
            }
        }
    }

    fn view(&mut self, id: i64, w: &mut Window, cx: &mut Context<Self>) {
        match self.vault.session_output(id) {
            Ok(output) => {
                let state = cx.new(|cx| {
                    InputState::new(w, cx)
                        .multi_line(true)
                        .soft_wrap(true)
                        .placeholder("No terminal output recorded.")
                        .default_value(output.map(|s| s.to_string()).unwrap_or_default())
                });
                self.viewer = Some((id, state));
            }
            Err(e) => self.error = Some(e.to_string()),
        }
        cx.notify();
    }

    fn edit(&mut self, id: i64, w: &mut Window, cx: &mut Context<Self>) {
        let Some(log) = self.rows.iter().find(|l| l.id == id && l.info.saved) else {
            return;
        };
        let input = field(&log.info.comment, "Add a comment", w, cx);
        cx.subscribe(&input, |s, source, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. })
                && let Some((id, current)) = &s.comment
                && *current == source
            {
                let value = source.read(cx).value();
                match s
                    .vault
                    .set_log_comment(*id, value.trim_end_matches(['\r', '\n']))
                {
                    Ok(()) => {
                        s.comment = None;
                        cx.set_global(LogsChanged);
                    }
                    Err(e) => s.error = Some(e.to_string()),
                }
                cx.notify();
            }
        })
        .detach();
        input.focus_handle(cx).focus(w);
        self.comment = Some((id, input));
        cx.notify();
    }

    fn header(&self, w: &Window, cx: &Context<Self>) -> Div {
        let p = palette();
        let [date, user, host] = widths(w);
        row()
            .w_full()
            .flex_none()
            .h(px(42.))
            .px(px(25.))
            .font_weight(FontWeight::SEMIBOLD)
            .border_b_1()
            .border_color(rgb(p.edge))
            .child(
                row().w(px(date)).gap(px(10.)).child("Date").child(
                    row()
                        .id("logs-sort")
                        .debug_selector(|| "logs-sort".into())
                        .size(px(22.))
                        .justify_center()
                        .rounded_md()
                        .hover(|s| s.bg(rgb(p.hover)))
                        .cursor_pointer()
                        .child(icon(
                            if self.ascending {
                                "log-ascending"
                            } else {
                                "log-descending"
                            },
                            14.,
                            p.ink,
                        ))
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.ascending = !s.ascending;
                            s.rows.reverse();
                            s.scroll.scroll_to_item(0, ScrollStrategy::Top);
                            cx.notify();
                        })),
                ),
            )
            .child(div().w(px(user)).child("User"))
            .child(div().w(px(host)).child("Host"))
            .child("Saved")
    }

    fn saved(&self, log: &SessionLog, cx: &Context<Self>) -> Div {
        let p = palette();
        let id = log.id;
        let saved = log.info.saved;
        let editing = self.comment.as_ref().filter(|(item, _)| *item == id);
        row()
            .flex_1()
            .min_w_0()
            .gap(px(10.))
            .child(
                row()
                    .id(("bookmark", id as usize))
                    .debug_selector(move || format!("bookmark-{id}"))
                    .size(px(24.))
                    .flex_none()
                    .rounded(px(6.))
                    .justify_center()
                    .cursor_pointer()
                    .bg(rgb(if saved { BLUE } else { p.canvas }))
                    .hover(|s| s.opacity(0.75))
                    .child(if saved {
                        icon("bookmark-filled", 16., 0xffffff)
                    } else {
                        icon("bookmark", 16., p.muted)
                    })
                    .on_click(cx.listener(move |s, _, _, cx| {
                        cx.stop_propagation();
                        match s.vault.set_log_saved(id, !saved) {
                            Ok(()) => cx.set_global(LogsChanged),
                            Err(e) => {
                                s.error = Some(e.to_string());
                                cx.notify();
                            }
                        }
                    })),
            )
            .when_some(editing, |d, (_, input)| {
                d.child(
                    div()
                        .id("log-comment")
                        .flex_1()
                        .min_w_0()
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(Input::new(input)),
                )
            })
            .when(saved && editing.is_none(), |d| {
                let empty = log.info.comment.is_empty();
                d.child(
                    div()
                        .id(("edit-comment", id as usize))
                        .debug_selector(move || format!("comment-{id}"))
                        .flex_1()
                        .min_w_0()
                        .line_clamp(2)
                        .overflow_hidden()
                        .cursor_text()
                        .when(empty, |d| d.text_color(rgb(p.muted)))
                        .child(if empty {
                            "Add a comment".into()
                        } else {
                            log.info.comment.clone()
                        })
                        .on_click(cx.listener(move |s, _, w, cx| {
                            cx.stop_propagation();
                            s.edit(id, w, cx);
                        })),
                )
            })
    }

    fn entry(&self, index: usize, w: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let p = palette();
        let log = &self.rows[index];
        let info = &log.info;
        let id = log.id;
        let [date, user, host] = widths(w);
        let (day, time) = dates(log);
        let glyph = match log.kind.as_str() {
            "Local" => "local-session",
            "Serial" => "plug",
            _ => "server",
        };
        let name = if info.account.is_empty() {
            "Personal".into()
        } else {
            info.account.clone()
        };
        let title = if info.host.is_empty() {
            log.kind.clone()
        } else {
            info.host.clone()
        };
        let subtitle = if info.detail.is_empty() {
            log.event.clone()
        } else {
            info.detail.clone()
        };
        row()
            .id(("log", id as usize))
            .debug_selector(move || format!("log-{id}"))
            .h(px(60.))
            .w_full()
            .px(px(25.))
            .cursor_pointer()
            .bg(rgb(p.surface))
            .hover(|s| s.bg(rgb(p.hover)))
            .when(index == 0, |d| d.rounded_t(px(15.)))
            .when(index + 1 == self.rows.len(), |d| d.rounded_b(px(15.)))
            .when(index > 0, |d| d.border_t_1().border_color(rgb(p.line)))
            .child(lines(day, time).w(px(date)).flex_none().pr_1())
            .child(
                row()
                    .w(px(user))
                    .flex_none()
                    .gap(px(10.))
                    .pr_2()
                    .child(
                        row()
                            .size(px(30.))
                            .rounded(px(10.))
                            .justify_center()
                            .flex_none()
                            .bg(rgb(p.tag))
                            .text_color(rgb(p.tag_text))
                            .child(name.chars().take(1).collect::<String>().to_uppercase()),
                    )
                    .child(lines(name, info.device.clone())),
            )
            .child(
                row()
                    .w(px(host))
                    .flex_none()
                    .gap(px(10.))
                    .pr_2()
                    .child(
                        row()
                            .size(px(24.))
                            .rounded(px(6.))
                            .flex_none()
                            .justify_center()
                            .bg(rgb(p.badge))
                            .child(icon(glyph, 15., 0xffffff)),
                    )
                    .child(lines(title, subtitle)),
            )
            .child(self.saved(log, cx))
            .on_click(cx.listener(move |s, _, w, cx| {
                s.focus.focus(w);
                s.view(id, w, cx);
            }))
    }

    fn back(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.viewer = None;
        self.focus.focus(w);
        cx.notify();
    }
}

impl Render for LogsPage {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette();
        let error = self
            .error
            .clone()
            .or_else(|| cx.try_global::<LogError>().map(|e| e.0.clone()));
        let body = col()
            .flex_1()
            .min_w_0()
            .h_full()
            .p(px(10.))
            .gap(px(10.))
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                if e.keystroke.key == "escape" && (s.comment.is_some() || s.viewer.is_some()) {
                    s.comment = None;
                    s.back(w, cx);
                    cx.stop_propagation();
                    w.prevent_default();
                }
            }))
            .when_some(error, |d, error| {
                d.child(div().text_color(rgb(p.error)).child(error))
            });
        if let Some((id, text)) = &self.viewer
            && let Some(log) = self.rows.iter().find(|l| l.id == *id)
        {
            return body
                .child(
                    row()
                        .gap_3()
                        .h(px(42.))
                        .flex_none()
                        .child(
                            row()
                                .id("close-log")
                                .debug_selector(|| "close-log".into())
                                .size(px(30.))
                                .rounded_md()
                                .justify_center()
                                .hover(|s| s.bg(rgb(p.hover)))
                                .cursor_pointer()
                                .child(icon("arrow-left", 18., p.ink))
                                .on_click(cx.listener(|s, _, w, cx| s.back(w, cx))),
                        )
                        .child(
                            div()
                                .max_w(relative(0.4))
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(log.info.host.clone()),
                        )
                        .child(dates(log).0)
                        .child(log.event.clone()),
                )
                .child(
                    div()
                        .min_h_0()
                        .flex_1()
                        .font_family(crate::terminal::themes::UI_MONO)
                        .rounded(px(15.))
                        .bg(rgb(p.surface))
                        .p_3()
                        .child(Input::new(text).disabled(true).appearance(false).h_full()),
                );
        }
        body.when(!preferences::get(cx).logs && !self.dismissed, |d| {
            d.child(
                row()
                    .h(px(54.))
                    .flex_none()
                    .rounded(px(15.))
                    .border_1()
                    .border_color(rgb(p.line))
                    .bg(rgb(p.surface))
                    .px(px(20.))
                    .child(
                        div()
                            .flex_1()
                            .child("Session logging is disabled. Enable it in Settings → Logs."),
                    )
                    .child(
                        row()
                            .id("dismiss-logs")
                            .cursor_pointer()
                            .child(icon("close", 14., p.muted))
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.dismissed = true;
                                cx.notify();
                            })),
                    ),
            )
        })
        .child(self.header(w, cx))
        .child(
            div()
                .relative()
                .mt(px(3.))
                .min_h_0()
                .flex_1()
                .rounded(px(15.))
                .overflow_hidden()
                .when(self.rows.is_empty(), |d| {
                    d.child(
                        row()
                            .debug_selector(|| "logs-empty".into())
                            .size_full()
                            .justify_center()
                            .text_color(rgb(p.muted))
                            .child("No logs yet"),
                    )
                })
                .when(!self.rows.is_empty(), |d| {
                    d.child(
                        uniform_list(
                            "session-logs",
                            self.rows.len(),
                            cx.processor(|s, range: Range<usize>, w, cx| {
                                range.map(|i| s.entry(i, w, cx)).collect::<Vec<_>>()
                            }),
                        )
                        .size_full()
                        .track_scroll(self.scroll.clone()),
                    )
                    .child(Scrollbar::vertical(&self.scroll).scrollbar_show(ScrollbarShow::Always))
                }),
        )
    }
}
