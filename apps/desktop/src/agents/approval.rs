//! One decision queue for all windows. Only the card position is window-local.
use super::{Changed, Control, Report, Shared, visible};
use crate::{
    icons::icon,
    theme::palette,
    ui::{button, col, row},
};
use gpui::{prelude::*, *};
use gpui_component::scroll::{Scrollbar, ScrollbarShow};
use std::{collections::BTreeSet, time::Duration};

mod explanation;
#[cfg(target_os = "macos")]
pub(crate) mod notifications;
#[cfg(test)]
mod tests;

// Task numbers are local to a single authenticated IPC connection.
type Key = (u64, u64);

#[derive(Default)]
pub(super) struct Queue {
    pending: Vec<Key>,
    selected: Option<Key>,
    hidden: bool,
    // A report can already be in flight when a decision is queued.
    answered: BTreeSet<Key>,
}

impl Queue {
    pub(super) fn sync(&mut self, reports: &[(u64, Report)]) {
        let mut live = BTreeSet::new();
        for (peer, report) in reports {
            for job in &report.jobs {
                if job.approval.is_some() && job.approval_remaining_ms != Some(0) {
                    live.insert((*peer, job.id));
                }
            }
        }
        self.answered.retain(|key| live.remove(key));
        self.pending.retain(|key| live.remove(key));
        if !live.is_empty() {
            if self.hidden {
                self.selected = live.first().copied();
            }
            self.hidden = false;
            self.pending.extend(live);
        }
        if !self.selected.is_some_and(|k| self.pending.contains(&k)) {
            self.selected = self.pending.first().copied();
        }
    }

    fn current(&self) -> Option<Key> {
        self.selected.filter(|_| !self.hidden)
    }

    fn decide(&mut self, key: Key, allow: bool) -> Option<Control> {
        if self.current() != Some(key) {
            return None;
        }
        self.answered.insert(key);
        self.pending.retain(|k| *k != key);
        self.selected = self.pending.first().copied();
        Some(if allow {
            Control::Allow(key.1)
        } else {
            Control::Deny(key.1)
        })
    }
}

fn queue(cx: &App) -> Option<&Queue> {
    Some(&cx.try_global::<Shared>()?.0.read(cx).approvals)
}

fn details(key: Key, cx: &App) -> Option<(&Report, &terust_automation::ipc::Activity)> {
    let (_, report) = super::reports(cx).iter().find(|(peer, _)| *peer == key.0)?;
    let job = report.jobs.iter().find(|job| job.id == key.1)?;
    Some((report, job))
}

fn change(cx: &mut App, f: impl FnOnce(&mut Queue)) {
    if let Some(shared) = cx.try_global::<Shared>() {
        shared.0.clone().update(cx, |hub, cx| {
            f(&mut hub.approvals);
            cx.set_global(Changed);
        });
    }
}

pub(super) fn review(key: Key, cx: &mut App) {
    change(cx, |q| {
        if q.pending.contains(&key) {
            q.selected = Some(key);
            q.hidden = false;
        }
    });
}

pub(crate) fn badge(cx: &App) -> Option<Stateful<Div>> {
    let n = queue(cx)?.pending.len();
    if n == 0 {
        return None;
    }
    let p = palette();
    Some(
        row()
            .id("approval-badge")
            .debug_selector(|| "approval-badge".into())
            .flex_none()
            .h(px(28.))
            .px_2()
            .mr_2()
            .gap_1()
            .rounded_md()
            .bg(rgb(p.warning_bg))
            .text_color(rgb(p.warning))
            .text_size(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(icon("shield", 16., p.warning))
            .child(n.to_string())
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
            })
            .on_click(|_, _, cx| change(cx, |q| q.hidden = !q.hidden)),
    )
}

#[derive(Default)]
pub(crate) struct Overlay {
    position: Option<Point<Pixels>>,
    grab: Point<Pixels>,
    last: Option<Key>,
    unlock: Option<Task<()>>,
    scroll: ScrollHandle,
}

struct DragCard(EntityId);

impl Overlay {
    pub(crate) fn mount<T: 'static>(cx: &mut Context<T>) -> Entity<Self> {
        let mut count = queue(cx).map_or(0, |q| q.pending.len());
        // Do not repaint the workspace for every progress report.
        cx.observe_global::<Changed>(move |_, cx| {
            let next = queue(cx).map_or(0, |q| q.pending.len());
            if count != next {
                count = next;
                cx.notify();
            }
        })
        .detach();
        cx.new(|cx: &mut Context<Self>| {
            cx.observe_global::<Changed>(|s, cx| {
                if s.last.is_some() || queue(cx).and_then(Queue::current).is_some() {
                    cx.notify();
                }
            })
            .detach();
            Self::default()
        })
    }

    fn decision(&self, key: Key, allow: bool) -> Stateful<Div> {
        let (id, label) = if allow {
            ("approval-allow", "Allow Once")
        } else {
            ("approval-deny", "Deny")
        };
        button(id, label, allow)
            .when(self.unlock.is_some(), |b| {
                b.opacity(0.5).cursor(CursorStyle::Arrow)
            })
            .when(self.unlock.is_none(), |b| {
                b.on_click(move |event, _, cx| {
                    if !matches!(event, ClickEvent::Mouse(_)) || event.click_count() > 1 {
                        return;
                    }
                    let mut decision = None;
                    change(cx, |q| decision = q.decide(key, allow));
                    if let Some(action) = decision {
                        super::send(key.0, action, cx);
                    }
                })
            })
    }

    fn step(&self, key: Key, forward: bool) -> Stateful<Div> {
        let (id, glyph) = if forward {
            ("approval-next", "chevron-right")
        } else {
            ("approval-previous", "chevron-left")
        };
        row()
            .id(id)
            .debug_selector(move || id.into())
            .size(px(26.))
            .justify_center()
            .cursor_pointer()
            .rounded_md()
            .hover(|s| s.bg(rgb(palette().hover)))
            .child(icon(glyph, 14., palette().muted))
            .on_click(move |_, _, cx| {
                change(cx, |q| {
                    if let Some(i) = q.pending.iter().position(|k| *k == key) {
                        let n = q.pending.len();
                        q.selected = Some(q.pending[(i + if forward { 1 } else { n - 1 }) % n]);
                    }
                })
            })
    }
}

impl Render for Overlay {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some((q, key)) = queue(cx).and_then(|q| Some((q, q.current()?))) else {
            self.last = None;
            self.unlock = None;
            return Empty.into_any_element();
        };
        let n = q.pending.len();
        let index = q.pending.iter().position(|k| *k == key).unwrap();
        if self.last != Some(key) {
            self.scroll = ScrollHandle::new();
        }
        // A subsequent click on the same screen coordinates must not decide
        // the next request, including when the preceding request expired.
        if self.last.replace(key).is_some_and(|old| old != key) {
            self.unlock = Some(cx.spawn(async move |weak, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(450))
                    .await;
                let _ = weak.update(cx, |s, cx| {
                    s.unlock = None;
                    cx.notify();
                });
            }));
        }
        let Some((report, job)) = details(key, cx) else {
            return Empty.into_any_element();
        };
        let agent = visible(&report.label);
        let host = visible(&job.label);
        let Some(request) = job.approval.as_deref() else {
            return Empty.into_any_element();
        };
        let (reason, request) = explanation::render(request, job.approval_detail.as_ref());
        let remaining = job.approval_remaining_ms.map(|ms| {
            let secs = ms.div_ceil(1000);
            format!("{:02}:{:02}", secs / 60, secs % 60)
        });
        let p = palette();
        let viewport = w.viewport_size();
        let width = px(398.).min(viewport.width - px(24.));
        let position = self
            .position
            .unwrap_or_else(|| point(viewport.width - width - px(16.), px(65.)));
        let handle = row()
            .id("approval-grip")
            .debug_selector(|| "approval-grip".into())
            .h(px(42.))
            .flex_1()
            .gap_2()
            .cursor(CursorStyle::OpenHand)
            .child(icon("shield", 18., p.warning))
            .font_weight(FontWeight::SEMIBOLD)
            .child("Approval required")
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, _, _| {
                    s.grab = e.position;
                }),
            )
            .on_drag(DragCard(cx.entity_id()), |_, _, _, cx| cx.new(|_| Empty))
            .on_drag_move(cx.listener(move |s, e: &DragMoveEvent<DragCard>, _, cx| {
                if e.drag(cx).0 == cx.entity_id() {
                    let delta = e.event.position - s.grab;
                    s.position = Some(position + delta);
                    s.grab = e.event.position;
                    cx.notify();
                }
            }));
        let body = col()
            .id("approval-request")
            .debug_selector(|| "approval-request".into())
            .max_h((viewport.height - px(210.)).clamp(px(60.), px(280.)))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .pr_4()
            .gap_2()
            .child(
                div()
                    .w_full()
                    .flex_none()
                    .whitespace_normal()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("{agent}  →  {host}")),
            )
            .child(reason)
            .child(
                div()
                    .debug_selector(|| "approval-command".into())
                    .w_full()
                    .flex_none()
                    .rounded_md()
                    .p_3()
                    .bg(rgb(p.canvas))
                    .font_family(crate::terminal::themes::UI_MONO)
                    .whitespace_normal()
                    .child(request),
            );
        let card = col()
            .id(SharedString::from(format!("approval-{}-{}", key.0, key.1)))
            .debug_selector(|| "approval-card".into())
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
            })
            .w(width)
            .rounded(px(14.))
            .border_1()
            .border_color(rgb(p.edge))
            .shadow_lg()
            .bg(rgb(p.surface))
            .text_color(rgb(p.ink))
            .text_size(px(13.))
            .child(
                row()
                    .px_3()
                    .gap_2()
                    .border_b_1()
                    .border_color(rgb(p.line))
                    .child(handle)
                    .when_some(remaining, |r, time| {
                        r.child(icon("clock", 14., p.warning))
                            .child(div().text_color(rgb(p.warning)).child(time))
                    })
                    .child(
                        row()
                            .id("approval-hide")
                            .debug_selector(|| "approval-hide".into())
                            .size(px(26.))
                            .justify_center()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(move |s| s.bg(rgb(p.hover)))
                            .child(icon("close", 16., p.muted))
                            .on_click(|_, _, cx| change(cx, |q| q.hidden = true)),
                    ),
            )
            .child(
                col()
                    .p_3()
                    .gap_3()
                    // A block places the absolute scrollbar after the body. Flex
                    // anchors its track to the same origin as the scroll viewport.
                    .child(col().relative().child(body).child(
                        Scrollbar::vertical(&self.scroll).scrollbar_show(ScrollbarShow::Always),
                    ))
                    .child(
                        row()
                            .gap_2()
                            .child(row().flex_1().text_color(rgb(p.muted)).when(n > 1, |r| {
                                r.child(self.step(key, false))
                                    .child(format!("{} of {n}", index + 1))
                                    .child(self.step(key, true))
                            }))
                            .child(self.decision(key, false))
                            .child(self.decision(key, true)),
                    ),
            );
        deferred(
            anchored()
                .position(position)
                .snap_to_window_with_margin(px(10.))
                .child(card),
        )
        .with_priority(3)
        .into_any_element()
    }
}
