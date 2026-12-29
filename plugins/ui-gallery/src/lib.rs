//! Offline component examples shared by the GPUI and WebAssembly previews.
use serde::{Deserialize, Serialize};
use terust_plugin_sdk::{Message, Plugin, components::*, ui::*, widgets::badge};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Page {
    Controls,
    Data,
    Layout,
    Feedback,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Action {
    Page(Page),
    Theme,
    Name,
    Port,
    Notes,
    Search,
    Region(usize),
    Auto,
    Verify,
    Method(bool),
    Save,
    Reset,
    Cancel,
    Confirm,
    Dismiss,
    Sort,
    Select(usize),
    Offset(usize),
    Filter(bool),
    Folder,
    File(usize),
    Notify,
    More,
    Loading,
    Retry,
}

const REGIONS: [&str; 3] = ["US East", "Europe West", "Asia Pacific"];
const FILES: [&str; 3] = ["deploy.sh", "compose.yaml", "README.md"];
type View = Node<Action>;
pub struct Gallery {
    pub page: Page,
    pub light: bool,
    pub name: String,
    pub port: String,
    pub notes: String,
    pub region: usize,
    pub auto: bool,
    pub verify: bool,
    pub password: bool,
    pub modal: bool,
    pub toast: Option<String>,
    pub query: String,
    pub reverse: bool,
    pub selected: usize,
    offset: usize,
    running_only: bool,
    pub expanded: bool,
    file: usize,
    loading: bool,
    progress: u8,
    engine: String,
}
impl Default for Gallery {
    fn default() -> Self {
        Self {
            page: Page::Controls,
            light: false,
            name: "api-east-01".into(),
            port: "22".into(),
            notes: "Production gateway".into(),
            region: 0,
            auto: true,
            verify: true,
            password: false,
            modal: false,
            toast: None,
            query: String::new(),
            reverse: false,
            selected: 0,
            offset: 0,
            running_only: false,
            expanded: true,
            file: 0,
            loading: false,
            progress: 64,
            engine: "Native".into(),
        }
    }
}

impl Plugin for Gallery {
    type Action = Action;
    fn light(&self) -> Option<bool> {
        Some(self.light)
    }
    fn update(&mut self, m: Message<Action>) -> Vec<terust_plugin_sdk::host::Request> {
        use Action::*;
        match m {
            Message::Open(engine) => self.engine = engine,
            Message::Escape => {
                self.modal = false;
                self.toast = None;
            }
            Message::Input(a, Event::Change(s)) if !self.modal => match a {
                Name => self.name = s,
                Port => self.port = s,
                Notes => self.notes = s.chars().take(8192).collect(),
                Search => {
                    self.query = s;
                    self.offset = 0
                }
                _ => {}
            },
            Message::Input(a, Event::Press(..)) => {
                if self.modal && !matches!(a, Cancel | Confirm) {
                    return vec![];
                }
                self.toast = None;
                match a {
                    Page(p) => self.page = p,
                    Theme => {
                        self.light = !self.light;
                        return vec![];
                    }
                    Auto => self.auto = !self.auto,
                    Verify => self.verify = !self.verify,
                    Method(password) => self.password = password,
                    Region(index) if index < REGIONS.len() => self.region = index,
                    Save => {
                        self.toast = Some(
                            if self.name.trim().is_empty()
                                || self.port.parse::<u16>().unwrap_or(0) == 0
                            {
                                "Enter a name and a port between 1 and 65535.".into()
                            } else {
                                format!("{} is valid", self.name)
                            },
                        )
                    }
                    Reset => self.modal = true,
                    Cancel => self.modal = false,
                    Confirm => {
                        *self = Self {
                            engine: self.engine.clone(),
                            page: self.page,
                            light: self.light,
                            toast: Some("Restored default values".into()),
                            ..Self::default()
                        };
                    }
                    Sort => self.reverse = !self.reverse,
                    Select(i) => self.selected = i,
                    Offset(i) => self.offset = i,
                    Filter(b) => {
                        self.running_only = b;
                        self.offset = 0;
                    }
                    Folder => self.expanded = !self.expanded,
                    File(i) if i < FILES.len() => self.file = i,
                    Notify => self.toast = Some("Example notification".into()),
                    More => {
                        self.progress = if self.progress >= 100 {
                            0
                        } else {
                            (self.progress + 12).min(100)
                        }
                    }
                    Loading => self.loading = !self.loading,
                    Retry => self.toast = Some("Refreshed the offline preview".into()),
                    _ => {}
                }
            }
            _ => {}
        }
        vec![]
    }
    fn view(&self, size: Size) -> View {
        let t = if self.light { LIGHT } else { DARK };
        let pages = [
            (Page::Controls, "settings", "Form controls"),
            (Page::Data, "layers", "Data table"),
            (Page::Layout, "sidebar", "Split view"),
            (Page::Feedback, "activity", "Feedback"),
        ];
        let title = pages.iter().find(|p| p.0 == self.page).unwrap().2;
        let sidebar = col([
            row([
                col([icon("puzzle", 22.).color(t.accent)])
                    .center()
                    .width(36.)
                    .height(36.)
                    .radius(10.)
                    .bg(t.selected),
                col([
                    text("Terust").bold().font(18.),
                    t.caption("Component library"),
                ])
                .gap(2.),
            ])
            .gap(11.)
            .pad(8., 0.),
            col([]).height(20.),
            t.caption("COMPONENTS").bold().pad(10., 0.),
        ])
        .children(pages.map(|(page, glyph, name)| {
            t.sidebar_item(glyph, name, self.page == page, Action::Page(page))
        }))
        .child(spacer())
        .child(t.divider())
        .child(
            row([
                badge(&self.engine, t.accent),
                spacer(),
                t.caption(format!("ABI {}", terust_plugin_sdk::ABI)),
            ])
            .pad(6., 10.),
        )
        .gap(8.)
        .bg(t.panel)
        .height(size.height)
        .width(211.)
        .pad(14., 24.);
        let heading = row([
            col([
                t.caption("Plugin SDK   /   Interactive examples"),
                text(title).bold().font(26.),
            ])
            .gap(6.)
            .flex(),
            t.action(
                "paint",
                if self.light {
                    "Dark theme"
                } else {
                    "Light theme"
                },
                Variant::Secondary,
                Action::Theme,
            )
            .tooltip("Switch the component palette"),
        ]);
        let body = match self.page {
            Page::Controls => self.controls(t),
            Page::Data => self.table(t),
            Page::Layout => self.layout(t),
            Page::Feedback => self.feedback(t),
        };
        let mut main = col([heading, body])
            .gap(24.)
            .pad(30., 25.)
            .height(size.height)
            .flex();
        if let Some(message) = &self.toast {
            main = main.child(t.toast(message, Action::Dismiss))
        }
        let root = row([
            sidebar,
            col([]).width(1.).height(size.height).bg(t.border),
            main,
        ])
        .bg(t.canvas)
        .color(t.foreground)
        .width(size.width)
        .height(size.height);
        if self.modal {
            stack([
                root,
                t.confirm(
                    "Reset example data?",
                    "This clears changes made in this preview. No remote host is connected.",
                    "Reset",
                    Action::Cancel,
                    Action::Confirm,
                ),
            ])
            .width(size.width)
            .height(size.height)
        } else {
            root
        }
    }
}

impl Gallery {
    fn controls(&self, t: Palette) -> View {
        let label = |s: &str| t.caption(s).bold();
        let form = t
            .card([
                text("Connection").bold().font(17.),
                col([
                    label("Display name"),
                    t.field(
                        "host",
                        &self.name,
                        "Host name",
                        FieldMode::Line,
                        Action::Name,
                    ),
                ])
                .gap(6.),
                row([
                    col([
                        label("Region"),
                        t.select(
                            "region",
                            REGIONS[self.region],
                            REGIONS
                                .iter()
                                .enumerate()
                                .map(|(i, s)| (*s, Action::Region(i))),
                        ),
                    ])
                    .gap(6.)
                    .flex(),
                    col([
                        label("Port"),
                        t.field("port", &self.port, "22", FieldMode::Digits, Action::Port),
                    ])
                    .gap(6.)
                    .width(96.),
                ])
                .gap(12.),
                col([
                    label("Notes"),
                    t.field(
                        "notes",
                        &self.notes,
                        "Add a note",
                        FieldMode::Multiline,
                        Action::Notes,
                    ),
                ])
                .gap(6.),
                t.divider(),
                row([
                    t.action("refresh", "Reset", Variant::Ghost, Action::Reset),
                    spacer(),
                    t.action("check", "Validate", Variant::Primary, Action::Save),
                ]),
            ])
            .flex();
        let preferences = t.card([
            text("Preferences").bold().font(17.),
            t.switch("Reconnect automatically", self.auto, Action::Auto),
            t.checkbox("Verify host key", self.verify, Action::Verify),
            t.divider(),
            label("Authentication"),
            row([
                t.radio("SSH key", !self.password, Action::Method(false)),
                t.radio("Password", self.password, Action::Method(true)),
            ])
            .gap(24.),
        ]);
        let summary = t.card([
            row([text("Preview").bold().flex(), badge("Offline", t.accent)]),
            row([
                icon("server", 21.).color(t.accent),
                text(format!("{}:{}", self.name, self.port))
                    .mono()
                    .font(14.)
                    .flex(),
            ])
            .gap(9.),
            t.caption(format!(
                "{}  ·  {}",
                REGIONS[self.region],
                if self.password { "Password" } else { "SSH key" }
            )),
        ]);
        col([
            grid(2, 20., [form, col([preferences, summary]).gap(18.)]),
            t.caption("This example stores changes in memory and never starts an SSH connection."),
        ])
        .gap(18.)
        .scroll("form-page")
    }

    fn table(&self, t: Palette) -> View {
        const PAGE: usize = 100;
        let q = self.query.to_lowercase();
        let mut rows = (0..240)
            .filter(|i| (!self.running_only || i % 5 != 0) && format!("worker-{i:03}").contains(&q))
            .collect::<Vec<_>>();
        if self.reverse {
            rows.reverse()
        }
        let count = rows.len();
        let table = TableLayout {
            widths: [None, Some(150.), Some(130.), Some(75.)],
            gap: 12.,
            padding: 12.,
        };
        let items = rows.into_iter().skip(self.offset).take(PAGE).map(|i| {
            let active = i % 5 != 0;
            table
                .line([
                    text(format!("worker-{i:03}")).bold(),
                    text(REGIONS[i % 3]),
                    badge(
                        if active { "Running" } else { "Stopped" },
                        if active { t.accent } else { t.muted },
                    ),
                    text(format!("{}%", if active { i * 7 % 97 } else { 0 })).mono(),
                ])
                .font(13.)
                .height(42.)
                .key(i.to_string())
                .bg(if self.selected == i {
                    t.selected
                } else {
                    t.panel
                })
                .hover(t.hover)
                .click(Action::Select(i))
        });
        let content = if count == 0 {
            t.empty_state("search", "No matches", "Try another worker name.")
        } else {
            table.resizable_table(
                "worker-table",
                [
                    row([
                        text("Name"),
                        icon(if self.reverse { "up" } else { "down" }, 12.),
                    ])
                    .gap(6.)
                    .click(Action::Sort)
                    .tooltip("Reverse order"),
                    text("Region"),
                    text("State"),
                    text("CPU"),
                ],
                items,
                42.,
                t,
            )
        };
        t.card([
            row([
                t.tabs([
                    ("All", !self.running_only, Action::Filter(false)),
                    ("Running", self.running_only, Action::Filter(true)),
                ]),
                spacer(),
                t.field(
                    "worker-filter",
                    &self.query,
                    "Find worker",
                    FieldMode::Line,
                    Action::Search,
                )
                .width(218.),
            ]),
            content,
            t.divider(),
            t.pagination(self.offset, count, PAGE, Action::Offset)
                .child(t.caption(format!("Selected   worker-{:03}", self.selected))),
        ])
        .flex()
    }

    fn layout(&self, t: Palette) -> View {
        let mut nav = col([t.tree_item("Workspace", 0, Some(self.expanded), Action::Folder)])
            .gap(3.)
            .flex()
            .pad(10., 10.)
            .bg(t.panel);
        if self.expanded {
            nav = nav.children(FILES.iter().enumerate().map(|(i, name)| {
                t.tree_item(name, 1, None, Action::File(i))
                    .bg(if self.file == i { t.selected } else { t.panel })
            }));
        }
        let lines = [
            "#!/bin/sh\nset -eu\n\necho 'Offline preview'",
            "services:\n  web:\n    image: example/web\n    ports:\n      - 8080:80",
            "# Preview files\n\nDrag the divider to resize the tree.\nThese files are held in memory.",
        ];
        let body = col([
            t.breadcrumbs([("Workspace", Action::Folder)], FILES[self.file]),
            t.divider(),
            col(lines[self.file].lines().map(|s| text(s).mono().font(14.)))
                .gap(7.)
                .scroll("file"),
        ])
        .gap(20.)
        .pad(22., 22.)
        .bg(t.panel)
        .flex();
        col([
            t.caption("Drag the divider to resize the file tree."),
            split_pane("file-split", 235., 155.0..380.0, nav, body),
        ])
        .gap(14.)
        .flex()
    }
    fn feedback(&self, t: Palette) -> View {
        let trigger = |label: &str| {
            row([text(label).flex(), icon("down", 15.)])
                .pad(12., 0.)
                .height(35.)
                .font(13.)
                .radius(7.)
                .bg(t.control)
        };
        let menu = || {
            t.menu([
                ("Show notification", Action::Notify),
                ("Reset defaults", Action::Reset),
            ])
        };
        let overlays = t.card([
            text("Menus & dialogs").bold().font(17.),
            popup("actions", trigger("Actions"), menu(), false),
            popup(
                "context",
                row([text("Right-click here").flex(), icon("more", 18.)])
                    .height(38.)
                    .pad(12., 0.)
                    .radius(7.)
                    .border(t.border)
                    .font(13.),
                menu(),
                true,
            ),
            popup(
                "popover",
                trigger("About this example"),
                t.card([
                    text("Local interactions").bold(),
                    t.caption("Menus open in GPUI. Press Escape to close.")
                        .wrap(),
                ])
                .width(236.),
                false,
            ),
            row([
                t.action("check", "Toast", Variant::Secondary, Action::Notify),
                t.action("refresh", "Confirm reset", Variant::Danger, Action::Reset),
            ])
            .gap(10.),
        ]);
        let progress = t.card([
            row([
                text("Transfer").bold().font(17.).flex(),
                text(format!("{}%", self.progress)).mono().color(t.accent),
            ]),
            t.progress(f32::from(self.progress) / 100.),
            area(
                vec![
                    0.12, 0.23, 0.21, 0.52, 0.34, 0.43, 0.76, 0.47, 0.62, 0.56, 0.79,
                ],
                t.accent,
            )
            .height(83.),
            t.action("plus", "Advance", Variant::Secondary, Action::More)
                .tooltip("Advance by 12 percentage points"),
        ]);
        let notice = if self.loading {
            t.loading("Loading preview…").height(122.)
        } else {
            t.empty_state("folder", "No saved reports", "Choose Refresh to try again.")
                .height(122.)
        };
        col([
            grid(2, 18., [overlays, progress]),
            t.card([
                notice,
                row([
                    spacer(),
                    t.action("refresh", "Refresh", Variant::Secondary, Action::Retry),
                    t.action(
                        "",
                        if self.loading {
                            "Show empty state"
                        } else {
                            "Show loading"
                        },
                        Variant::Secondary,
                        Action::Loading,
                    ),
                    spacer(),
                ])
                .gap(10.),
            ]),
        ])
        .gap(18.)
        .scroll("feedback-page")
    }
}

terust_plugin_sdk::export_plugin!(Gallery);
