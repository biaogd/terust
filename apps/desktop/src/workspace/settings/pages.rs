use super::*;

impl Settings {
    pub(super) fn account(&self, p: Colors, cx: &Context<Self>) -> Div {
        let mut card = p
            .card()
            .debug_selector(|| "account-sync-card".into())
            .gap(px(16.))
            .child(p.heading("Sync"));
        let mut actions = row().justify_end().gap_3();
        let mut action_label = "Set up sync";
        if let Some(model) = &self.sync {
            let (status, busy, description, last) = model.read(cx).summary();
            if status.connected {
                action_label = "Manage sync";
                let model = model.clone();
                card = card
                    .child(
                        row()
                            .justify_between()
                            .child("Sync keys and identities")
                            .child(p.note(if status.credentials {
                                "Enabled"
                            } else {
                                "Disabled"
                            })),
                    )
                    .child(
                        row()
                            .gap_3()
                            .justify_between()
                            .child(
                                col()
                                    .gap_1()
                                    .child(description)
                                    .child(p.note(format!("Last synchronization  {last}"))),
                            )
                            .child(
                                button("settings-sync-now", "Sync now")
                                    .when(busy, |b| b.opacity(0.45))
                                    .when(!busy, |b| {
                                        b.on_click(move |_, _, cx| {
                                            model.update(cx, |s, cx| s.sync_now(cx))
                                        })
                                    }),
                            ),
                    );
            } else {
                actions = actions.child(
                    p.note(description)
                        .debug_selector(|| "settings-sync-description".into())
                        .flex_1()
                        .min_w_0()
                        .whitespace_normal(),
                );
            }
        }
        stack()
            .child(
                p.card().gap(px(15.)).child(p.heading("Account")).child(
                    row()
                        .gap_3()
                        .child(
                            row()
                                .size(px(40.))
                                .rounded(px(10.))
                                .justify_center()
                                .bg(rgb(p.selected))
                                .child(icon("vault", 22., p.ink)),
                        )
                        .child(
                            col()
                                .gap_1()
                                .child("Personal")
                                .child(p.note("Local Vault · No sign-in required")),
                        ),
                ),
            )
            .child(card.child(
                actions.child(
                    primary("settings-sync", action_label).on_click(
                        cx.listener(|s, _, w, cx| s.navigate(Page::Synchronization, w, cx)),
                    ),
                ),
            ))
    }

    pub(super) fn service(&self, p: Colors) -> Div {
        let (glyph, title, subtitle, detail) = if self.page == Page::SshId {
            (
                "ssh-id",
                "SSH authentication",
                "Terust uses your own SSH credentials.",
                "Manage keys in Keychain and select a key in the host’s SSH settings.",
            )
        } else {
            (
                "vault",
                "Personal vault",
                "Team invitations are unavailable in Terust.",
                "Pair your own devices in Settings → Sync.",
            )
        };
        stack().child(
            p.card()
                .items_center()
                .gap_4()
                .child(
                    row()
                        .size(px(60.))
                        .justify_center()
                        .rounded(px(16.))
                        .bg(rgb(p.selected))
                        .child(icon(glyph, 28., p.ink)),
                )
                .child(
                    div()
                        .text_size(px(18.))
                        .font_weight(FontWeight::BOLD)
                        .child(title),
                )
                .child(p.note(subtitle))
                .child(p.note(detail).max_w(px(390.)).text_center()),
        )
    }

    pub(super) fn sftp(&self, p: Colors, cx: &Context<Self>) -> Div {
        if !cfg!(target_os = "macos") {
            return stack().child(p.card()
                .debug_selector(|| "settings-no-associations".into())
                .gap_3()
                .child(p.heading("File type associations"))
                .child(p.note("Double-click local text files, images or PDFs in SFTP to open them with the default app. Change file associations in your system settings.")));
        }
        let associations = &preferences::get(cx).associations;
        if associations.is_empty() {
            return stack().child(
                p.card()
                    .debug_selector(|| "settings-no-associations".into())
                    .items_center()
                    .child(
                        row()
                            .size(px(60.))
                            .bg(rgb(p.selected))
                            .rounded(px(16.))
                            .justify_center()
                            .child(icon("folder", 24., p.ink)),
                    )
                    .child(
                        div()
                            .mt(px(28.))
                            .text_size(px(18.))
                            .font_weight(FontWeight::BOLD)
                            .child("No file type associations yet"),
                    )
                    .child(
                        div()
                            .mt(px(12.))
                            .text_center()
                            .text_color(rgb(p.muted))
                            .child("Apps you choose using the “Open with…”"),
                    )
                    .child(
                        div()
                            .text_color(rgb(p.muted))
                            .child("option to open files via SFTP will appear here."),
                    ),
            );
        }
        let mut card = p.card().gap_3().child(p.heading("File type associations"));
        for (idx, (ext, path)) in associations.iter().enumerate() {
            let ext = ext.clone();
            card = card.child(
                row()
                    .gap_3()
                    .h(px(42.))
                    .child(div().w(px(94.)).truncate().child(format!(".{ext}")))
                    .child(
                        div().flex_1().truncate().child(
                            path.file_stem()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .into_owned(),
                        ),
                    )
                    .child(
                        button(format!("forget-app-{idx}"), "Remove")
                            .text_color(rgb(p.error))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.change(cx, |prefs| {
                                    prefs.associations.remove(&ext);
                                })
                            })),
                    ),
            );
        }
        stack().child(card)
    }

    pub(super) fn load_events(&mut self, cx: &mut Context<Self>) {
        match cx.global::<Store>().vault.has_logs() {
            Ok(events) => self.has_logs = events,
            Err(err) => self.error = Some(err.to_string()),
        }
        cx.notify();
    }

    fn confirm_clear(&mut self, _: &ClickEvent, w: &mut Window, cx: &mut Context<Self>) {
        let answer = w.prompt(
            PromptLevel::Warning,
            "Delete existing logs?",
            Some("This removes all logs, session output, bookmarks and comments from this device."),
            &["Delete", "Cancel"],
            cx,
        );
        cx.spawn(async move |view, cx| {
            if answer.await == Ok(0) {
                let _ = view.update(cx, |s, cx| {
                    match cx.global::<Store>().vault.clear_connection_events() {
                        Ok(()) => {
                            cx.set_global(preferences::LogsCleared);
                            cx.set_global(preferences::LogsChanged);
                            cx.refresh_windows();
                        }
                        Err(e) => {
                            s.error = Some(e.to_string());
                            cx.notify();
                        }
                    }
                });
            }
        })
        .detach();
    }

    pub(super) fn logs(&self, p: Colors, cx: &Context<Self>) -> Div {
        let enabled = preferences::get(cx).logs;
        let card = p
            .card()
            .gap(px(4.))
            .child(p.heading("Log retention"))
            .child(p.note("Control how logs are stored in your vaults."))
            .child(
                row()
                    .mt(px(12.))
                    .pt(px(16.))
                    .border_t_1()
                    .border_color(rgb(p.line))
                    .gap_3()
                    .child(icon("vault", 18., p.muted))
                    .child(div().flex_1().child("Personal"))
                    .child(self.choice(
                        "log-retention",
                        enabled,
                        &[("Enabled", true), ("Disabled", false)],
                        |s, v, cx| s.change(cx, |p| p.logs = v),
                        cx,
                    )),
            );
        stack().child(card).child(
            p.card()
                .flex_row()
                .items_center()
                .gap_3()
                .child(
                    col()
                        .flex_1()
                        .min_w_0()
                        .child(
                            p.note("Logs are encrypted on this device. MCP keeps the latest 100 recordings plus bookmarks.")
                                .whitespace_normal(),
                        )
                        .child(
                            p.note("Agent commands and output may contain secrets.")
                                .whitespace_normal(),
                        ),
                )
                .child(
                    button("delete-logs", "Delete existing logs")
                        .text_color(rgb(p.error))
                        .when(!self.has_logs, |b| b.opacity(0.45))
                        .when(self.has_logs, |b| {
                            b.on_click(cx.listener(Self::confirm_clear))
                        }),
                ),
        )
    }
}
