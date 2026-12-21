use super::{HostsPage, style::*};
use crate::theme::palette;
use crate::{
    icons::icon,
    ui::{col, row},
};
use gpui::{prelude::*, *};
use terust_model::{Host, KeyId, KnownHost};

actions!(host_confirmation, [SwitchButton]);

pub(super) fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("tab", SwitchButton, Some("HostConfirmation")),
        KeyBinding::new("shift-tab", SwitchButton, Some("HostConfirmation")),
    ]);
}

pub(super) enum Confirmation {
    Remove(Vec<Host>),
    RemoveGroup { group: String, hosts: Vec<Host> },
    Discard,
    StaleHost,
    DiscardKey,
    Forward(Option<i64>),
    Forget(Vec<KnownHost>),
    Team,
    RemoveKey(KeyId),
}

pub(super) struct Dialog {
    purpose: Confirmation,
    focus: FocusHandle,
    close: FocusHandle,
    accept: FocusHandle,
}

impl HostsPage {
    pub(super) fn confirm(
        &mut self,
        purpose: Confirmation,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dialog = Dialog {
            purpose,
            focus: cx.focus_handle(),
            close: cx.focus_handle(),
            accept: cx.focus_handle(),
        };
        match dialog.purpose {
            Confirmation::Remove(_)
            | Confirmation::RemoveGroup { .. }
            | Confirmation::Team
            | Confirmation::StaleHost => dialog.focus.focus(w),
            Confirmation::Discard | Confirmation::DiscardKey => dialog.accept.focus(w),
            Confirmation::Forget(_) => dialog.accept.focus(w),
            Confirmation::RemoveKey(_) | Confirmation::Forward(_) => dialog.accept.focus(w),
        }
        self.dialog = Some(dialog);
        cx.notify();
    }

    fn finish_confirmation(&mut self, accept: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        match (dialog.purpose, accept) {
            (Confirmation::Remove(targets), true) => {
                let ids: Vec<_> = targets.iter().map(|host| host.id).collect();
                match self
                    .vault
                    .remove_reviewed_hosts(&targets)
                    .and_then(|()| self.vault.hosts())
                {
                    Ok(hosts) => {
                        if self
                            .editor
                            .as_ref()
                            .and_then(|e| e.id)
                            .is_some_and(|id| ids.contains(&id))
                        {
                            self.editor = None;
                        }
                        self.hosts = hosts;
                        if let Some(forwarding) = &self.forwarding {
                            forwarding.update(cx, |page, cx| page.load(cx));
                        }
                        let result = self.tags.reload(&self.vault);
                        self.select(None);
                        self.error = result.err().map(|error| error.to_string());
                    }
                    Err(error) => self.report_error(error.to_string(), cx),
                }
                self.results_focus.focus(w);
            }
            (Confirmation::Remove(_), false) => {
                if let Some(editor) = &self.editor {
                    editor.focus.focus(w);
                } else {
                    self.results_focus.focus(w);
                }
            }
            (Confirmation::RemoveGroup { group, .. }, true) => {
                self.remove_group_confirmed(&group, w, cx);
                return;
            }
            (Confirmation::RemoveGroup { .. }, false) => self.results_focus.focus(w),
            (Confirmation::StaleHost, true) => {
                self.editor = None;
                self.refresh_library(cx);
                self.close_editor(w, cx);
            }
            (Confirmation::Discard, true) => {
                self.editor = None;
                self.close_editor(w, cx);
            }
            (Confirmation::Discard | Confirmation::StaleHost, false) => {
                if let Some(editor) = &self.editor {
                    editor.focus.focus(w);
                }
            }
            (Confirmation::DiscardKey, true) => self.dismiss_key_drawer(w, cx),
            (Confirmation::DiscardKey, false) => {
                if let Some(editor) = &self.editor {
                    editor.focus.focus(w);
                } else {
                    self.results_focus.focus(w);
                }
            }
            (Confirmation::Team, _) => self.results_focus.focus(w),
            (Confirmation::Forget(entries), accept) => {
                if accept {
                    self.error = self
                        .vault
                        .forget_known_hosts(&entries)
                        .err()
                        .map(|e| e.to_string());
                    self.reload_known_hosts(cx);
                    if self.error.is_none() {
                        cx.set_global(super::known_hosts::Changed);
                    }
                }
                self.results_focus.focus(w);
            }
            (Confirmation::RemoveKey(id), accept) => self.finish_key_removal(id, accept, w, cx),
            (Confirmation::Forward(id), accept) => {
                if let Some(page) = &self.forwarding {
                    page.update(cx, |page, cx| page.confirmed(id, accept, w, cx));
                }
            }
        }
        cx.notify();
    }
}

fn host_preview(host: &Host) -> Div {
    let protocol = super::library::host_subtitle(host);
    let badge = row()
        .size(px(40.))
        .rounded_lg()
        .bg(rgb(palette().badge))
        .justify_center()
        .child(icon("server", 24., 0xffffff));
    row()
        .bg(rgb(palette().hover))
        .rounded_xl()
        .h(px(60.))
        .px_2()
        .gap_3()
        .child(badge)
        .child(
            col()
                .flex_1()
                .min_w_0()
                .child(div().truncate().child(host.profile.label.clone()))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(palette().muted))
                        .child(protocol),
                ),
        )
}

fn group_preview(name: &str, host_count: usize) -> Div {
    let badge = row()
        .size(px(40.))
        .rounded_lg()
        .bg(rgb(palette().badge))
        .justify_center()
        .child(icon("groups", 22., 0xffffff));
    let subtitle = if host_count == 1 {
        String::from("1 Host")
    } else {
        format!("{host_count} Hosts")
    };
    row()
        .bg(rgb(palette().hover))
        .rounded_xl()
        .h(px(60.))
        .px_2()
        .gap_3()
        .child(badge)
        .child(
            col()
                .flex_1()
                .min_w_0()
                .child(div().truncate().child(name.to_owned()))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(palette().muted))
                        .child(subtitle),
                ),
        )
}

impl Dialog {
    pub(super) fn render(
        &self,
        w: &Window,
        cx: &mut Context<HostsPage>,
    ) -> impl IntoElement + use<> {
        let remove_message;
        let team = matches!(self.purpose, Confirmation::Team);
        let (title, message, button) = match self.purpose {
            Confirmation::Team => ("Set up your team vault", "", "Set up"),
            Confirmation::Remove(ref targets) if targets.len() > 1 => (
                "Remove hosts",
                "You are going to remove these hosts:",
                "Remove",
            ),
            Confirmation::Remove(_) => (
                "Remove a host",
                "You are going to remove this host:",
                "Remove",
            ),
            Confirmation::RemoveGroup { .. } => (
                "Remove a group",
                "You are going to remove this group:",
                "Remove",
            ),
            Confirmation::Forward(Some(_)) => (
                "Remove Port Forwarding rule",
                "Are you sure you want to delete 1 rule?",
                "Remove",
            ),
            Confirmation::StaleHost => (
                "Host changed or was removed",
                "Your edits could not be saved. Discard this draft and reload Hosts?",
                "Discard changes",
            ),
            Confirmation::Discard | Confirmation::DiscardKey | Confirmation::Forward(None) => (
                "Do you want to discard changes?",
                "Not all required fields are filled. Do you want to finish editing and discard all changes?",
                "Discard changes",
            ),
            Confirmation::Forget(ref entries) if entries.len() > 1 => {
                remove_message = format!(
                    "Are you sure you want to remove {} known hosts?",
                    entries.len()
                );
                ("Remove known host", remove_message.as_str(), "Remove")
            }
            Confirmation::Forget(_) => (
                "Remove known host",
                "Are you sure you want to remove 1 known host?",
                "Remove",
            ),
            Confirmation::RemoveKey(_) => (
                "Remove key",
                "Are you sure you want to delete 1 key?",
                "Remove",
            ),
        };
        let group_target = match &self.purpose {
            Confirmation::RemoveGroup { group, hosts } => Some((group.as_str(), hosts.len())),
            _ => None,
        };
        let previews = match &self.purpose {
            Confirmation::Remove(targets) => targets.as_slice(),
            Confirmation::RemoveGroup { hosts, .. } => hosts.as_slice(),
            _ => &[],
        };
        let hosts_heading =
            (group_target.is_some() && !previews.is_empty()).then_some(if previews.len() == 1 {
                "And this host:"
            } else {
                "And these hosts:"
            });
        let close = self.close.clone();
        let accept = self.accept.clone();
        let panel = col()
            .w(px(500.))
            .max_w_full()
            .rounded(px(20.))
            .overflow_hidden()
            .bg(rgb(palette().card))
            .child(
                row()
                    .h(px(76.))
                    .rounded_tl(px(20.))
                    .rounded_tr(px(20.))
                    .px(px(28.))
                    .bg(rgb(0x292a3e))
                    .text_color(rgb(0xffffff))
                    .justify_between()
                    .text_size(px(16.))
                    .child(title)
                    .child(
                        action("dismiss-confirmation", "×")
                            .text_size(px(22.))
                            .track_focus(&close)
                            .focus(|s| s.border_1().border_color(rgb(0xffffff)))
                            .on_click(
                                cx.listener(|s, _, w, cx| s.finish_confirmation(false, w, cx)),
                            ),
                    ),
            )
            .child(
                col()
                    .px(px(30.))
                    .pt(px(26.))
                    .pb(px(if matches!(self.purpose, Confirmation::Forget(_)) {
                        30.
                    } else {
                        20.
                    }))
                    .gap(px(if matches!(self.purpose, Confirmation::Forget(_)) {
                        6.
                    } else {
                        16.
                    }))
                    .child(message.to_owned())
                    .when_some(group_target, |s, (name, count)| {
                        s.child(group_preview(name, count))
                    })
                    .when_some(hosts_heading, |s, heading| s.child(heading))
                    .when(!previews.is_empty(), |s| {
                        s.child(
                            col()
                                .id("remove-host-previews")
                                .debug_selector(|| "remove-host-previews".into())
                                .max_h(w.viewport_size().height * 0.45)
                                .overflow_y_scroll()
                                .gap(px(12.))
                                .children(previews.iter().map(host_preview)),
                        )
                    })
                    .child(
                        row().justify_end().mt(px(14.)).child(
                            action("accept-confirmation", button)
                                .track_focus(&accept)
                                .h(px(36.))
                                .px_4()
                                .rounded_lg()
                                .text_color(rgb(0xffffff))
                                .bg(rgb(0xf36067))
                                .on_click(
                                    cx.listener(|s, _, w, cx| s.finish_confirmation(true, w, cx)),
                                ),
                        ),
                    ),
            );
        let panel = if team {
            col()
                .w(px(700.))
                .max_w_full()
                .rounded(px(18.))
                .bg(rgb(palette().surface))
                .child(
                    col()
                        .h(px(430.))
                        .max_h(w.viewport_size().height * 0.7)
                        .items_center()
                        .justify_center()
                        .text_center()
                        .gap(px(10.))
                        .child(
                            row()
                                .size(px(60.))
                                .rounded(px(16.))
                                .bg(rgb(palette().control))
                                .justify_center()
                                .child(icon("vault-solid", 24., palette().ink)),
                        )
                        .child(
                            div()
                                .mt_4()
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(24.))
                                .child(title),
                        )
                        .child(
                            div()
                                .text_color(rgb(palette().muted))
                                .child("Team vaults aren’t available in this version of Terust."),
                        ),
                )
                .child(
                    row()
                        .h(px(74.))
                        .px_3()
                        .justify_between()
                        .border_t_1()
                        .border_color(rgb(palette().line))
                        .child(
                            action("cancel-team", "Cancel")
                                .track_focus(&close)
                                .on_click(
                                    cx.listener(|s, _, w, cx| s.finish_confirmation(false, w, cx)),
                                ),
                        )
                        .child(
                            row()
                                .h(px(36.))
                                .rounded(px(10.))
                                .px_4()
                                .bg(rgb(palette().control))
                                .text_color(rgb(palette().disabled))
                                .child(button),
                        ),
                )
        } else {
            panel
        };
        let backdrop = div()
            .id("host-confirmation")
            .debug_selector(|| "host-confirmation".into())
            .w(w.viewport_size().width)
            .h(w.viewport_size().height)
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x14152d80))
            .text_color(rgb(palette().ink))
            .track_focus(&self.focus)
            .key_context("HostConfirmation")
            .on_action(cx.listener({
                let close = close.clone();
                let accept = accept.clone();
                move |_, _: &SwitchButton, w, _| {
                    if !team && close.is_focused(w) {
                        accept.focus(w);
                    } else {
                        close.focus(w);
                    }
                }
            }))
            .on_key_down(cx.listener(move |s, key: &KeyDownEvent, w, cx| {
                match key.keystroke.key.as_str() {
                    "escape" if !team => s.finish_confirmation(false, w, cx),
                    "enter" | "space" if accept.is_focused(w) => s.finish_confirmation(true, w, cx),
                    "enter" | "space" if close.is_focused(w) => s.finish_confirmation(false, w, cx),
                    _ => {}
                }
                cx.stop_propagation();
            }))
            .child(panel);
        deferred(anchored().position(point(px(0.), px(0.))).child(backdrop)).with_priority(2)
    }
}
