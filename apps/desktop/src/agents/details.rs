use super::*;
use gpui_component::input::{Input, InputState};
use terust_vault::LogInfo;

#[cfg(test)]
mod tests;

pub(super) struct Detail {
    audit: Audit,
    transcript: Transcript,
}

enum Transcript {
    Missing,
    Unreadable,
    Recorded(LogInfo, Entity<InputState>),
}

pub(super) fn result_label(a: &Audit) -> String {
    match (a.outcome.as_str(), a.exit_code) {
        ("nonzero_exit", Some(code)) => format!("Exit {code}"),
        ("success", _) => "Success".into(),
        ("unknown", _) => "Unknown".into(),
        ("not_executed", _) => "Not run".into(),
        _ => a.outcome.clone(),
    }
}

fn outcome_note(a: &Audit) -> Option<&'static str> {
    let reason = a.error.as_deref().unwrap_or(&a.outcome);
    if a.outcome == "not_executed" {
        match reason {
            "timed_out" => return Some("The request timed out before execution."),
            "cancelled" => return Some("The request was cancelled before execution."),
            "exec_failed" => return Some("SSH could not start the command."),
            _ => {}
        }
    }
    Some(match reason {
        "timed_out" => {
            "The operation exceeded its time limit. A remote command may still be running."
        }
        "cancelled" => "The task was cancelled. A remote command may still be running.",
        "approval_required" => "Desktop was unavailable to approve this command.",
        "approval_denied" => "The command was declined before execution.",
        "approval_expired" => "The approval request expired before execution.",
        "host_key_changed" => "The SSH key did not match the trusted fingerprint.",
        "authentication_required" => "The saved SSH credentials could not complete authentication.",
        "connection_failed" => "The agent could not establish an SSH connection.",
        "nonzero_exit" => "The command returned a nonzero exit code.",
        "access_revoked" | "client_revoked" => "The agent’s permission was revoked.",
        "disconnected" => "The SSH connection closed during this operation.",
        _ if a.outcome == "unknown" => {
            "The remote result is unknown. Verify the remote state before retrying."
        }
        _ => return None,
    })
}

fn missing_note(audit: &Audit, enabled: bool) -> &'static str {
    if !matches!(
        audit.operation.as_str(),
        "exec" | "run_snippet" | "open_session"
    ) {
        return "File operations keep a summary only. File contents are never logged.";
    }
    if audit.outcome == "not_executed" || audit.outcome.starts_with("approval_") {
        return "The command did not run. No transcript was recorded.";
    }
    if enabled {
        "No transcript is available. This activity was not recorded or its log was removed. Earlier output cannot be recovered."
    } else {
        "No transcript is available. Enable Settings → Logs → Personal to record future commands and output on this device."
    }
}

impl ActivityPage {
    pub(super) fn agent_label(&self, a: &Audit) -> String {
        self.clients
            .get(&a.client)
            .cloned()
            .unwrap_or_else(|| format!("Revoked · #{}", a.client))
    }

    pub(super) fn host_label(&self, a: &Audit) -> String {
        a.host_label
            .clone()
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| format!("Unknown · #{}", a.host))
    }

    pub(super) fn open_detail(&mut self, id: i64, w: &mut Window, cx: &mut Context<Self>) {
        let Some(audit) = self.history.iter().find(|a| a.id == id).cloned() else {
            return;
        };
        let transcript = match self.vault.mcp_transcript(&audit) {
            Ok(Some((info, text))) => Transcript::Recorded(
                info,
                cx.new(|cx| {
                    InputState::new(w, cx)
                        .multi_line(true)
                        .soft_wrap(true)
                        .default_value(text.to_string())
                }),
            ),
            Ok(None) => Transcript::Missing,
            Err(_) => Transcript::Unreadable,
        };
        self.detail = Some(Detail { audit, transcript });
        self.focus.focus(w);
        cx.notify();
    }

    // A log can be cleared or pruned while its activity stays in the list.
    // Never leave its decrypted contents visible or switch to a different row.
    pub(super) fn refresh_detail(&mut self) {
        let Some(detail) = &mut self.detail else {
            return;
        };
        match self.history.iter().find(|a| a.id == detail.audit.id) {
            None => self.detail = None,
            Some(a) if a.log != detail.audit.log => {
                detail.audit = a.clone();
                detail.transcript = Transcript::Missing;
            }
            _ => {}
        }
    }

    pub(super) fn back(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.detail = None;
        self.focus.focus(w);
        cx.notify();
    }

    pub(super) fn detail_view(&self, detail: &Detail, cx: &Context<Self>) -> Stateful<Div> {
        let p = palette();
        let a = &detail.audit;
        let audit_id = a.id;
        let time = chrono::DateTime::from_timestamp(a.created, 0)
            .map(|t| {
                t.with_timezone(&chrono::Local)
                    .format("%Y-%m-%d %H:%M:%S %Z")
                    .to_string()
            })
            .unwrap_or_else(|| "—".into());
        let mut agent = self.agent_label(a);
        let mut host = self.host_label(a);
        if let Transcript::Recorded(info, _) = &detail.transcript {
            if !info.account.is_empty() {
                agent = info.account.clone();
            }
            if !info.host.is_empty() {
                host = info.host.clone();
            }
        }
        let color = match a.outcome.as_str() {
            "completed" | "success" => p.success,
            "timed_out" | "cancelled" | "unknown" => p.warning,
            _ => p.error,
        };
        let card = || col().rounded(px(15.)).bg(rgb(p.surface)).p(px(16.)).gap_3();
        let field = |name: &'static str, value: String| {
            col()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(
                    div()
                        .text_color(rgb(p.muted))
                        .text_size(px(12.))
                        .child(name),
                )
                .child(div().w_full().whitespace_normal().child(value))
        };
        let duration = if a.duration < 1000 {
            format!("{} ms", a.duration)
        } else {
            format!("{:.3} s", a.duration as f64 / 1000.)
        };
        let summary = card()
            .flex_none()
            .child(
                row()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .font_weight(FontWeight::BOLD)
                            .child(a.operation.clone()),
                    )
                    .child(div().text_color(rgb(color)).child(result_label(a))),
            )
            .child(
                row()
                    .gap_3()
                    .items_start()
                    .child(field("Agent", agent))
                    .child(field("Host", host)),
            )
            .child(
                row()
                    .gap_3()
                    .items_start()
                    .child(field("Recorded", time))
                    .child(field("Duration", duration)),
            )
            .when_some(a.error.as_ref(), |d, error| {
                d.child(
                    row()
                        .debug_selector(move || format!("activity-error-{audit_id}"))
                        .child(field("Reason", error.clone())),
                )
            })
            .when_some(a.exit_code, |d, code| {
                d.child(
                    row()
                        .debug_selector(move || format!("activity-exit-code-{audit_id}"))
                        .child(field("Exit code", code.to_string())),
                )
            })
            .when_some(outcome_note(a), |d, note| {
                d.child(
                    div()
                        .debug_selector(|| "activity-reason".into())
                        .text_color(rgb(p.muted))
                        .w_full()
                        .whitespace_normal()
                        .child(note),
                )
            });
        let log = card().child(div().font_weight(FontWeight::SEMIBOLD).child(
            if matches!(a.operation.as_str(), "exec" | "run_snippet") {
                "Command and output"
            } else {
                "Session log"
            },
        ));
        let log = match &detail.transcript {
            Transcript::Recorded(info, text) => log.flex_1().min_h(px(190.))
                .when(!info.detail.is_empty(), |d| d.child(div().text_color(rgb(p.muted)).w_full().whitespace_normal().child(info.detail.clone())))
                .child(div().flex_1().min_h_0().font_family(crate::terminal::themes::UI_MONO)
                    .debug_selector(|| "activity-transcript".into())
                    .child(Input::new(text).disabled(true).appearance(false).h_full())),
            Transcript::Missing => log.flex_none().child(div().debug_selector(|| "activity-no-transcript".into())
                .text_color(rgb(p.muted)).w_full().whitespace_normal().child(missing_note(a, preferences::get(cx).logs))),
            Transcript::Unreadable => log.flex_none().child(div().text_color(rgb(p.error)).whitespace_normal()
                .child("The encrypted log could not be opened. Check Keychain access and reopen this activity.")),
        };
        col()
            .id(("activity-detail", a.id as usize))
            .debug_selector(|| "activity-detail".into())
            .size_full()
            .gap_3()
            .overflow_y_scroll()
            .child(
                row()
                    .justify_between()
                    .flex_none()
                    .child(
                        row()
                            .id("activity-back")
                            .debug_selector(|| "activity-back".into())
                            .cursor_pointer()
                            .gap_2()
                            .h(px(32.))
                            .rounded_md()
                            .hover(|s| s.bg(rgb(p.hover)))
                            .child(icon("arrow-left", 16., p.ink))
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(18.))
                                    .child("Agent Activity"),
                            )
                            .on_click(cx.listener(|s, _, w, cx| s.back(w, cx))),
                    )
                    .child(div().text_color(rgb(p.muted)).child(format!("#{}", a.id))),
            )
            .child(summary)
            .child(log)
    }
}
