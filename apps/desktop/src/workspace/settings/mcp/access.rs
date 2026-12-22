use super::super::terminal::switch;
use super::*;

const MODES: [Access; 3] = [Access::ReadOnly, Access::AskBeforeChanges, Access::Full];

pub(super) fn summary(mode: Access) -> &'static str {
    match mode {
        Access::Disabled => "Disabled",
        Access::ReadOnly => "Read Only",
        Access::AskBeforeChanges => "Ask Before Changes",
        Access::Full => "Full Access",
        Access::Ask => "Ask Before Changes · Every command",
        Access::SnippetsOnly => "Ask Before Changes · Shared snippets only (preapproved)",
    }
}

pub(super) fn file_summary(policy: &Policy) -> String {
    let level = match policy.files {
        Files::Disabled => return "Off".into(),
        Files::Read => "Read only",
        Files::Write if policy.access == Access::Full => "Read and write",
        Files::Write => "Ask before writing",
    };
    format!("{level} ({})", policy.root)
}

fn level(mode: Access) -> Access {
    match mode {
        Access::Ask | Access::SnippetsOnly => Access::AskBeforeChanges,
        _ => mode,
    }
}

fn files_enabled(mode: Access) -> Files {
    match mode {
        Access::ReadOnly => Files::Read,
        Access::Disabled => Files::Disabled,
        _ => Files::Write,
    }
}

fn select(policy: &mut Policy, mode: Access) {
    if mode == Access::Disabled {
        *policy = Policy::default();
        return;
    }
    if mode == Access::ReadOnly {
        policy.snippets.clear();
    }
    // Preserve an older, narrower SFTP grant even when changing advanced options.
    if policy.files != Files::Disabled && policy.files == files_enabled(policy.access) {
        policy.files = files_enabled(mode);
    }
    policy.access = mode;
}

impl Panel {
    fn set_access(&mut self, mode: Access, cx: &mut Context<Self>) {
        select(&mut self.policy, mode);
        if level(mode) != Access::AskBeforeChanges {
            self.advanced_access = false;
        }
        self.message = None;
        cx.notify();
    }

    pub(super) fn access_controls(&self, body: Div, p: Colors, cx: &Context<Self>) -> Div {
        let mode = self.policy.access;
        let on = mode != Access::Disabled;
        let mut body = body.child(
            switch(p, "mcp-enable-host", "Enable host access", on).on_click(cx.listener(
                move |s, _, _, cx| {
                    let next = if on {
                        Access::Disabled
                    } else {
                        Access::AskBeforeChanges
                    };
                    s.set_access(next, cx);
                },
            )),
        );
        let note = |text| p.note(text).w_full().flex_none().whitespace_normal();
        if !on {
            return body.child(note("This client cannot see or use this host."));
        }
        body = body.child(row().justify_between().child("Access level").child(pick(
            "mcp-mode",
            Selection::Value(level(mode)),
            MODES.map(|m| (summary(m).into(), m)).into(),
            None,
            |s, choice, _, cx| {
                if level(s.policy.access) != choice {
                    s.set_access(choice, cx);
                }
            },
            cx,
        )));
        body = body.child(note(match mode {
            Access::ReadOnly => "Only built-in system queries and authorized file reads. Other commands and scripts are blocked.",
            Access::AskBeforeChanges => "Built-in system queries run automatically. Other commands, scripts and file changes need approval.",
            Access::Ask => "Approve every command, shared script and file change.",
            Access::SnippetsOnly => "Only shared scripts can run, without approval. File changes still need approval.",
            Access::Full => "Commands, shared scripts and shells run without approval. Shell access is not limited to the SFTP folder.",
            Access::Disabled => unreachable!(),
        }));
        if level(mode) == Access::AskBeforeChanges {
            let label = if self.advanced_access {
                "Hide advanced options"
            } else {
                "Advanced options"
            };
            body = body.child(row().child(p.pill("mcp-access-options", label).on_click(
                cx.listener(|s, _, _, cx| {
                    s.advanced_access = !s.advanced_access;
                    cx.notify();
                }),
            )));
            if self.advanced_access {
                for (id, restriction, label) in [
                    (
                        "mcp-every",
                        Access::Ask,
                        "Require approval for every command",
                    ),
                    (
                        "mcp-only",
                        Access::SnippetsOnly,
                        "Allow only shared snippets",
                    ),
                ] {
                    body = body.child(
                        Checkbox::new(id)
                            .checked(mode == restriction)
                            .label(label)
                            .on_click(cx.listener(move |s, check: &bool, _, cx| {
                                s.set_access(
                                    if *check {
                                        restriction
                                    } else {
                                        Access::AskBeforeChanges
                                    },
                                    cx,
                                );
                            })),
                    );
                }
            }
        }
        let files = self.policy.files != Files::Disabled;
        body = body.child(
            switch(p, "mcp-files", "SFTP access", files).on_click(cx.listener(
                move |s, _, _, cx| {
                    s.policy.files = if files {
                        Files::Disabled
                    } else {
                        files_enabled(s.policy.access)
                    };
                    cx.notify();
                },
            )),
        );
        if files {
            let detail = match (self.policy.files, mode) {
                (Files::Read, Access::ReadOnly) => "Read only within this remote folder.",
                (Files::Read, _) => {
                    "Existing read-only limit retained. Turn SFTP off and on to use the host access level."
                }
                (_, Access::Full) => {
                    "Read and write in this folder. Uploading a local file always requires approval."
                }
                _ => "Read in this folder. Approve each write, upload or rename once.",
            };
            body = body.child(note(detail)).child(field(&self.root));
        }
        body
    }
}

#[cfg(test)]
mod tests {
    use super::{Access, Files, MODES, Policy, file_summary, level, select};

    #[test]
    fn three_levels_keep_v32_restrictions_and_remove_incompatible_permissions() {
        assert_eq!(MODES.len(), 3);
        for mode in [Access::Ask, Access::SnippetsOnly] {
            assert_eq!(level(mode), Access::AskBeforeChanges);
            let mut policy = Policy {
                access: mode,
                files: Files::Read,
                root: "/logs".into(),
                ..Default::default()
            };
            select(&mut policy, Access::AskBeforeChanges);
            assert_eq!(policy.files, Files::Read);
            assert!(file_summary(&policy).contains("Read only"));
            policy.files = Files::Write;
            policy.snippets.insert(1, vec![1]);
            select(&mut policy, Access::ReadOnly);
            assert!(policy.snippets.is_empty());
            assert_eq!(policy.files, Files::Read);
            select(&mut policy, Access::AskBeforeChanges);
            assert_eq!(policy.files, Files::Write);
            select(&mut policy, Access::Disabled);
            assert_eq!(policy, Policy::default());
        }
    }
}
