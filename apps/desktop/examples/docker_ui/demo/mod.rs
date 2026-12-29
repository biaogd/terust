//! Entire application below this boundary is plain Rust, including the plugin views.
use crate::ui::*;
use chrono::Local;

mod docker;
mod shell;
#[cfg(test)]
mod tests;
mod widgets;
use widgets::*;

type View = Node<Action>;
const HOSTS: [(&str, &str, &str); 4] = [
    ("api-east", "192.0.2.18", "orders"),
    ("web-west", "198.51.100.42", "web"),
    ("build-runner", "192.0.2.24", "build"),
    ("staging-01", "203.0.113.28", "stage"),
];
const PAGES: [(&str, &str); 4] = [
    ("Containers", "cube"),
    ("Images", "layers"),
    ("Volumes", "disk"),
    ("Networks", "net"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Hosts,
    Terminal,
    Docker,
    Settings,
}
use Screen::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    Overview,
    Logs,
    Inspect,
    Exec,
}
use Detail::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Manager,
    Plugins,
    Snippets,
    Appearance,
    Quick,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Start,
    Stop,
    Restart,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Popup {
    Host(usize, bool),
    Choose,
    New,
    Actions(usize),
    Confirm(usize, Operation),
    Uninstall,
}
#[derive(Clone, Copy, Debug)]
pub enum Action {
    Tour(Screen),
    Navigate(Screen),
    Close(Screen),
    Tab(Screen),
    Reset,
    Back,
    Dismiss,
    Layout,
    CopyId,
    Menu(Popup),
    Pick(usize),
    Connect(usize),
    Manage(usize),
    Show(Panel),
    Sidebar,
    Enable,
    Install,
    Remove,
    Pin,
    Page(usize),
    Filter(usize),
    Sort,
    Refresh,
    Hide,
    Select(usize, Detail),
    ShowDetail(Detail),
    Confirm,
    Related(usize),
    Search,
    FindHost,
    FindSide,
    Shell,
}

#[derive(Clone)]
struct Container {
    name: String,
    id: String,
    icon: &'static str,
    color: u32,
    image: &'static str,
    port: &'static str,
    cpu: f32,
    mem: usize,
    age: &'static str,
    running: bool,
    logs: Vec<String>,
    history: Vec<String>,
}
impl Container {
    fn fixture(host: usize) -> Vec<Self> {
        [
            (
                "api",
                "cube",
                0x6ab7ff,
                "platform/api:2.8",
                "8080:8080",
                12.4,
                248,
                "3 hours",
                "8f3a2c91b4de",
            ),
            (
                "nginx",
                "nginx",
                0x46dd91,
                "nginx:1.27",
                "80:80",
                0.6,
                32,
                "5 days",
                "a1d807c3f29b",
            ),
            (
                "db",
                "disk",
                0x69aefa,
                "postgres:16",
                "5432:5432",
                4.8,
                512,
                "5 days",
                "02bc317f8e3d",
            ),
            (
                "cache",
                "layers",
                0xff777e,
                "redis:7.4",
                "6379:6379",
                1.2,
                86,
                "5 days",
                "ffe16e072ac5",
            ),
            (
                "worker",
                "bolt",
                0xbb9aff,
                "platform/worker:2.8",
                "—",
                6.5,
                192,
                "3 hours",
                "709e4bc301d5",
            ),
            (
                "metrics",
                "activity",
                0xffa95d,
                "prom/prometheus:v3",
                "9090:9090",
                2.1,
                128,
                "2 days",
                "b25e78d53a61",
            ),
            (
                "migration",
                "swap",
                0xa6b4c8,
                "platform/api:2.8",
                "—",
                0.3,
                40,
                "2 hours",
                "28a04fb986be",
            ),
            (
                "backup",
                "folder",
                0xe3b76b,
                "alpine:3.21",
                "—",
                0.5,
                59,
                "1 day",
                "e663d48971a0",
            ),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (name, icon, color, image, port, cpu, mem, age, id))| {
            let running = i < 6 - host % 3;
            let name = format!("{}-{name}", HOSTS[host].2);
            let event = [
                "GET /health 200 · 3 ms",
                "GET / HTTP/1.1 200",
                "Checkpoint complete",
                "Background save complete",
                "Processed job #1842",
                "Scrape completed",
                "Schema up to date",
                "Backup completed",
            ][i];
            let mut logs = vec![format!("09:38:24 Starting {name}"), "09:38:25 Ready".into()];
            for t in ["10:21:05", "10:22:21", "10:24:02"] {
                logs.push(format!("{t} {event}"))
            }
            if !running {
                logs.push("10:24:06 Process exited".into())
            }
            Self {
                name,
                id: if host == 0 {
                    id.into()
                } else {
                    format!("{host}{}", &id[1..])
                },
                icon,
                color,
                image,
                port,
                cpu,
                mem,
                age,
                running,
                logs,
                history: Vec::new(),
            }
        })
        .collect()
    }
}
struct Resource {
    name: String,
    description: String,
    members: Vec<usize>,
}
pub struct Demo {
    db: [Vec<Container>; 4],
    screen: Screen,
    previous: Screen,
    host: usize,
    terminal: Option<usize>,
    docker: Option<usize>,
    panel: Panel,
    side: bool,
    pinned: bool,
    enabled: bool,
    installed: bool,
    host_list: bool,
    copied: bool,
    page: usize,
    filter: usize,
    sort: Option<bool>,
    selected: Option<usize>,
    detail: Detail,
    query: String,
    side_query: String,
    host_query: String,
    command: String,
    popup: Option<(Popup, f32, f32)>,
    updated: String,
    revision: usize,
}
impl Default for Demo {
    fn default() -> Self {
        Self {
            db: std::array::from_fn(Container::fixture),
            screen: Docker,
            previous: Docker,
            host: 0,
            terminal: Some(0),
            docker: Some(0),
            panel: Panel::Manager,
            side: true,
            pinned: true,
            enabled: true,
            installed: true,
            host_list: false,
            copied: false,
            page: 0,
            filter: 0,
            sort: None,
            selected: Some(0),
            detail: Overview,
            query: String::new(),
            side_query: String::new(),
            host_query: String::new(),
            command: String::new(),
            popup: None,
            updated: "10:24:08".into(),
            revision: 0,
        }
    }
}
impl Demo {
    fn name(&self) -> &'static str {
        HOSTS[self.host].0
    }
    fn containers(&self) -> &[Container] {
        &self.db[self.host]
    }
    fn matches(&self, i: usize) -> bool {
        let r = &self.containers()[i];
        (self.filter == 0 || r.running == (self.filter == 1))
            && [r.name.as_str(), r.id.as_str(), r.image, r.port]
                .iter()
                .any(|t| t.contains(&self.query.to_lowercase()))
    }
    fn visible(&self) -> Vec<usize> {
        let mut ids: Vec<_> = (0..self.containers().len())
            .filter(|&i| self.matches(i))
            .collect();
        if let Some(desc) = self.sort {
            ids.sort_by_key(|&i| &self.containers()[i].name);
            if desc {
                ids.reverse()
            }
        }
        ids
    }
    fn resources(&self, page: usize) -> Vec<Resource> {
        let mut result: Vec<Resource> = Vec::new();
        let prefix = HOSTS[self.host].2;
        match page {
            1 => {
                for (i, r) in self.containers().iter().enumerate() {
                    if let Some(prev) = result.iter_mut().find(|x| x.name == r.image) {
                        prev.members.push(i)
                    } else {
                        result.push(Resource {
                            name: r.image.into(),
                            description: format!("{} MB", [188, 48, 432, 41, 212, 267, 0, 8][i]),
                            members: vec![i],
                        })
                    }
                }
            }
            2 | 3 => {
                let all = (0..self.containers().len()).collect();
                let entries = if page == 2 {
                    [
                        ("pgdata", "4.2 GB", vec![2]),
                        ("cache", "85 MB", vec![3]),
                        ("archives", "788 MB", vec![7]),
                    ]
                } else {
                    [
                        ("default", "bridge", all),
                        ("internal", "bridge", vec![0]),
                        ("metrics", "bridge", vec![5]),
                    ]
                };
                for (n, d, members) in entries {
                    result.push(Resource {
                        name: format!("{prefix}_{n}"),
                        description: d.into(),
                        members,
                    })
                }
            }
            _ => {}
        }
        result
    }
    fn reconcile(&mut self) {
        if self.selected.is_none_or(|i| !self.matches(i)) {
            self.selected = self.visible().first().copied();
            self.detail = Overview;
            self.command.clear();
        }
    }
    fn page(&mut self, index: usize) {
        self.page = index;
        self.query.clear();
        self.filter = 0;
        self.detail = Overview;
        self.selected = Some(0);
        self.command.clear();
    }
    fn switch(&mut self, h: usize) {
        if self.host != h {
            self.host = h;
            self.page(0);
            self.side_query.clear();
        }
    }
    fn go(&mut self, target: Screen) {
        let screen = if target == Docker && !self.enabled {
            Settings
        } else {
            target
        };
        if screen == Settings && self.screen != Settings {
            self.previous = self.screen
        }
        if screen == Terminal {
            self.terminal = Some(self.host)
        }
        if screen == Docker {
            self.docker = Some(self.host)
        }
        self.screen = screen;
    }
    fn tab(&mut self, screen: Screen) {
        let target = match screen {
            Terminal => self.terminal,
            Docker => self.docker,
            _ => Some(self.host),
        };
        if let Some(h) = target {
            self.switch(h);
            self.go(screen)
        } else {
            self.go(Hosts)
        }
    }
    fn disable(&mut self) {
        self.enabled = false;
        self.docker = None;
        self.panel = Panel::Plugins;
    }
    fn simulate(&mut self, line: String) {
        self.command.clear();
        let Some(i) = self.selected else { return };
        if self.detail != Exec || !self.containers()[i].running {
            return;
        }
        let r = &mut self.db[self.host][i];
        let cmd = line.trim();
        let answer = match cmd {
            "ls" => "bin  config  data  logs",
            "pwd" => "/app",
            "whoami" => "demo",
            "hostname" => &r.id,
            "clear" => {
                r.history.clear();
                return;
            }
            "exit" => {
                self.detail = Overview;
                return;
            }
            _ => "Demo commands: ls, pwd, whoami, hostname, clear, exit",
        };
        r.history.push(format!("/app # {cmd}"));
        r.history.push(answer.to_owned());
        if r.history.len() > 30 {
            r.history.drain(..2);
        }
    }
    fn refresh(&mut self) {
        self.revision += 1;
        self.updated = Local::now().format("%T").to_string();
        for (i, r) in self.db[self.host]
            .iter_mut()
            .enumerate()
            .filter(|(_, r)| r.running)
        {
            r.cpu = (r.cpu + ((i + self.revision) % 5) as f32 * 0.2 - 0.4).clamp(0.1, 99.);
            r.mem = (r.mem + ((i + self.revision) % 7)).saturating_sub(3).max(1);
            r.logs.push(format!("{} Health check passed", self.updated));
            if r.logs.len() > 40 {
                r.logs.remove(0);
            }
        }
    }
}
impl Program for Demo {
    fn icon_path(&self, name: String) -> String {
        if name == "whale" {
            "path:M1 19h23q2.5 0 4-1.7-1.8-2.7-.6-6.2 3.1 1.3 3.6 4.6 2.1-.9 5 .4-1.2 3.4-5.6 3.5C26.7 28.5 20.4 30 12.5 30 5.3 30 1.8 26.1 1 19M3 14.6h4v3.5H3zm5 0h4v3.5H8zm5 0h4v3.5h-4zm5 0h4v3.5h-4zm-10-4.5h4v3.5H8zm5 0h4v3.5h-4zm5 0h4v3.5h-4zM13 5.6h4v3.5h-4z".into()
        } else {
            name
        }
    }
    type Action = Action;
    fn update(&mut self, a: Action, event: Event) {
        use Action::*;
        self.copied = matches!(a, CopyId);
        match event {
            Event::Change(v) => {
                if self.popup.is_some() {
                    return;
                }
                match a {
                    Search => {
                        self.query = v;
                        if self.page == 0 {
                            self.reconcile()
                        }
                    }
                    FindSide => self.side_query = v,
                    FindHost => self.host_query = v,
                    Shell => self.command = v,
                    _ => {}
                }
                return;
            }
            Event::Submit(v) => {
                if matches!(a, Shell) && self.popup.is_none() {
                    self.simulate(v)
                }
                return;
            }
            _ => {}
        }
        let previous = self.popup.take();
        match a {
            Menu(p) => {
                if let Event::Press(mut x, mut y) = event {
                    if let (Popup::Host(_, true), Some((_, old_x, old_y))) = (p, previous) {
                        (x, y) = (old_x, old_y)
                    }
                    self.popup = Some((p, x, y));
                }
            }
            Confirm => match previous {
                Some((Popup::Confirm(i, op), _, _)) => {
                    let r = &mut self.db[self.host][i];
                    r.running = op != Operation::Stop;
                    r.age = "1 second";
                    self.updated = Local::now().format("%T").to_string();
                    r.logs.push(format!("{} {op:?} successful", self.updated));
                    if self.detail == Exec {
                        self.detail = Overview
                    }
                    self.reconcile();
                }
                Some((Popup::Uninstall, _, _)) => {
                    self.disable();
                    self.installed = false
                }
                _ => {}
            },
            Tour(t) => {
                if !self.enabled && t != Settings {
                    self.go(Settings);
                    return;
                }
                self.go(t);
                match t {
                    Hosts => {
                        self.host_query.clear();
                        self.popup = Some((
                            Popup::Host(self.host, true),
                            320. + (self.host % 2) as f32 * 335.,
                            230. + (self.host / 2) as f32 * 155.,
                        ))
                    }
                    Terminal => {
                        self.side = true;
                        self.panel = if self.pinned {
                            Panel::Manager
                        } else {
                            Panel::Plugins
                        };
                        self.side_query.clear()
                    }
                    Docker => self.page(0),
                    _ => {}
                }
            }
            Tab(t) => self.tab(t),
            Navigate(t) => self.go(t),
            Back => self.tab(self.previous),
            Close(t) => {
                if t == Docker {
                    self.docker = None
                } else {
                    self.terminal = None
                }
                if self.screen == t {
                    self.tab(if t == Docker { Terminal } else { Docker })
                }
            }
            Layout => self.host_list = !self.host_list,
            CopyId => {}
            Sidebar => {
                self.side = self.screen != Terminal || !self.side;
                self.switch(self.terminal.unwrap_or(self.host));
                self.go(Terminal)
            }
            Manage(h) => {
                self.switch(h);
                self.page(0);
                self.go(Docker)
            }
            Connect(h) => {
                self.switch(h);
                self.go(Terminal)
            }
            Pick(h) => {
                self.switch(h);
                self.go(self.screen)
            }
            Show(p) => self.panel = p,
            Enable => {
                if self.enabled {
                    self.disable()
                } else {
                    self.enabled = true
                }
            }
            Install => {
                self.installed = true;
                self.enabled = true;
                self.pinned = true;
                self.panel = Panel::Manager
            }
            Remove => self.popup = Some((Popup::Uninstall, 0., 0.)),
            Pin => self.pinned = !self.pinned,
            Page(i) => self.page(i),
            Related(i) => {
                let group = &self.resources(self.page)[i];
                let query = match (self.page, group.members.len()) {
                    (1, _) => group.name.clone(),
                    (_, 1) => self.containers()[group.members[0]].name.clone(),
                    _ => String::new(),
                };
                self.page(0);
                self.query = query;
                self.reconcile()
            }
            Filter(i) => {
                self.filter = i;
                self.reconcile()
            }
            Sort => self.sort = Some(!self.sort.unwrap_or(true)),
            Refresh => self.refresh(),
            Hide => self.selected = None,
            Select(i, d) => {
                if self.screen != Docker {
                    self.page(0);
                    self.go(Docker)
                }
                self.selected = Some(i);
                self.detail = d;
                self.command.clear()
            }
            ShowDetail(d) => self.detail = d,
            Reset => *self = Self::default(),
            Dismiss | Shell | Search | FindSide | FindHost => {}
        }
    }
    fn escape(&mut self) {
        if self.popup.take().is_some() {
            return;
        }
        match self.screen {
            Settings => self.tab(self.previous),
            Docker => self.selected = None,
            Terminal => self.side = false,
            _ => {}
        }
    }
    fn view(&self, size: Size) -> View {
        self.window(size)
    }
}
