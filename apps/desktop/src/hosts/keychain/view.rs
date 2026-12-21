use super::{HostsPage, KeyDraft, KeyForm, key_type_label};
use crate::theme::palette;
use crate::{
    hosts::{confirmation::Confirmation, style::*},
    icons::icon,
    ui::{col, row},
};
use gpui::{prelude::*, *};
use gpui_component::{
    Icon,
    button::{Button, ButtonVariants},
    input::{Enter as InputEnter, Escape as InputEscape, IndentInline, Input, OutdentInline},
    menu::{ContextMenuExt, DropdownMenu, PopupMenuItem},
};
use terust_model::KeyEntry;

const BLUE_HOVER: u32 = 0x1f7ad6;

impl HostsPage {
    pub(in crate::hosts) fn keychain_view(&self, w: &Window, cx: &mut Context<Self>) -> Div {
        let library = col()
            .flex_1()
            .h_full()
            .min_w_0()
            .child(self.key_toolbar(cx))
            .child(self.key_results(cx));
        row()
            .items_start()
            .h_full()
            .flex_1()
            .min_w_0()
            .track_focus(&self.results_focus)
            .capture_action(cx.listener(|page, _: &InputEscape, w, cx| {
                if page.dialog.is_none() && page.key_draft.is_some() {
                    page.finish_key_edit(w, cx);
                    cx.stop_propagation();
                }
            }))
            .capture_key_down(cx.listener(|page, event: &KeyDownEvent, w, cx| {
                if page.dialog.is_some() {
                    return;
                }
                let key = &event.keystroke;
                if key.key == "escape" && page.key_draft.is_some() {
                    page.finish_key_edit(w, cx);
                } else if key.key == "e"
                    && key.modifiers == Modifiers::default()
                    && page.key_draft.is_none()
                    && page.results_focus.is_focused(w)
                    && let Some(id) = page.selected_key
                {
                    page.edit_key(id, w, cx);
                } else {
                    return;
                }
                w.prevent_default();
                cx.stop_propagation();
            }))
            .child(library)
            .when_some(self.key_draft.as_ref(), |view, draft| {
                view.child(self.key_drawer(draft, w, cx))
            })
    }

    pub(super) fn key_form_body(&self, form: &KeyForm, w: &Window, cx: &mut Context<Self>) -> Div {
        let is_new = form.id.is_none();
        let show_certificate = is_new || form.private_key.read(cx).text().len() > 0;
        let encrypted = form.info.as_ref().is_some_and(|info| info.encrypted);
        let private_height = if is_new {
            102.
        } else if form.info.is_some() {
            270.
        } else {
            126.
        };

        col()
            .flex_none()
            .gap(px(15.))
            .child(vault_selector_card())
            .child(
                key_form_card()
                    .p(px(15.))
                    .gap(px(if is_new { 14. } else { 10. }))
                    .child(outlined_field(
                        "key-label",
                        "Label",
                        !is_new,
                        &form.label,
                        false,
                        false,
                        false,
                        if is_new { 40. } else { 36. },
                        w,
                        cx,
                    ))
                    .when(encrypted, |card| {
                        card.child(outlined_field(
                            "key-passphrase-input",
                            "Passphrase",
                            false,
                            &form.passphrase,
                            false,
                            true,
                            false,
                            40.,
                            w,
                            cx,
                        ))
                    })
                    .child(
                        col()
                            .w_full()
                            .gap_1()
                            .child(outlined_field(
                                "key-private-input",
                                "Private key",
                                true,
                                &form.private_key,
                                true,
                                false,
                                form.private_error.is_some(),
                                private_height,
                                w,
                                cx,
                            ))
                            .when_some(form.private_error.clone(), |group, error| {
                                group.child(
                                    row()
                                        .id("key-private-error")
                                        .debug_selector(|| "key-private-error".into())
                                        .gap_1p5()
                                        .px_1()
                                        .text_xs()
                                        .text_color(rgb(palette().error))
                                        .child(icon("alert-circle", 13., palette().error))
                                        .child(error),
                                )
                            }),
                    )
                    .when(!form.for_host, |card| {
                        card.child(outlined_field(
                            "key-public-preview",
                            "Public key",
                            false,
                            &form.public_key,
                            true,
                            false,
                            false,
                            if is_new { 96. } else { 90. },
                            w,
                            cx,
                        ))
                    })
                    .when(show_certificate, |card| {
                        card.child(outlined_field(
                            "key-certificate-input",
                            "Certificate",
                            false,
                            &form.certificate,
                            true,
                            false,
                            false,
                            if is_new { 96. } else { 90. },
                            w,
                            cx,
                        ))
                    }),
            )
            .when(is_new && !form.for_host, |column| {
                column.child(
                    key_form_card()
                        .gap_3()
                        .child(
                            col()
                                .id("key-file-drop")
                                .debug_selector(|| "key-file-drop".into())
                                .gap_2p5()
                                .items_center()
                                .justify_center()
                                .py_4()
                                .px_3()
                                .min_h(px(108.))
                                .rounded_lg()
                                .border_1()
                                .border_dashed()
                                .border_color(rgb(palette().edge))
                                .drag_over::<ExternalPaths>(|style, _, _, _| {
                                    style.bg(rgb(palette().highlight)).border_color(rgb(BLUE))
                                })
                                .on_drop(cx.listener(|page, paths: &ExternalPaths, w, cx| {
                                    page.drop_key_file(paths, w, cx);
                                }))
                                .child(
                                    div()
                                        .relative()
                                        .size(px(46.))
                                        .child(icon("drop-key-file", 46., palette().placeholder))
                                        .child(div().absolute().inset_0().child(icon(
                                            "drop-key-arrow",
                                            46.,
                                            BLUE,
                                        ))),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_center()
                                        .text_color(rgb(palette().muted))
                                        .child(if form.loading {
                                            "Reading private key…"
                                        } else {
                                            "Drag and drop a private key file to import"
                                        }),
                                ),
                        )
                        .child(
                            primary_blue_action("choose-key-file", "Import from key file")
                                .on_click(
                                    cx.listener(|page, _, w, cx| page.choose_key_file(w, cx)),
                                ),
                        ),
                )
            })
    }

    fn key_toolbar(&self, cx: &mut Context<Self>) -> Div {
        let page = cx.weak_entity();
        row()
            .debug_selector(|| "keychain-toolbar".into())
            .h(px(56.))
            .flex_none()
            .gap_3()
            .px_4()
            .bg(rgb(palette().surface))
            .border_b_1()
            .border_color(rgb(palette().line))
            .child(
                row()
                    .flex_none()
                    .bg(rgb(palette().control))
                    .rounded_md()
                    .overflow_hidden()
                    .child(
                        action("new-key", "＋ New key")
                            .rounded(px(0.))
                            .text_color(rgb(palette().ink))
                            .on_click(cx.listener(|page, _, w, cx| page.start_import(w, cx))),
                    )
                    .child(div().w(px(1.)).h(px(18.)).bg(rgb(palette().separator)))
                    .child(
                        div().debug_selector(|| "key-add-menu".into()).child(
                            Button::new("key-add-menu")
                                .ghost()
                                .icon(Icon::empty().path("chevron-down"))
                                .dropdown_menu_with_anchor(Corner::TopLeft, move |menu, _, _| {
                                    let page = page.clone();
                                    menu.item(
                                        key_menu_item("generate-key-menu", "Generate key")
                                            .on_click(move |_, w, cx| {
                                                let _ = page.update(cx, |page, cx| {
                                                    page.start_key_generation(w, cx)
                                                });
                                            }),
                                    )
                                }),
                        ),
                    ),
            )
            .child(div().flex_1())
            .child(
                row()
                    .w(px(220.))
                    .min_w(px(90.))
                    .max_w(relative(0.48))
                    .h(px(32.))
                    .px_2()
                    .rounded_md()
                    .debug_selector(|| "keychain-search".into())
                    .child(
                        Input::new(&self.key_search)
                            .appearance(false)
                            .bordered(false)
                            .prefix(icon("search", 14., palette().muted))
                            .cleanable(true),
                    ),
            )
            .child(
                action("keychain-layout", "")
                    .w(px(30.))
                    .justify_center()
                    .child(icon(
                        if self.list { "list" } else { "grid" },
                        15.,
                        palette().ink,
                    ))
                    .on_click(cx.listener(|page, _, _, cx| {
                        page.list = !page.list;
                        cx.notify();
                    })),
            )
    }

    fn key_results(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let draft_card = match &self.key_draft {
            Some(KeyDraft::Form(form)) if form.id.is_none() => {
                let raw_label = form.label.read(cx).value();
                let label = raw_label.trim();
                let (title, placeholder) = if label.is_empty() {
                    ("Add a label...".to_owned(), true)
                } else {
                    (label.to_owned(), false)
                };
                let subtitle = key_type_label(form.info.as_ref().and_then(|info| info.algorithm));
                Some(self.draft_key_card(title, placeholder, subtitle))
            }
            _ => None,
        };
        let keys: Vec<_> = self.visible_keys(cx).cloned().collect();
        let query_non_empty = !self.key_search.read(cx).value().trim().is_empty();

        col()
            .id("keychain-list")
            .debug_selector(|| "keychain-list".into())
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .when(!self.list, |s| s.px(px(30.)))
            .when(self.list, |s| s.bg(rgb(palette().card)))
            .py(px(20.))
            .gap(px(15.))
            .when(self.key_draft.is_none(), |view| {
                view.when_some(self.error.clone(), |view, error| {
                    view.child(key_error(error))
                })
            })
            .when(
                keys.is_empty() && draft_card.is_none() && query_non_empty,
                |view| {
                    view.child(
                        col()
                            .flex_1()
                            .justify_center()
                            .items_center()
                            .py(px(72.))
                            .gap_2()
                            .child(
                                row()
                                    .size(px(56.))
                                    .justify_center()
                                    .rounded_xl()
                                    .bg(rgb(palette().hover))
                                    .child(icon("search", 22., palette().ink)),
                            )
                            .child(
                                div()
                                    .mt_3()
                                    .text_size(px(17.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("No results found"),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(palette().muted))
                                    .child("Adjust your search and try again."),
                            ),
                    )
                },
            )
            .when(
                !keys.is_empty() || draft_card.is_some() || !query_non_empty,
                |view| {
                    view.child(heading("Keys").when(self.list, |s| s.px_6()))
                        .child(
                            div()
                                .flex()
                                .when(self.list, |s| s.flex_col())
                                .when(!self.list, |s| s.flex_row().flex_wrap().gap_3())
                                .items_start()
                                .when_some(draft_card, |container, card| container.child(card))
                                .children(keys.iter().map(|key| self.key_card(key, cx))),
                        )
                },
            )
    }

    fn draft_key_card(&self, title: String, placeholder: bool, subtitle: String) -> Stateful<Div> {
        row()
            .id("new-key-draft-card")
            .debug_selector(|| "new-key-draft-card".into())
            .gap_3()
            .bg(rgb(palette().card))
            .when(self.list, |s| {
                s.w_full().h(px(62.)).px_6().bg(rgb(palette().highlight))
            })
            .when(!self.list, |s| {
                s.w(px(350.))
                    .max_w_full()
                    .h(px(60.))
                    .px_3()
                    .rounded_xl()
                    .border_2()
                    .border_color(rgb(BLUE))
            })
            .child(key_icon_badge())
            .child(
                col()
                    .min_w_0()
                    .flex_1()
                    .gap_0p5()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(if placeholder {
                                palette().placeholder
                            } else {
                                palette().ink
                            }))
                            .child(title),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(11.))
                            .text_color(rgb(palette().muted))
                            .child(subtitle),
                    ),
            )
    }

    fn key_card(&self, key: &KeyEntry, cx: &Context<Self>) -> impl IntoElement + use<> {
        let id = key.id;
        let selected = self.selected_key == Some(id);
        let subtitle = match &self.key_draft {
            Some(KeyDraft::Form(form)) if form.id == Some(id) && form.material_changed => {
                key_type_label(form.info.as_ref().and_then(|info| info.algorithm))
            }
            _ => key_type_label(key.algorithm.as_deref()),
        };
        let page = cx.weak_entity();
        row()
            .id(("saved-key", id.0 as usize))
            .group("key-card")
            .debug_selector(move || format!("saved-key-{}", id.0))
            .gap(px(10.))
            .bg(rgb(palette().card))
            .cursor_pointer()
            .when(self.list, |s| {
                s.w_full()
                    .h(px(62.))
                    .px_6()
                    .when(selected, |s| s.bg(rgb(palette().selected)))
                    .hover(move |s| {
                        s.bg(rgb(if selected {
                            palette().selected
                        } else {
                            palette().hover
                        }))
                    })
            })
            .when(!self.list, |s| {
                s.w(px(350.))
                    .max_w_full()
                    .h(px(60.))
                    .px(px(10.))
                    .rounded(px(14.))
                    .border_2()
                    .border_color(rgb(if selected { BLUE } else { palette().card }))
                    .hover(|card| card.bg(rgb(palette().hover)))
            })
            .child(key_icon_badge())
            .child(
                col()
                    .min_w_0()
                    .flex_1()
                    .gap_0p5()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(key.label.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(11.))
                            .text_color(rgb(palette().muted))
                            .child(subtitle),
                    ),
            )
            .child(
                row()
                    .id(("key-pencil", id.0 as usize))
                    .debug_selector(move || format!("key-pencil-{}", id.0))
                    .size(px(30.))
                    .flex_none()
                    .justify_center()
                    .rounded_md()
                    .hover(|s| s.bg(rgb(palette().selected)))
                    .when(!selected, |s| {
                        s.invisible().group_hover("key-card", |s| s.visible())
                    })
                    .child(icon("pencil", 14., palette().ink))
                    .on_click(cx.listener(move |page, _, w, cx| {
                        cx.stop_propagation();
                        page.edit_key(id, w, cx);
                    })),
            )
            .on_click(cx.listener(move |page, _, w, cx| {
                if !page.close_key_drawer(w, cx) {
                    return;
                }
                page.selected_key = Some(id);
                page.results_focus.focus(w);
                cx.notify();
            }))
            .context_menu(move |menu, _, _| {
                let edit = page.clone();
                let remove = page.clone();
                menu.item(key_menu_item("edit-key", "Edit").on_click(move |_, w, cx| {
                    let _ = edit.update(cx, |page, cx| page.edit_key(id, w, cx));
                }))
                .item(
                    key_menu_item("remove-key", "Remove").on_click(move |_, w, cx| {
                        let _ = remove.update(cx, |page, cx| {
                            page.confirm(Confirmation::RemoveKey(id), w, cx)
                        });
                    }),
                )
            })
    }

    fn key_drawer(&self, draft: &KeyDraft, w: &Window, cx: &mut Context<Self>) -> Div {
        let title = match draft {
            KeyDraft::Form(form) if form.id.is_none() => "New Key",
            KeyDraft::Form(_) => "Edit Key",
            KeyDraft::Generate(_) => "Generate Key",
        };
        let page = cx.weak_entity();
        let body = col()
            .id("key-drawer-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(15.))
            .gap(px(15.))
            .when_some(self.error.clone(), |view, error| {
                view.child(key_error(error))
            });

        let body = match draft {
            KeyDraft::Form(form) => body.child(self.key_form_body(form, w, cx)),
            KeyDraft::Generate(draft) => body
                .child(vault_selector_card())
                .child(
                    key_form_card()
                        .pt(px(14.))
                        .gap_3()
                        .child(outlined_field(
                            "key-label",
                            "Label",
                            false,
                            &draft.label,
                            false,
                            false,
                            false,
                            40.,
                            w,
                            cx,
                        ))
                        .child(
                            col()
                                .w_full()
                                .gap_2()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(palette().ink))
                                        .child("Key type"),
                                )
                                .child(
                                    row()
                                        .w_full()
                                        .p(px(2.))
                                        .rounded_md()
                                        .bg(rgb(palette().hover))
                                        .border_1()
                                        .border_color(rgb(palette().edge))
                                        .child(
                                            row()
                                                .px_3()
                                                .h(px(28.))
                                                .rounded_sm()
                                                .bg(rgb(BLUE))
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(rgb(0xffffff))
                                                .child("ED25519"),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(palette().muted))
                                        .child("OpenSSH 6.5+"),
                                ),
                        ),
                )
                .child(
                    key_form_card()
                        .pt(px(14.))
                        .gap_3()
                        .child(outlined_field(
                            "key-generation-passphrase",
                            "Passphrase",
                            false,
                            &draft.passphrase,
                            false,
                            true,
                            false,
                            40.,
                            w,
                            cx,
                        ))
                        .when(!draft.passphrase.read(cx).value().is_empty(), |view| {
                            view.child(
                                row()
                                    .justify_between()
                                    .px_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(palette().muted))
                                            .child("Cipher"),
                                    )
                                    .child(div().text_sm().child("AES-256")),
                            )
                            .child(outlined_field(
                                "key-generation-rounds",
                                "Rounds",
                                false,
                                &draft.rounds,
                                false,
                                false,
                                false,
                                40.,
                                w,
                                cx,
                            ))
                        }),
                )
                .child(
                    primary_blue_action(
                        "generate-and-save-key",
                        if draft.loading {
                            "Generating…"
                        } else {
                            "Generate & save"
                        },
                    )
                    .on_click(cx.listener(|page, _, w, cx| page.generate_key(w, cx))),
                ),
        };

        let form_header_actions = match draft {
            KeyDraft::Form(form) => Some((form.id, form.dirty)),
            KeyDraft::Generate(_) => None,
        };

        col()
            .debug_selector(|| "key-drawer".into())
            // Tab moves between fields without inserting whitespace in key material.
            .capture_action(|_: &IndentInline, w, cx| {
                w.focus_next();
                cx.stop_propagation();
            })
            .capture_action(|_: &OutdentInline, w, cx| {
                w.focus_prev();
                cx.stop_propagation();
            })
            // Single-line inputs propagate Enter after emitting PressEnter.
            .on_action(|_: &InputEnter, _, cx| cx.stop_propagation())
            .w(px(DRAWER_WIDTH))
            .max_w(relative(0.48))
            .h_full()
            .flex_none()
            .border_l_1()
            .border_color(rgb(palette().line))
            .bg(rgb(palette().canvas))
            .child(
                row()
                    .h(px(56.))
                    .flex_none()
                    .pl(px(15.))
                    .pr(px(5.))
                    .justify_between()
                    .bg(rgb(palette().surface))
                    .border_b_1()
                    .border_color(rgb(palette().line))
                    .child(heading(title))
                    .child(
                        row()
                            .gap_1()
                            .when_some(form_header_actions, |actions, (saved_id, dirty)| {
                                let menu_page = page.clone();
                                actions
                                    .when(dirty, |r| {
                                        r.child(
                                            div()
                                                .px_1()
                                                .text_xs()
                                                .text_color(rgb(palette().muted))
                                                .child("…"),
                                        )
                                    })
                                    .when(!dirty && saved_id.is_some(), |r| {
                                        r.child(
                                            div()
                                                .px_1()
                                                .child(icon("icons/check.svg", 13., palette().muted)),
                                        )
                                    })
                                    .child(
                                        div().debug_selector(|| "key-more-menu".into()).child(
                                            Button::new("key-more-menu")
                                                .ghost()
                                                .icon(Icon::empty().path("more-horizontal"))
                                                .dropdown_menu_with_anchor(
                                                    Corner::TopRight,
                                                    move |menu, _, _| {
                                                        if let Some(id) = saved_id {
                                                            let copy = menu_page.clone();
                                                            let remove = menu_page.clone();
                                                            menu.item(
                                                                key_menu_item(
                                                                    "menu-copy-public-key",
                                                                    "Copy public key",
                                                                )
                                                                .on_click(move |_, w, cx| {
                                                                    let _ = copy.update(
                                                                        cx,
                                                                        |page, cx| {
                                                                            page.copy_public_key(
                                                                                w, cx,
                                                                            )
                                                                        },
                                                                    );
                                                                }),
                                                            )
                                                            .item(
                                                                key_menu_item(
                                                                    "menu-remove-key",
                                                                    "Remove",
                                                                )
                                                                .on_click(move |_, w, cx| {
                                                                    let _ = remove.update(
                                                                        cx,
                                                                        |page, cx| {
                                                                            page.confirm(
                                                                                Confirmation::RemoveKey(id),
                                                                                w,
                                                                                cx,
                                                                            )
                                                                        },
                                                                    );
                                                                }),
                                                            )
                                                        } else {
                                                            let import = menu_page.clone();
                                                            let discard = menu_page.clone();
                                                            menu.item(
                                                                key_menu_item(
                                                                    "menu-import-key-file",
                                                                    "Import from key file",
                                                                )
                                                                .on_click(move |_, w, cx| {
                                                                    let _ = import.update(
                                                                        cx,
                                                                        |page, cx| {
                                                                            page.choose_key_file(
                                                                                w, cx,
                                                                            )
                                                                        },
                                                                    );
                                                                }),
                                                            )
                                                            .item(
                                                                key_menu_item(
                                                                    "menu-discard-key",
                                                                    "Discard",
                                                                )
                                                                .on_click(move |_, w, cx| {
                                                                    let _ = discard.update(
                                                                        cx,
                                                                        |page, cx| {
                                                                            page.dismiss_key_drawer(
                                                                                w, cx,
                                                                            )
                                                                        },
                                                                    );
                                                                }),
                                                            )
                                                        }
                                                    },
                                                ),
                                        ),
                                    )
                            })
                            .child(
                                action("close-key-drawer", "")
                                    .w(px(32.))
                                    .justify_center()
                                    .child(icon("close-drawer", 19., palette().ink))
                                    .on_click(cx.listener(|page, _, w, cx| {
                                        page.close_key_drawer(w, cx);
                                    })),
                            ),
                    ),
            )
            .child(body)
    }
}

fn vault_selector_card() -> Div {
    row()
        .w_full()
        .h(px(51.))
        .px(px(20.))
        .rounded(px(10.))
        .bg(rgb(palette().surface))
        .justify_between()
        .child(
            row()
                .gap_3()
                .child(icon("vault-solid", 18., palette().ink))
                .child(div().font_weight(FontWeight::MEDIUM).child("Personal")),
        )
        .child(icon("chevron-down", 12., palette().ink))
}

fn key_form_card() -> Div {
    col()
        .w_full()
        .p_4()
        .rounded(px(10.))
        .bg(rgb(palette().surface))
}

fn key_icon_badge() -> Div {
    row()
        .size(px(40.))
        .flex_none()
        .rounded_lg()
        .justify_center()
        .bg(rgb(palette().badge))
        .child(icon("key", 20., 0xffffff))
}

fn key_error(error: String) -> Div {
    div()
        .text_xs()
        .text_color(rgb(palette().error))
        .child(error)
}

fn primary_blue_action(id: &'static str, label: &'static str) -> Stateful<Div> {
    crate::ui::colored_button(id, label, BLUE, 0xffffff, BLUE_HOVER)
        .w_full()
        .h(px(38.))
        .rounded_lg()
}

fn key_menu_item(id: &'static str, label: &'static str) -> PopupMenuItem {
    PopupMenuItem::element(move |_, _| row().id(id).debug_selector(move || id.into()).child(label))
}
