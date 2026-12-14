use super::*;
use crate::{
    theme::palette,
    ui::{button, caption, col, row},
};
use gpui::prelude::*;
use gpui::*;
use gpui_component::checkbox::Checkbox;

pub(super) struct Panel;

impl Render for Panel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette();
        let prefs = preferences::get(cx);
        let mut body = col()
            .id("update-content")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap_3()
            .p_4()
            .rounded_lg()
            .bg(rgb(p.card));
        let mut bar = row().gap_2().justify_end();
        let phase = &cx.global::<Updater>().phase;
        let title = match phase {
            Phase::Idle | Phase::Checking => "Checking for updates…",
            Phase::Current => "Terust is up to date",
            Phase::Found(_) => "A new version is available",
            Phase::Downloading(..) => "Downloading update",
            Phase::Ready(..) => "Ready to install",
            Phase::Preparing => "Preparing installer…",
            Phase::Failed(_) => "Update unavailable",
        };
        if let Phase::Found(u) | Phase::Downloading(u, _) | Phase::Ready(u, _) = phase {
            let mut summary = row()
                .justify_between()
                .child(format!("Terust {}", u.version));
            if let Some(pkg) = &u.package {
                summary = summary.child(caption(format!("{:.1} MB", pkg.size as f64 / 1_000_000.)));
            }
            body = body.child(summary);
        }
        match phase {
            Phase::Found(u) => {
                body = body
                    .child(div().text_size(px(13.)).child(u.notes.clone()))
                    .child(
                        button("refresh-update", "Check Again", false)
                            .on_click(|_, _, cx| check(cx)),
                    );
                let update = u.clone();
                let version = u.version.to_string();
                bar = bar.child(button("skip-update", "Skip This Version", false).on_click(
                    move |_, w, cx| match preferences::change(cx, |prefs| {
                        prefs.skipped_update = Some(version.clone())
                    }) {
                        Ok(()) => {
                            set(cx, Phase::Idle);
                            w.remove_window();
                        }
                        Err(err) => set(cx, Phase::Failed(err.to_string())),
                    },
                ));
                if u.package.is_some() {
                    bar = bar.child(
                        button("download-update", "Download", true)
                            .on_click(move |_, _, cx| download(update.clone(), cx)),
                    );
                } else {
                    bar = bar.child(
                        button("view-releases", "View Releases", true)
                            .on_click(|_, _, cx| cx.open_url(feed::RELEASES)),
                    );
                }
            }
            Phase::Downloading(u, progress) => {
                let done = progress.received.load(Ordering::Relaxed);
                let total = u.package.as_ref().unwrap().size;
                let fraction = (done as f32 / total as f32).min(1.);
                body = body
                    .child(caption(format!(
                        "{:.0}% · {:.1} MB of {:.1} MB",
                        fraction * 100.,
                        done as f64 / 1e6,
                        total as f64 / 1e6
                    )))
                    .child(
                        div()
                            .w_full()
                            .h(px(6.))
                            .rounded_full()
                            .bg(rgb(p.edge))
                            .child(
                                div()
                                    .h_full()
                                    .rounded_full()
                                    .bg(rgb(0x2688f4))
                                    .w(relative(fraction)),
                            ),
                    );
                bar = bar.child(
                    button("cancel-update", "Cancel", false).on_click(|_, _, cx| cancel(cx)),
                );
            }
            Phase::Ready(..) => {
                body = body.child(caption("Signature, size and SHA-256 verified."));
                let active = crate::menus::update_activity(cx);
                if !active.is_empty() {
                    body = body.child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("Active now: {}.", active.join(", "))),
                    );
                }
                body = body.child("Save your work first. Quitting closes terminal sessions and tunnels. It can interrupt file transfers and agent approvals.");
                #[cfg(windows)]
                let explanation = "Close MCP clients before proceeding. Follow the Windows setup wizard to finish and reopen Terust.";
                #[cfg(target_os = "linux")]
                let explanation =
                    "Confirm installation in your system package manager, then reopen Terust.";
                #[cfg(target_os = "macos")]
                let explanation = "Terust will replace the app in Applications and reopen it.";
                body = body.child(caption(explanation));
                bar = bar.child(
                    button(
                        "install-update",
                        if cfg!(target_os = "macos") {
                            "Install and Restart"
                        } else {
                            "Quit and Install"
                        },
                        true,
                    )
                    .on_click(move |_, _, cx| install(active.clone(), cx)),
                );
            }
            Phase::Current | Phase::Failed(_) => {
                if let Phase::Failed(error) = phase {
                    body = body.child(error.clone());
                    bar = bar.child(
                        button("open-releases", "View Releases", false)
                            .on_click(|_, _, cx| cx.open_url(feed::RELEASES)),
                    );
                } else {
                    body = body.child("You have the latest stable release.");
                }
                bar = bar.child(
                    button("retry-update", "Check Again", true).on_click(|_, _, cx| check(cx)),
                );
            }
            Phase::Preparing => {
                body = body.child(
                    "Verifying the installer. Close this window to stop before installation.",
                );
            }
            Phase::Idle | Phase::Checking => {
                body = body.child("You can close this window and continue working.");
            }
        }
        let close = if matches!(phase, Phase::Found(_) | Phase::Ready(..)) {
            "Later"
        } else {
            "Close"
        };
        col()
            .size_full()
            .bg(rgb(p.canvas))
            .text_color(rgb(p.ink))
            .text_size(px(14.))
            .p_5()
            .gap_3()
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(18.))
                    .child(title),
            )
            .child(caption(format!("Installed version · {}", current())))
            .child(body)
            .child(
                Checkbox::new("auto-update")
                    .checked(prefs.automatic_updates)
                    .label("Check GitHub for updates automatically every day")
                    .on_click(|v: &bool, _, cx| {
                        if let Err(err) = preferences::change(cx, |p| p.automatic_updates = *v) {
                            set(cx, Phase::Failed(err.to_string()));
                        }
                    }),
            )
            .child(
                row()
                    .justify_between()
                    .child(
                        button("close-update", close, false).on_click(|_, w, _| w.remove_window()),
                    )
                    .child(bar),
            )
    }
}
