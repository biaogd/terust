use super::groups::{Group, Step};
use super::*;
use crate::ui::{caption, sidebar, sidebar_item};
use gpui_component::{
    button::{Button, ButtonVariants},
    input::Input,
    menu::{DropdownMenu, PopupMenuItem},
};

fn link(id: &'static str, title: &'static str) -> Stateful<Div> {
    row()
        .id(id)
        .debug_selector(move || id.into())
        .flex_none()
        .h(px(30.))
        .px_2()
        .rounded_md()
        .gap_1()
        .text_size(px(13.))
        .text_color(rgb(palette().info))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(palette().hover)))
        .child(title)
}
fn heading(title: &'static str, count: usize) -> Div {
    row()
        .mt_2()
        .gap_2()
        .flex_none()
        .h(px(32.))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(16.))
                .child(title),
        )
        .child(
            caption(count.to_string())
                .px_2()
                .rounded_md()
                .bg(rgb(palette().card)),
        )
        .child(div().flex_1())
}
fn empty(message: &'static str) -> Div {
    caption(message)
        .bg(rgb(palette().card))
        .p_5()
        .rounded_xl()
        .flex_none()
}
fn plural(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}
// Client labels are user-editable. Only match known names for presentation,
// never infer an identity or a permission from the icon.
fn client_icon(label: &str) -> Option<&'static str> {
    let name = label.trim().to_ascii_lowercase();
    match name.strip_suffix(" demo").unwrap_or(&name).trim_end() {
        "codex" | "codex cli" | "openai codex" => Some("agents/codex.svg"),
        "claude" | "claude code" | "claude-code" | "claude_code" | "claudecode" => {
            Some("agents/claude.svg")
        }
        "cursor" | "cursor ide" => Some("agents/cursor.svg"),
        _ => None,
    }
}

fn badge(id: i64, agent: &str, size: f32) -> Div {
    let tile = row().size(px(size)).flex_none().justify_center();
    if let Some(path) = client_icon(agent) {
        let source = ImageSource::Resource(Resource::Embedded(path.into()));
        return tile.child(img(source).size_full());
    }
    let color = [0x257fa6, 0x645bc2, 0x17816e][id.unsigned_abs() as usize % 3];
    tile.bg(rgb(color))
        .rounded_lg()
        .child(icon("agent", size * 0.65, 0xffffff))
}

impl Status {
    fn text(self) -> &'static str {
        match self {
            Self::Done => "Calls complete",
            Self::Denied => "Denied",
            Self::Expired => "Expired",
            Self::Failed => "Failed",
            Self::Unknown => "Unknown",
            Self::Running => "Running",
            Self::Approval => "Approval",
        }
    }
    fn color(self) -> u32 {
        let p = palette();
        match self {
            Self::Done => p.success,
            Self::Failed => p.error,
            Self::Expired | Self::Denied | Self::Unknown | Self::Approval => p.warning,
            Self::Running => p.info,
        }
    }
}
fn picker<T: Copy + PartialEq + 'static>(
    id: &'static str,
    title: &'static str,
    value: Option<T>,
    options: Vec<(T, String)>,
    apply: fn(&mut Filters, Option<T>),
    cx: &Context<ActivityPage>,
) -> impl IntoElement + use<T> {
    let weak = cx.weak_entity();
    let label = options
        .iter()
        .find(|(key, _)| Some(*key) == value)
        .map(|(_, label)| label.clone())
        .unwrap_or_else(|| title.into());
    Button::new(id)
        .ghost()
        .bg(rgb(palette().card))
        .child(
            row()
                .gap_1()
                .max_w(px(132.))
                .text_size(px(13.))
                .child(div().line_clamp(1).text_ellipsis().child(label))
                .child(icon("chevron-down", 12., palette().muted).flex_none()),
        )
        .dropdown_menu_with_anchor(Corner::TopRight, move |mut menu, _, _| {
            for (key, label) in std::iter::once((None, title.to_string()))
                .chain(options.iter().map(|(k, l)| (Some(*k), l.clone())))
            {
                let weak = weak.clone();
                menu = menu.item(PopupMenuItem::new(label).checked(value == key).on_click(
                    move |_, _, cx| {
                        let _ = weak.update(cx, |s, cx| {
                            apply(&mut s.filters, key);
                            s.scroll.set_offset(Point::default());
                            cx.notify()
                        });
                    },
                ));
            }
            menu
        })
}

impl ActivityPage {
    fn agent(&self, id: i64) -> String {
        self.clients
            .get(&id)
            .cloned()
            .unwrap_or_else(|| format!("Revoked · #{id}"))
    }
    fn settings(&self, cx: &Context<Self>) -> Stateful<Div> {
        link("manage-agents", "Manage agents")
            .bg(rgb(palette().card))
            .border_1()
            .border_color(rgb(palette().edge))
            .text_color(rgb(palette().ink))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Manage::Settings)))
    }
    fn sidebar(&self, tasks: &[Group], cx: &Context<Self>) -> Stateful<Div> {
        let p = palette();
        let mut nav = sidebar().id("agents-nav").h_full();
        for (page, id, label, glyph) in [
            (Page::Overview, "agents-overview", "Overview", "grid"),
            (Page::Activity, "agents-activity", "Activity", "log-time"),
            (Page::Access, "agents-access", "Host access", "key"),
        ] {
            nav = nav.child(
                sidebar_item(glyph, label)
                    .id(id)
                    .debug_selector(move || id.into())
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(p.hover)))
                    .when(self.page == page, |s| s.bg(rgb(p.selected)))
                    .on_click(
                        cx.listener(move |s, _, w, cx| s.navigate(page, Filters::default(), w, cx)),
                    ),
            );
        }
        let mut recent = col()
            .id("recent-agent-hosts")
            .gap(px(8.))
            .overflow_y_scroll()
            .flex_1()
            .min_h_0()
            .mt_3()
            .pt_4()
            .border_t_1()
            .border_color(rgb(p.line));
        let mut seen = BTreeSet::new();
        for step in tasks.iter().flat_map(|g| g.steps.iter().rev()) {
            let host = step.host();
            if !seen.insert(host) {
                continue;
            }
            if seen.len() == 1 {
                recent = recent.child(div().px_3().child("Recent hosts"))
            }
            recent = recent.child(
                sidebar_item("server", visible(step.label()))
                    .id(("recent-agent-host", host as usize))
                    .debug_selector(move || format!("recent-agent-host-{host}"))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(p.hover)))
                    .when(self.filters.host == Some(host), |s| s.bg(rgb(p.selected)))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.navigate(
                            Page::Activity,
                            Filters {
                                host: Some(host),
                                ..Default::default()
                            },
                            w,
                            cx,
                        )
                    })),
            );
            if seen.len() >= 8 {
                break;
            }
        }
        nav.child(recent).child(
            sidebar_item("external-link", "MCP Settings")
                .id("agents-settings")
                .debug_selector(|| "agents-settings".into())
                .cursor_pointer()
                .hover(|s| s.bg(rgb(p.hover)))
                .on_click(cx.listener(|_, _, _, cx| cx.emit(Manage::Settings))),
        )
    }

    fn clients_view(&self, cx: &Context<Self>) -> Div {
        let p = palette();
        let mut cards = row().flex_none().gap_3().flex_wrap();
        if self.clients.is_empty() {
            return empty("No agents configured. Connect a client in MCP Settings.");
        }
        for (&id, name) in &self.clients {
            let sessions = reports(cx).iter().filter(|(_, r)| r.client == id);
            let http = sessions.clone().any(|(_, r)| r.http);
            let stdio = sessions.clone().any(|(_, r)| !r.http);
            let transport = match (http, stdio) {
                (true, true) => "HTTP · stdio",
                (true, false) => "HTTP",
                (false, true) => "stdio",
                _ => "",
            };
            let online = http || stdio;
            let hosts = self
                .grants
                .get(&id)
                .map(|g| plural(g.len(), "host"))
                .unwrap_or_else(|| "Unavailable".into());
            cards = cards.child(
                col()
                    .id(("agent-card", id as usize))
                    .debug_selector(move || format!("agent-card-{id}"))
                    .flex_1()
                    .min_w(px(182.))
                    .max_w(px(370.))
                    .bg(rgb(p.card))
                    .rounded_xl()
                    .p_4()
                    .gap_3()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(p.hover)))
                    .child(
                        row()
                            .gap_3()
                            .child(badge(id, name, 36.))
                            .child(
                                col()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .line_clamp(1)
                                            .text_ellipsis()
                                            .child(visible(name)),
                                    )
                                    .child(
                                        caption(if online {
                                            "●  Connected"
                                        } else {
                                            "●  Offline"
                                        })
                                        .when(online, |s| s.text_color(rgb(p.success))),
                                    ),
                            )
                            .child(icon("chevron-right", 14., p.muted)),
                    )
                    .child(
                        row()
                            .gap_2()
                            .pt_2()
                            .border_t_1()
                            .border_color(rgb(p.line))
                            .child(icon("server", 14., p.muted))
                            .child(caption(hosts).flex_1())
                            .child(caption(transport)),
                    )
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.navigate(
                            Page::Access,
                            Filters {
                                agent: Some(id),
                                ..Default::default()
                            },
                            w,
                            cx,
                        )
                    })),
            );
        }
        cards
    }

    fn filter_options(&self, tasks: &[Group]) -> (BTreeMap<i64, String>, BTreeMap<i64, String>) {
        let mut agents = self.clients.clone();
        let mut hosts = BTreeMap::new();
        if self.page == Page::Activity {
            for task in tasks {
                agents
                    .entry(task.key.0)
                    .or_insert_with(|| self.agent(task.key.0));
                for step in &task.steps {
                    hosts
                        .entry(step.host())
                        .or_insert_with(|| visible(step.label()));
                }
            }
            // A grant may never have been used, or its last operation may
            // have aged out of the history. Never label a filtered view "All".
            if let Some(id) = self.filters.host {
                hosts.entry(id).or_insert_with(|| {
                    self.hosts
                        .get(&id)
                        .cloned()
                        .unwrap_or_else(|| format!("Unknown · #{id}"))
                });
            }
            if let Some(id) = self.filters.agent {
                agents.entry(id).or_insert_with(|| self.agent(id));
            }
        } else {
            hosts.clone_from(&self.hosts);
        }
        (agents, hosts)
    }

    fn filters(&self, tasks: &[Group], cx: &Context<Self>) -> Div {
        let (agents, hosts) = self.filter_options(tasks);
        row()
            .flex_wrap()
            .flex_none()
            .gap_2()
            .when(self.page == Page::Activity, |d| {
                d.child(
                    div()
                        .min_w(px(170.))
                        .flex_1()
                        .child(Input::new(&self.input).cleanable(true)),
                )
            })
            .child(picker(
                "filter-agent",
                "All agents",
                self.filters.agent,
                agents.into_iter().collect(),
                |f, v| f.agent = v,
                cx,
            ))
            .child(picker(
                "filter-host",
                "All hosts",
                self.filters.host,
                hosts.into_iter().collect(),
                |f, v| f.host = v,
                cx,
            ))
            .when(self.page == Page::Activity, |d| {
                d.child(picker(
                    "filter-result",
                    "All results",
                    self.filters.result,
                    std::iter::once((ResultFilter::Attention, "Needs attention".to_string()))
                        .chain(
                            [
                                Status::Denied,
                                Status::Expired,
                                Status::Running,
                                Status::Approval,
                                Status::Done,
                                Status::Failed,
                                Status::Unknown,
                            ]
                            .into_iter()
                            .map(|s| (ResultFilter::Status(s), s.text().into())),
                        )
                        .collect(),
                    |f, v| f.result = v,
                    cx,
                ))
                .child(picker(
                    "filter-period",
                    "All time",
                    self.filters.hours,
                    vec![(1, "Last hour".into()), (6, "Last 6 hours".into())],
                    |f, v| f.hours = v,
                    cx,
                ))
            })
            .when(self.page == Page::Access, |d| {
                d.child(self.reset_filters(cx))
            })
    }

    fn reset_filters(&self, cx: &Context<Self>) -> Stateful<Div> {
        link("clear-agent-filters", "Clear filters")
            .on_click(cx.listener(|s, _, w, cx| s.navigate(s.page, Default::default(), w, cx)))
    }

    fn access(&self, cx: &Context<Self>) -> Div {
        let p = palette();
        let mut body = col().gap_3().flex_none().child(caption(
            "Permissions are local to this device. Select a host to edit access in MCP Settings.",
        ));
        if self.clients.is_empty() {
            return empty("No agents configured.");
        }
        for (&id, label) in &self.clients {
            if self.filters.agent.is_some_and(|key| key != id) {
                continue;
            }
            let mut card = col()
                .flex_none()
                .bg(rgb(p.card))
                .rounded_xl()
                .p_4()
                .gap_3()
                .child(
                    row()
                        .gap_2()
                        .child(badge(id, label, 30.))
                        .child(
                            div()
                                .flex_1()
                                .line_clamp(1)
                                .text_ellipsis()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(label.clone()),
                        )
                        .child(link("agent-history", "Activity").on_click(cx.listener(
                            move |s, _, w, cx| {
                                s.navigate(
                                    Page::Activity,
                                    Filters {
                                        agent: Some(id),
                                        host: s.filters.host,
                                        ..Default::default()
                                    },
                                    w,
                                    cx,
                                )
                            },
                        )))
                        .child(
                            link("agent-revoke", "Revoke")
                                .text_color(rgb(p.error))
                                .on_click(cx.listener(move |s, _, w, cx| {
                                    if let Some(label) = s.clients.get(&id) {
                                        s.revoke(id, label, w, cx)
                                    }
                                })),
                        ),
                );
            let grants = self.grants.get(&id);
            if self.hosts.is_empty() {
                card = card.child(caption("No saved hosts"));
            }
            for (&host, label) in &self.hosts {
                if self.filters.host.is_some_and(|key| key != host) {
                    continue;
                }
                let grant = grants.and_then(|permissions| permissions.get(&host));
                card = card.child(
                    row()
                        .id(("permission", host as usize))
                        .debug_selector(move || format!("permission-{id}-{host}"))
                        .pt_3()
                        .min_h(px(43.))
                        .border_t_1()
                        .border_color(rgb(p.line))
                        .gap_3()
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(p.hover)))
                        .child(icon("server", 16., p.muted))
                        .child(
                            div()
                                .flex_1()
                                .line_clamp(1)
                                .text_ellipsis()
                                .min_w_0()
                                .child(label.clone()),
                        )
                        .when_some(grant, |d, grant| {
                            d.child(caption(grant.access))
                                .child(caption(grant.files))
                                .child(
                                    link("permission-history", "Activity")
                                        .debug_selector(move || {
                                            format!("permission-history-{id}-{host}")
                                        })
                                        .on_click(cx.listener(move |s, _, w, cx| {
                                            cx.stop_propagation();
                                            s.navigate(
                                                Page::Activity,
                                                Filters {
                                                    agent: Some(id),
                                                    host: Some(host),
                                                    ..Default::default()
                                                },
                                                w,
                                                cx,
                                            )
                                        })),
                                )
                        })
                        .when(grant.is_none(), |d| {
                            d.child(
                                caption(if grants.is_some() {
                                    "Disabled"
                                } else {
                                    "Unavailable"
                                })
                                .debug_selector(move || format!("permission-disabled-{id}-{host}")),
                            )
                        })
                        .child(icon("chevron-right", 14., p.muted))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(Manage::Access {
                                client: id,
                                host: terust_model::HostId(host),
                            });
                        })),
                );
            }
            for (peer, r) in reports(cx).iter().filter(|(_, r)| r.client == id) {
                let mut matching = r
                    .connections
                    .iter()
                    .filter(|(host, _)| self.filters.host.is_none_or(|id| id == *host))
                    .peekable();
                if matching.peek().is_none() {
                    continue;
                }
                let mut connections = col().id(("peer", *peer as usize)).gap_2();
                for (host, name) in matching {
                    let host = *host;
                    connections = connections.child(
                        row()
                            .debug_selector(move || format!("connection-{id}-{host}"))
                            .gap_2()
                            .child(
                                caption(format!("Connected · {}", visible(name)))
                                    .flex_1()
                                    .line_clamp(1)
                                    .text_ellipsis(),
                            )
                            .child(Self::action(
                                host as usize,
                                "Disconnect",
                                *peer,
                                Control::Disconnect(host),
                            )),
                    );
                }
                card = card.child(connections)
            }
            body = body.child(div().id(("agent-access", id as usize)).child(card));
        }
        body
    }

    fn step(&self, step: Step, cx: &Context<Self>) -> AnyElement {
        let status = step.status();
        let p = palette();
        let color = status.color();
        let glyph = match status {
            Status::Done => "transfer-done",
            Status::Running => "sync-arrows",
            Status::Approval => "shield",
            _ => "alert-circle",
        };
        let label = visible(step.command());
        let line = row()
            .gap_2()
            .px_2()
            .min_h(px(34.))
            .cursor_pointer()
            .rounded_md()
            .child(icon(glyph, 14., color).flex_none())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(crate::terminal::themes::UI_MONO)
                    .text_size(px(12.))
                    .line_clamp(1)
                    .text_ellipsis()
                    .child(label),
            )
            .child(caption(format!("{:.1} s", step.duration() as f64 / 1000.)).flex_none());
        match step {
            Step::Saved(a) => {
                let id = a.id;
                line.id(("audit", id as usize))
                    .debug_selector(move || format!("activity-row-{id}"))
                    .when(status != Status::Done, |d| {
                        d.child(caption(details::result_label(a)).text_color(rgb(color)))
                    })
                    .hover(|s| s.bg(rgb(p.hover)))
                    .child(icon("chevron-right", 13., p.muted))
                    .on_click(cx.listener(move |s, _, w, cx| s.open_detail(id, w, cx)))
                    .into_any_element()
            }
            Step::Live(peer, job) => {
                let id = job.id;
                let selected = self.selected == Some((peer, id));
                col()
                    .id(("live-operation", id as usize))
                    .rounded_md()
                    .bg(rgb(p.info_bg))
                    .child(
                        line.id(("active-job", id as usize))
                            .when(job.approval.is_some(), |d| {
                                d.child(link("review-approval", "Review").on_click(
                                    move |_, _, cx| {
                                        cx.stop_propagation();
                                        approval::review((peer, id), cx)
                                    },
                                ))
                            })
                            .child(Self::action(
                                id as usize,
                                "Cancel",
                                peer,
                                Control::Cancel(id),
                            ))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.selected = (!selected).then_some((peer, id));
                                cx.notify()
                            })),
                    )
                    .when(selected, |d| {
                        d.child(
                            caption(if job.preview.is_empty() {
                                "No recorded output".into()
                            } else {
                                visible(&job.preview)
                            })
                            .px_3()
                            .pb_2()
                            .w_full()
                            .whitespace_normal()
                            .font_family(crate::terminal::themes::UI_MONO),
                        )
                    })
                    .into_any_element()
            }
        }
    }

    fn task(&self, g: &Group, cx: &Context<Self>) -> Stateful<Div> {
        let p = palette();
        let key = g.key;
        let expanded = self.expanded.contains(&key);
        let agent = self.agent(key.0);
        let first = g.steps[0];
        let row_id = match first {
            Step::Live(_, j) => format!("live-task-{}", j.id),
            Step::Saved(a) => format!("saved-task-{}", a.id),
        };
        let mut subtitle = format!(
            "{}   ·   {}   ·   {}",
            agent,
            plural(g.hosts.len(), "host"),
            plural(g.steps.len(), "operation")
        );
        if self.page == Page::Activity
            && let Some(time) = chrono::DateTime::from_timestamp_millis(g.start)
        {
            subtitle.push_str(&format!(
                "   ·   {}",
                time.with_timezone(&chrono::Local).format("%b %-d %H:%M")
            ));
        }
        let seconds = (g.end - g.start).max(0) / 1000;
        let duration = if seconds < 60 {
            format!("{:.1} s", (g.end - g.start).max(0) as f64 / 1000.)
        } else {
            format!("{:02}:{:02}", seconds / 60, seconds % 60)
        };
        let header = row()
            .id("toggle-task")
            .debug_selector(move || row_id.clone())
            .h(px(68.))
            .flex_none()
            .px_4()
            .gap_3()
            .cursor_pointer()
            .rounded_t_xl()
            .when(!expanded, |d| d.rounded_b_xl())
            .when(expanded, |d| d.bg(rgb(p.hover)))
            .hover(|s| s.bg(rgb(p.selected)))
            .child(
                icon(
                    if expanded {
                        "chevron-down"
                    } else {
                        "chevron-right"
                    },
                    14.,
                    p.muted,
                )
                .flex_none(),
            )
            .child(badge(key.0, &agent, 32.))
            .child(
                col()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .line_clamp(1)
                            .text_ellipsis()
                            .child(visible(&g.title())),
                    )
                    .child(caption(subtitle).line_clamp(1).text_ellipsis()),
            )
            .child(
                caption(g.status.text())
                    .text_color(rgb(g.status.color()))
                    .font_weight(FontWeight::SEMIBOLD)
                    .rounded_md()
                    .px_2()
                    .py_1()
                    .bg(rgb(p.surface)),
            )
            .child(
                div()
                    .w(px(48.))
                    .text_right()
                    .text_size(px(12.))
                    .child(duration),
            )
            .on_click(cx.listener(move |s, _, _, cx| {
                if !s.expanded.remove(&key) {
                    s.expanded.insert(key);
                }
                cx.notify()
            }));
        let mut card = col()
            .id(SharedString::from(format!("task-{key:?}")))
            .flex_none()
            .rounded_xl()
            .overflow_hidden()
            .bg(rgb(p.card))
            .child(header);
        if expanded {
            for &host in &g.hosts {
                let mut steps = g
                    .steps
                    .iter()
                    .copied()
                    .filter(|s| s.host() == host)
                    .peekable();
                let name = visible(steps.peek().unwrap().label());
                let hidden = self.collapsed.contains(&(key, host));
                let host_row = row()
                    .id(("toggle-host", host as usize))
                    .w(px(154.))
                    .gap_2()
                    .h(px(34.))
                    .flex_none()
                    .cursor_pointer()
                    .child(
                        icon(
                            if hidden {
                                "chevron-right"
                            } else {
                                "chevron-down"
                            },
                            12.,
                            p.muted,
                        )
                        .flex_none(),
                    )
                    .child(icon("server", 14., p.muted).flex_none())
                    .child(
                        caption(name)
                            .line_clamp(1)
                            .text_ellipsis()
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if !s.collapsed.remove(&(key, host)) {
                            s.collapsed.insert((key, host));
                        }
                        cx.notify()
                    }));
                card = card.child(
                    row()
                        .items_start()
                        .mx_4()
                        .gap_2()
                        .py_2()
                        .border_t_1()
                        .border_color(rgb(p.line))
                        .child(host_row)
                        .when(!hidden, |d| {
                            d.child(
                                col()
                                    .min_w_0()
                                    .flex_1()
                                    .children(steps.map(|step| self.step(step, cx))),
                            )
                        }),
                );
            }
            let targets: Vec<_> = g
                .steps
                .iter()
                .filter_map(|step| match step {
                    Step::Live(peer, job) => Some((*peer, job.id)),
                    _ => None,
                })
                .collect();
            if targets.len() > 1 {
                let description = format!(
                    "Request cancellation of {} active operations in {}? Remote processes may continue. Later calls will not be cancelled.",
                    targets.len(),
                    visible(&g.title())
                );
                card = card.child(
                    row()
                        .justify_end()
                        .px_3()
                        .py_1()
                        .border_t_1()
                        .border_color(rgb(p.line))
                        .child(
                            link("cancel-active-steps", "Cancel active operations")
                                .text_color(rgb(p.error))
                                .on_click(cx.listener(move |_, _, w, cx| {
                                    let answer = w.prompt(
                                        PromptLevel::Warning,
                                        "Cancel active operations?",
                                        Some(&description),
                                        &["Keep running", "Cancel operations"],
                                        cx,
                                    );
                                    let targets = targets.clone();
                                    cx.spawn(async move |weak, cx| {
                                        if answer.await == Ok(1) {
                                            let _ = weak.update(cx, |_, cx| {
                                                for (peer, id) in targets {
                                                    send(peer, Control::Cancel(id), cx)
                                                }
                                            });
                                        }
                                    })
                                    .detach()
                                })),
                        ),
                );
            }
        }
        card
    }
}

impl Render for ActivityPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette();
        let tasks = groups::collect(&self.history, reports(cx));
        if !self.expanded.is_empty() || !self.collapsed.is_empty() {
            let keys: BTreeSet<_> = tasks.iter().map(|g| g.key).collect();
            self.expanded.retain(|k| keys.contains(k));
            self.collapsed.retain(|(k, _)| keys.contains(k));
        }
        let title = match self.page {
            Page::Overview => "Agents",
            Page::Activity => "Activity",
            Page::Access => "Host access",
        };
        let mut body = col()
            .id("agent-activity")
            .debug_selector(|| "agent-activity".into())
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .px_6()
            .py_5()
            .gap_3()
            .child(
                row()
                    .mb_1()
                    .flex_none()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(22.))
                            .font_weight(FontWeight::BOLD)
                            .child(title),
                    )
                    .child(if self.page == Page::Activity {
                        self.reset_filters(cx)
                    } else {
                        self.settings(cx)
                    }),
            );
        if let Some(message) = self.error.clone().or_else(|| error(cx)) {
            body = body.child(div().text_color(rgb(p.error)).child(message))
        }
        match self.page {
            Page::Overview => {
                let active = tasks.iter().filter(|g| g.live());
                let count = active.clone().count();
                body = body
                    .child(self.clients_view(cx))
                    .child(
                        heading("Running now", count)
                            .debug_selector(|| "agents-running".into())
                            .child(
                                link("view-agent-activity", "View activity")
                                    .child(icon("chevron-right", 13., p.info))
                                    .on_click(cx.listener(|s, _, w, cx| {
                                        s.navigate(Page::Activity, Default::default(), w, cx)
                                    })),
                            ),
                    )
                    .when(count == 0, |d| d.child(empty("No operations running")))
                    .children(active.map(|g| self.task(g, cx)));
                let attention = tasks.iter().filter(|g| g.attention());
                let count = attention.clone().count();
                body = body
                    .child(
                        heading("Needs attention", count)
                            .debug_selector(|| "agents-attention".into())
                            .when(count > 0, |d| {
                                d.child(link("review-issues", "Review").on_click(cx.listener(
                                    |s, _, w, cx| {
                                        s.navigate(
                                            Page::Activity,
                                            Filters {
                                                result: Some(ResultFilter::Attention),
                                                ..Default::default()
                                            },
                                            w,
                                            cx,
                                        )
                                    },
                                )))
                            }),
                    )
                    .when(count == 0, |d| d.child(empty("Nothing needs attention")))
                    .children(attention.take(3).map(|g| self.task(g, cx)));
            }
            Page::Activity => {
                let query = self.input.read(cx).value().trim().to_lowercase();
                let since = self
                    .filters
                    .hours
                    .map(|h| chrono::Utc::now().timestamp_millis() - h * 3600000);
                let found: Vec<_> = tasks
                    .iter()
                    .filter(|g| {
                        self.filters.agent.is_none_or(|id| id == g.key.0)
                            && since.is_none_or(|t| g.live() || g.end >= t)
                            && self.filters.result.is_none_or(|result| match result {
                                ResultFilter::Attention => g.attention(),
                                ResultFilter::Status(status) => g.status == status,
                            })
                            && g.matches(self.filters.host, &query, &self.agent(g.key.0))
                    })
                    .collect();
                let count = found.iter().map(|g| g.steps.len()).sum();
                let matches = found.len();
                body = body
                    .child(self.filters(&tasks, cx))
                    .child(
                        caption(format!(
                            "{}  ·  {}  ·  Running and the latest {} recorded operations",
                            plural(found.len(), "task"),
                            plural(count, "operation"),
                            terust_vault::mcp::RECENT_ACTIVITY_LIMIT
                        ))
                        .debug_selector(move || format!("activity-matches-{matches}-{count}")),
                    )
                    .when(found.is_empty(), |d| d.child(empty("No matching activity")))
                    .children(found.into_iter().map(|g| self.task(g, cx)));
            }
            Page::Access => body = body.child(self.filters(&tasks, cx)).child(self.access(cx)),
        }
        row()
            .id("agents-page")
            .relative()
            .size_full()
            .bg(rgb(p.canvas))
            .text_color(rgb(p.ink))
            .text_size(px(14.))
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                if e.keystroke.key == "escape" && s.detail.is_some() {
                    s.back(w, cx);
                    cx.stop_propagation();
                    w.prevent_default()
                }
            }))
            .child(self.sidebar(&tasks, cx))
            .child(body)
            .when_some(self.detail.as_ref(), |d, detail| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .bg(gpui::rgba(0x00000040))
                        .occlude()
                        .on_mouse_down(MouseButton::Left, cx.listener(|s, _, w, cx| s.back(w, cx))),
                )
                .child(
                    div()
                        .debug_selector(|| "activity-drawer".into())
                        .absolute()
                        .top_0()
                        .right_0()
                        .bottom_0()
                        .w(relative(0.4))
                        .min_w(px(340.))
                        .max_w(px(420.))
                        .p_4()
                        .bg(rgb(p.surface))
                        .occlude()
                        .child(self.detail_view(detail, cx)),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::client_icon;
    use gpui::AssetSource;
    use std::collections::BTreeSet;
    use terust_mcp::config::Format;

    #[gpui::test]
    fn host_filter_scopes_connections_and_survives_empty_history(cx: &mut gpui::TestAppContext) {
        use super::{ActivityPage, ClientsChanged, Page, Permission, Report, Shared, Vault};
        use gpui::{AppContext, Modifiers, VisualTestContext};
        use gpui_component::Root;

        let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let dir = tempfile::tempdir().unwrap();
        cx.update(gpui_component::init);
        cx.update(|cx| {
            crate::preferences::install(vault.clone(), cx);
            crate::agents::install(
                vault.clone(),
                &dir.path().join("vault"),
                rt.handle().clone(),
                cx,
            );
        });
        vault.enable_mcp(true).unwrap();
        let client = vault.add_mcp_client("Test").unwrap().id;
        vault.add_mcp_client("Other").unwrap();
        let mut view = None;
        let win = cx.add_window(|w, cx| {
            cx.global::<Shared>().0.clone().update(cx, |hub, _| {
                hub.reports = vec![(
                    9,
                    Report {
                        client,
                        http: true,
                        label: "Test".into(),
                        jobs: vec![],
                        connections: vec![(2, "East".into()), (3, "West".into())],
                        revision: 0,
                    },
                )];
            });
            let page = cx.new(|cx| {
                let mut page = ActivityPage::new(vault.clone(), w, cx);
                page.page = Page::Access;
                page.filters.agent = Some(client);
                page.filters.host = Some(3);
                page.hosts.insert(2, "East".into());
                page.hosts.insert(3, "West".into());
                page.grants.insert(
                    client,
                    std::collections::BTreeMap::from([(
                        3,
                        Permission {
                            access: "Full access",
                            files: "SFTP off",
                        },
                    )]),
                );
                page
            });
            view = Some(page.clone());
            Root::new(page, w, cx)
        });
        let view = view.unwrap();
        let mut ui = VisualTestContext::from_window(win.into(), cx);
        ui.run_until_parked();
        ui.update(|_, cx| {
            let page = view.read(cx);
            let (_, hosts) = page.filter_options(&[]);
            assert_eq!(hosts.len(), 2);
            assert_eq!(hosts[&2], "East");
            assert_eq!(hosts[&3], "West");
            assert_eq!(page.grants[&client].len(), 1);
        });
        assert!(ui.debug_bounds("permission-1-2").is_none());
        assert!(ui.debug_bounds("connection-1-2").is_none());
        assert!(ui.debug_bounds("connection-1-3").is_some());
        let grant = ui.debug_bounds("permission-history-1-3").unwrap().center();
        ui.simulate_click(grant, Modifiers::default());
        ui.run_until_parked();
        assert!(ui.debug_bounds("activity-matches-0-0").is_some());
        ui.update(|_, cx| {
            let page = view.read(cx);
            assert_eq!(page.filters.host, Some(3));
            assert_eq!(page.filter_options(&[]).1[&3], "West");
        });
        vault.revoke_mcp_client(client).unwrap();
        ui.update(|_, cx| cx.set_global(ClientsChanged));
        ui.run_until_parked();
        ui.update(|_, cx| {
            view.update(cx, |page, cx| {
                let (agents, hosts) = page.filter_options(&[]);
                assert_eq!(agents[&client], "Revoked · #1");
                assert_eq!(hosts[&3], "Unknown · #3");
                page.page = Page::Access;
                page.refresh_data(cx);
                assert_eq!(page.filters.agent, None);
                assert_eq!(page.filters.host, None);
                assert_eq!(page.clients.len(), 1);
            })
        });
    }

    #[test]
    fn agent_badges_resolve_distinct_embedded_assets_for_clients_and_demos() {
        let mut assets = BTreeSet::new();
        for client in [Format::Codex, Format::Claude, Format::Cursor] {
            let label = client.label();
            let path = client_icon(label).unwrap();
            assert_eq!(client_icon(&format!("  {label} Demo  ")), Some(path));
            assert_eq!(client_icon(&label.to_ascii_uppercase()), Some(path));
            let data = crate::icons::Icons.load(path).unwrap().unwrap();
            assert!(assets.insert(data));
        }
        for name in ["Claude", "Claude Code", "claude-code", "Claude Code Demo"] {
            assert_eq!(client_icon(name), Some("agents/claude.svg"));
        }
        for other in [
            "",
            "Custom",
            "巡检助手·华东",
            "Codex-Proxy-Observability-East-Cluster-Production-2026-12-17",
            "My Codex Proxy",
            "Cursorless",
            "Claude Desktop",
        ] {
            assert_eq!(client_icon(other), None);
        }
    }
}
