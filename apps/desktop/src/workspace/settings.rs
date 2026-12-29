mod mcp;
mod pages;
mod shortcuts;
pub(super) use shortcuts::install_shortcuts;
pub(crate) use shortcuts::refresh_shortcuts;
pub(super) use shortcuts::shortcut_hint;
mod terminal;

use super::*;
use crate::{
    icons::icon,
    preferences::{self, Appearance, Preferences, Store},
    sync,
    theme::{Palette, palette},
    ui::settings_controls::{
        CARD_GAP, CONTROL_HEIGHT, CONTROL_RADIUS, CONTROL_TEXT, button, checkbox, field, primary,
    },
};
use gpui_component::{
    Root, Side,
    button::{Button, ButtonCustomVariant, ButtonVariants},
    input::{InputEvent, InputState},
    menu::{DropdownMenu, PopupMenuItem},
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Account,
    Synchronization,
    SshId,
    Invite,
    Terminal,
    Sftp,
    Logs,
    Mcp,
    #[cfg(feature = "plugins")]
    Plugins,
    Shortcuts,
}
const PAGES: &[(Page, &str)] = &[
    (Page::Account, "Account"),
    (Page::Synchronization, "Sync"),
    (Page::SshId, "SSH ID"),
    (Page::Invite, "Invite People"),
    (Page::Terminal, "Terminal"),
    (Page::Sftp, "SFTP"),
    (Page::Logs, "Logs"),
    (Page::Mcp, "MCP"),
    #[cfg(feature = "plugins")]
    (Page::Plugins, "Plugins"),
    (Page::Shortcuts, "Shortcuts"),
];

const BLUE: u32 = 0x2191f5;
const SIDEBAR_WIDTH: f32 = 220.;
const CARD_WIDTH: f32 = 600.;
const PAGE_PADDING: f32 = 30.;
type Colors = &'static Palette;

fn stack() -> Div {
    col()
        .w_full()
        .items_center()
        .p(px(PAGE_PADDING))
        .gap(px(CARD_GAP))
        .flex_none()
}

impl Palette {
    pub(crate) fn card(&self) -> Div {
        col()
            .w_full()
            .max_w(px(CARD_WIDTH))
            .flex_none()
            .rounded(px(10.))
            .p(px(20.))
            .bg(rgb(self.surface))
    }
    pub(crate) fn heading(&self, text: &'static str) -> Div {
        row()
            .h(px(24.))
            .flex_none()
            .font_weight(FontWeight::BOLD)
            .child(text)
    }
    pub(crate) fn note(&self, text: impl Into<SharedString>) -> Div {
        div()
            .text_color(rgb(self.muted))
            .text_size(px(13.))
            .child(text.into())
    }
}

struct Settings {
    approvals: Entity<crate::agents::approval::Overlay>,
    owner: WeakEntity<Workspace>,
    executor: tokio::runtime::Handle,
    focus: FocusHandle,
    page: Page,
    size: Entity<InputState>,
    font: Entity<InputState>,
    font_picker: bool,
    error: Option<String>,
    recording: Option<&'static str>,
    sync: Option<Entity<sync::Coordinator>>,
    sync_panel: Option<Entity<sync::Panel>>,
    has_logs: bool,
    mcp: Option<Entity<mcp::Panel>>,
    mcp_scroll: ScrollHandle,
    #[cfg(feature = "plugins")]
    plugins: Option<AnyView>,
}

struct SettingsWindow {
    handle: AnyWindowHandle,
    view: WeakEntity<Settings>,
}
impl Global for SettingsWindow {}

#[derive(Clone, Copy)]
enum Destination {
    Mcp,
    Current,
    Synchronization,
    Host(HostId, Option<i64>),
}

impl Workspace {
    pub(crate) fn settings_window(
        owner: Entity<Self>,
        cx: &mut App,
    ) -> anyhow::Result<AnyWindowHandle> {
        Self::open_settings(owner, Destination::Current, cx)
    }
    pub(super) fn mcp_settings_window(
        owner: Entity<Self>,
        request: crate::agents::Manage,
        cx: &mut App,
    ) -> anyhow::Result<AnyWindowHandle> {
        let target = match request {
            crate::agents::Manage::Settings => Destination::Mcp,
            crate::agents::Manage::Access { client, host } => Destination::Host(host, Some(client)),
        };
        Self::open_settings(owner, target, cx)
    }
    pub(crate) fn sync_settings_window(
        owner: Entity<Self>,
        cx: &mut App,
    ) -> anyhow::Result<AnyWindowHandle> {
        Self::open_settings(owner, Destination::Synchronization, cx)
    }
    pub(super) fn settings_for_host(
        owner: Entity<Self>,
        host: HostId,
        cx: &mut App,
    ) -> anyhow::Result<AnyWindowHandle> {
        Self::open_settings(owner, Destination::Host(host, None), cx)
    }
    fn open_settings(
        owner: Entity<Self>,
        target: Destination,
        cx: &mut App,
    ) -> anyhow::Result<AnyWindowHandle> {
        if let Some(existing) = cx.try_global::<SettingsWindow>()
            && let Some(view) = existing.view.upgrade()
        {
            let handle = existing.handle;
            if handle
                .update(cx, |_, w, cx| {
                    view.update(cx, |s, cx| s.open_destination(target, w, cx));
                    w.activate_window();
                })
                .is_ok()
            {
                return Ok(handle);
            }
        }
        if !cx.has_global::<Store>() {
            let vault = owner.read(cx).hosts.read(cx).vault();
            preferences::install(vault, cx);
        }
        let bounds = Bounds::centered(None, size(px(1100.), px(680.)), cx);
        let window = cx.open_window(
            WindowOptions {
                #[cfg(target_os = "linux")]
                app_id: Some("dev.terust.desktop".into()),
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(720.), px(460.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Terust - Settings".into()),
                    appears_transparent: cfg!(target_os = "macos"),
                    traffic_light_position: cfg!(target_os = "macos")
                        .then_some(point(px(9.), px(9.))),
                }),
                ..Default::default()
            },
            move |w, cx| {
                let settings = cx.new(|cx| {
                    let mut s = Settings::new(owner, w, cx);
                    s.open_destination(target, w, cx);
                    s
                });
                cx.set_global(SettingsWindow {
                    handle: w.window_handle(),
                    view: settings.downgrade(),
                });
                cx.new(|cx| Root::new(settings, w, cx))
            },
        )?;
        Ok(window.into())
    }
}

impl Settings {
    fn new(owner: Entity<Workspace>, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(w);
        Self::capture_shortcuts(w, cx);
        cx.observe_global::<preferences::LogsChanged>(|settings, cx| {
            if settings.page == Page::Logs {
                settings.load_events(cx);
            }
        })
        .detach();
        let current = owner.read(cx).terminal_settings.clone();
        let size = cx.new(|cx| {
            InputState::new(w, cx)
                .default_value(current.font_size.to_string())
                .validate(|s, _| s.len() <= 3 && s.bytes().all(|b| b.is_ascii_digit()))
        });
        let font = cx.new(|cx| InputState::new(w, cx).default_value(current.font_family));
        cx.subscribe_in(&size, w, |s, _, event: &InputEvent, w, cx| {
            if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                s.commit_size(w, cx);
                if matches!(event, InputEvent::PressEnter { .. }) {
                    s.focus.focus(w);
                }
            }
        })
        .detach();
        cx.subscribe_in(&font, w, |s, _, event: &InputEvent, w, cx| match event {
            InputEvent::Focus => {
                s.font_picker = true;
                cx.notify();
            }
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => s.commit_font(w, cx),
            InputEvent::Blur => {
                s.font_picker = false;
                s.restore_font(w, cx);
            }
        })
        .detach();
        cx.observe_in(&owner, w, |s, owner, w, cx| {
            let values = owner.read(cx).terminal_settings.clone();
            if !s.size.focus_handle(cx).is_focused(w)
                && s.size.read(cx).value() != values.font_size.to_string()
            {
                s.size
                    .update(cx, |i, cx| i.set_value(values.font_size.to_string(), w, cx));
            }
            if !s.font_picker && s.font.read(cx).value() != values.font_family {
                s.font
                    .update(cx, |i, cx| i.set_value(values.font_family, w, cx));
            }
            cx.notify();
        })
        .detach();
        cx.observe_release_in(&owner, w, |_, _, w, _| w.remove_window())
            .detach();
        cx.observe_window_activation(w, |s, w, cx| {
            menus::terminal_visible(false, w, cx);
            if !w.is_window_active() {
                s.recording = None;
            }
        })
        .detach();
        preferences::observe_appearance(w);
        let sync = sync::coordinator(cx);
        if let Some(sync) = &sync {
            cx.observe(sync, |_, _, cx| cx.notify()).detach();
        }
        Self {
            approvals: crate::agents::approval::Overlay::mount(cx),
            owner: owner.downgrade(),
            executor: owner.read(cx).ssh.executor().clone(),
            focus,
            page: Page::Account,
            size,
            font,
            font_picker: false,
            error: cx.global::<Store>().error.clone(),
            recording: None,
            sync,
            sync_panel: None,
            has_logs: false,
            mcp: None,
            mcp_scroll: ScrollHandle::new(),
            #[cfg(feature = "plugins")]
            plugins: None,
        }
    }

    fn change(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Preferences)) {
        self.error = preferences::change(cx, f).err().map(|e| e.to_string());
        cx.notify();
    }

    fn open_destination(&mut self, target: Destination, w: &mut Window, cx: &mut Context<Self>) {
        match target {
            Destination::Current => {}
            Destination::Mcp => self.navigate(Page::Mcp, w, cx),
            Destination::Synchronization if self.page != Page::Synchronization => {
                self.navigate(Page::Synchronization, w, cx)
            }
            Destination::Synchronization => {}
            Destination::Host(host, client) => {
                self.mcp = Some(cx.new(|cx| {
                    let mut panel = mcp::Panel::new(Some(host), self.executor.clone(), w, cx);
                    if let Some(client) = client {
                        panel.open_access(client, host, &self.mcp_scroll, w, cx);
                    }
                    panel
                }));
                self.navigate(Page::Mcp, w, cx);
            }
        }
    }

    fn navigate(&mut self, page: Page, w: &mut Window, cx: &mut Context<Self>) {
        self.recording = None;
        self.error = None;
        self.focus.focus(w);
        self.page = page;
        if page == Page::Synchronization {
            if let Some(sync) = &self.sync {
                self.sync_panel
                    .get_or_insert_with(|| cx.new(|cx| sync::Panel::new(sync.clone(), w, cx)));
            }
        } else {
            // Forget pasted secrets and unconfirmed device actions on departure.
            // In-flight sync and pairing state belong to the shared coordinator.
            self.sync_panel = None;
        }
        if page == Page::Mcp {
            if let Some(panel) = &self.mcp {
                panel.update(cx, |panel, cx| panel.refresh(w, cx));
            } else {
                self.mcp = Some(cx.new(|cx| mcp::Panel::new(None, self.executor.clone(), w, cx)));
            }
        } else if let Some(panel) = &self.mcp {
            panel.update(cx, |panel, _| panel.cancel_verification());
        }
        #[cfg(feature = "plugins")]
        if page == Page::Plugins && self.plugins.is_none() {
            match crate::plugins::settings_panel(cx) {
                Ok(panel) => self.plugins = Some(panel),
                Err(err) => self.error = Some(format!("Cannot load plugins · {err:#}")),
            }
        }
        if page == Page::Logs {
            self.load_events(cx);
        }
        cx.notify();
    }

    fn sidebar(&self, p: Colors, cx: &Context<Self>) -> Stateful<Div> {
        let mut nav = col()
            .id("settings-nav")
            .h_full()
            .w(px(SIDEBAR_WIDTH))
            .flex_none()
            .overflow_y_scroll()
            .bg(rgb(p.surface))
            .border_r_1()
            .border_color(rgb(p.edge))
            .py(px(8.))
            .pl(px(10.))
            .pr(px(18.))
            .gap(px(8.));
        for &(page, name) in PAGES {
            nav = nav.child(
                row()
                    .id(name)
                    .debug_selector(move || name.into())
                    .cursor_pointer()
                    .rounded(px(10.))
                    .px(px(15.))
                    .h(px(36.))
                    .flex_none()
                    .when(self.page == page, |r| r.bg(rgb(p.selected)))
                    .hover(|r| r.bg(rgb(p.edge)))
                    .child(name)
                    .on_click(cx.listener(move |s, _, w, cx| s.navigate(page, w, cx))),
            );
        }
        let prefs = preferences::get(cx);
        nav = nav.child(
            row()
                .px(px(15.))
                .pr(px(5.))
                .mt(px(8.))
                .h(px(36.))
                .flex_none()
                .justify_between()
                .child("Theme")
                .child(self.choice(
                    "settings-theme",
                    prefs.theme,
                    &[
                        ("Auto", Appearance::Auto),
                        ("Light", Appearance::Light),
                        ("Dark", Appearance::Dark),
                    ],
                    |s, v, cx| s.change(cx, |opts| opts.theme = v),
                    cx,
                )),
        );
        for (name, path) in [("Documentation", "README.md"), ("Changelog", "ROADMAP.md")] {
            nav = nav.child(
                row()
                    .id(name)
                    .cursor_pointer()
                    .h(px(36.))
                    .flex_none()
                    .pl(px(15.))
                    .pr(px(10.))
                    .rounded(px(10.))
                    .justify_between()
                    .hover(|r| r.bg(rgb(p.hover)))
                    .child(name)
                    .child(icon("external-link", 13., p.muted))
                    .on_click(move |_, w, cx| {
                        let bundled = std::env::current_exe().ok().and_then(|exe| {
                            Some(exe.parent()?.parent()?.join("Resources").join(path))
                        });
                        let file = bundled.filter(|f| f.is_file()).or_else(|| {
                            // A distributed binary must not embed the builder's checkout path.
                            option_env!("TERUST_DISTRIBUTION").is_none().then(|| {
                                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                                    .join("../..")
                                    .join(path)
                            })
                        });
                        if let Some(file) = file.filter(|f| f.is_file())
                            && let Ok(url) = reqwest::Url::from_file_path(file)
                        {
                            cx.open_url(url.as_str());
                        } else {
                            w.dispatch_action(Box::new(menus::LearnMore), cx);
                        }
                    }),
            );
        }
        nav.child(
            row()
                .id("settings-version")
                .cursor_pointer()
                .h(px(36.))
                .flex_none()
                .px(px(15.))
                .justify_between()
                .rounded(px(10.))
                .hover(|r| r.bg(rgb(p.hover)))
                .child(if crate::update::available(cx) {
                    "Update available"
                } else {
                    "Version"
                })
                .child(p.note(env!("CARGO_PKG_VERSION")))
                .on_click(|_, w, cx| w.dispatch_action(Box::new(menus::CheckUpdate), cx)),
        )
    }
}

impl Render for Settings {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        menus::terminal_visible(false, w, cx);
        let p = palette();
        let body = match self.page {
            Page::Terminal => self.terminal_page(p, w, cx),
            Page::Shortcuts => self.shortcuts(p, cx),
            Page::Sftp => self.sftp(p, cx),
            Page::Logs => self.logs(p, cx),
            // Measure long configuration paths at their final width so wrapped
            // lines also contribute to the scroll area and following cards.
            Page::Mcp => div()
                .w((w.viewport_size().width - px(SIDEBAR_WIDTH))
                    .min(px(CARD_WIDTH + 2. * PAGE_PADDING)))
                .child(self.mcp.clone().unwrap()),
            #[cfg(feature = "plugins")]
            Page::Plugins => div()
                .w((w.viewport_size().width - px(SIDEBAR_WIDTH))
                    .min(px(CARD_WIDTH + 2. * PAGE_PADDING)))
                .p(px(PAGE_PADDING))
                .flex_none()
                .children(self.plugins.clone()),
            Page::Account => self.account(p, cx),
            Page::Synchronization => div()
                .w((w.viewport_size().width - px(SIDEBAR_WIDTH))
                    .min(px(CARD_WIDTH + 2. * PAGE_PADDING)))
                .p(px(PAGE_PADDING))
                .flex_none()
                .children(self.sync_panel.clone())
                .when(self.sync_panel.is_none(), |s| {
                    s.child(p.note("Sync is unavailable."))
                }),
            Page::SshId | Page::Invite => self.service(p),
        };
        col()
            .size_full()
            .track_focus(&self.focus)
            .bg(rgb(p.canvas))
            .text_color(rgb(p.ink))
            .text_size(px(14.))
            .capture_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                if w.default_prevented() {
                    return;
                }
                if e.keystroke.modifiers == Modifiers::secondary_key() && e.keystroke.key == "w" {
                    if s.size.focus_handle(cx).is_focused(w) {
                        s.commit_size(w, cx);
                    }
                    w.remove_window();
                } else if e.keystroke.key == "escape" {
                    s.recording = None;
                    s.error = None;
                    if s.size.focus_handle(cx).is_focused(w) {
                        let value = s.current(cx).font_size.to_string();
                        s.size.update(cx, |i, cx| i.set_value(value, w, cx));
                    }
                    s.focus.focus(w);
                    cx.notify();
                } else {
                    return;
                }
                w.prevent_default();
                cx.stop_propagation();
            }))
            .child(
                row()
                    .debug_selector(|| "settings-header".into())
                    .h(px(if cfg!(target_os = "macos") { 80. } else { 52. }))
                    .flex_none()
                    .px(px(20.))
                    .when(cfg!(target_os = "macos"), |s| s.pt(px(16.)))
                    .bg(rgb(p.surface))
                    .border_b_1()
                    .border_color(rgb(p.edge))
                    .font_weight(FontWeight::BOLD)
                    .child("Settings")
                    .child(div().flex_1())
                    .children(crate::agents::approval::badge(cx))
                    .on_mouse_down(MouseButton::Left, |e, w, _| {
                        if e.click_count == 2 {
                            w.titlebar_double_click();
                        } else {
                            w.start_window_move();
                        }
                    }),
            )
            .child(
                row()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .items_start()
                    .child(self.sidebar(p, cx))
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .when_some(self.error.clone(), |c, e| {
                                c.child(div().p_2().text_color(rgb(0xe45152)).child(e))
                            })
                            .child(
                                col()
                                    .id(("settings-scroll", self.page as usize))
                                    .size_full()
                                    .overflow_y_scroll()
                                    .when(self.page == Page::Mcp, |d| {
                                        d.track_scroll(&self.mcp_scroll)
                                    })
                                    .items_center()
                                    .child(body),
                            ),
                    ),
            )
            .child(self.approvals.clone())
    }
}

impl Settings {
    fn choice<T: Copy + Eq + 'static>(
        &self,
        id: &'static str,
        value: T,
        options: &'static [(&'static str, T)],
        apply: fn(&mut Settings, T, &mut Context<Settings>),
        cx: &Context<Settings>,
    ) -> impl IntoElement + use<T> {
        pick(
            id,
            Selection::Value(value),
            options.iter().map(|&(name, v)| (name.into(), v)).collect(),
            Some(self.focus.clone()),
            move |s, v, _, cx| apply(s, v, cx),
            cx,
        )
    }
}

enum Selection<T> {
    Value(T),
    Action(&'static str),
}

fn picker_label(title: SharedString) -> Div {
    div()
        .min_w_0()
        .whitespace_normal()
        .line_clamp(1)
        .text_ellipsis()
        .child(title)
}

fn pick<V: 'static, T: Copy + Eq + 'static, F>(
    id: &'static str,
    selection: Selection<T>,
    options: Vec<(SharedString, T)>,
    focus: Option<FocusHandle>,
    apply: F,
    cx: &Context<V>,
) -> impl IntoElement + use<V, T, F>
where
    F: Fn(&mut V, T, &mut Window, &mut Context<V>) + Clone + 'static,
{
    const MENU_WIDTH: f32 = 320.;
    const INSET: f32 = 9.;
    const BORDER: f32 = 1.;
    const CHECK_SPACE: f32 = 30.;
    let p = palette();
    let view = cx.weak_entity();
    // Keep each field stable across selections without stretching short labels.
    let width = match id {
        "settings-theme" => 76.,
        "key-profile" | "mcp-host" | "mcp-mode" | "mcp-client" => 188.,
        "term" | "mcp-agent" => 140.,
        "autocomplete" | "log-retention" | "mcp-install" | "mcp-transport" => 100.,
        _ => 120.,
    };
    let (title, selected) = match selection {
        Selection::Value(value) => {
            let title = options
                .iter()
                .find(|(_, v)| *v == value)
                .map(|(title, _)| title.clone())
                .unwrap_or_default();
            (title, Some(value))
        }
        Selection::Action(title) => (title.into(), None),
    };
    let anchor = match id {
        "mcp-agent" | "mcp-client" | "mcp-install" | "key-profile" => Corner::TopLeft,
        _ => Corner::TopRight,
    };
    let background = if selected.is_some() {
        p.card
    } else {
        p.selected
    };
    let padding = 2. * (INSET + BORDER);
    Button::new(id)
        .debug_selector(move || id.into())
        .custom(
            ButtonCustomVariant::new(cx)
                .color(rgb(background).into())
                .foreground(rgb(p.ink).into())
                .border(rgb(p.edge).into())
                .hover(rgb(p.hover).into())
                .active(rgb(p.highlight).into())
                .shadow(false),
        )
        .cursor_pointer()
        .rounded(px(CONTROL_RADIUS))
        .h(px(CONTROL_HEIGHT))
        .w(px(width))
        .flex_none()
        .px(px(INSET))
        .child(
            row()
                .w(px(width - padding))
                .gap(px(8.))
                .text_size(px(CONTROL_TEXT))
                .font_weight(FontWeight::NORMAL)
                .text_color(rgb(p.ink))
                .child(picker_label(title).flex_1())
                .child(icon("chevron-down", 12., p.muted).flex_none()),
        )
        .dropdown_menu_with_anchor(anchor, move |menu, window, _| {
            let mut menu = menu
                .min_w(px(width - 2. * BORDER))
                .max_w(px(MENU_WIDTH - 2. * BORDER))
                .check_side(Side::Right)
                .scrollable(
                    px(options.len() as f32 * 32. + 8.) > window.viewport_size().height / 2.,
                );
            if let Some(focus) = &focus {
                menu = menu.action_context(focus.clone());
            }
            for (ix, (title, value)) in options.iter().enumerate() {
                let (view, apply, value) = (view.clone(), apply.clone(), *value);
                let checked = Some(value) == selected;
                let title = title.clone();
                menu = menu.item(
                    PopupMenuItem::element(move |_, _| {
                        row()
                            .debug_selector(move || format!("{id}-option-{ix}"))
                            .min_w_0()
                            .flex_grow()
                            .h(px(30.))
                            .text_size(px(CONTROL_TEXT))
                            .text_color(rgb(if checked { p.info } else { p.ink }))
                            .child(
                                picker_label(title.clone())
                                    .max_w(px(MENU_WIDTH - padding - CHECK_SPACE)),
                            )
                    })
                    .checked(checked)
                    .on_click(move |_, w, cx| {
                        let _ = view.update(cx, |s, cx| apply(s, value, w, cx));
                    }),
                );
            }
            menu
        })
}
