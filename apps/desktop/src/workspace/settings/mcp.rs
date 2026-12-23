use super::*;
use crate::agents;
#[cfg(target_os = "macos")]
use crate::agents::approval::notifications;
use terust_mcp::config::{ClientPlan, ClientStatus, Format, Transport};
use terust_model::Host;
use terust_vault::mcp::{Access, Client, Files, McpTarget as Target, Policy};

mod access;
mod jev;
mod verification;

enum SetupAction {
    CopyConfig(Format),
    CopyToken,
}

pub(super) struct Panel {
    vault: Vault,
    executor: tokio::runtime::Handle,
    verification: Option<Task<()>>,
    verification_error: Option<String>,
    name: Entity<InputState>,
    root: Entity<InputState>,
    kube_context: Entity<InputState>,
    kube_namespace: Entity<InputState>,
    jev: jev::Editor,
    selected: Option<i64>,
    host: Option<HostId>,
    policy: Policy,
    advanced_access: bool,
    targets: Vec<Target>,
    reveal_access: Option<ScrollHandle>,
    message: Option<String>,
    error: Option<String>,
    agent: Format,
    configured: Transport,
    setup: Transport,
    codex_path: Result<std::path::PathBuf, String>,
    status: Result<ClientStatus, String>,
    agent_client: Option<Client>,
    advanced: bool,
}
fn display(host: &Host) -> String {
    let p = &host.profile;
    if p.label.is_empty() {
        p.target.endpoint.to_string()
    } else {
        p.label.clone()
    }
}

fn route_details((host, verified): &Target) -> String {
    if host.profile.host_chain.is_empty() {
        return String::new();
    }
    let Some(route) = verified else {
        return "Host Chaining · Connect to this host in Hosts and verify each SSH key before granting access.".into();
    };
    let mut details = String::from("Jump hosts · Forwarding only");
    for hop in &route.jumps {
        details.push_str(&format!("\n{}\n{}", hop.target, hop.fingerprint));
    }
    details
}

fn agent_state(
    agent: Format,
    status: &Result<ClientStatus, String>,
    connected: bool,
) -> (&'static str, String, Option<&'static str>) {
    match status {
        Ok(ClientStatus::Missing) => (
            "Not configured",
            format!(
                "Connect {} with a private token. New clients start without host access.",
                agent.label()
            ),
            Some(match agent {
                Format::Codex => "Connect Codex",
                Format::Cursor => "Connect Cursor",
                Format::Claude => "Connect Claude Code",
            }),
        ),
        Ok(ClientStatus::Stale(issues)) => (
            "Needs repair",
            format!("{} needs repair ({})", agent.label(), issues.join(", ")),
            Some("Repair"),
        ),
        Ok(ClientStatus::OtherClient) => (
            "Other client",
            "This agent is configured for another Terust client.".into(),
            None,
        ),
        Err(e) => ("Check config", e.clone(), None),
        Ok(ClientStatus::Ready) if connected => (
            "Connected",
            format!("{} configuration verified.", agent.label()),
            None,
        ),
        Ok(ClientStatus::Ready) => (
            "Configured",
            "No active session. Restart the agent if it was open during setup.".into(),
            None,
        ),
    }
}

impl Panel {
    pub fn new(
        host: Option<HostId>,
        executor: tokio::runtime::Handle,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let vault = cx.global::<Store>().vault.clone();
        let name = cx.new(|cx| InputState::new(w, cx).placeholder("Client name, e.g. My Agent"));
        let root = cx.new(|cx| InputState::new(w, cx).placeholder("Absolute remote folder"));
        let mut panel = Self {
            vault,
            executor,
            verification: None,
            verification_error: None,
            name,
            root,
            kube_context: cx.new(|cx| InputState::new(w, cx).placeholder("Kubernetes context")),
            kube_namespace: cx.new(|cx| InputState::new(w, cx).placeholder("Namespace")),
            jev: jev::Editor::new(w, cx),
            host,
            selected: None,
            policy: Default::default(),
            advanced_access: false,
            targets: vec![],
            reveal_access: None,
            agent: Format::Codex,
            configured: Transport::Stdio,
            setup: if agents::http_running(cx) {
                Transport::Http
            } else {
                Transport::Stdio
            },
            codex_path: if cfg!(test) {
                Err("No test configuration selected.".into())
            } else {
                Format::Codex.path().map_err(|e| e.to_string())
            },
            status: Ok(ClientStatus::Missing),
            agent_client: None,
            advanced: false,
            message: None,
            error: None,
        };
        panel.reload(w, cx);
        #[cfg(target_os = "macos")]
        notifications::refresh(cx);
        cx.observe_window_activation(w, |s, w, cx| {
            if w.is_window_active() {
                #[cfg(target_os = "macos")]
                notifications::refresh(cx);
                s.refresh(w, cx);
            }
        })
        .detach();
        cx.observe_global_in::<crate::hosts::KnownHostsChanged>(w, |s, w, cx| s.refresh(w, cx))
            .detach();
        cx.observe_global::<agents::Changed>(|_, cx| cx.notify())
            .detach();
        panel
    }
    pub(super) fn open_access(
        &mut self,
        client: i64,
        host: HostId,
        scroll: &ScrollHandle,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected = Some(client);
        self.host = Some(host);
        self.reload(w, cx);
        if self.error.is_some() {
            self.selected = None;
            return;
        }
        if self.selected != Some(client) || self.host != Some(host) {
            self.selected = None;
            self.error = Some("The client or host was removed. Reopen Host access.".into());
            return;
        }
        // Custom clients have no linked installation card.
        self.advanced = self.agent_client.as_ref().map(|c| c.id) != Some(client);
        self.reveal_access = Some(scroll.clone());
    }

    fn reload(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.cancel_verification();
        self.message = None;
        self.error = None;
        self.check_agent(cx);
        let mut load = || -> anyhow::Result<()> {
            self.targets = self.vault.mcp_targets()?;
            let clients = self.vault.mcp_clients()?;
            if !clients.iter().any(|c| Some(c.id) == self.selected) {
                self.selected = self.agent_client.as_ref().or(clients.first()).map(|c| c.id);
            }
            if !self.targets.iter().any(|(h, _)| Some(h.id) == self.host) {
                self.host = self.targets.first().map(|(h, _)| h.id);
            }
            self.policy = if let Some(id) = self.selected {
                self.vault
                    .mcp_grants(id)?
                    .into_iter()
                    .find(|g| Some(g.host.id) == self.host)
                    .map(|g| g.policy)
                    .unwrap_or_default()
            } else {
                Policy::default()
            };
            self.advanced_access = matches!(self.policy.access, Access::Ask | Access::SnippetsOnly)
                || !self.policy.queries.disabled();
            let cluster = self.policy.queries.kubernetes.clone().unwrap_or_default();
            self.kube_context
                .update(cx, |i, cx| i.set_value(cluster.context, w, cx));
            self.kube_namespace
                .update(cx, |i, cx| i.set_value(cluster.namespace, w, cx));
            self.root.update(cx, |input, cx| {
                input.set_value(self.policy.root.clone(), w, cx)
            });
            Ok(())
        };
        if let Err(e) = load() {
            self.error = Some(e.to_string());
        }
        cx.notify();
    }
    fn plan(&self, agent: Format, explicit: Option<&Client>) -> Result<ClientPlan, String> {
        let path = if agent == Format::Codex {
            self.codex_path.clone()?
        } else if cfg!(test) {
            self.codex_path
                .as_ref()
                .map_err(Clone::clone)?
                .with_file_name(agent.label())
        } else {
            agent.path().map_err(|e| e.to_string())?
        };
        ClientPlan::prepare(agent, &path, &self.vault, explicit).map_err(|e| e.to_string())
    }

    pub(super) fn check_agent(&mut self, cx: &mut Context<Self>) {
        let plan = self.plan(self.agent, None);
        self.agent_client = plan.as_ref().ok().and_then(|p| p.client().cloned());
        self.configured = plan.as_ref().map(|p| p.transport()).unwrap_or_default();
        self.status = plan.map(|p| p.status().clone());
        cx.notify();
    }

    fn configure_agent(
        &mut self,
        agent: Format,
        explicit: Option<&Client>,
        mode: Transport,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.error = None;
        self.message = None;
        cx.notify();
        let plan = match self.plan(agent, explicit) {
            Ok(p) => p,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        if plan.status() == &ClientStatus::OtherClient {
            self.error = Some(format!(
                "{} is already linked to another client.",
                agent.label()
            ));
            return;
        }
        if mode == Transport::Http && !agents::http_running(cx) {
            self.error = Some("Start local HTTP first.".into());
            return;
        }
        let enabled = self.vault.mcp_enabled().unwrap_or(false);
        let action = match plan.status() {
            ClientStatus::Missing => "Connect",
            _ if plan.transport() != mode => "Switch",
            ClientStatus::Stale(_) => "Repair",
            _ if !enabled => "Connect",
            _ => {
                self.selected = plan.client().map(|c| c.id);
                self.reload(w, cx);
                self.message = Some(format!("{} is already configured.", agent.label()));
                return;
            }
        };
        let label = plan.client().map_or(agent.label(), |c| c.label.as_str());
        let notice = if enabled {
            "Existing host permissions stay unchanged."
        } else {
            "This enables MCP for all saved clients with their existing permissions."
        };
        let detail = format!(
            "Save the private token for {label} in {}. {notice} Restart the agent after saving.",
            plan.path().display()
        );
        let answer = w.prompt(
            PromptLevel::Warning,
            &format!("{action} {} via {}?", agent.label(), mode.label()),
            Some(&detail),
            &["Cancel", action],
            cx,
        );
        cx.spawn_in(w, async move |weak, cx| {
            if answer.await == Ok(1) {
                let _ = weak.update_in(cx, |s, w, cx| {
                    if mode == Transport::Http && !agents::http_running(cx) {
                        s.error = Some("Local HTTP stopped. Check again.".into());
                    } else {
                        match plan.apply_as(&s.vault, mode) {
                            Ok(client) => {
                                s.selected = Some(client.id);
                                s.agent = agent;
                                agents::refresh(cx);
                                s.reload(w, cx);
                                s.message = Some(format!(
                                    "Restart {} to load the {} configuration.",
                                    agent.label(),
                                    mode.label()
                                ));
                            }
                            Err(e) => {
                                s.error = Some(e.to_string());
                                s.check_agent(cx);
                            }
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }
    fn toggle_http(&mut self, enable: bool, w: &mut Window, cx: &mut Context<Self>) {
        match self.vault.enable_mcp_http(enable) {
            Ok(()) => {
                agents::refresh(cx);
                self.setup = if agents::http_running(cx) {
                    Transport::Http
                } else {
                    Transport::Stdio
                };
                self.reload(w, cx);
            }
            Err(e) => self.error = Some(e.to_string()),
        }
        cx.notify();
    }
    fn toggle(&mut self, enable: bool, w: &mut Window, cx: &mut Context<Self>) {
        if !enable {
            self.setup = Transport::Stdio;
        }
        match self.vault.enable_mcp(enable) {
            Ok(()) => {
                agents::refresh(cx);
                self.reload(w, cx);
            }
            Err(e) => self.error = Some(e.to_string()),
        }
        cx.notify();
    }
    fn add(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let label = self.name.read(cx).value();
        match self.vault.add_mcp_client(&label) {
            Ok(client) => {
                self.selected = Some(client.id);
                self.name.update(cx, |s, cx| s.set_value("", w, cx));
                self.reload(w, cx);
                self.message = Some("Client added. Configure your agent below.".into());
                agents::refresh(cx);
            }
            Err(e) => self.error = Some(e.to_string()),
        }
        cx.notify();
    }
    fn configure(
        &mut self,
        client: Client,
        action: SetupAction,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mode = self.setup;
        let warning = "The clipboard will contain a secret token with this client’s permissions. Paste it only into private MCP settings, never into chat.";
        let (button, title, detail) = match &action {
            SetupAction::CopyConfig(_) => ("Copy", "Copy configuration", warning.to_string()),
            SetupAction::CopyToken => ("Copy", "Copy token", warning.to_string()),
        };
        let answer = w.prompt(
            PromptLevel::Warning,
            &format!("{title} for {}?", client.label),
            Some(&detail),
            &["Cancel", button],
            cx,
        );
        cx.spawn(async move |weak, cx| {
            if answer.await != Ok(1) {
                return;
            }
            let _ = weak.update(cx, |s, cx| {
                let result = (|| -> anyhow::Result<_> {
                    anyhow::ensure!(s.vault.mcp_enabled()?, "MCP is disabled.");
                    anyhow::ensure!(
                        s.selected == Some(client.id),
                        "Client changed. Please retry."
                    );
                    let token = s.vault.mcp_token(&client)?;
                    match action {
                        SetupAction::CopyConfig(format) => {
                            cx.write_to_clipboard(ClipboardItem::new_string(
                                format.configuration_for(mode, &token)?,
                            ));
                            Ok("Configuration copied. Keep the token private.")
                        }
                        SetupAction::CopyToken => {
                            cx.write_to_clipboard(ClipboardItem::new_string(token.to_string()));
                            Ok("Token copied. Keep it private.")
                        }
                    }
                })();
                s.error = None;
                s.message = None;
                match result {
                    Ok(message) => s.message = Some(message.into()),
                    Err(e) => s.error = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn revoke(&mut self, id: i64, w: &mut Window, cx: &mut Context<Self>) {
        let answer = w.prompt(
            PromptLevel::Warning,
            "Revoke this client?",
            Some("Its token, connections and host permissions will be removed."),
            &["Cancel", "Revoke"],
            cx,
        );
        cx.spawn_in(w, async move |weak, cx| {
            if answer.await == Ok(1) {
                let _ = weak.update_in(cx, |s, w, cx| {
                    match s.vault.revoke_mcp_client(id) {
                        Ok(()) => {
                            s.reload(w, cx);
                            agents::refresh(cx);
                        }
                        Err(e) => s.error = Some(e.to_string()),
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }
    fn save(&mut self, group: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(client) = self.selected else { return };
        let Some(current) = self.targets.iter().find(|(h, _)| Some(h.id) == self.host) else {
            return;
        };
        let group_name = &current.0.profile.group;
        if !self.can_save(current, group) {
            return;
        }
        let targets = self
            .targets
            .iter()
            .filter(|(h, _)| {
                if group {
                    !group_name.is_empty() && h.profile.group == *group_name
                } else {
                    Some(h.id) == self.host
                }
            })
            .cloned()
            .collect::<Vec<_>>();
        let mut policy = self.policy.clone();
        if let Some(k) = &mut policy.queries.kubernetes {
            k.context = self.kube_context.read(cx).value().trim().into();
            k.namespace = self.kube_namespace.read(cx).value().trim().into();
        }
        policy.root = self.root.read(cx).value().trim().into();
        policy.group = group.then(|| group_name.clone());
        if policy.access == Access::Disabled {
            policy = Policy::default();
        }
        if policy.files == Files::Disabled {
            policy.root.clear();
        }
        let message = format!(
            "Save access for {}?",
            self.vault
                .mcp_clients()
                .unwrap_or_default()
                .into_iter()
                .find(|c| c.id == client)
                .map(|c| c.label)
                .unwrap_or_default()
        );
        let detail = format!(
            "{} · SFTP: {} · {} shared scripts · Logs: {}{}\n\n{}",
            access::summary(policy.access),
            access::file_summary(&policy),
            policy.snippets.len(),
            policy.logs,
            access::query_summary(&policy),
            targets
                .iter()
                .map(|target @ (h, _)| {
                    let mut line = format!("{}   {}", display(h), h.profile.target);
                    if !h.profile.host_chain.is_empty() {
                        line.push('\n');
                        line.push_str(&route_details(target));
                    }
                    line
                })
                .collect::<Vec<_>>()
                .join("\n")
        );
        let answer = w.prompt(
            PromptLevel::Warning,
            &message,
            Some(&detail),
            &["Cancel", "Save Access"],
            cx,
        );
        cx.spawn_in(w, async move |weak, cx| {
            if answer.await == Ok(1) {
                let _ = weak.update_in(cx, |s, w, cx| {
                    match s.vault.grant_mcp(client, &targets, &policy) {
                        Ok(()) => {
                            s.reload(w, cx);
                            s.message = Some("Access saved on this device.".into());
                            agents::refresh(cx);
                        }
                        Err(e) => s.error = Some(e.to_string()),
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }
    fn manual_setup(&self, client: Option<&Client>, p: Colors, cx: &Context<Self>) -> Div {
        let card = p
            .card()
            .debug_selector(|| "mcp-manual".into())
            .gap_3()
            .child(
                row()
                    .gap_2()
                    .child(p.heading("Manual setup"))
                    .child(p.note(self.setup.label()))
                    .when_some(client, |r, c| {
                        r.child(p.note(format!("·  {}", c.label)).min_w_0().truncate())
                    }),
            );
        // Build the preview and shareable instructions without reading a vault secret.
        let template = match Format::Cursor.configuration_for(self.setup, "<private token>") {
            Ok(text) => text,
            Err(e) => return card.child(p.note(e.to_string()).text_color(rgb(p.error))),
        };
        let instructions = format!(
            "Set up Terust as a local {transport} MCP server in your private user settings. \
             Adapt this JSON to your client’s format, preserving other servers. \
             Leave the token placeholder for me to fill in privately. Never ask for it in chat. \
             After I set the token and restart the client, call list_hosts to verify access.\n\n{template}",
            transport = self.setup.label()
        );
        let hint = if client.is_some() {
            "Instructions omit the token. Share them with your agent, then fill in the token privately. Copy JSON above includes the token."
        } else {
            "Instructions omit the token. Enable MCP and add a client to get a private token."
        };
        card.child(p.note(hint).w_full().flex_none().whitespace_normal())
            .child(
                row()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        primary("mcp-instructions", "Copy Instructions").on_click(cx.listener(
                            move |s, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    instructions.clone(),
                                ));
                                s.message = Some("Instructions copied without a token.".into());
                                s.error = None;
                                cx.notify();
                            },
                        )),
                    )
                    .when_some(client.cloned(), |r, client| {
                        r.child(button("mcp-token", "Copy Token").on_click(cx.listener(
                            move |s, _, w, cx| {
                                s.configure(client.clone(), SetupAction::CopyToken, w, cx)
                            },
                        )))
                    }),
            )
            .child(
                col()
                    .debug_selector(|| "mcp-template".into())
                    .w_full()
                    .flex_none()
                    .rounded(px(8.))
                    .bg(rgb(p.canvas))
                    .p_3()
                    .font_family(crate::terminal::themes::UI_MONO)
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .children(template.lines().map(|line| {
                        div()
                            .w_full()
                            .min_w_0()
                            .flex_none()
                            .whitespace_normal()
                            .child(line.to_owned())
                    })),
            )
            .child(
                p.note("Restart your agent and call list_hosts to verify access.")
                    .debug_selector(|| "mcp-verify".into())
                    .w_full()
                    .flex_none()
                    .whitespace_normal(),
            )
    }
    fn permissions(&mut self, client: &Client, p: Colors, cx: &Context<Self>) -> Div {
        let Some(current @ (host, pin)) =
            self.targets.iter().find(|(h, _)| Some(h.id) == self.host)
        else {
            return p
                .card()
                .debug_selector(|| "mcp-permissions".into())
                .child(p.note("Save a host in Hosts to configure permissions."));
        };
        let target = &host.profile.target;
        let mut body = p
            .card()
            .when_some(self.reveal_access.take(), |body, scroll| {
                // Custom clients have extra cards above this one. Measure once
                // after layout so later edits do not disturb manual scrolling.
                body.child(
                    canvas(
                        move |bounds, w, cx| {
                            let y = scroll.offset().y + scroll.bounds().top() - bounds.top();
                            w.defer(cx, move |w, _| {
                                scroll.set_offset(point(px(0.), y));
                                w.refresh();
                            });
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
            })
            .gap_3()
            .child(
                row()
                    .justify_between()
                    .gap_2()
                    .child(
                        row()
                            .min_w_0()
                            .gap_2()
                            .child(p.heading("Host access"))
                            .child(p.note(format!("·  {}", client.label)).min_w_0().truncate()),
                    )
                    .child(pick(
                        "mcp-host",
                        Selection::Value(host.id),
                        self.targets
                            .iter()
                            .map(|(h, _)| (display(h).into(), h.id))
                            .collect(),
                        None,
                        |s, id, w, cx| {
                            s.host = Some(id);
                            s.reload(w, cx);
                        },
                        cx,
                    )),
            )
            .child(
                p.note(format!("{}@{}", target.username, target.endpoint))
                    .debug_selector(|| "mcp-endpoint".into())
                    .w_full()
                    .h(px(21.))
                    .flex_none()
                    .truncate(),
            )
            .when(
                pin.is_some() || host.profile.host_chain.is_empty(),
                |body| {
                    body.child(self.verification_row(
                        pin.as_ref().map(|r| r.fingerprint.as_str()),
                        p,
                        cx,
                    ))
                },
            )
            .when(!host.profile.host_chain.is_empty(), |body| {
                body.child(
                    p.note(route_details(current))
                        .debug_selector(|| "mcp-route".into())
                        .w_full()
                        .flex_none()
                        .whitespace_normal(),
                )
            });
        let mode = self.policy.access;
        body = self.access_controls(body, p, cx);
        if mode != Access::Disabled {
            body = body.child(
                checkbox("mcp-logs")
                    .checked(self.policy.logs)
                    .label("Allow access to this client’s own session logs")
                    .on_click(cx.listener(|s, b: &bool, _, cx| {
                        s.policy.logs = *b;
                        cx.notify();
                    })),
            );
            if mode != Access::ReadOnly
                && let Ok(scripts) = self.vault.snippets()
                && !scripts.is_empty()
            {
                body = body.child(p.heading("Shared snippets")).child(
                    p.note(
                        "Clients can read selected scripts. Editing a script invalidates access.",
                    )
                    .w_full()
                    .flex_none()
                    .whitespace_normal(),
                );
                for script in scripts {
                    let id = script.id;
                    let allowed = self.policy.allows(&script);
                    let code = script.script.clone();
                    body = body
                        .child(
                            checkbox(("share", id as usize))
                                .checked(allowed)
                                .label(script.label.clone())
                                .on_click(cx.listener(move |s, b: &bool, _, cx| {
                                    if *b {
                                        s.policy.allow_snippet(&script);
                                    } else {
                                        s.policy.snippets.remove(&id);
                                    }
                                    cx.notify();
                                })),
                        )
                        .when(allowed, |d| {
                            d.child(
                                p.note(code)
                                    .w_full()
                                    .flex_none()
                                    .whitespace_normal()
                                    .font_family(crate::terminal::themes::UI_MONO),
                            )
                        });
                }
            }
        }
        let group_ready = self.can_save(current, true);
        if !host.profile.group.is_empty() {
            let note = if group_ready {
                format!(
                    "Apply to Group affects current members of “{}” only.",
                    host.profile.group
                )
            } else {
                "Verify every host in this group before granting group access.".into()
            };
            body = body.child(p.note(note).w_full().flex_none().whitespace_normal());
        }
        body.child(
            row()
                .justify_end()
                .gap_2()
                .when(!host.profile.group.is_empty(), |d| {
                    d.child(
                        button("mcp-group", "Apply to Group")
                            .when(!group_ready, |b| b.opacity(0.45).cursor_default())
                            .when(group_ready, |b| {
                                b.on_click(cx.listener(|s, _, w, cx| s.save(true, w, cx)))
                            }),
                    )
                })
                .child(
                    primary("mcp-save", "Save Access")
                        .when(pin.is_none(), |b| b.opacity(0.45).cursor_default())
                        .when(pin.is_some(), |b| {
                            b.on_click(cx.listener(|s, _, w, cx| s.save(false, w, cx)))
                        }),
                ),
        )
    }
}
impl Render for Panel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette();
        let enabled = self.vault.mcp_enabled().unwrap_or(false);
        let reports = agents::reports(cx);
        let clients = self.vault.mcp_clients().unwrap_or_default();
        let connected = enabled
            && self
                .agent_client
                .as_ref()
                .is_some_and(|c| reports.iter().any(|(_, r)| r.client == c.id));
        let running = agents::http_running(cx);
        let http = self.vault.mcp_http_enabled().unwrap_or(false);
        if !running {
            self.setup = Transport::Stdio;
        }
        let (mut status, mut detail, mut action) = agent_state(self.agent, &self.status, connected);
        let existing = matches!(
            self.status,
            Ok(ClientStatus::Ready | ClientStatus::Stale(_))
        );
        if existing {
            detail = format!("{} · {detail}", self.configured.label());
            if self.configured == Transport::Http && !running {
                status = "HTTP stopped";
                detail = "Start local HTTP or switch this agent to stdio.".into();
                action = None;
            } else if !enabled && matches!(self.status, Ok(ClientStatus::Ready)) {
                status = "MCP disabled";
                detail = "Enable MCP to resume the saved connection.".into();
                action = None;
            }
        }
        let switch = existing && self.setup != self.configured;
        if switch {
            action = Some(if self.setup == Transport::Http {
                "Switch to HTTP"
            } else {
                "Switch to stdio"
            });
        }
        let warning = self.status.is_err() || matches!(self.status, Ok(ClientStatus::Stale(_)));
        let toggle = if enabled {
            button("mcp-toggle", "Disable").text_color(rgb(p.error))
        } else {
            primary("mcp-toggle", "Enable")
        }
        .on_click(cx.listener(move |s, _, w, cx| s.toggle(!enabled, w, cx)));
        let http_status = match (running, http) {
            (true, _) => "Local HTTP · Running",
            (false, true) => "Local HTTP · Unavailable",
            _ => "Local HTTP · Off",
        };
        let hint = if running {
            "Keep Desktop open for HTTP. Switching requires confirmation."
        } else {
            "stdio works without a listener. Starting HTTP keeps existing configurations unchanged."
        };
        let http_buttons = row()
            .gap_2()
            .when(http && !running, |r| {
                r.child(
                    button("mcp-retry", "Retry")
                        .on_click(cx.listener(|s, _, w, cx| s.toggle_http(true, w, cx))),
                )
            })
            .child(
                button("mcp-http", if http { "Stop HTTP" } else { "Start HTTP" })
                    .on_click(cx.listener(move |s, _, w, cx| s.toggle_http(!http, w, cx))),
            );
        let copy_url = button("mcp-url", "Copy URL").on_click(cx.listener(|s, _, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(terust_mcp::http::endpoint()));
            s.message = Some("Local URL copied without a token.".into());
            cx.notify();
        }));
        let transport = pick(
            "mcp-transport",
            Selection::Value(self.setup),
            vec![
                ("HTTP".into(), Transport::Http),
                ("stdio".into(), Transport::Stdio),
            ],
            None,
            |s, t, _, cx| {
                s.setup = t;
                s.message = None;
                cx.notify();
            },
            cx,
        );
        let card = p
            .card()
            .gap_2()
            .child(
                row()
                    .justify_between()
                    .child(p.heading("MCP Server"))
                    .child(toggle),
            )
            .when(enabled, |card| {
                card.child(
                    row()
                        .gap_2()
                        .flex_wrap()
                        .justify_between()
                        .child(
                            p.note(http_status)
                                .when(running, |d| d.text_color(rgb(p.success))),
                        )
                        .child(http_buttons),
                )
                .when(running, |d| {
                    d.child(
                        row()
                            .justify_between()
                            .flex_wrap()
                            .child(p.note(terust_mcp::http::endpoint()))
                            .child(copy_url),
                    )
                    .child(
                        row()
                            .justify_between()
                            .child("Setup transport")
                            .child(transport),
                    )
                })
                .child(
                    p.note(hint)
                        .w_full()
                        .line_height(px(20.))
                        .whitespace_normal(),
                )
            });
        #[cfg(target_os = "macos")]
        let card = card.when_some(notifications::setting(cx), |card, (on, hint)| {
            card.child(
                checkbox("mcp-notifications")
                    .debug_selector(|| "mcp-notifications".into())
                    .checked(on)
                    .label("Notify me of pending approvals")
                    .on_click(|enabled, _, cx| notifications::toggle(*enabled, cx)),
            )
            .child(p.note(hint).w_full().whitespace_normal())
        });
        let mut page = stack()
            .child(card)
            .child(
                p.card()
                    .gap_3()
                    .child(
                        row()
                            .justify_between()
                            .child(pick(
                                "mcp-agent",
                                Selection::Value(self.agent),
                                [Format::Codex, Format::Claude, Format::Cursor]
                                    .into_iter()
                                    .map(|a| (a.label().into(), a))
                                    .collect(),
                                None,
                                |s, a, w, cx| {
                                    s.agent = a;
                                    s.selected = None;
                                    s.reload(w, cx);
                                },
                                cx,
                            ))
                            .child(
                                p.note(status)
                                    .debug_selector(move || format!("mcp-status-{status}"))
                                    .when(connected, |d| d.text_color(rgb(p.success)))
                                    .when(warning, |d| d.text_color(rgb(p.warning))),
                            ),
                    )
                    .child(p.note(detail).w_full().whitespace_normal())
                    .child(
                        row()
                            .gap_2()
                            .flex_wrap()
                            .when_some(action, |r, label| {
                                let id = if switch {
                                    "mcp-switch"
                                } else if matches!(self.status, Ok(ClientStatus::Stale(_))) {
                                    "mcp-repair"
                                } else {
                                    "mcp-connect"
                                };
                                r.child(primary(id, label).on_click(cx.listener(|s, _, w, cx| {
                                    s.configure_agent(s.agent, None, s.setup, w, cx)
                                })))
                            })
                            .child(button("mcp-check", "Check again").on_click(cx.listener(
                                |s, _, w, cx| {
                                    s.message = None;
                                    s.error = None;
                                    s.refresh(w, cx);
                                },
                            )))
                            .child(
                                button(
                                    "mcp-advanced",
                                    if self.advanced {
                                        "Hide clients"
                                    } else {
                                        "Manage clients"
                                    },
                                )
                                .on_click(cx.listener(
                                    |s, _, w, cx| {
                                        s.advanced = !s.advanced;
                                        if !s.advanced {
                                            s.selected = s.agent_client.as_ref().map(|c| c.id);
                                            s.reload(w, cx);
                                        }
                                        cx.notify();
                                    },
                                )),
                            ),
                    ),
            )
            .when_some(self.error.clone().or_else(|| agents::error(cx)), |d, e| {
                d.child(p.note(e).text_color(rgb(p.error)).whitespace_normal())
            })
            .when_some(self.message.clone(), |d, msg| {
                d.child(p.note(msg).text_color(rgb(p.success)).whitespace_normal())
            });
        if !enabled {
            if self.advanced {
                page = page.child(self.manual_setup(None, p, cx));
            }
            return page.child(self.jev_card(p, cx));
        }
        let selected = clients.iter().find(|c| Some(c.id) == self.selected);
        if !self.advanced {
            let linked = selected.filter(|c| self.agent_client.as_ref() == Some(*c));
            return page
                .when_some(linked, |d, client| d.child(self.permissions(client, p, cx)))
                .child(self.jev_card(p, cx));
        }
        let mut card = p.card().gap_3().child(p.heading("Clients")).child(
            row()
                .gap_2()
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .debug_selector(|| "mcp-name".into())
                        .child(field(&self.name)),
                )
                .child(
                    primary("mcp-add", "Add Client")
                        .on_click(cx.listener(|s, _, w, cx| s.add(w, cx))),
                ),
        );
        if let Some(client) = selected {
            let id = client.id;
            let connected = reports.iter().any(|(_, r)| r.client == id);
            let status = if connected { "Connected" } else { "Offline" };
            let client = client.clone();
            let codex = client.clone();
            let install_client = client.clone();
            card = card
                .child(div().w_full().h(px(1.)).flex_none().bg(rgb(p.edge)))
                .child(
                    row()
                        .justify_between()
                        .gap_2()
                        .child(pick(
                            "mcp-client",
                            Selection::Value(client.id),
                            clients
                                .iter()
                                .map(|c| (c.label.clone().into(), c.id))
                                .collect(),
                            None,
                            |s, id, w, cx| {
                                s.selected = Some(id);
                                s.reload(w, cx);
                            },
                            cx,
                        ))
                        .child(
                            row()
                                .gap(px(6.))
                                .flex_none()
                                .child(div().size(px(6.)).rounded_full().bg(rgb(if connected {
                                    p.success
                                } else {
                                    p.placeholder
                                })))
                                .child(
                                    p.note(status)
                                        .when(connected, |d| d.text_color(rgb(p.success))),
                                ),
                        ),
                )
                .child(
                    row()
                        .gap_2()
                        .flex_wrap()
                        .child(pick(
                            "mcp-install",
                            Selection::Action("Install…"),
                            vec![
                                ("Codex".into(), Format::Codex),
                                ("Cursor".into(), Format::Cursor),
                                ("Claude Code".into(), Format::Claude),
                            ],
                            None,
                            move |s, v, w, cx| {
                                s.configure_agent(v, Some(&install_client), s.setup, w, cx)
                            },
                            cx,
                        ))
                        .child(button("mcp-toml", "Copy Codex TOML").on_click(cx.listener(
                            move |s, _, w, cx| {
                                s.configure(
                                    codex.clone(),
                                    SetupAction::CopyConfig(Format::Codex),
                                    w,
                                    cx,
                                )
                            },
                        )))
                        .child(button("mcp-json", "Copy JSON").on_click(cx.listener(
                            move |s, _, w, cx| {
                                s.configure(
                                    client.clone(),
                                    SetupAction::CopyConfig(Format::Cursor),
                                    w,
                                    cx,
                                )
                            },
                        )))
                        .child(
                            row().flex_grow().justify_end().child(
                                button("mcp-revoke", "Revoke")
                                    .text_color(rgb(p.error))
                                    .on_click(cx.listener(move |s, _, w, cx| s.revoke(id, w, cx))),
                            ),
                        ),
                );
        }
        page.child(card)
            .child(self.manual_setup(selected, p, cx))
            .when_some(selected, |d, client| {
                d.child(self.permissions(client, p, cx))
            })
            .child(self.jev_card(p, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{ClientPlan, ClientStatus, Format, Panel, Root, Vault, agent_state, preferences};
    use gpui::{AppContext, Modifiers, TestAppContext, VisualTestContext, px, size};

    #[gpui::test]
    fn jev_is_opt_in_and_forgets_the_key_when_disabled(cx: &mut TestAppContext) {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
        vault
            .save_desktop_preferences(r#"{"session_logs":true}"#)
            .unwrap();
        cx.update(gpui_component::init);
        cx.update(|cx| {
            preferences::install(vault.clone(), cx);
            crate::agents::install(
                vault.clone(),
                &dir.path().join("vault"),
                runtime.handle().clone(),
                cx,
            );
        });
        let window = cx.add_window(|w, cx| {
            let panel = cx.new(|cx| Panel::new(None, runtime.handle().clone(), w, cx));
            Root::new(panel, w, cx)
        });
        let mut ui = VisualTestContext::from_window(window.into(), cx);
        ui.simulate_resize(size(px(900.), px(1500.)));
        ui.run_until_parked();
        for width in [900., 500.] {
            ui.simulate_resize(size(px(width), px(1500.)));
            ui.run_until_parked();
            for id in [
                "mcp-toggle",
                "mcp-agent",
                "mcp-check",
                "mcp-advanced",
                "mcp-jev-save",
            ] {
                let bounds = ui.debug_bounds(id).expect(id);
                assert_eq!(bounds.size.height, px(28.), "{id} at {width}");
            }
            let key = ui.debug_bounds("mcp-jev-key").unwrap();
            let enable = ui.debug_bounds("mcp-jev-save").unwrap();
            assert_eq!(key.size.height, enable.size.height);
            assert_eq!(key.top(), enable.top());
            assert!(key.right() + px(6.) <= enable.left());
            assert_eq!(
                enable.right(),
                ui.debug_bounds("mcp-toggle").unwrap().right()
            );
            assert!(
                !ui.debug_bounds("mcp-check")
                    .unwrap()
                    .intersects(&ui.debug_bounds("mcp-advanced").unwrap())
            );
        }
        let click = |ui: &mut VisualTestContext, id: &'static str| {
            let point = ui.debug_bounds(id).expect(id).center();
            ui.simulate_click(point, Modifiers::default());
            ui.run_until_parked();
        };
        click(&mut ui, "mcp-jev-save");
        assert!(vault.jev_settings().unwrap().is_none());
        click(&mut ui, "mcp-jev-key");
        ui.simulate_input("samplekey");
        ui.run_until_parked();
        click(&mut ui, "mcp-jev-save");
        let settings = vault.jev_settings().unwrap().unwrap();
        assert_eq!(vault.open_jev_key(&settings).unwrap().as_str(), "samplekey");
        assert!(!settings.cache);
        assert!(
            !vault
                .desktop_preferences()
                .unwrap()
                .unwrap()
                .contains("samplekey")
        );
        click(&mut ui, "mcp-jev-cache");
        assert!(vault.jev_settings().unwrap().unwrap().cache);
        ui.update(|_, cx| {
            preferences::install(vault.clone(), cx);
            assert!(preferences::get(cx).logs);
            assert!(preferences::get(cx).mcp_jev.is_some());
        });
        click(&mut ui, "mcp-jev-save");
        assert!(vault.jev_settings().unwrap().is_none());
        assert!(ui.debug_bounds("mcp-jev-key").is_some());
        assert!(!vault.mcp_enabled().unwrap());
    }

    #[gpui::test]
    fn host_access_opens_the_selected_clients_granted_and_disabled_hosts(cx: &mut TestAppContext) {
        use super::super::{HostsPage, SettingsWindow, SshClient, Workspace};
        use std::sync::Arc;
        use terust_model::{Authentication, Endpoint, HostProfile, KnownHosts, SshTarget};
        use terust_vault::mcp::{Access, Policy};

        let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
        vault.enable_mcp(true).unwrap();
        let first = vault.add_mcp_client("First").unwrap();
        let second = vault.add_mcp_client("Second").unwrap();
        let mut profile = HostProfile {
            label: "Gateway".into(),
            group: String::new(),
            agent_forwarding: false,
            host_chain: Vec::new(),
            ssh_theme: None,
            telnet: None,
            backspace: Default::default(),
            target: SshTarget {
                username: "test".into(),
                auth: Authentication::Password,
                endpoint: Endpoint {
                    address: "gateway.invalid".into(),
                    port: 22,
                },
            },
        };
        let gateway = vault.save(None, &profile).unwrap();
        vault.trust(&profile.target.endpoint, "gateway").unwrap();
        vault
            .grant_mcp(
                first.id,
                &vault.mcp_targets().unwrap(),
                &Policy {
                    access: Access::Ask,
                    ..Default::default()
                },
            )
            .unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let ssh = SshClient::new(runtime.handle().clone(), Arc::new(vault.clone()));
        cx.update(gpui_component::init);
        cx.update(|cx| preferences::install(vault.clone(), cx));
        let window = cx.add_window(|w, cx| {
            let hosts = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
            let owner = cx.new(|cx| Workspace::new(hosts, ssh, w, cx));
            Root::new(owner, w, cx)
        });
        let mut main = VisualTestContext::from_window(window.into(), cx);
        main.simulate_resize(size(px(1000.), px(800.)));
        main.run_until_parked();
        let mut click = |key: &'static str| {
            let point = main.debug_bounds(key).expect(key).center();
            main.simulate_click(point, Modifiers::default());
            main.run_until_parked();
        };
        click("agents-tab");
        click("agents-access");
        click("vault-tab");
        profile.label = "New private host with a long name behind the gateway".into();
        profile.target.endpoint.address = "private.invalid".into();
        profile.host_chain.push(gateway);
        let dest = vault.save(None, &profile).unwrap();
        vault.trust(&profile.target.endpoint, "private").unwrap();
        click("agents-tab");
        click("permission-disabled-2-2");
        let handle = cx.update(|cx| cx.global::<SettingsWindow>().handle);
        let mut settings = VisualTestContext::from_window(handle, cx);
        settings.run_until_parked();
        let check = |ui: &mut VisualTestContext, client, host, access| {
            ui.update(|_, cx| {
                let view = cx.global::<SettingsWindow>().view.upgrade().unwrap();
                let panel = view.read(cx).mcp.as_ref().unwrap().read(cx);
                assert_eq!(panel.selected, Some(client));
                assert_eq!(panel.host, Some(host));
                assert_eq!(panel.policy.access, access);
            });
            let target = ui.debug_bounds("mcp-endpoint").unwrap();
            assert!(
                target.top() >= px(0.) && target.bottom() < px(680.),
                "{target:?}"
            );
        };
        check(&mut settings, second.id, dest, Access::Disabled);
        assert!(settings.debug_bounds("mcp-route").is_some());
        assert!(settings.debug_bounds("mcp-mode").is_none());
        let toggle = |ui: &mut VisualTestContext, key: &'static str| {
            let point = ui.debug_bounds(key).expect(key).center();
            ui.simulate_click(point, Modifiers::default());
            ui.run_until_parked();
        };
        toggle(&mut settings, "mcp-enable-host");
        check(&mut settings, second.id, dest, Access::AskBeforeChanges);
        let mode = settings.debug_bounds("mcp-mode").unwrap();
        let host = settings.debug_bounds("mcp-host").unwrap();
        assert_eq!(mode.size.height, px(28.));
        assert_eq!(
            mode.size.height,
            settings.debug_bounds("mcp-save").unwrap().size.height
        );
        assert_eq!(mode.size, host.size);
        assert_eq!(mode.left(), host.left());
        toggle(&mut settings, "mcp-mode");
        let first_option = settings.debug_bounds("mcp-mode-option-0").unwrap();
        let selected = settings.debug_bounds("mcp-mode-option-1").unwrap();
        assert_eq!(first_option.left(), selected.left());
        assert!(first_option.bottom() <= selected.top());
        toggle(&mut settings, "mcp-mode-option-0");
        check(&mut settings, second.id, dest, Access::ReadOnly);
        assert_eq!(settings.debug_bounds("mcp-mode").unwrap().size, mode.size);
        assert!(settings.debug_bounds("mcp-files").is_some());
        settings.simulate_resize(size(px(720.), px(680.)));
        settings.run_until_parked();
        let narrow_host = settings.debug_bounds("mcp-host").unwrap();
        assert_eq!(narrow_host.size, mode.size);
        assert!(narrow_host.right() < px(720.));
        assert_eq!(
            settings.debug_bounds("mcp-mode").unwrap().left(),
            narrow_host.left()
        );
        toggle(&mut settings, "mcp-host");
        let long_name = settings.debug_bounds("mcp-host-option-1").unwrap();
        assert!(long_name.right() < narrow_host.right());
        assert!(long_name.left() >= narrow_host.right() - px(320.));
        settings.simulate_keystrokes("escape");
        settings.run_until_parked();
        check(&mut settings, second.id, dest, Access::ReadOnly);
        toggle(&mut settings, "mcp-enable-host");
        check(&mut settings, second.id, dest, Access::Disabled);
        assert!(vault.mcp_grants(second.id).unwrap().is_empty());
        click("permission-1-1");
        check(&mut settings, first.id, gateway, Access::Ask);
        assert_eq!(vault.mcp_grants(first.id).unwrap().len(), 1);
    }

    #[gpui::test]
    fn http_opt_in_does_not_migrate_codex_without_confirmation(cx: &mut TestAppContext) {
        use terust_mcp::config::Transport;
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
        let original = ClientPlan::automatic(&path, &vault)
            .unwrap()
            .apply(&vault)
            .unwrap();
        let before = std::fs::read(&path).unwrap();
        cx.update(gpui_component::init);
        cx.update(|cx| {
            preferences::install(vault.clone(), cx);
            crate::agents::install(
                vault.clone(),
                &dir.path().join("vault"),
                runtime.handle().clone(),
                cx,
            );
        });
        let win = cx.add_window(|w, cx| {
            let panel = cx.new(|cx| {
                let mut p = Panel::new(None, runtime.handle().clone(), w, cx);
                p.codex_path = Ok(path.clone());
                p.reload(w, cx);
                p
            });
            Root::new(panel, w, cx)
        });
        let mut ui = VisualTestContext::from_window(win.into(), cx);
        ui.simulate_resize(size(px(900.), px(1100.)));
        ui.run_until_parked();
        let click = |ui: &mut VisualTestContext, id: &'static str| {
            let point = ui.debug_bounds(id).expect(id).center();
            ui.simulate_click(point, Modifiers::default());
            ui.run_until_parked();
        };
        assert!(!vault.mcp_http_enabled().unwrap());
        click(&mut ui, "mcp-http");
        assert!(vault.mcp_http_enabled().unwrap());
        click(&mut ui, "mcp-url");
        let url = ui.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap());
        assert_eq!(url, terust_mcp::http::endpoint());
        click(&mut ui, "mcp-switch");
        cx.simulate_prompt_answer("Cancel");
        ui.run_until_parked();
        assert_eq!(std::fs::read(&path).unwrap(), before);
        click(&mut ui, "mcp-switch");
        cx.simulate_prompt_answer("Switch");
        ui.run_until_parked();
        let plan = ClientPlan::automatic(&path, &vault).unwrap();
        assert_eq!(plan.client(), Some(&original));
        assert_eq!(plan.transport(), Transport::Http);
        click(&mut ui, "mcp-advanced");
        click(&mut ui, "mcp-instructions");
        let text = ui.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap());
        assert!(text.contains(&url) && text.contains("Bearer <private token>"));
        assert!(!text.contains(vault.mcp_token(&original).unwrap().as_str()));
        click(&mut ui, "mcp-http");
        assert!(!vault.mcp_http_enabled().unwrap());
        assert!(vault.mcp_enabled().unwrap());
        assert_eq!(
            ClientPlan::automatic(&path, &vault).unwrap().transport(),
            Transport::Http
        );
    }

    #[gpui::test]
    fn connect_codex_from_disabled_after_confirmation(cx: &mut TestAppContext) {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
        cx.update(gpui_component::init);
        cx.update(|cx| preferences::install(vault.clone(), cx));
        let win = cx.add_window(|w, cx| {
            let panel = cx.new(|cx| {
                let mut p = Panel::new(None, runtime.handle().clone(), w, cx);
                p.codex_path = Ok(path.clone());
                p.check_agent(cx);
                p
            });
            Root::new(panel, w, cx)
        });
        let mut ui = VisualTestContext::from_window(win.into(), cx);
        ui.simulate_resize(size(px(1100.), px(680.)));
        ui.run_until_parked();
        assert!(!vault.mcp_enabled().unwrap());
        assert!(ui.debug_bounds("mcp-name").is_none());
        assert!(ui.debug_bounds("mcp-template").is_none());
        assert!(ui.debug_bounds("mcp-install").is_none());
        let point = ui.debug_bounds("mcp-connect").unwrap().center();
        ui.simulate_click(point, Modifiers::default());
        ui.run_until_parked();
        assert!(!path.exists());
        cx.simulate_prompt_answer("Connect");
        ui.run_until_parked();
        assert!(ui.debug_bounds("mcp-status-Configured").is_some());
        let clients = vault.mcp_clients().unwrap();
        assert_eq!(clients.len(), 1);
        assert_eq!(clients[0].label, "Codex");
        assert!(vault.mcp_enabled().unwrap());
        assert!(vault.mcp_grants(clients[0].id).unwrap().is_empty());
        assert_eq!(
            ClientPlan::automatic(&path, &vault).unwrap().status(),
            &ClientStatus::Ready
        );
        let point = ui.debug_bounds("mcp-advanced").unwrap().center();
        ui.simulate_click(point, Modifiers::default());
        ui.run_until_parked();
        assert!(ui.debug_bounds("mcp-toml").is_some());
        assert!(ui.debug_bounds("mcp-json").is_some());
        let name = ui.debug_bounds("mcp-name").unwrap();
        let add = ui.debug_bounds("mcp-add").unwrap();
        let client = ui.debug_bounds("mcp-client").unwrap();
        let install = ui.debug_bounds("mcp-install").unwrap();
        let copy = ui.debug_bounds("mcp-json").unwrap();
        let revoke = ui.debug_bounds("mcp-revoke").unwrap();
        assert_eq!(name.size.height, add.size.height);
        assert_eq!(client.size.height, install.size.height);
        // Text and button centers may round to different physical pixels.
        assert!((install.center().y - copy.center().y).abs() < px(1.));
        assert_eq!(add.right(), revoke.right());
        ui.simulate_resize(size(px(500.), px(820.)));
        ui.run_until_parked();
        let copy = ui.debug_bounds("mcp-json").unwrap();
        let revoke = ui.debug_bounds("mcp-revoke").unwrap();
        assert!(!copy.intersects(&revoke));
        assert_eq!(ui.debug_bounds("mcp-add").unwrap().right(), revoke.right());
        let template = ui.debug_bounds("mcp-template").unwrap();
        assert_eq!(template.right(), revoke.right());
        let instructions = ui.debug_bounds("mcp-instructions").unwrap();
        let token = ui.debug_bounds("mcp-token").unwrap();
        assert!(!instructions.intersects(&token));
        assert!(token.bottom() <= template.top());
        let card = ui.debug_bounds("mcp-manual").unwrap();
        let verify = ui.debug_bounds("mcp-verify").unwrap();
        assert!(
            verify.bottom() <= card.bottom() - px(19.),
            "{verify:?} {card:?}"
        );
    }

    #[gpui::test]
    fn codex_repair_confirms_and_rechecks_the_selected_client(cx: &mut TestAppContext) {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
        vault.enable_mcp(true).unwrap();
        let client = vault.add_mcp_client("Codex").unwrap();
        cx.update(gpui_component::init);
        cx.update(|cx| preferences::install(vault.clone(), cx));
        let mut view = None;
        let win = cx.add_window(|w, cx| {
            let panel = cx.new(|cx| {
                let mut p = Panel::new(None, runtime.handle().clone(), w, cx);
                p.codex_path = Ok(path.clone());
                p.check_agent(cx);
                p
            });
            view = Some(panel.clone());
            Root::new(panel, w, cx)
        });
        let mut ui = VisualTestContext::from_window(win.into(), cx);
        ui.simulate_resize(size(px(1100.), px(820.)));
        ui.run_until_parked();
        let click = |ui: &mut VisualTestContext, id: &'static str| {
            let point = ui.debug_bounds(id).expect(id).center();
            ui.simulate_click(point, Modifiers::default());
            ui.run_until_parked();
        };
        assert!(ui.debug_bounds("mcp-status-Not configured").is_some());
        let old = "[mcp_servers.terust]\ncommand='/old/Terust'\nargs=['mcp']\nenv={TERUST_MCP_TOKEN='expired'}\n";
        std::fs::write(&path, old).unwrap();
        click(&mut ui, "mcp-check");
        assert!(ui.debug_bounds("mcp-status-Needs repair").is_some());
        click(&mut ui, "mcp-repair");
        cx.simulate_prompt_answer("Cancel");
        ui.run_until_parked();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), old);
        click(&mut ui, "mcp-repair");
        cx.simulate_prompt_answer("Repair");
        ui.run_until_parked();
        assert!(ui.debug_bounds("mcp-status-Configured").is_some());
        // GPUI retains old debug bounds. Check the current view's action directly.
        ui.update(|_, cx| {
            let state = &view.as_ref().unwrap().read(cx).status;
            assert_eq!(agent_state(Format::Codex, state, false).2, None);
        });
        assert_eq!(
            ClientPlan::inspect(&path, &vault, &client)
                .unwrap()
                .status(),
            &ClientStatus::Ready
        );
        assert_eq!(
            agent_state(Format::Codex, &Ok(ClientStatus::Ready), true).0,
            "Connected"
        );
        assert!(vault.mcp_grants(client.id).unwrap().is_empty());
    }
}
