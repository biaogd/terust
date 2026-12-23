use super::{SessionAction, State, Terminal};
use crate::theme::palette;
use crate::{icons::icon, ui::*};
use gpui::{prelude::*, *};
use gpui_component::{
    Icon, Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputState},
    scroll::{Scrollbar, ScrollbarShow},
};
use terust_session::{AuthPrompt, SecretKind, TrustDecision};

const CONN_BLUE: u32 = 0x2688f4;
const CONN_BLUE_HOVER: u32 = 0x1b7ae4;

pub(super) struct PromptField {
    pub(super) input: Entity<InputState>,
    pub(super) revealed: bool,
}

impl PromptField {
    pub(super) fn new(input: Entity<InputState>) -> Self {
        Self {
            input,
            revealed: false,
        }
    }

    pub(super) fn toggle(&mut self, w: &mut Window, cx: &mut Context<Terminal>) {
        self.revealed = !self.revealed;
        self.input
            .update(cx, |input, cx| input.set_masked(!self.revealed, w, cx));
        cx.notify();
    }

    pub(super) fn secret_input(
        &self,
        cx: &Context<Terminal>,
        toggle: impl Fn(&mut Terminal, &mut Window, &mut Context<Terminal>) + 'static,
    ) -> Input {
        let glyph = if self.revealed { "eye" } else { "eye-off" };
        Input::new(&self.input).suffix(
            div()
                .id(("auth-secret-visibility", self.input.entity_id()))
                .debug_selector(|| "auth-secret-visibility".into())
                .child(
                    Button::new("secret-visibility")
                        .ghost()
                        .xsmall()
                        .tooltip("Toggle visibility")
                        .icon(Icon::empty().path(glyph))
                        .on_click(cx.listener(move |terminal, _, w, cx| toggle(terminal, w, cx))),
                ),
        )
    }
}

impl Terminal {
    pub(crate) fn for_forwarding(mut self, host: String) -> Self {
        self.forwarding = true;
        self.title = host;
        self
    }

    pub(crate) fn for_files(mut self, destination: String) -> Self {
        self.file_destination = Some(destination);
        self
    }

    pub(super) fn connection_panel(&self, cx: &Context<Self>) -> Div {
        let is_files = self.file_destination.is_some();
        let closed = matches!(self.state, State::Closed(_));
        let heading = self
            .file_destination
            .as_deref()
            .unwrap_or(self.title.as_str())
            .to_owned();
        let view_id = if is_files {
            "sftp-connection-view"
        } else {
            "ssh-connection-view"
        };
        col()
            .size_full()
            .bg(rgb(palette().canvas))
            .text_color(rgb(palette().ink))
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::prompt_key))
            .child(
                col()
                    .id(view_id)
                    .debug_selector(move || view_id.into())
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .items_center()
                    .px_4()
                    .when(self.forwarding, |s| s.px(px(12.)))
                    .child(
                        col()
                            .w_full()
                            .max_w(px(460.))
                            .pt(px(52.))
                            .when(self.forwarding, |s| s.pt(px(31.)))
                            .pb_6()
                            .gap_4()
                            .child(
                                row()
                                    .gap_3()
                                    .when(self.forwarding, |s| s.px_2())
                                    .child(
                                        row()
                                            .size(px(38.))
                                            .flex_none()
                                            .justify_center()
                                            .rounded(px(9.))
                                            .bg(rgb(0x164775))
                                            .child(icon("server", 20., 0xffffff)),
                                    )
                                    .child(
                                        col()
                                            .flex_1()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .truncate()
                                                    .text_size(px(15.))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(rgb(palette().ink))
                                                    .child(heading),
                                            )
                                            .child(
                                                div()
                                                    .truncate()
                                                    .text_color(rgb(palette().muted))
                                                    .text_size(px(12.))
                                                    .child(format!(
                                                        "{} {}",
                                                        self.kind.label(),
                                                        self.endpoint
                                                    )),
                                            ),
                                    )
                                    .child(if closed && !is_files {
                                        self.copy_logs_button(cx)
                                    } else {
                                        self.connection_logs_button(cx)
                                    }),
                            )
                            .child(connection_stepper(
                                self.connection_stage,
                                closed,
                                self.forwarding,
                            ))
                            .when(self.show_logs && !closed, |body| {
                                body.child(self.connection_log_box())
                            })
                            .map(|body| {
                                if let Some(prompt) = &self.prompt {
                                    body.child(self.prompt_panel(prompt, cx))
                                } else if closed {
                                    body.child(self.connection_failed_panel(is_files, cx))
                                } else {
                                    body.child(
                                        col()
                                            .gap_3()
                                            .child(
                                                div()
                                                    .text_size(px(13.))
                                                    .text_color(rgb(palette().muted))
                                                    .child(self.status()),
                                            )
                                            .child(
                                                row().gap_2().child(
                                                    self.light_button(
                                                        if is_files {
                                                            "close-file-connection"
                                                        } else {
                                                            "close-connecting"
                                                        },
                                                        "Close",
                                                        false,
                                                    )
                                                    .on_click(cx.listener(|_, _, _, cx| {
                                                        cx.emit(SessionAction::Close)
                                                    })),
                                                ),
                                            ),
                                    )
                                }
                            }),
                    ),
            )
    }

    fn connection_log_box(&self) -> Div {
        let closed = matches!(self.state, State::Closed(_));
        let (id, height) = if closed {
            ("connection-failed-log", 230.)
        } else {
            ("connection-logs-box", 180.)
        };
        let scroll = self.log_scroll.clone();
        let offset_y = scroll.offset().y;
        col()
            .relative()
            .w_full()
            .min_w_0()
            .flex_none()
            .rounded_md()
            .when(closed, |d| d.rounded_lg())
            .border_1()
            .border_color(rgb(palette().edge))
            .bg(rgb(palette().card))
            .child(
                div()
                    .id(id)
                    .debug_selector(move || id.into())
                    .flex()
                    .items_start()
                    .w_full()
                    .max_h(px(height))
                    .overflow_scroll()
                    .track_scroll(&scroll)
                    .on_scroll_wheel(move |event, window, cx| {
                        // Let the page scroll only once the log reaches a vertical edge.
                        let delta = event.delta.pixel_delta(window.line_height());
                        if delta.x.abs() > delta.y.abs()
                            || (delta.y < px(0.) && offset_y > -scroll.max_offset().height)
                            || (delta.y > px(0.) && offset_y < px(0.))
                        {
                            cx.stop_propagation();
                        }
                    })
                    .pl_3()
                    .pt_3()
                    .pr_4()
                    .pb_4()
                    .child(
                        div()
                            .debug_selector(|| "connection-log-text".into())
                            .flex_none()
                            .whitespace_nowrap()
                            .font_family(crate::terminal::themes::UI_MONO)
                            .text_size(px(12.))
                            .text_color(rgb(palette().ink))
                            .child(self.log_text()),
                    ),
            )
            .child(Scrollbar::new(&self.log_scroll).scrollbar_show(ScrollbarShow::Always))
    }

    fn connection_failed_panel(&self, is_files: bool, cx: &Context<Self>) -> Div {
        let close_id = if is_files {
            "close-file-connection"
        } else {
            "close-failure"
        };
        let retry_id = if is_files {
            "retry-file-connection"
        } else {
            "reconnect"
        };
        col()
            .gap_3()
            .child(
                div()
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(palette().error))
                    .child("Connection failed"),
            )
            .child(self.connection_log_box())
            .child(
                row()
                    .pt_1()
                    .gap_2()
                    .child(
                        self.light_button(close_id, "Close", false)
                            .focusable()
                            .tab_stop(true)
                            .focus(|s| s.border_color(rgb(CONN_BLUE)))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(SessionAction::Close)))
                            .on_key_down(cx.listener(|_, event: &KeyDownEvent, w, cx| {
                                if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                                    w.prevent_default();
                                    cx.stop_propagation();
                                    cx.emit(SessionAction::Close);
                                }
                            })),
                    )
                    .when(!is_files && self.can_edit_host, |actions| {
                        actions.child(
                            self.light_button("edit-host", "Edit host", false)
                                .focusable()
                                .tab_stop(true)
                                .focus(|s| s.border_color(rgb(CONN_BLUE)))
                                .on_click(
                                    cx.listener(|_, _, _, cx| cx.emit(SessionAction::EditHost)),
                                )
                                .on_key_down(cx.listener(|_, event: &KeyDownEvent, w, cx| {
                                    if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                                        w.prevent_default();
                                        cx.stop_propagation();
                                        cx.emit(SessionAction::EditHost);
                                    }
                                })),
                        )
                    })
                    .child(div().flex_1())
                    .child(
                        self.light_button(retry_id, "Start over", true)
                            .focusable()
                            .tab_stop(true)
                            .focus(|s| s.border_color(rgb(palette().ink)))
                            .on_click(cx.listener(|t, _, _, cx| t.start_over(cx)))
                            .on_key_down(cx.listener(|t, event: &KeyDownEvent, w, cx| {
                                if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                                    w.prevent_default();
                                    cx.stop_propagation();
                                    t.start_over(cx);
                                }
                            })),
                    ),
            )
    }

    fn connection_logs_button(&self, cx: &Context<Self>) -> Stateful<Div> {
        self.light_button(
            "trust-logs",
            if self.show_logs {
                "Hide logs"
            } else {
                "Show logs"
            },
            false,
        )
        .on_click(cx.listener(|t, _, _, cx| {
            t.show_logs = !t.show_logs;
            cx.notify();
        }))
    }

    fn copy_logs_button(&self, cx: &Context<Self>) -> Stateful<Div> {
        self.light_button("copy-logs", "Copy logs", false)
            .on_click(cx.listener(|t, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(t.log_text()));
            }))
    }

    pub(super) fn light_button(
        &self,
        id: &'static str,
        label: &'static str,
        primary: bool,
    ) -> Stateful<Div> {
        let button = if primary {
            colored_button(id, label, CONN_BLUE, 0xffffff, CONN_BLUE_HOVER)
        } else {
            colored_button(
                id,
                label,
                palette().control,
                palette().ink,
                palette().selected,
            )
        };
        button.when(self.forwarding, |s| s.h(px(24.)).px(px(9.)).flex_none())
    }

    pub(super) fn prompt_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.prompt.is_none() || event.keystroke.modifiers != Modifiers::default() {
            return;
        }
        match event.keystroke.key.as_str() {
            "escape" if !matches!(self.prompt, Some(AuthPrompt::Challenge(..))) => {
                self.answer(TrustDecision::Reject, w, cx);
            }
            "enter" | "space" if self.accept_prompt.is_focused(w) => {
                self.answer(TrustDecision::Once, w, cx);
            }
            "enter" | "space" if self.save_prompt.is_focused(w) => {
                self.answer(TrustDecision::Save, w, cx);
            }
            "enter" | "space" if self.cancel_prompt.is_focused(w) => self.close_prompt(w, cx),
            _ => return,
        }
        w.prevent_default();
        cx.stop_propagation();
    }

    pub(super) fn prompt_panel(&self, prompt: &AuthPrompt, cx: &Context<Self>) -> Div {
        let trust = matches!(prompt, AuthPrompt::Trust(..));
        let can_save_password = self.jump_host.is_none()
            && self.can_save_password
            && matches!(prompt, AuthPrompt::Secret(SecretKind::Password, _));
        let panel = col()
            .w_full()
            .gap_3()
            .when_some(self.jump_host.as_ref(), |panel, host| {
                panel.child(div().text_sm().child(format!("Host Chaining · {host}")))
            })
            .when(self.forwarding && trust, |s| s.pt(px(11.)).gap(px(24.)));
        let panel = match prompt {
            AuthPrompt::Username(_) => panel
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(palette().ink))
                        .child("SSH username"),
                )
                .child(
                    div()
                        .rounded_md()
                        .bg(rgb(palette().card))
                        .child(Input::new(&self.password.input)),
                ),
            AuthPrompt::Trust(details, _) => panel
                .child(
                    div()
                        .text_size(px(17.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(palette().ink))
                        .child("Are you sure you want to connect?"),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(rgb(palette().ink))
                        .child(format!(
                            "The authenticity of host {} can't be established.",
                            details.endpoint
                        )),
                )
                .when(self.forwarding, |s| {
                    let (scheme, value) = details
                        .fingerprint
                        .split_once(':')
                        .unwrap_or(("", &details.fingerprint));
                    let algorithm = details.algorithm.trim_start_matches("ssh-").to_uppercase();
                    s.child(div().child(format!("{algorithm} fingerprint is {scheme}:")))
                        .child(div().child(value.to_owned()))
                })
                .when(!self.forwarding, |s| {
                    s.child(
                        col()
                            .p_3()
                            .gap_1()
                            .rounded_lg()
                            .border_1()
                            .border_color(rgb(palette().edge))
                            .bg(rgb(palette().card))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(rgb(palette().muted))
                                    .child(format!("{} key fingerprint", details.algorithm)),
                            )
                            .child(
                                div()
                                    .font_family(crate::terminal::themes::UI_MONO)
                                    .text_size(px(12.))
                                    .text_color(rgb(palette().ink))
                                    .child(details.fingerprint.clone()),
                            ),
                    )
                })
                .when_some(details.previous_fingerprint.as_ref(), |panel, previous| {
                    panel.child(
                        div()
                            .p_2()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(palette().error_edge))
                            .bg(rgb(palette().error_bg))
                            .text_size(px(12.))
                            .text_color(rgb(palette().error))
                            .child(format!(
                                "Host key changed. Previously trusted fingerprint: {previous}"
                            )),
                    )
                })
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(rgb(palette().muted))
                        .child("Do you want to add it to the list of known hosts?"),
                ),
            AuthPrompt::Secret(title, _) => panel
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(palette().ink))
                        .child(match title {
                            SecretKind::Password => "SSH password",
                            SecretKind::KeyPassphrase => "Private key passphrase",
                        }),
                )
                .child(div().rounded_md().bg(rgb(palette().card)).child(
                    self.password.secret_input(cx, |terminal, w, cx| {
                        if matches!(terminal.prompt, Some(AuthPrompt::Secret(..))) {
                            terminal.password.toggle(w, cx);
                        }
                    }),
                )),
            AuthPrompt::Challenge(details, _) => {
                panel.children(self.challenge.as_ref().map(|form| form.render(details, cx)))
            }
        };
        panel
            .child(
                row()
                    .pt_1()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        self.light_button("reject", "Close", false)
                            .track_focus(&self.cancel_prompt)
                            .tab_index(0)
                            .focus(|s| s.border_color(rgb(CONN_BLUE)))
                            .on_click(cx.listener(|t, _, w, cx| t.close_prompt(w, cx))),
                    )
                    .child(div().flex_1())
                    .when(can_save_password, |bar| {
                        bar.child(
                            row()
                                .rounded_md()
                                .overflow_hidden()
                                .bg(rgb(CONN_BLUE))
                                .child(
                                    self.answer_button(
                                        "accept",
                                        "Continue",
                                        true,
                                        TrustDecision::Once,
                                        cx,
                                    )
                                    .rounded_none(),
                                )
                                .child(div().w(px(1.)).h(px(20.)).bg(rgb(0x5aa6f7)))
                                .child(
                                    colored_button(
                                        "password-options",
                                        "▾",
                                        CONN_BLUE,
                                        0xffffff,
                                        CONN_BLUE_HOVER,
                                    )
                                    .rounded_none()
                                    .px_2()
                                    .on_click(cx.listener(
                                        |t, _, _, cx| {
                                            t.password_options = !t.password_options;
                                            cx.notify();
                                        },
                                    )),
                                ),
                        )
                    })
                    .when(!can_save_password, |bar| {
                        bar.child(self.answer_button(
                            "accept",
                            "Continue",
                            !trust,
                            TrustDecision::Once,
                            cx,
                        ))
                    })
                    .when(trust, |bar| {
                        bar.child(self.answer_button(
                            "trust-save",
                            "Add and continue",
                            true,
                            TrustDecision::Save,
                            cx,
                        ))
                    }),
            )
            .when(can_save_password && self.password_options, |panel| {
                panel.child(
                    row().justify_end().child(
                        div()
                            .p_1()
                            .rounded_lg()
                            .border_1()
                            .border_color(rgb(palette().edge))
                            .bg(rgb(palette().card))
                            .child(
                                self.answer_button(
                                    "password-save",
                                    "Continue & Save",
                                    false,
                                    TrustDecision::Save,
                                    cx,
                                )
                                .bg(rgb(palette().card)),
                            ),
                    ),
                )
            })
    }

    fn answer_button(
        &self,
        id: &'static str,
        label: &'static str,
        primary: bool,
        decision: TrustDecision,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let focus = match decision {
            TrustDecision::Reject => &self.cancel_prompt,
            TrustDecision::Once => &self.accept_prompt,
            TrustDecision::Save => &self.save_prompt,
        };
        self.light_button(id, label, primary)
            .track_focus(focus)
            .tab_index(0)
            .focus(|s| s.border_color(rgb(if primary { palette().ink } else { CONN_BLUE })))
            .on_click(cx.listener(move |t, _, w, cx| t.answer(decision, w, cx)))
    }
}

fn connection_stepper(stage: usize, failed: bool, forwarding: bool) -> Div {
    let steps: &[&str] = if forwarding {
        &["plug", "shield", "terminal"]
    } else {
        &["plug", "shield", "key", "terminal"]
    };
    let stage = stage.min(steps.len() - 1);
    let mut bar = row().w_full().items_center().py_1();
    if forwarding {
        bar = bar.px_2().py(px(10.));
    }
    for (index, glyph) in steps.iter().enumerate() {
        let reached = index <= stage;
        let circle_bg = if failed && index == stage {
            palette().error
        } else if reached {
            CONN_BLUE
        } else {
            palette().control
        };
        let glyph_color = if reached { 0xffffff } else { palette().muted };
        bar = bar.child(
            row()
                .size(px(if forwarding { 24. } else { 28. }))
                .flex_none()
                .justify_center()
                .rounded_full()
                .bg(rgb(circle_bg))
                .child(icon(glyph, 14., glyph_color)),
        );
        if index + 1 < steps.len() {
            let line_color = if index < stage {
                CONN_BLUE
            } else {
                palette().separator
            };
            bar = bar.child(div().flex_1().h(px(2.)).bg(rgb(line_color)));
        }
    }
    bar
}
