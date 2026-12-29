//! The Docker tab. Each cell, plot, action and inspector is built from SDK nodes.
use super::*;
use Action::*;

impl Demo {
    pub(super) fn manager(&self, size: Size) -> View {
        let h = size.height;
        let rail = if size.width >= 1130. { 202. } else { 175. };
        let detail = if size.width >= 1250. { 350. } else { 315. };
        let show = self.page == 0 && self.selected.is_some();
        let compact = size.width < 1030. && show;
        let left = if compact { 56. } else { rail };
        let width = size.width - left - if show { detail + 2. } else { 1. };
        let mut body = row([
            self.rail(compact).width(left).height(h),
            divider(h),
            self.list(width, h).height(h).flex(),
        ])
        .height(h);
        if let (0, Some(i)) = (self.page, self.selected) {
            body = body
                .child(divider(h))
                .child(self.inspector(i, h).width(detail).height(h));
        }
        body
    }

    fn rail(&self, compact: bool) -> View {
        let brand = if compact {
            icon("whale", 32.).color(BLUE)
        } else {
            row([
                icon("whale", 35.).color(0x53aeff),
                text("Docker").font(21.).bold(),
            ])
            .gap(9.)
            .pad(7., 0.)
        };
        let mut rail = col([brand, col([]).height(12.)])
            .pad(if compact { 10. } else { 12. }, 17.)
            .gap(4.)
            .bg(RAIL);
        let pick = Menu(Popup::Choose);
        let chooser = if compact {
            ib("server", pick)
        } else {
            row([
                icon("server", 16.),
                text(self.name()).flex(),
                dot(true),
                icon("down", 15.),
            ])
            .gap(9.)
            .pad(11., 0.)
            .height(39.)
            .bg(PANEL)
            .radius(8.)
            .border(0x334656)
            .hover(HOVER)
            .click(pick)
        };
        rail = rail.child(chooser).child(col([]).height(13.));
        for (i, (label, k)) in PAGES.iter().enumerate() {
            let n = if i == 0 {
                self.containers().len()
            } else {
                self.resources(i).len()
            };
            let item = if compact {
                ib(k, Page(i)).color(if self.page == i { MINT } else { DIM })
            } else {
                nav(k, *label, Page(i), self.page == i).child(text(n.to_string()).font(12.))
            };
            rail = rail.child(item);
        }
        rail = rail.child(spacer());
        if !compact {
            rail = rail.child(
                col([
                    row([
                        icon("activity", 15.).color(MINT),
                        text("Docker Engine").font(12.),
                    ])
                    .gap(6.),
                    small("v27.5.1 · linux/amd64"),
                ])
                .pad(9., 14.)
                .gap(5.),
            );
        }
        rail = rail.child(rule()).child(col([]).height(4.));
        for (k, t, a) in [
            ("shell", "SSH terminal", Navigate(Terminal)),
            ("settings", "Plugin settings", Navigate(Settings)),
        ] {
            rail = rail.child(if compact {
                ib(k, a)
            } else {
                nav(k, t, a, false)
            });
        }
        rail
    }

    fn list(&self, w: f32, h: f32) -> View {
        let title = PAGES[self.page].0;
        let head = row([
            text(title)
                .font(if w < 515. { 19. } else { 23. })
                .bold()
                .flex(),
            search("filter", &self.query, "Search", Search).width((w * 0.32).clamp(124., 260.)),
            ib("refresh", Refresh).border(EDGE),
        ])
        .pad(if w < 520. { 12. } else { 23. }, 20.)
        .gap(9.);
        let mut main = col([head]);
        let count;
        if self.page == 0 {
            let n = self.containers().len();
            let live = self.containers().iter().filter(|r| r.running).count();
            let filters = ["All", "Running", "Stopped"]
                .into_iter()
                .enumerate()
                .map(|(i, t)| {
                    let mut b = row([])
                        .gap(7.)
                        .height(30.)
                        .font(13.)
                        .pad(10., 0.)
                        .radius(7.)
                        .hover(HOVER)
                        .click(Filter(i));
                    if i == self.filter {
                        b = b.bg(FILL)
                    } else {
                        b = b.color(DIM)
                    }
                    if i > 0 {
                        b = b.child(dot(i == 1))
                    }
                    b.child(text(t))
                        .child(small([n, live, n - live][i].to_string()))
                });
            main = main
                .child(row(filters).gap(5.).pad(16., 0.))
                .child(col([]).height(16.));
            let table =
                |name: View, image: View, state: View, port: View, cpu: View, more: View| {
                    let cells = if w >= 645. {
                        cells(
                            [
                                None,
                                Some(w * 0.21),
                                Some(98.),
                                Some(88.),
                                Some(60.),
                                Some(31.),
                            ],
                            [name, image, state, port, cpu, more],
                        )
                    } else if w >= 540. {
                        cells(
                            [None, Some(124.), Some(94.), Some(84.), Some(31.)],
                            [name, image, state, port, more],
                        )
                    } else if w >= 430. {
                        cells(
                            [None, Some(94.), Some(85.), Some(31.)],
                            [name, state, port, more],
                        )
                    } else {
                        cells([None, Some(87.), Some(31.)], [name, state, more])
                    };
                    cells.pad(if w < 500. { 12. } else { 20. }, 0.).gap(4.)
                };
            let sort = row([
                icon(
                    if self.sort == Some(false) {
                        "up"
                    } else {
                        "down"
                    },
                    13.,
                ),
                text("Name"),
            ])
            .gap(5.)
            .click(Sort);
            main = main
                .child(rule())
                .child(
                    table(
                        sort,
                        text("Image"),
                        text("Status"),
                        text("Ports"),
                        text("CPU"),
                        col([]),
                    )
                    .height(34.)
                    .color(DIM)
                    .font(12.)
                    .bg(0x162330),
                )
                .child(rule());
            let ids = self.visible();
            count = ids.len();
            let row_h = ((h - 210.) / 8.).clamp(57., 77.);
            let items = ids.into_iter().map(|i| {
                let r = &self.containers()[i];
                let name = row([
                    logo(r, false),
                    col([
                        text(&r.name).font(14.).bold().color(FG),
                        small(&r.id[..8]).font(11.).mono(),
                    ])
                    .gap(3.)
                    .flex(),
                ])
                .gap(10.);
                let cpu = if r.running {
                    format!("{:.1}%", r.cpu)
                } else {
                    "—".into()
                };
                let menu = Menu(Popup::Actions(i));
                let selected = Some(i) == self.selected;
                let line = table(
                    name,
                    text(r.image),
                    status(r),
                    text(r.port).color(0x92caff).mono().font(12.),
                    text(cpu),
                    ib("more", menu),
                )
                .height(row_h)
                .font(13.)
                .color(0xc2d1df)
                .bg(if selected { 0x183437 } else { BG })
                .hover(if selected { ACTIVE } else { PANEL })
                .click(Select(i, Overview))
                .right_click(menu);
                let line = if selected {
                    line.child(col([]).at(0., 0.).width(3.).height(row_h).bg(MINT))
                } else {
                    line
                };
                col([line, rule()])
            });
            main = main.child(col(items).scroll("containers"));
        } else {
            let resources = self.resources(self.page);
            let list: Vec<_> = resources
                .into_iter()
                .enumerate()
                .filter(|(_, x)| x.name.contains(&self.query.to_lowercase()))
                .map(|(i, x)| {
                    let n = x.members.len();
                    let caption = format!(
                        "{} · {} container{}",
                        x.description,
                        n,
                        if n == 1 { "" } else { "s" }
                    );
                    col([
                        row([
                            icon(PAGES[self.page].1, 18.).color(BLUE),
                            col([text(x.name).bold(), small(caption)]).gap(5.).flex(),
                            button(
                                "cube",
                                if n == 1 {
                                    self.containers()[x.members[0]].name.as_str()
                                } else {
                                    "View containers"
                                },
                                Related(i),
                            )
                            .bg(FILL),
                        ])
                        .height(75.)
                        .gap(13.)
                        .pad(22., 0.),
                        rule(),
                    ])
                })
                .collect();
            count = list.len();
            main = main.child(rule()).child(col(list).scroll("resources"));
        }
        if count == 0 {
            main = main.child(
                col([
                    text("No matching results").color(DIM),
                    button("", "Clear filters", Page(self.page)).color(BLUE),
                ])
                .center()
                .gap(10.)
                .flex(),
            );
        }
        main.child(rule()).child(
            row([
                small(format!("{count} {}", title.to_lowercase())).flex(),
                small(format!("Updated {}", self.updated)),
            ])
            .pad(22., 0.)
            .height(43.),
        )
    }

    fn inspector(&self, i: usize, h: f32) -> View {
        let r = &self.containers()[i];
        let head = row([
            logo(r, true),
            col([
                text(&r.name).bold().font(17.),
                row([
                    small(&r.id).mono(),
                    icon(if self.copied { "check" } else { "copy" }, 14.)
                        .color(if self.copied { MINT } else { DIM })
                        .copy_on_click(&r.id, CopyId),
                ])
                .gap(7.),
            ])
            .flex()
            .gap(3.),
            ib("x", Hide),
        ])
        .gap(11.)
        .pad(19., 17.);
        let op = if r.running {
            Operation::Stop
        } else {
            Operation::Start
        };
        let mut actions = row([button(
            if r.running { "stop" } else { "play" },
            format!("{op:?}"),
            Menu(Popup::Confirm(i, op)),
        )
        .bg(FILL)
        .flex()])
        .gap(7.)
        .pad(19., 0.);
        if r.running {
            actions = actions
                .child(
                    button(
                        "refresh",
                        "Restart",
                        Menu(Popup::Confirm(i, Operation::Restart)),
                    )
                    .bg(FILL)
                    .flex(),
                )
                .child(
                    button("cli", "Exec", ShowDetail(Exec))
                        .bg(if self.detail == Exec { ACTIVE } else { FILL })
                        .flex(),
                );
        }
        let tabs = [Overview, Logs, Inspect].map(|t| {
            let selected = t == self.detail;
            col([
                text(format!("{t:?}"))
                    .bold()
                    .font(13.)
                    .color(if selected { MINT } else { DIM }),
                col([]).bg(if selected { MINT } else { RAIL }).height(2.),
            ])
            .gap(9.)
            .click(ShowDetail(t))
        });
        let body = match self.detail {
            Overview => self.overview(r, i, h),
            Logs => col([row([
                section("Container logs").flex(),
                ib("refresh", Refresh),
            ])])
            .children(log_lines(r, usize::MAX))
            .gap(12.),
            Inspect => {
                let json = serde_json::json!({"Id":r.id,"Name":r.name,"Image":r.image,"State":{"Running":r.running,"Status":if r.running{"running"}else{"exited"}},"NetworkSettings":{"Ports":if r.port=="—"{vec![]}else{vec![r.port]},"Network":format!("{}_default",HOSTS[self.host].2)},"Config":{"WorkingDir":"/app","Hostname":r.id}});
                col(serde_json::to_string_pretty(&json)
                    .unwrap()
                    .lines()
                    .map(|l| text(l).mono().font(12.).color(0xbdd6ea)))
                .gap(5.)
            }
            Exec => col([small("Simulated shell · type help"), rule(), spacer()])
                .children(r.history.iter().map(|l| text(l).mono().font(12.)))
                .child(
                    row([
                        text("/app #").mono().color(MINT),
                        input("command", &self.command, "ls, pwd, whoami", Shell).flex(),
                    ])
                    .gap(6.)
                    .bg(BG)
                    .pad(9., 4.)
                    .radius(6.),
                )
                .gap(7.),
        };
        let key = match self.detail {
            Overview => "overview",
            Logs => "logs",
            Inspect => "inspect",
            Exec => "exec",
        };
        col([
            head,
            actions,
            col([]).height(22.),
            row(tabs).gap(22.).pad(20., 0.),
            rule(),
            body.pad(19., 18.).scroll(key),
        ])
        .bg(RAIL)
    }

    fn overview(&self, r: &Container, i: usize, h: f32) -> View {
        let spec = |k: &str, v: View| {
            row([text(k).color(DIM).width(92.), v.flex()])
                .font(13.)
                .gap(8.)
        };
        let fields = col([
            spec("Status", status(r)),
            spec("Image", text(r.image)),
            spec(
                if r.running { "Uptime" } else { "Exited" },
                text(if r.running {
                    r.age.into()
                } else {
                    format!("{} ago", r.age)
                }),
            ),
            spec("Ports", text(r.port).color(BLUE).font(12.).mono()),
            spec("Network", text(format!("{}_default", HOSTS[self.host].2))),
        ])
        .gap(10.);
        let plot = |memory: bool| {
            let (k, label, color, reading) = if memory {
                ("layers", "Memory", BLUE, format!("{} MB", r.mem))
            } else {
                ("chip", "CPU usage", MINT, format!("{:.1}%", r.cpu))
            };
            let mut seed =
                17 + i * 71 + self.host * 503 + self.revision * 3 + if memory { 67 } else { 0 };
            let mut y = 37.;
            let points = (0..69)
                .map(|j| {
                    seed = (seed * 16807) % 2147483647;
                    let variation = seed as f32 / 2147483647. - 0.5;
                    let x = j as f32;
                    y = if memory {
                        39. - x * 0.24 + (x / 7.).sin() * 4. + variation * 4.
                            - if j > 42 { 6. } else { 0. }
                    } else {
                        (y * 0.54 + 15. + variation * 29. - if j % 18 == 0 { 15. } else { 0. })
                            .clamp(8., 53.)
                    };
                    if r.running { 1. - y / 62. } else { 0.02 }
                })
                .collect();
            col([
                row([
                    icon(k, 16.).color(DIM),
                    small(label).flex(),
                    text(if r.running { reading } else { "—".into() })
                        .bold()
                        .color(color),
                ])
                .gap(8.),
                area(points, color).height((h * 0.09).clamp(44., 95.)),
                row([small("60s ago").font(10.).flex(), small("Now").font(10.)]),
            ])
            .gap(5.)
        };
        col([
            fields,
            rule(),
            section("Resource usage"),
            plot(false),
            plot(true),
            rule(),
            row([
                section("Recent logs").flex(),
                button("next", "View all", Select(i, Logs)).color(BLUE),
            ]),
        ])
        .gap(if h < 700. {
            9.
        } else if h < 770. {
            11.
        } else {
            15.
        })
        .child(col(log_lines(r, 3)).gap(9.))
    }
}
fn log_lines(r: &Container, n: usize) -> impl Iterator<Item = View> + '_ {
    r.logs.iter().skip(r.logs.len().saturating_sub(n)).map(|l| {
        let (t, v) = l.split_once(' ').unwrap_or(("", l));
        row([text(t).color(DIM), text("INFO").color(MINT), text(v).flex()])
            .font(11.)
            .gap(7.)
            .mono()
    })
}
