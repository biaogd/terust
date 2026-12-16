use super::*;
use crate::hosts::KnownHostsChanged;
use terust_session::HostKey;

#[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
mod tests;

fn verification_details(key: &HostKey, synced: Option<&str>) -> (String, bool) {
    let mut detail = format!(
        "{}  ·  {}\nServer fingerprint\n{}",
        key.endpoint, key.algorithm, key.fingerprint
    );
    if let Some(fp) = synced {
        detail.push_str(&format!("\n\nSynced fingerprint\n{fp}"));
        if fp != key.fingerprint {
            detail.push_str("\n\nThe fingerprints differ. Check the key with your administrator before connecting in Hosts.");
            return (detail, false);
        }
        detail.push_str("\n\nThe fingerprints match.");
    }
    detail.push_str("\n\nCheck the fingerprint with a trusted source. Trust Host saves it to Known Hosts on this device. You grant agent access separately.");
    (detail, true)
}

impl Panel {
    pub(in crate::workspace::settings) fn cancel_verification(&mut self) {
        self.verification = None;
        self.verification_error = None;
    }

    // Keep the form (including the SFTP path) when first trust arrives from
    // another window. Never carry it onto a different profile or a changed key.
    pub(in crate::workspace::settings) fn refresh(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.check_agent(cx);
        let targets = match self.vault.mcp_targets() {
            Ok(targets) => targets,
            Err(e) => {
                self.error = Some(e.to_string());
                return;
            }
        };
        if targets == self.targets {
            return;
        }
        let selected = |(h, _): &&Target| Some(h.id) == self.host;
        match (
            self.targets.iter().find(selected),
            targets.iter().find(selected),
        ) {
            (Some((old, before)), Some((host, pin)))
                if old == host && (before.is_none() || before == pin) =>
            {
                if before != pin {
                    self.cancel_verification();
                    self.error = None;
                }
                self.targets = targets;
            }
            _ => self.reload(w, cx),
        }
    }

    pub(super) fn can_save(&self, current: &Target, group: bool) -> bool {
        if !group {
            return current.1.is_some();
        }
        let name = &current.0.profile.group;
        !name.is_empty()
            && (self.policy.access == Access::Disabled
                || self
                    .targets
                    .iter()
                    .all(|(h, pin)| h.profile.group != *name || pin.is_some()))
    }

    pub(super) fn verification_row(&self, pin: Option<&str>, p: Colors, cx: &Context<Self>) -> Div {
        if let Some(pin) = pin {
            return col().w_full().flex_none().child(
                p.note(pin.to_owned())
                    .debug_selector(|| "mcp-fingerprint".into())
                    .font_family(crate::terminal::themes::UI_MONO)
                    .w_full()
                    .whitespace_normal(),
            );
        }
        let busy = self.verification.is_some();
        col()
            .w_full()
            .flex_none()
            .gap_2()
            .child(
                row()
                    .gap_2()
                    .justify_between()
                    .flex_wrap()
                    .child(
                        p.note("Verify the SSH fingerprint before granting access.")
                            .whitespace_normal(),
                    )
                    .child(
                        p.pill(
                            "mcp-verify-host",
                            if busy { "Verifying…" } else { "Verify Host" },
                        )
                        .text_color(rgb(BLUE))
                        .when(busy, |b| b.opacity(0.5).cursor_default())
                        .when(!busy, |b| {
                            b.on_click(cx.listener(|s, _, w, cx| s.verify(w, cx)))
                        }),
                    ),
            )
            .when_some(self.verification_error.clone(), |d, message| {
                d.child(
                    p.note(message)
                        .w_full()
                        .whitespace_normal()
                        .text_color(rgb(p.error)),
                )
            })
    }

    fn verify(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.verification.is_some() {
            return;
        }
        let Some((host, None)) = self.targets.iter().find(|(h, _)| Some(h.id) == self.host) else {
            return;
        };
        let host = host.clone();
        self.message = None;
        self.error = None;
        self.verification_error = None;
        let synced = match self.vault.mcp_verification_candidate(&host) {
            Ok(candidate) => candidate,
            Err(e) => {
                self.refresh(w, cx);
                self.error = Some(e.to_string());
                return;
            }
        };
        let endpoint = host.profile.target.endpoint.clone();
        let job = self
            .executor
            .spawn(async move { terust_ssh::server_host_key(&endpoint).await });
        self.verification = Some(cx.spawn_in(w, async move |weak, cx| {
            let key = match job.await.map_err(anyhow::Error::from).and_then(|r| r) {
                Ok(key) => key,
                Err(e) => {
                    let _ = weak.update_in(cx, |s, _, cx| {
                        s.verification = None;
                        s.verification_error = Some(e.to_string());
                        cx.notify();
                    });
                    return;
                }
            };
            let (detail, can_trust) = verification_details(&key, synced.as_deref());
            let (title, buttons): (_, &[&str]) = if can_trust {
                ("Trust this SSH host?", &["Cancel", "Trust Host"])
            } else {
                ("SSH fingerprint mismatch", &["Close"])
            };
            let Ok(answer) = weak.update_in(cx, |_, w, cx| {
                w.prompt(PromptLevel::Warning, title, Some(&detail), buttons, cx)
            }) else {
                return;
            };
            let confirmed = answer.await == Ok(1) && can_trust;
            let _ = weak.update_in(cx, |s, w, cx| {
                s.verification = None;
                if confirmed {
                    match s
                        .vault
                        .confirm_mcp_host(&host, synced.as_deref(), &key.fingerprint)
                    {
                        Ok(()) => cx.set_global(KnownHostsChanged),
                        Err(e) => {
                            s.refresh(w, cx);
                            s.error = Some(e.to_string());
                            return;
                        }
                    }
                } else if !can_trust {
                    s.verification_error =
                        Some("Fingerprint mismatch. The host was not trusted.".into());
                }
                s.refresh(w, cx);
            });
        }));
        cx.notify();
    }
}
