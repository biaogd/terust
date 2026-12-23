//! Use only the authenticated report for the decision and the original text.
//! Never infer risk from a command preview or from agent-supplied labels.
use super::{col, palette, visible};
use gpui::{Div, FontWeight, HighlightStyle, StyledText, div, prelude::*, px, rgb};
use terust_automation::ipc::{ApprovalDetail, ApprovalReason, JevIssue, RiskKind, RiskSpan};

fn label(kind: RiskKind) -> &'static str {
    match kind {
        RiskKind::Change => "May change files, processes or services",
        RiskKind::Delete => "May delete files or directories",
        RiskKind::Permissions => "May change file permissions or ownership",
        RiskKind::Service => "May change service state or configuration",
        RiskKind::Redirect => "Output redirection needs review",
        RiskKind::Elevated => "Requests a different user or higher privileges",
        RiskKind::Script => "Runs a script or interpreter",
        RiskKind::ToolPermission => "Automatic queries for this tool are disabled",
        RiskKind::Unverified => "Command or arguments not verified as read-only",
        RiskKind::Syntax => "Shell syntax could not be verified",
        RiskKind::Limit => "Request exceeds automatic review limits",
    }
}

fn colors(kind: RiskKind) -> (u32, u32) {
    let p = palette();
    match kind {
        RiskKind::Change
        | RiskKind::Delete
        | RiskKind::Permissions
        | RiskKind::Service
        | RiskKind::Redirect
        | RiskKind::Elevated => (p.error, p.error_bg),
        _ => (p.warning, p.warning_bg),
    }
}

// Escaping controls can change byte offsets. Convert each complete segment
// separately, preserving all unmarked text including the connection header.
fn escaped(raw: &str, spans: &[RiskSpan]) -> Option<(String, Vec<RiskSpan>)> {
    let mut text = String::new();
    let mut marks = Vec::new();
    let mut pos = 0;
    for span in spans {
        if span.range.is_empty() {
            return None;
        }
        text.push_str(&visible(raw.get(pos..span.range.start)?));
        let start = text.len();
        text.push_str(&visible(raw.get(span.range.clone())?));
        marks.push(RiskSpan {
            range: start..text.len(),
            kind: span.kind,
        });
        pos = span.range.end;
    }
    text.push_str(&visible(raw.get(pos..)?));
    Some((text, marks))
}

pub(super) fn render(raw: &str, detail: Option<&ApprovalDetail>) -> (Div, StyledText) {
    let p = palette();
    let (text, marks) = detail
        .and_then(|d| escaped(raw, &d.risks))
        .unwrap_or_else(|| (visible(raw), vec![]));
    let reason = match detail.map(|d| d.reason) {
        Some(ApprovalReason::EveryCommand) => "This host requires approval for every command.",
        Some(ApprovalReason::SharedSnippet) => "This shared snippet requires approval.",
        Some(ApprovalReason::FileChange) => "This operation changes remote files.",
        Some(ApprovalReason::LocalUpload) => {
            "Terust will read a local file and upload it to this host."
        }
        Some(ApprovalReason::Command) if !marks.is_empty() => "Allow Once runs the entire request.",
        _ => "Review the full request before allowing it.",
    };
    let mut reasons = col()
        .debug_selector(|| "approval-reason".into())
        .w_full()
        .flex_none()
        .gap_1()
        .whitespace_normal()
        .text_size(px(12.));
    let mut kinds = Vec::new();
    if let Some(issue) = detail.and_then(|d| d.jev) {
        let message = match issue {
            JevIssue::LowConfidence => "Jev’s read-only confidence did not exceed 90%.",
            JevIssue::Review => "Jev recommended reviewing this request.",
            JevIssue::KeyRejected => "TypeSafe denied access. Check the API key in MCP settings.",
            JevIssue::Timeout => "Jev did not respond within 2 seconds.",
            JevIssue::Unavailable => "Jev could not return a valid decision.",
        };
        reasons = reasons.child(
            div()
                .debug_selector(|| "approval-jev".into())
                .text_color(rgb(p.warning))
                .child(message),
        );
    }
    for mark in &marks {
        if !kinds.contains(&mark.kind) {
            kinds.push(mark.kind);
        }
    }
    for kind in kinds {
        reasons = reasons.child(
            div()
                .debug_selector(|| "approval-risk".into())
                .text_color(rgb(colors(kind).0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(label(kind)),
        );
    }
    let command = StyledText::new(text).with_highlights(marks.into_iter().map(|span| {
        let (fg, bg) = colors(span.kind);
        (
            span.range,
            HighlightStyle {
                color: Some(rgb(fg).into()),
                background_color: Some(rgb(bg).into()),
                font_weight: Some(FontWeight::SEMIBOLD),
                ..Default::default()
            },
        )
    }));
    (
        reasons.child(div().text_color(rgb(p.muted)).child(reason)),
        command,
    )
}

#[test]
fn escaped_highlights_respect_unicode_and_reject_invalid_offsets() {
    let raw = "用户@host:22\n\necho '\u{202e}'\nrm 旧文件;\tcustom";
    let start = raw.find("rm ").unwrap();
    let end = raw.find(';').unwrap();
    let risks = [
        RiskSpan {
            range: start..end,
            kind: RiskKind::Delete,
        },
        RiskSpan {
            range: raw.find("custom").unwrap()..raw.len(),
            kind: RiskKind::Unverified,
        },
    ];
    let (text, marks) = escaped(raw, &risks).unwrap();
    assert_eq!(text, visible(raw));
    assert_eq!(&text[marks[0].range.clone()], "rm 旧文件");
    assert_eq!(&text[marks[1].range.clone()], "custom");
    assert_ne!(marks[0].range, risks[0].range);
    assert!(escaped(raw, &[risks[1].clone(), risks[0].clone()]).is_none());
    for range in [0..1, 0..0, start..usize::MAX] {
        assert!(
            escaped(
                raw,
                &[RiskSpan {
                    range,
                    kind: RiskKind::Change
                }]
            )
            .is_none()
        );
    }
}
