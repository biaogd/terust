use super::{HostsPage, editor::Editor, style::*};
use crate::theme::palette;
use crate::{
    icons::icon,
    ui::{col, row},
};
use gpui::{prelude::*, *};
use gpui_component::{
    ActiveTheme,
    button::{Button, ButtonVariants},
    input::{Escape as InputEscape, InputEvent, InputState},
    menu::{DropdownMenu, PopupMenuItem},
};
use std::{collections::BTreeSet, path::Path};
use terust_model::{Authentication, KeyEntry};

#[derive(Copy, Clone, PartialEq, Eq)]
pub(super) enum Kind {
    Password,
    Key,
    Certificate,
    Fido,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Password => "Password",
            Self::Key => "Key",
            Self::Certificate => "Certificate",
            Self::Fido => "FIDO2",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::Key => "key",
            Self::Certificate => "certificate",
            Self::Fido => "fido2",
        }
    }
}

fn local_path(query: &str) -> bool {
    !query.chars().any(char::is_control)
        && (Path::new(query).is_absolute() || query.starts_with("~/"))
}

pub(super) fn subscribe(query: &Entity<InputState>, w: &mut Window, cx: &mut Context<HostsPage>) {
    cx.subscribe_in(query, w, |page, field, event, w, cx| {
        let Some(editor) = &mut page.editor else {
            return;
        };
        if editor.query != *field {
            return;
        }
        match event {
            InputEvent::PressEnter { .. } if editor.credential == Some(Kind::Key) => {
                let path = field.read(cx).value();
                let path = path.trim_end_matches(['\r', '\n']);
                if local_path(path) {
                    page.attach_key(
                        Authentication::PrivateKey {
                            path: path.to_owned(),
                        },
                        w,
                        cx,
                    );
                }
            }
            InputEvent::Change => cx.notify(),
            _ => {}
        }
    })
    .detach();
}

impl HostsPage {
    fn pick_credential(&mut self, kind: Kind, w: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        if kind == Kind::Password {
            editor.show_password = true;
            editor.credential = None;
            editor.password.focus_handle(cx).focus(w);
            cx.notify();
            return;
        }
        editor.credential = Some(kind);
        editor.query.update(cx, |s, cx| {
            s.set_placeholder(kind.label(), w, cx);
            s.set_value("", w, cx);
            s.focus_handle(cx).focus(w);
        });
        cx.notify();
    }

    fn close_credential_picker(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        editor.credential = None;
        editor.query.update(cx, |q, cx| q.set_value("", w, cx));
        editor.focus.focus(w);
        cx.notify();
    }

    pub(super) fn attach_key(
        &mut self,
        authentication: Authentication,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        if authentication == Authentication::Password {
            editor.show_password = true;
        } else if editor.password.read(cx).value().is_empty() {
            editor.show_password = false;
        }
        editor.authentication = authentication;
        editor.credential = None;
        editor.focus.focus(w);
        if editor.id.is_some() && !editor.address_missing(cx) {
            self.error = self.persist(cx).err().map(|e| e.to_string());
        }
        cx.notify();
    }
}

impl Editor {
    pub(super) fn login_fields(&self, telnet: bool, cx: &mut Context<HostsPage>) -> Div {
        let (user, password, revealed, user_id, password_id, eye_id, show_password) = if telnet {
            (
                &self.telnet.user,
                &self.telnet.password,
                self.telnet.revealed,
                "telnet-user",
                "telnet-password",
                "telnet-eye",
                true,
            )
        } else {
            (
                &self.user,
                &self.password,
                self.reveal_password,
                "host-user",
                "host-password",
                "show-password",
                self.show_password,
            )
        };
        col()
            .w_full()
            .gap_2()
            .border_t_1()
            .border_color(rgb(palette().line))
            .pt_3()
            .child(heading("Credentials"))
            .child(
                col()
                    .w_full()
                    .id(user_id)
                    .debug_selector(|| user_id.into())
                    .child(details_input(user).prefix(icon("user", 14., palette().muted))),
            )
            .when(show_password, |fields| {
                fields.child(
                    col()
                        .w_full()
                        .id(password_id)
                        .debug_selector(|| password_id.into())
                        .child(
                            details_input(password)
                                .prefix(icon("password", 14., palette().muted))
                                .suffix(
                                    action(eye_id, "")
                                        .child(icon(
                                            if revealed { "eye" } else { "eye-off" },
                                            15.,
                                            palette().muted,
                                        ))
                                        .on_click(cx.listener(move |s, _, w, cx| {
                                            cx.stop_propagation();
                                            if let Some(e) = &mut s.editor {
                                                let (visible, input) = if telnet {
                                                    (&mut e.telnet.revealed, &e.telnet.password)
                                                } else {
                                                    (&mut e.reveal_password, &e.password)
                                                };
                                                *visible = !*visible;
                                                input.update(cx, |p, cx| {
                                                    p.set_masked(!*visible, w, cx)
                                                });
                                                cx.notify();
                                            }
                                        })),
                                ),
                        ),
                )
            })
    }

    pub(super) fn credentials(
        &self,
        hosts: &[terust_model::Host],
        keys: &[KeyEntry],
        cx: &mut Context<HostsPage>,
    ) -> Div {
        let choices: Vec<_> = [Kind::Password, Kind::Key, Kind::Certificate, Kind::Fido]
            .into_iter()
            .filter(|k| {
                Some(*k) != self.credential
                    && !(*k == Kind::Password && self.show_password)
                    && !(*k == Kind::Key && self.authentication != Authentication::Password)
            })
            .collect();
        let mut labels = vec!["SSH ID"];
        labels.extend(choices.iter().map(|k| k.label()));
        let page = cx.weak_entity();
        let mut fields = self.login_fields(false, cx);
        let attached = match &self.authentication {
            Authentication::Password => None,
            Authentication::PrivateKey { path } => Some(
                Path::new(path)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(path),
            ),
            Authentication::ManagedKey { id } => Some(
                keys.iter()
                    .find(|key| key.id == *id)
                    .map_or("Private key", |key| key.label.as_str()),
            ),
        };
        let attached_kind = keys
            .iter()
            .find(|key| Some(key.id) == self.authentication.key_id())
            .map_or(Kind::Key, |key| {
                if key.has_certificate {
                    Kind::Certificate
                } else if key.algorithm.as_deref() == Some("FIDO2") {
                    Kind::Fido
                } else {
                    Kind::Key
                }
            });
        if let Some(label) = attached
            && self.credential != Some(Kind::Key)
        {
            fields = fields.child(
                row()
                    .id("attached-key")
                    .debug_selector(|| "attached-key".into())
                    .w_full()
                    .h_8()
                    .px_3()
                    .gap_2()
                    .justify_between()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().input)
                    .bg(rgb(palette().card))
                    .shadow_xs()
                    .cursor_pointer()
                    .hover(|s| s.border_color(rgb(palette().separator)))
                    .on_click(cx.listener(|s, _, w, cx| {
                        s.pick_credential(Kind::Key, w, cx);
                    }))
                    .child(
                        row()
                            .min_w_0()
                            .flex_1()
                            .gap_2()
                            .child(icon(attached_kind.icon(), 14., palette().muted))
                            .child(
                                div()
                                    .min_w_0()
                                    .flex_1()
                                    .truncate()
                                    .text_size(DETAILS_TEXT)
                                    .text_color(rgb(palette().ink))
                                    .child(label.to_owned()),
                            ),
                    )
                    .child(
                        row()
                            .id("detach-key")
                            .debug_selector(|| "detach-key".into())
                            .size(px(20.))
                            .flex_none()
                            .justify_center()
                            .rounded_sm()
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(palette().hover)))
                            .child(icon("close", 11., palette().muted))
                            .on_click(cx.listener(|s, _, w, cx| {
                                cx.stop_propagation();
                                s.attach_key(Authentication::Password, w, cx);
                            })),
                    ),
            );
        }
        if let Some(kind) = self.credential {
            let query = self.query.read(cx).value();
            let mut picker = col()
                .w_full()
                .gap_1p5()
                .capture_action(cx.listener(|s, _: &InputEscape, w, cx| {
                    s.close_credential_picker(w, cx);
                    cx.stop_propagation();
                }))
                .capture_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                    if e.keystroke.key == "escape" {
                        s.close_credential_picker(w, cx);
                        w.prevent_default();
                        cx.stop_propagation();
                    }
                }))
                .child(
                    col()
                        .w_full()
                        .id("credential-query")
                        .debug_selector(|| "credential-query".into())
                        .child(
                            details_input(&self.query)
                                .prefix(icon(kind.icon(), 14., palette().muted))
                                .suffix(
                                    row()
                                        .id("close-credential-picker")
                                        .size(px(20.))
                                        .justify_center()
                                        .rounded_sm()
                                        .cursor_pointer()
                                        .hover(|s| s.bg(rgb(palette().hover)))
                                        .child(icon("close", 11., palette().muted))
                                        .on_click(cx.listener(|s, _, w, cx| {
                                            cx.stop_propagation();
                                            s.close_credential_picker(w, cx);
                                        })),
                                ),
                        ),
                );
            {
                let needle = query.to_lowercase();
                let matching_keys: Vec<_> = keys
                    .iter()
                    .filter(|key| match kind {
                        Kind::Certificate => key.has_certificate,
                        Kind::Fido => key.algorithm.as_deref() == Some("FIDO2"),
                        _ => true,
                    })
                    .filter(|key| key.label.to_lowercase().contains(&needle))
                    .collect();
                let mut paths: BTreeSet<String> = hosts
                    .iter()
                    .filter(|_| kind == Kind::Key)
                    .filter_map(|h| h.profile.target.auth.key_path())
                    .filter(|p| p.to_lowercase().contains(&needle))
                    .map(str::to_owned)
                    .collect();
                if kind == Kind::Key && local_path(&query) {
                    paths.insert(query.to_string());
                }
                let mut list = col()
                    .id("credential-key-list")
                    .w_full()
                    .max_h(px(210.))
                    .overflow_y_scroll()
                    .rounded_lg()
                    .border_1()
                    .border_color(rgb(palette().edge))
                    .bg(rgb(palette().card))
                    .p_1()
                    .gap_0p5()
                    .shadow_xs();
                let show_list = kind == Kind::Key || !matching_keys.is_empty();
                if kind == Kind::Key && paths.is_empty() && matching_keys.is_empty() {
                    list = list.child(
                        div()
                            .px_2p5()
                            .py_2()
                            .text_xs()
                            .text_color(rgb(palette().muted))
                            .child("No matching keys — enter a local private key path"),
                    );
                }
                for key in matching_keys {
                    let id = key.id;
                    let selected = self.authentication == Authentication::ManagedKey { id };
                    let algo = key
                        .algorithm
                        .as_deref()
                        .filter(|a| !a.trim().is_empty())
                        .map(|a| a.trim().to_uppercase());
                    list = list.child(
                        row()
                            .id(("managed-key", id.0 as usize))
                            .debug_selector(move || format!("managed-key-{}", id.0))
                            .w_full()
                            .h(px(34.))
                            .px_2p5()
                            .gap_2()
                            .justify_between()
                            .rounded_md()
                            .cursor_pointer()
                            .when(selected, |s| s.bg(rgb(palette().highlight)))
                            .hover(move |s| {
                                s.bg(rgb(if selected {
                                    palette().highlight
                                } else {
                                    palette().hover
                                }))
                            })
                            .on_click(cx.listener(move |s, _, w, cx| {
                                s.attach_key(Authentication::ManagedKey { id }, w, cx);
                            }))
                            .child(
                                row()
                                    .min_w_0()
                                    .flex_1()
                                    .gap_2()
                                    .child(icon(
                                        "key",
                                        14.,
                                        if selected { BLUE } else { palette().muted },
                                    ))
                                    .child(
                                        div()
                                            .min_w_0()
                                            .flex_1()
                                            .truncate()
                                            .text_sm()
                                            .text_color(rgb(palette().ink))
                                            .child(key.label.clone()),
                                    ),
                            )
                            .child(
                                row()
                                    .flex_none()
                                    .gap_1p5()
                                    .when_some(algo, |r, algo| {
                                        r.child(
                                            div()
                                                .text_xs()
                                                .text_color(rgb(palette().muted))
                                                .child(algo),
                                        )
                                    })
                                    .when(selected, |r| {
                                        r.child(icon("icons/check.svg", 13., BLUE))
                                    }),
                            ),
                    );
                }
                for (ix, path) in paths.into_iter().enumerate() {
                    let selected = self.authentication.key_path() == Some(path.as_str());
                    let chosen = path.clone();
                    list = list.child(
                        row()
                            .id(("local-key-path", ix))
                            .w_full()
                            .h(px(34.))
                            .px_2p5()
                            .gap_2()
                            .justify_between()
                            .rounded_md()
                            .cursor_pointer()
                            .when(selected, |s| s.bg(rgb(palette().highlight)))
                            .hover(move |s| {
                                s.bg(rgb(if selected {
                                    palette().highlight
                                } else {
                                    palette().hover
                                }))
                            })
                            .on_click(cx.listener(move |s, _, w, cx| {
                                s.attach_key(
                                    Authentication::PrivateKey {
                                        path: chosen.clone(),
                                    },
                                    w,
                                    cx,
                                )
                            }))
                            .child(
                                row()
                                    .min_w_0()
                                    .flex_1()
                                    .gap_2()
                                    .child(icon(
                                        "file",
                                        13.,
                                        if selected { BLUE } else { palette().muted },
                                    ))
                                    .child(
                                        div()
                                            .min_w_0()
                                            .flex_1()
                                            .truncate()
                                            .text_sm()
                                            .text_color(rgb(palette().ink))
                                            .child(path),
                                    ),
                            )
                            .when(selected, |r| r.child(icon("icons/check.svg", 13., BLUE))),
                    );
                }
                if show_list {
                    picker = picker.child(list);
                }
            }
            if kind != Kind::Key && !query.trim().is_empty() {
                let (prefix, suffix) = match kind {
                    Kind::Certificate => ("Create Certificate ", Some(query.to_string())),
                    Kind::Fido => ("Create FIDO2", None),
                    Kind::Key | Kind::Password => unreachable!(),
                };
                picker = picker.child(
                    div()
                        .w_full()
                        .rounded_lg()
                        .border_1()
                        .border_color(rgb(palette().edge))
                        .bg(rgb(palette().card))
                        .p_1()
                        .shadow_xs()
                        .child(
                            row()
                                .id("create-credential")
                                .debug_selector(|| "create-credential".into())
                                .cursor_pointer()
                                .on_click(cx.listener(move |page, _, w, cx| {
                                    page.create_credential(kind, w, cx)
                                }))
                                .w_full()
                                .h(px(34.))
                                .px_2p5()
                                .rounded_md()
                                .bg(rgb(palette().hover))
                                .text_sm()
                                .child(div().text_color(rgb(palette().muted)).child(prefix))
                                .when_some(suffix, |r, text| {
                                    r.child(
                                        div()
                                            .min_w_0()
                                            .truncate()
                                            .text_color(rgb(palette().ink))
                                            .child(text),
                                    )
                                }),
                        ),
                );
            }
            fields = fields.child(picker);
        }
        let trigger_label = labels.join(", ");
        fields.child(
            div()
                .id("add-credential")
                .debug_selector(|| "add-credential".into())
                .w_full()
                .child(
                    Button::new("credential-menu")
                        .ghost()
                        .w_full()
                        .justify_start()
                        .px_0()
                        .child(
                            row()
                                .gap_2()
                                .text_size(DETAILS_HINT)
                                .text_color(rgb(palette().muted))
                                .child(icon("plus", 14., palette().muted))
                                .child(trigger_label),
                        )
                        .dropdown_menu_with_anchor(Corner::BottomLeft, move |mut menu, _, _| {
                            menu = menu.item(
                                PopupMenuItem::element(|_, _| {
                                    row()
                                        .w_full()
                                        .justify_between()
                                        .gap_3()
                                        .py_1()
                                        .child(
                                            row()
                                                .gap_2p5()
                                                .items_start()
                                                .child(div().pt(px(2.)).child(icon(
                                                    "ssh-id",
                                                    15.,
                                                    palette().ink,
                                                )))
                                                .child(
                                                    col()
                                                        .child(
                                                            div()
                                                                .text_sm()
                                                                .font_weight(FontWeight::MEDIUM)
                                                                .text_color(rgb(palette().ink))
                                                                .child("SSH ID"),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .text_color(rgb(palette().muted))
                                                                .child("Passkeys for SSH"),
                                                        ),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .px_2()
                                                .py_0p5()
                                                .rounded_md()
                                                .bg(rgb(palette().tag))
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(palette().tag_text))
                                                .child("Set up"),
                                        )
                                })
                                .disabled(true),
                            );
                            for kind in &choices {
                                let page = page.clone();
                                let kind = *kind;
                                menu = menu.item(
                                    PopupMenuItem::element(move |_, _| {
                                        row()
                                            .gap_2p5()
                                            .child(icon(kind.icon(), 14., palette().muted))
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .text_color(rgb(palette().ink))
                                                    .child(kind.label()),
                                            )
                                    })
                                    .on_click(
                                        move |_, w, cx| {
                                            let _ = page
                                                .update(cx, |s, cx| s.pick_credential(kind, w, cx));
                                        },
                                    ),
                                );
                            }
                            menu.min_w(260.)
                        }),
                ),
        )
    }
}
