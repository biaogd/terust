use super::*;
use Action::*;
impl Demo {
    pub(super) fn window(&self, size: Size) -> View {
        let body = Size {
            width: size.width,
            height: size.height - 100.,
        };
        let page = match self.screen {
            Docker => self.manager(body),
            Terminal => self.terminal_view(body),
            Hosts => self.hosts(body),
            Settings => self.settings(body),
        };
        let mut root = col([
            self.header(size.width),
            rule(),
            page.height(body.height),
            rule(),
            self.footer(),
        ])
        .width(size.width)
        .height(size.height)
        .bg(BG)
        .color(FG);
        if let Some((popup, x, y)) = self.popup {
            let mut backdrop = col([])
                .at(0., 0.)
                .width(size.width)
                .height(size.height)
                .click(Dismiss)
                .right_click(Dismiss);
            if matches!(popup, Popup::Confirm(..) | Popup::Uninstall) {
                backdrop = backdrop.bg_alpha(0x030911, 154)
            }
            root = root.child(backdrop);
            root = root.children(self.popups(popup, x, y, size))
        }
        root
    }

    fn header(&self, width: f32) -> View {
        let tab = |t: Screen, name: String, k, s| {
            row([
                row([icon(k, 17.), text(name).flex()])
                    .flex()
                    .gap(8.)
                    .pad(10., 0.)
                    .height(34.)
                    .click(Tab(t)),
                ib("x", Close(t)).width(26.),
            ])
            .width(s)
            .height(34.)
            .radius(9.)
            .bg(if self.screen == t { ACTIVE } else { PANEL })
            .color(if self.screen == t { MINT } else { 0xbac6d6 })
            .hover(HOVER)
        };
        let mut bar = row([
            col([]).width(if cfg!(target_os = "macos") { 71. } else { 0. }),
            button("vault", "Vaults", Navigate(Hosts)).bg(if self.screen == Hosts {
                ACTIVE
            } else {
                PANEL
            }),
        ])
        .pad(14., 0.)
        .gap(6.)
        .bg(BAR)
        .height(53.)
        .color(0xbac6d6);
        if width >= 1030. {
            for (k, s) in [("folder", "SFTP"), ("bolt", "Agents")] {
                bar = bar.child(
                    row([icon(k, 16.), text(s)])
                        .font(13.)
                        .gap(7.)
                        .pad(11., 0.)
                        .height(32.)
                        .bg(PANEL)
                        .color(0x8191a4)
                        .radius(8.),
                )
            }
        }
        bar = bar.child(divider(24.));
        if let Some(h) = self.terminal {
            bar = bar.child(tab(
                Terminal,
                HOSTS[h].0.into(),
                "shell",
                if width >= 1180. { 218. } else { 158. },
            ))
        }
        if let Some(h) = self.docker {
            bar = bar.child(tab(
                Docker,
                format!("Docker · {}", HOSTS[h].0),
                "whale",
                223.,
            ))
        }
        bar.child(ib("plus", Menu(Popup::New)))
            .child(spacer().height(52.).draggable())
            .child(ib("settings", Navigate(Settings)))
            .child(ib("sidebar", Sidebar))
    }
    fn footer(&self) -> View {
        let mut bar = row([small("原型导览").bold()])
            .height(45.)
            .pad(18., 0.)
            .gap(6.)
            .bg(BAR);
        for (t, k, n) in [
            (Hosts, "server", "主机右键"),
            (Terminal, "sidebar", "终端侧栏"),
            (Docker, "whale", "独立标签页"),
            (Settings, "puzzle", "插件设置"),
        ] {
            let b = button(k, n, Tour(t)).font(12.).height(30.);
            bar = bar.child(if self.screen == t {
                b.color(BLUE).bg(0x1c344a)
            } else {
                b.color(DIM)
            })
        }
        bar.child(spacer())
            .child(small("模拟数据 · 不连接服务器").font(11.))
            .child(ib("history", Reset))
    }

    fn hosts(&self, size: Size) -> View {
        let rail = col([
            row([
                icon("vault", 26.).color(BLUE),
                text("Vaults").font(21.).bold(),
            ])
            .gap(10.)
            .pad(9., 4.),
            col([]).height(15.),
            nav("server", "Hosts", Navigate(Hosts), true),
        ])
        .children(
            [
                ("key", "Keychain"),
                ("swap", "Port Forwarding"),
                ("braces", "Snippets"),
                ("check", "Known Hosts"),
                ("file", "Logs"),
            ]
            .map(|(k, t)| {
                row([icon(k, 16.), text(t)])
                    .color(DIM)
                    .pad(11., 0.)
                    .height(40.)
                    .gap(10.)
            }),
        )
        .child(spacer())
        .child(nav("puzzle", "Plugins", Navigate(Settings), false))
        .width(194.)
        .height(size.height)
        .gap(4.)
        .pad(12., 18.)
        .bg(RAIL);
        let width = ((size.width - 275.) / 2.).min(340.);
        let mut list = col([
            row([text("Hosts").font(23.).bold().flex(), ib("grid", Layout)])
                .width(width * 2. + 16.),
            search(
                "find-host",
                &self.host_query,
                "Find a host or IP address",
                FindHost,
            )
            .width(width * 2. + 16.),
        ])
        .gap(19.);
        let mut count = 0;
        for (j, title) in ["Production", "Development"].iter().enumerate() {
            let mut group = if self.host_list {
                col([]).gap(7.)
            } else {
                row([]).gap(16.)
            };
            let mut found = false;
            for (i, &(h, ip, _)) in HOSTS.iter().enumerate().skip(j * 2).take(2) {
                let q = self.host_query.to_lowercase();
                if !h.contains(&q) && !ip.contains(&q) {
                    continue;
                }
                let action = Menu(Popup::Host(i, false));
                let card = row([
                    row([icon("server", 23.).color(BLUE)])
                        .width(42.)
                        .height(42.)
                        .center()
                        .bg(FILL)
                        .radius(10.),
                    col([
                        section(h),
                        small(format!("{ip} · SSH")),
                        small(if i % 2 == 0 {
                            "Ubuntu 24.04"
                        } else {
                            "Debian 12"
                        }),
                    ])
                    .flex()
                    .gap(3.),
                    ib("more", action),
                ])
                .gap(12.)
                .width(if self.host_list {
                    width * 2. + 16.
                } else {
                    width
                })
                .height(if self.host_list { 78. } else { 96. })
                .bg(PANEL)
                .radius(11.)
                .pad(16., 0.)
                .border(
                    if matches!(self.popup,Some((Popup::Host(id,_),_,_)) if i==id) {
                        BLUE
                    } else {
                        PANEL
                    },
                )
                .hover(HOVER)
                .click(Connect(i))
                .right_click(action);
                found = true;
                count += 1;
                group = group.child(card);
            }
            if found {
                list = list.child(text(*title).font(18.).bold()).child(group)
            }
        }
        list = list.child(small(if count == 0 {
            "No matching hosts"
        } else {
            "Right-click a host or use ••• to open Plugins."
        }));
        row([
            rail,
            divider(size.height),
            list.scroll("hosts").height(size.height).pad(28., 26.),
        ])
    }

    fn terminal_view(&self, size: Size) -> View {
        let h = size.height;
        let prompt = |cmd: &str| {
            row([
                text(format!("demo@{}", self.name())).color(MINT),
                text("~/platform").color(BLUE),
                text("❯").color(MINT),
                text(cmd),
            ])
            .gap(9.)
        };
        let mut body = col([
            prompt("git status -sb"),
            text("## main...origin/main").color(RED),
            col([]).height(14.),
            prompt("docker compose ps -a"),
            text("NAME                IMAGE                 STATUS").color(DIM),
        ])
        .gap(6.)
        .height(h)
        .flex()
        .pad(23., 22.)
        .mono()
        .font(if size.width >= 1250. { 15. } else { 13. })
        .color(0xc6d5e4);
        for r in self.containers() {
            let state = if r.running {
                format!("Up {}", r.age)
            } else {
                format!("Exited {} ago", r.age)
            };
            body = body.child(row([
                text(format!("{:20}{:22}", r.name, r.image)),
                text(state).color(if r.running { MINT } else { DIM }),
            ]));
        }
        body = body
            .children([
                col([]).height(14.),
                prompt("df -h /"),
                text("Filesystem     Size  Used Avail Use% Mounted on").color(DIM),
                text("/dev/vda1       80G   18G   62G  23% /"),
                col([]).height(14.),
                prompt("uptime"),
                text(format!(
                    " {} up 12 days, 4:21, 1 user, load average: 0.15, 0.21, 0.18",
                    self.updated
                )),
                col([]).height(14.),
                prompt("█"),
            ])
            .scroll("terminal");
        let mut term = row([body]).height(h).bg(0x101d2a);
        if self.side {
            let mut tools = row([]).gap(6.).pad(12., 0.);
            for (p, k) in [
                (Panel::Quick, "rocket"),
                (Panel::Snippets, "braces"),
                (Panel::Appearance, "paint"),
                (Panel::Manager, "whale"),
                (Panel::Plugins, "puzzle"),
            ] {
                if p == Panel::Manager && (!self.pinned || !self.enabled) {
                    continue;
                }
                let b = ib(k, Show(p));
                tools = tools.child(if p == self.panel {
                    b.bg(ACTIVE).color(MINT)
                } else {
                    b
                });
            }
            let panel = col([
                tools.child(spacer()).child(ib("x", Sidebar)),
                self.panel_body(h),
            ])
            .gap(17.)
            .height(h - 12.)
            .width((size.width * 0.26).clamp(305., 383.))
            .bg(0x1b2333)
            .radius(12.)
            .pad(0., 11.);
            term = term.child(panel).child(col([]).width(10.))
        }
        term
    }
    fn panel_body(&self, h: f32) -> View {
        if self.panel == Panel::Manager && self.enabled {
            let live = self.containers().iter().filter(|r| r.running).count();
            let summary = format!("{} · {live} running", self.name());
            let list = self
                .containers()
                .iter()
                .enumerate()
                .filter(|(_, r)| {
                    r.name.contains(&self.side_query.to_lowercase())
                        || r.image.contains(&self.side_query.to_lowercase())
                })
                .map(|(i, r)| {
                    let caption = if r.running {
                        format!("{:.1}% CPU · {} MB", r.cpu, r.mem)
                    } else {
                        "Stopped".into()
                    };
                    let action = Menu(Popup::Actions(i));
                    col([
                        rule(),
                        row([
                            logo(r, false),
                            col([section(&r.name), small(caption)]).gap(3.).flex(),
                            dot(r.running),
                            ib("more", action),
                        ])
                        .height(((h - 237.) / 8.).clamp(53., 70.))
                        .gap(11.)
                        .pad(15., 0.)
                        .hover(HOVER)
                        .click(Select(i, Overview))
                        .right_click(action),
                    ])
                })
                .collect::<Vec<_>>();
            let list = if list.is_empty() {
                col([small("No matching containers")]).pad(16., 10.)
            } else {
                col(list)
            };
            return col([
                row([
                    col([text("Docker").bold().font(17.), small(summary).mono()])
                        .flex()
                        .gap(2.),
                    ib("refresh", Refresh),
                    ib("out", Manage(self.host)),
                ])
                .pad(16., 0.),
                col([search(
                    "find-side",
                    &self.side_query,
                    "Find container",
                    FindSide,
                )])
                .pad(15., 0.),
                list.scroll("side-list"),
                col([button("out", "Open Docker Manager", Tour(Docker)).bg(FILL)]).pad(15., 0.),
            ])
            .gap(13.)
            .flex();
        }
        let title = match self.panel {
            Panel::Quick => "Quick actions",
            Panel::Snippets => "Snippets",
            Panel::Appearance => "Theme",
            _ => "Plugins",
        };
        let mut body = col([text(title).bold().font(18.), rule()])
            .gap(13.)
            .flex()
            .pad(14., 0.);
        match self.panel {
            Panel::Quick => {
                body = body.child(nav("server", "Switch host", Menu(Popup::Choose), false))
            }
            Panel::Appearance => body = body.child(text("Terust Dark")),
            Panel::Snippets => {
                body = body.children([
                    text("System load"),
                    small("uptime").mono(),
                    rule(),
                    text("Running containers"),
                    small("docker ps").mono(),
                ])
            }
            _ if self.enabled => {
                body = body.child(row([
                    nav("whale", "Docker Manager", Show(Panel::Manager), false).flex(),
                    ib("pin", Pin).color(if self.pinned { MINT } else { DIM }),
                ]))
            }
            _ => body = body.child(small("No enabled plugins")),
        }
        body.child(spacer())
            .child(button("settings", "Manage plugins", Navigate(Settings)).bg(FILL))
    }

    fn settings(&self, size: Size) -> View {
        let rail = col([
            row([
                icon("settings", 23.).color(BLUE),
                text("Settings").font(20.).bold(),
            ])
            .gap(10.)
            .pad(10., 4.),
            col([]).height(12.),
        ])
        .children(
            [
                ("vault", "Account"),
                ("shell", "Terminal"),
                ("folder", "SFTP"),
                ("file", "Logs"),
                ("braces", "Shortcuts"),
                ("bolt", "MCP"),
            ]
            .map(|(k, t)| {
                row([icon(k, 17.), text(t)])
                    .height(40.)
                    .gap(11.)
                    .pad(11., 0.)
                    .color(DIM)
            }),
        )
        .child(nav("puzzle", "Plugins", Navigate(Settings), true))
        .child(spacer())
        .child(nav("x", "Close settings", Back, false))
        .width(190.)
        .height(size.height)
        .gap(5.)
        .pad(12., 18.)
        .bg(RAIL);
        let toggle = |on: bool, a| {
            let knob = col([]).width(16.).height(16.).radius(8.).bg(FG);
            row(if on {
                [spacer(), knob]
            } else {
                [knob, spacer()]
            })
            .radius(12.)
            .bg(if on { 0x26b895 } else { FILL })
            .pad(3., 0.)
            .width(38.)
            .height(22.)
            .click(a)
        };
        let field = |name: &str, detail: &str, action: View| {
            row([col([text(name), small(detail)]).gap(4.).flex(), action])
                .pad(17., 14.)
                .gap(12.)
        };
        let mut body = col([
            row([text("Plugins").flex().font(23.).bold(), ib("x", Back)]),
            col([
                row([
                    icon("whale", 37.).color(BLUE),
                    col([
                        text("Docker Manager").font(18.).bold(),
                        small(if self.enabled {
                            "v1.0.0 · Enabled"
                        } else if self.installed {
                            "v1.0.0 · Disabled"
                        } else {
                            "v1.0.0 · Available"
                        }),
                    ])
                    .flex()
                    .gap(3.),
                    if self.installed {
                        toggle(self.enabled, Enable)
                    } else {
                        button("", "Install", Install).bg(ACTIVE).color(MINT)
                    },
                ])
                .gap(13.)
                .pad(17., 15.),
                rule(),
                small("Browse containers, view logs and open a simulated container shell.")
                    .pad(17., 14.),
            ])
            .radius(12.)
            .border(EDGE)
            .bg(PANEL),
        ])
        .gap(19.);
        if self.enabled {
            body = body.children([
                section("Open Docker Manager"),
                col([
                    field(
                        "Host context menu",
                        "Vaults → Hosts → Plugins → Docker Manager",
                        ib("arrow", Tour(Hosts)),
                    ),
                    rule(),
                    field(
                        "Pin to terminal sidebar",
                        "Available under Plugins in the sidebar.",
                        toggle(self.pinned, Pin),
                    ),
                    rule(),
                    field(
                        "Open in a tab",
                        &format!("Docker · {}", self.name()),
                        button("out", "Open", Manage(self.host)).bg(FILL),
                    ),
                ])
                .radius(12.)
                .border(EDGE)
                .bg(PANEL),
                section("Access"),
                col([
                    field(
                        &format!("SSH · {}", self.name()),
                        "Confirm each start, stop or restart.",
                        button("down", "Switch host", Menu(Popup::Choose)).bg(FILL),
                    ),
                    rule(),
                    field(
                        "Local files and network",
                        "Offline prototype",
                        small("No access"),
                    ),
                ])
                .radius(12.)
                .border(EDGE)
                .bg(PANEL),
            ]);
        }
        if self.installed {
            body = body.child(row([button("", "Uninstall plugin", Remove).color(RED)]))
        }
        row([
            rail,
            divider(size.height),
            body.height(size.height)
                .pad(((size.width - 190. - 630.) / 2.).max(18.), 28.)
                .scroll("settings"),
        ])
    }

    fn popups(&self, p: Popup, x: f32, y: f32, size: Size) -> Vec<View> {
        let item = |k, t: &str, a| nav(k, t, a, false).height(34.).font(13.);
        let mut left = x.min(size.width - 246.);
        let mut top = y;
        let mut extra = None;
        let mut panel = col([]).gap(3.).pad(6., 6.);
        let heading = |s: &str| small(s).bold().pad(10., 6.);
        match p {
            Popup::Host(i, expanded) => {
                left = left.min(size.width - 490.);
                panel = panel.children([
                    heading(HOSTS[i].0),
                    item("bolt", "Quick Connect", Connect(i)),
                    item("shell", "Connect with SSH", Connect(i)),
                    rule(),
                    item("puzzle", "Plugins", Menu(Popup::Host(i, true)))
                        .bg(HOVER)
                        .child(icon("next", 16.)),
                    rule(),
                    item("settings", "Manage plugins", Navigate(Settings)),
                ]);
                if expanded {
                    let contents = if self.enabled {
                        item("whale", "Docker Manager", Manage(i))
                    } else {
                        item("settings", "Manage plugins", Navigate(Settings))
                    };
                    extra = Some(col([contents]).pad(6., 6.));
                }
            }
            Popup::New => {
                panel = panel.children([
                    heading("New tab"),
                    item("server", "Browse hosts", Navigate(Hosts)),
                    item("shell", self.name(), Navigate(Terminal)),
                    rule(),
                    heading("Plugins"),
                ]);
                if self.enabled {
                    panel = panel.child(item(
                        "whale",
                        &format!("Docker · {}", self.name()),
                        Manage(self.host),
                    ))
                }
                panel = panel.child(item("settings", "Manage plugins", Navigate(Settings)));
            }
            Popup::Choose => {
                panel = panel
                    .child(heading("Switch host"))
                    .children(HOSTS.iter().enumerate().map(|(i, h)| {
                        let v = item("server", h.0, Pick(i));
                        if i == self.host {
                            v.child(icon("check", 15.).color(MINT))
                        } else {
                            v
                        }
                    }));
            }
            Popup::Actions(i) => {
                let r = &self.containers()[i];
                let action = |op| Menu(Popup::Confirm(i, op));
                panel = panel.children([
                    heading(&r.name),
                    item("cube", "Open details", Select(i, Overview)),
                    item("file", "View logs", Select(i, Logs)),
                ]);
                if r.running {
                    panel = panel.children([
                        item("cli", "Open shell", Select(i, Exec)),
                        rule(),
                        item("refresh", "Restart", action(Operation::Restart)),
                        item("stop", "Stop", action(Operation::Stop)).color(RED),
                    ]);
                } else {
                    panel = panel.child(item("play", "Start", action(Operation::Start)))
                }
            }
            Popup::Confirm(..) | Popup::Uninstall => {
                let (title, info, op) = if let Popup::Confirm(i, op) = p {
                    let r = &self.containers()[i];
                    (
                        format!("{op:?} {}?", r.name),
                        format!("{} · {} · {}", self.name(), HOSTS[self.host].1, r.id),
                        format!("{op:?}"),
                    )
                } else {
                    (
                        "Uninstall Docker Manager?".into(),
                        "SSH sessions will stay open.".into(),
                        "Uninstall".into(),
                    )
                };
                let color = if op == "Stop" || op == "Uninstall" {
                    RED
                } else {
                    MINT
                };
                return vec![
                    col([
                        text(title).bold().font(19.),
                        text(info).color(DIM),
                        small("原型模拟，不向服务器发送命令。"),
                        row([
                            spacer(),
                            button("", "Cancel", Dismiss).bg(FILL),
                            button("", op, Confirm).color(color).bg(HOVER),
                        ])
                        .gap(10.),
                    ])
                    .gap(17.)
                    .pad(22., 22.)
                    .width(416.)
                    .border(0x456078)
                    .bg(PANEL)
                    .radius(13.)
                    .at((size.width - 416.) / 2., (size.height - 195.) / 2.),
                ];
            }
        }
        top = top.min(size.height - 265.);
        let popup = |p: View, x, y| {
            p.width(237.)
                .bg(0x1e2d3e)
                .border(0x405469)
                .radius(12.)
                .at(x, y)
        };
        let mut result = vec![popup(panel, left, top)];
        if let Some(sub) = extra {
            result.push(popup(sub, left + 240., top + 112.))
        }
        result
    }
}
