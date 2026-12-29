use super::{HostsPage, SshClient, Workspace};
use gpui::{AppContext, Modifiers, MouseButton, TestAppContext};
use gpui_component::Root;
use std::sync::Arc;
use terust_vault::Vault;

mod network;

#[cfg(feature = "plugins")]
impl Workspace {
    pub(crate) fn attach_fixture(
        &mut self,
        session: terust_session::Session,
        probe: tokio::sync::oneshot::Receiver<terust_ssh::ShellProbe>,
        w: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) {
        let view = cx.new(|cx| {
            let mut t =
                super::Terminal::new(session, "fixture".into(), super::SessionKind::Ssh, w, cx);
            t.watch_network(probe, cx);
            t
        });
        self.open_tab(("fixture".into(), view), w, cx);
    }

    pub(crate) fn active_contains(&self, text: &str, cx: &gpui::App) -> bool {
        self.active
            .as_ref()
            .is_some_and(|t| t.read(cx).is_active() && t.read(cx).contains_text(text))
    }

    pub(crate) fn close_fixture(&mut self, w: &mut gpui::Window, cx: &mut gpui::Context<Self>) {
        assert_eq!(self.tabs.len(), 1);
        self.close(self.tabs[0].1.entity_id(), w, cx);
    }
}

#[gpui::test]
fn mcp_starts_disabled_adds_unprivileged_clients_and_confirms_revocation(cx: &mut TestAppContext) {
    use crate::preferences;
    use gpui::{VisualTestContext, px, size};
    fn click(w: &mut VisualTestContext, key: &'static str) {
        let point = w.debug_bounds(key).expect(key).center();
        w.simulate_click(point, Modifiers::default());
        w.run_until_parked();
    }
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let ssh = SshClient::new(runtime.handle().clone(), Arc::new(vault.clone()));
    cx.update(gpui_component::init);
    cx.update(|cx| preferences::install(vault.clone(), cx));
    let mut workspace = None;
    let window = cx.add_window(|w, cx| {
        let hosts = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        let owner = cx.new(|cx| Workspace::new(hosts, ssh, w, cx));
        workspace = Some(owner.clone());
        Root::new(owner, w, cx)
    });
    let mut main = VisualTestContext::from_window(window.into(), cx);
    main.simulate_resize(size(px(1280.), px(800.)));
    main.run_until_parked();
    let vault_rows =
        ["all-hosts", "keychain", "port-forwarding"].map(|id| main.debug_bounds(id).expect(id));
    click(&mut main, "agents-tab");
    let agent_rows = ["agents-overview", "agents-activity", "agents-access"]
        .map(|id| main.debug_bounds(id).expect(id));
    assert_eq!(agent_rows, vault_rows);
    assert!(main.debug_bounds("agent-activity").is_some());
    click(&mut main, "vault-tab");
    click(&mut main, "vault-logs");
    assert!(main.debug_bounds("logs-empty").is_some());
    click(&mut main, "agents-tab");
    click(&mut main, "agents-settings");
    let settings = main.update(|_, cx| Workspace::settings_window(workspace.unwrap(), cx).unwrap());
    let mut panel = VisualTestContext::from_window(settings, cx);
    panel.simulate_resize(size(px(1100.), px(1080.)));
    panel.run_until_parked();
    assert!(panel.debug_bounds("mcp-advanced").is_some());
    assert!(!vault.mcp_enabled().unwrap());
    click(&mut panel, "mcp-advanced");
    assert!(panel.debug_bounds("mcp-template").is_some());
    assert!(panel.debug_bounds("mcp-token").is_none());
    click(&mut panel, "mcp-instructions");
    let clipboard = |ui: &mut VisualTestContext| {
        ui.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap())
    };
    let instructions = clipboard(&mut panel);
    assert!(instructions.contains("list_hosts"));
    assert!(!vault.mcp_enabled().unwrap());
    click(&mut panel, "mcp-toggle");
    assert!(panel.debug_bounds("mcp-token").is_none());
    click(&mut panel, "mcp-name");
    panel.simulate_input("QA");
    click(&mut panel, "mcp-add");
    let client = vault.mcp_clients().unwrap().pop().unwrap();
    assert!(vault.mcp_grants(client.id).unwrap().is_empty());
    let card = panel.debug_bounds("mcp-manual").unwrap();
    let verify = panel.debug_bounds("mcp-verify").unwrap();
    assert!(
        verify.bottom() <= card.bottom() - px(19.),
        "{verify:?} {card:?}"
    );
    let permissions = panel.debug_bounds("mcp-permissions").unwrap();
    assert_eq!(permissions.top(), card.bottom() + px(20.));
    click(&mut panel, "mcp-json");
    cx.simulate_prompt_answer("Copy");
    panel.run_until_parked();
    let config = panel.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap());
    let value = serde_json::from_str::<serde_json::Value>(&config).unwrap();
    let token = value["mcpServers"]["terust"]["env"]["TERUST_MCP_TOKEN"]
        .as_str()
        .unwrap();
    assert_eq!(vault.authenticate_mcp(token).unwrap(), client);
    click(&mut panel, "mcp-instructions");
    assert_eq!(clipboard(&mut panel), instructions);
    assert!(!instructions.contains(token));
    let (_, template) = instructions.split_once("\n\n").unwrap();
    let mut preview: serde_json::Value = serde_json::from_str(template).unwrap();
    let server = &mut preview["mcpServers"]["terust"];
    assert_eq!(server["type"], "stdio");
    assert_eq!(
        server["command"],
        std::env::current_exe().unwrap().to_str().unwrap()
    );
    assert_eq!(server["args"], serde_json::json!(["mcp"]));
    assert_eq!(server["env"]["TERUST_MCP_TOKEN"], "<private token>");
    server["env"]["TERUST_MCP_TOKEN"] = token.into();
    assert!(preview == value);
    click(&mut panel, "mcp-token");
    cx.simulate_prompt_answer("Cancel");
    panel.run_until_parked();
    assert!(clipboard(&mut panel) == instructions);
    click(&mut panel, "mcp-token");
    cx.simulate_prompt_answer("Copy");
    panel.run_until_parked();
    assert!(clipboard(&mut panel) == token);
    let old_button = panel.debug_bounds("mcp-token").unwrap().center();
    click(&mut panel, "mcp-revoke");
    cx.simulate_prompt_answer("Cancel");
    panel.run_until_parked();
    assert!(vault.authenticate_mcp(token).is_ok());
    click(&mut panel, "mcp-revoke");
    cx.simulate_prompt_answer("Revoke");
    panel.run_until_parked();
    assert!(vault.authenticate_mcp(token).is_err());
    assert!(vault.mcp_clients().unwrap().is_empty());
    // GPUI retains debug bounds from earlier frames. Check the live hit target.
    panel.simulate_click(old_button, Modifiers::default());
    panel.run_until_parked();
    assert!(!cx.has_pending_prompt());
}

#[gpui::test]
fn logs_sort_bookmarks_notes_and_clear_across_windows(cx: &mut TestAppContext) {
    use crate::preferences;
    use gpui::{VisualTestContext, px, size};
    fn click(w: &mut VisualTestContext, selector: &'static str) {
        let point = w.debug_bounds(selector).expect(selector).center();
        w.simulate_click(point, Modifiers::default());
        w.run_until_parked();
    }
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    for host in ["left", "right"] {
        let id = vault
            .begin_session_log(
                "SSH",
                &terust_vault::LogInfo {
                    scope: host.into(),
                    host: host.into(),
                    ..Default::default()
                },
            )
            .unwrap();
        vault.write_session_output(id, "example").unwrap();
        vault.end_session_log(id, "Closed").unwrap();
    }
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let ssh = SshClient::new(runtime.handle().clone(), Arc::new(vault.clone()));
    cx.update(gpui_component::init);
    cx.update(|cx| preferences::install(vault.clone(), cx));
    let mut workspace = None;
    let window = cx.add_window(|w, cx| {
        let hosts = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        let owner = cx.new(|cx| Workspace::new(hosts, ssh, w, cx));
        workspace = Some(owner.clone());
        Root::new(owner, w, cx)
    });
    let mut main = VisualTestContext::from_window(window.into(), cx);
    main.simulate_resize(size(px(1280.), px(800.)));
    main.run_until_parked();
    click(&mut main, "vault-logs");
    let ordered = |w: &mut VisualTestContext| {
        w.debug_bounds("log-1").unwrap().top() < w.debug_bounds("log-2").unwrap().top()
    };
    assert!(!ordered(&mut main));
    click(&mut main, "logs-sort");
    assert!(ordered(&mut main));
    click(&mut main, "bookmark-1");
    click(&mut main, "comment-1");
    main.simulate_input("saved");
    main.simulate_keystrokes("enter");
    main.run_until_parked();
    assert_eq!(vault.session_logs().unwrap()[1].info.comment, "saved");
    click(&mut main, "comment-1");
    main.simulate_input("discard");
    main.simulate_keystrokes("escape");
    main.run_until_parked();
    assert_eq!(vault.session_logs().unwrap()[1].info.comment, "saved");
    main.simulate_resize(size(px(740.), px(510.)));
    main.run_until_parked();
    assert!(main.debug_bounds("comment-1").unwrap().right() <= px(740.));
    click(&mut main, "log-1");
    assert!(main.debug_bounds("close-log").is_some());
    main.simulate_keystrokes("escape");
    main.run_until_parked();
    click(&mut main, "log-2");
    let settings = main.update(|_, cx| Workspace::settings_window(workspace.unwrap(), cx).unwrap());
    let mut panel = VisualTestContext::from_window(settings, cx);
    panel.simulate_resize(size(px(1100.), px(680.)));
    panel.run_until_parked();
    click(&mut panel, "Logs");
    let delete = panel.debug_bounds("delete-logs").unwrap();
    assert!(delete.right() <= px(960.));
    assert_eq!(delete.size.height, px(28.));
    let retention = panel.debug_bounds("log-retention").unwrap();
    assert_eq!(retention.size, size(px(100.), px(28.)));
    click(&mut panel, "delete-logs");
    cx.simulate_prompt_answer("Cancel");
    panel.run_until_parked();
    assert!(vault.has_logs().unwrap());
    click(&mut panel, "delete-logs");
    cx.simulate_prompt_answer("Delete");
    panel.run_until_parked();
    main.run_until_parked();
    assert!(!vault.has_logs().unwrap());
    assert!(main.debug_bounds("logs-empty").is_some());
}

#[gpui::test]
fn global_appearance_updates_open_pages_without_resetting_the_editor(cx: &mut TestAppContext) {
    use crate::{
        preferences::{self, Appearance},
        theme::palette,
    };
    use gpui::{Hsla, px, rgb, size};
    use gpui_component::Theme;

    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let ssh = SshClient::new(runtime.handle().clone(), Arc::new(vault.clone()));
    cx.update(gpui_component::init);
    cx.update(|cx| preferences::install(vault.clone(), cx));
    let mut workspace = None;
    let window = cx.add_window(|w, cx| {
        let hosts = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        let owner = cx.new(|cx| Workspace::new(hosts, ssh, w, cx));
        workspace = Some(owner.clone());
        Root::new(owner, w, cx)
    });
    let mut main = gpui::VisualTestContext::from_window(window.into(), cx);
    main.simulate_resize(size(px(1280.), px(800.)));
    main.run_until_parked();
    let settings = main.update(|_, cx| Workspace::settings_window(workspace.unwrap(), cx).unwrap());
    let mut panel = gpui::VisualTestContext::from_window(settings, cx);
    panel.simulate_resize(size(px(1100.), px(680.)));
    panel.run_until_parked();
    for (page, marker) in [
        ("keychain", "new-key"),
        ("vault-snippets", "new-snippet"),
        ("known-hosts", "known-hosts-list"),
        ("all-hosts", "search"),
        ("sftp-tab", "sftp-left-endpoint"),
        ("vault-tab", "search"),
        ("port-forwarding", "new-forward"),
        ("new-forward", "forward-label"),
    ] {
        let point = main.debug_bounds(page).expect(page).center();
        main.simulate_click(point, Modifiers::default());
        main.run_until_parked();
        let focus = main.update(|w, cx| w.focused(cx));
        if page == "new-forward" {
            main.simulate_input("ThemeReview");
        }
        for mode in [Appearance::Dark, Appearance::Light] {
            panel.update(|_, cx| preferences::change(cx, |opts| opts.theme = mode).unwrap());
            panel.run_until_parked();
            main.run_until_parked();
            assert!(main.debug_bounds(marker).is_some(), "{marker}");
            main.update(|w, cx| {
                let p = palette();
                let t = cx.global::<Theme>();
                assert_eq!(t.is_dark(), mode == Appearance::Dark);
                assert_eq!(p.canvas, if t.is_dark() { 0x1e2032 } else { 0xecf1f2 });
                assert_eq!(t.foreground, Hsla::from(rgb(p.ink)));
                assert_eq!(t.popover, Hsla::from(rgb(p.surface)));
                assert_eq!(t.muted_foreground, Hsla::from(rgb(p.placeholder)));
                assert_eq!(w.focused(cx), focus);
            });
        }
    }
    panel.update(|_, cx| {
        preferences::change(cx, |p| p.theme = Appearance::Dark).unwrap();
        preferences::install(vault, cx);
        assert_eq!(preferences::get(cx).theme, Appearance::Dark);
        assert!(cx.global::<Theme>().is_dark());
        preferences::change(cx, |p| p.theme = Appearance::Auto).unwrap();
        assert_eq!(
            cx.global::<Theme>().is_dark(),
            Appearance::Auto.dark(cx.window_appearance())
        );
    });
}

pub(super) fn native_key(mac: &'static str, pc: &'static str) -> &'static str {
    if cfg!(target_os = "macos") { mac } else { pc }
}

#[gpui::test]
fn mac_menu_routes_commands_to_focused_page_and_terminal(cx: &mut TestAppContext) {
    use crate::{
        menus,
        terminal::{SessionKind, Terminal},
    };
    use gpui::{ClipboardItem, Focusable, px, size};
    use gpui_component::input;
    use terust_session::{Command, Event};
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let ssh = SshClient::new(runtime.handle().clone(), Arc::new(vault.clone()));
    cx.update(gpui_component::init);
    // Also exercise explicitly saved Mac profiles on Windows and Linux.
    vault
        .save_desktop_preferences(r#"{"profile":"Mac"}"#)
        .unwrap();
    cx.update(|cx| crate::preferences::install(vault.clone(), cx));
    cx.update(menus::install);
    let mut other = None;
    cx.add_window(|w, cx| {
        let hosts = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        let workspace = cx.new(|cx| Workspace::new(hosts, ssh.clone(), w, cx));
        menus::register(&workspace, w, cx);
        other = Some(workspace.clone());
        Root::new(workspace, w, cx)
    });
    let (session, backend) = terust_session::channel();
    let mut owner = None;
    let mut active = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let hosts = cx.new(|cx| HostsPage::new(vault, vec![], vec![], w, cx));
        let view = cx.new(|cx| Terminal::new(session, "Probe".into(), SessionKind::Local, w, cx));
        active = Some(view.clone());
        let workspace = cx.new(|cx| {
            let mut s = Workspace::new(hosts, ssh, w, cx);
            s.tabs.push(("Probe".into(), view.clone()));
            s.activate(Some(view), w, cx);
            s
        });
        menus::register(&workspace, w, cx);
        owner = Some(workspace.clone());
        Root::new(workspace, w, cx)
    });
    let view = active.unwrap();
    w.simulate_resize(size(px(1280.), px(800.)));
    backend
        .events
        .try_send(Event::Data(b"probe data".to_vec()))
        .unwrap();
    w.run_until_parked();
    let font =
        |w: &mut gpui::VisualTestContext| w.update(|_, cx| view.read(cx).effective_font_size());
    let original = font(w);
    w.dispatch_action(menus::Increase);
    assert_eq!(font(w), original + 1);
    w.dispatch_action(menus::Decrease);
    assert_eq!(font(w), original);
    w.simulate_keystrokes("secondary-=");
    assert_eq!(font(w), original + 1);
    w.dispatch_action(menus::Reset);
    assert_eq!(font(w), original);
    w.dispatch_action(input::SelectAll);
    w.dispatch_action(input::Copy);
    w.update(|_, cx| {
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().unwrap().trim(),
            "probe data"
        );
        cx.write_to_clipboard(ClipboardItem::new_string("safe-input".into()));
    });
    w.dispatch_action(input::Paste);
    assert!(
        std::iter::from_fn(|| backend.commands.try_recv().ok())
            .any(|c| matches!(c,Command::Write(s) if s==b"safe-input"))
    );
    w.dispatch_action(menus::Find);
    w.run_until_parked();
    w.update(|w, cx| assert!(view.read(cx).search.focus_handle(cx).is_focused(w)));
    w.dispatch_action(input::Paste);
    w.update(|_, cx| assert_eq!(view.read(cx).search.read(cx).value(), "safe-input"));
    w.dispatch_action(input::Undo);
    w.update(|_, cx| assert!(view.read(cx).search.read(cx).value().is_empty()));
    w.dispatch_action(input::Redo);
    w.dispatch_action(input::SelectAll);
    w.dispatch_action(input::Cut);
    w.update(|_, cx| assert!(view.read(cx).search.read(cx).value().is_empty()));
    assert!(
        !std::iter::from_fn(|| backend.commands.try_recv().ok())
            .any(|c| matches!(c, Command::Write(_)))
    );
    w.simulate_keystrokes("cmd-.");
    w.run_until_parked();
    w.update(|_, cx| assert!(owner.as_ref().unwrap().read(cx).side_panel.is_none()));
    w.dispatch_action(menus::Sftp);
    w.run_until_parked();
    assert_eq!(w.window_title().as_deref(), Some("Terust - SFTP"));
    w.update(|w, cx| assert!(!w.is_action_available(&menus::SidePanel, cx)));
    w.dispatch_action(menus::Vaults);
    w.run_until_parked();
    assert_eq!(w.window_title().as_deref(), Some("Terust - Hosts"));
    w.simulate_keystrokes("cmd-alt-s");
    w.run_until_parked();
    assert!(w.debug_bounds("serial-form").is_some());
    let more = w.debug_bounds("serial-advanced").unwrap();
    w.simulate_click(more.center(), Modifiers::default());
    w.run_until_parked();
    w.update(|w, cx| assert!(w.is_action_available(&menus::SidePanel, cx)));
    w.simulate_keystrokes("cmd-w");
    w.run_until_parked();
    assert_eq!(w.window_title().as_deref(), Some("Terust - Probe"));
    let main_windows = w.update(|_, cx| cx.windows());
    w.dispatch_action(menus::Settings);
    w.run_until_parked();
    let settings = w.update(|_, cx| {
        assert_eq!(cx.windows().len(), 3);
        cx.windows()
            .into_iter()
            .find(|h| !main_windows.contains(h))
            .unwrap()
    });
    let mut panel = gpui::VisualTestContext::from_window(settings, cx);
    panel.simulate_resize(size(px(1100.), px(680.)));
    for id in ["Terminal", "font-size-inc", "Shortcuts"] {
        let target = panel.debug_bounds(id).expect(id).center();
        panel.simulate_click(target, Modifiers::default());
        panel.run_until_parked();
    }
    assert!(panel.debug_bounds("settings-shortcuts").is_some());
    assert_eq!(
        panel.debug_bounds("key-profile").unwrap().size.height,
        px(28.)
    );
    let click = |panel: &mut gpui::VisualTestContext, id| {
        let target = panel.debug_bounds(id).expect(id).center();
        panel.simulate_click(target, Modifiers::default());
        panel.run_until_parked();
    };
    click(&mut panel, "binding-serial");
    panel.simulate_keystrokes("cmd-l");
    panel.update(|_, cx| assert!(crate::preferences::get(cx).bindings.is_empty()));
    panel.simulate_keystrokes("cmd-shift-y");
    panel.run_until_parked();
    // GPUI serializes the platform modifier with its native name.
    let recorded = if cfg!(target_os = "macos") {
        "cmd-shift-y"
    } else if cfg!(windows) {
        "win-shift-y"
    } else {
        "super-shift-y"
    };
    panel.update(|_, cx| assert_eq!(crate::preferences::get(cx).bindings["Mac/serial"], recorded));
    for id in ["SSH ID", "Invite People", "Logs", "SFTP"] {
        click(&mut panel, id);
    }
    assert!(panel.debug_bounds("settings-no-associations").is_some());
    #[cfg(target_os = "macos")]
    {
        panel.update(|_, cx| {
            crate::preferences::change(cx, |p| {
                p.associations
                    .insert("txt".into(), "/Applications/Example.app".into());
            })
            .unwrap();
        });
        panel.run_until_parked();
        assert_eq!(
            panel.debug_bounds("forget-app-0").unwrap().size.height,
            px(28.)
        );
        click(&mut panel, "forget-app-0");
        panel.update(|_, cx| assert!(crate::preferences::get(cx).associations.is_empty()));
    }
    click(&mut panel, "Terminal");
    for width in [1100., 720.] {
        panel.simulate_resize(size(px(width), px(680.)));
        panel.run_until_parked();
        for id in [
            "settings-theme",
            "autocomplete",
            "term",
            "terminal-font",
            "settings-size",
            "font-size-dec",
            "font-size-inc",
        ] {
            let bounds = panel.debug_bounds(id).expect(id);
            assert_eq!(bounds.size.height, px(28.), "{id} at {width}");
            assert!(bounds.right() < px(width), "{id} at {width}");
        }
        let theme = panel.debug_bounds("settings-theme").unwrap();
        assert_eq!(theme.size.width, px(76.));
        let autocomplete = panel.debug_bounds("autocomplete").unwrap();
        let term = panel.debug_bounds("term").unwrap();
        assert_eq!(autocomplete.size.width, px(100.));
        assert_eq!(term.size.width, px(140.));
        assert_eq!(autocomplete.right(), term.right());
        let [dec, value, inc] = ["font-size-dec", "settings-size", "font-size-inc"]
            .map(|id| panel.debug_bounds(id).unwrap());
        assert_eq!(dec.top(), value.top());
        assert_eq!(inc.top(), value.top());
        assert!(dec.right() < value.left() && value.right() < inc.left());
    }
    click(&mut panel, "auto-reconnect");
    click(&mut panel, "bell");
    panel.update(|_, cx| {
        let prefs = crate::preferences::get(cx);
        assert!(!prefs.reconnect && prefs.bell);
    });
    panel.update(|_, cx| {
        assert_eq!(
            other.unwrap().read(cx).terminal_settings.font_size,
            original + 1
        );
        assert_eq!(view.read(cx).effective_font_size(), original + 1);
    });
    panel.simulate_keystrokes("secondary-w");
    panel.run_until_parked();
    assert_eq!(cx.windows().len(), 2);
    let mut main = gpui::VisualTestContext::from_window(
        main_windows
            .into_iter()
            .find(|h| {
                gpui::VisualTestContext::from_window(*h, cx)
                    .window_title()
                    .as_deref()
                    == Some("Terust - Probe")
            })
            .unwrap(),
        cx,
    );
    main.simulate_keystrokes("cmd-alt-s");
    main.run_until_parked();
    assert_eq!(main.window_title().as_deref(), Some("Terust - Probe"));
    main.simulate_keystrokes("cmd-shift-y");
    main.run_until_parked();
    assert_eq!(main.window_title().as_deref(), Some("Terust - Serial"));
    main.simulate_keystrokes("cmd-w");
    main.run_until_parked();
    main.update(|_, cx| {
        let vault = cx.global::<crate::preferences::Store>().vault.clone();
        crate::preferences::install(vault, cx);
        let prefs = crate::preferences::get(cx);
        assert!(!prefs.reconnect && prefs.bell);
        assert_eq!(prefs.bindings["Mac/serial"], recorded);
    });
}

#[gpui::test]
fn pc_shortcuts_keep_control_bytes_and_clipboard_separate(cx: &mut TestAppContext) {
    use crate::{
        menus, preferences,
        terminal::{SessionKind, Terminal},
    };
    use gpui::{ClipboardItem, Focusable, px, size};
    use terust_session::{Command, Event};
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let ssh = SshClient::new(runtime.handle().clone(), Arc::new(vault.clone()));
    cx.update(gpui_component::init);
    cx.update(|cx| {
        preferences::install(vault.clone(), cx);
        preferences::change(cx, |p| p.profile = preferences::Profile::Pc).unwrap();
        menus::install(cx);
    });
    let (session, backend) = terust_session::channel();
    let mut active = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let hosts = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        let t = cx.new(|cx| Terminal::new(session, "QA".into(), SessionKind::Local, w, cx));
        active = Some(t.clone());
        let view = cx.new(|cx| {
            let mut ws = Workspace::new(hosts, ssh, w, cx);
            ws.tabs.push(("QA".into(), t.clone()));
            ws.activate(Some(t), w, cx);
            ws
        });
        menus::register(&view, w, cx);
        Root::new(view, w, cx)
    });
    let t = active.unwrap();
    w.simulate_resize(size(px(960.), px(640.)));
    backend
        .events
        .try_send(Event::Data(b"copy test".to_vec()))
        .unwrap();
    w.run_until_parked();
    let written = || {
        std::iter::from_fn(|| backend.commands.try_recv().ok())
            .filter_map(|c| match c {
                Command::Write(bytes) => Some(bytes),
                _ => None,
            })
            .flatten()
            .collect::<Vec<_>>()
    };
    w.simulate_keystrokes("ctrl-c ctrl-d ctrl-f ctrl-l ctrl-n ctrl-q ctrl-v ctrl-w ctrl-z");
    w.run_until_parked();
    assert_eq!(written(), [3, 4, 6, 12, 14, 17, 22, 23, 26]);
    w.simulate_keystrokes("ctrl-shift-a ctrl-shift-c");
    w.run_until_parked();
    w.update(|_, cx| {
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().unwrap().trim(),
            "copy test"
        );
        cx.write_to_clipboard(ClipboardItem::new_string("paste test".into()));
    });
    w.simulate_keystrokes("ctrl-shift-v");
    w.run_until_parked();
    assert_eq!(written(), b"paste test");
    w.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("first\nsecond".into())));
    w.simulate_keystrokes("ctrl-shift-v");
    w.run_until_parked();
    assert!(written().is_empty());
    assert!(w.debug_bounds("terminal-input-notice").is_some());
    w.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("paste test".into())));
    w.simulate_keystrokes("ctrl-shift-f");
    w.run_until_parked();
    w.update(|w, cx| assert!(t.read(cx).search.focus_handle(cx).is_focused(w)));
    w.simulate_keystrokes("secondary-v");
    w.run_until_parked();
    w.update(|_, cx| assert_eq!(t.read(cx).search.read(cx).value(), "paste test"));
    assert!(written().is_empty());
    w.simulate_keystrokes("escape ctrl-shift-t");
    w.run_until_parked();
    assert_eq!(w.window_title().as_deref(), Some("Terust - New Tab"));
    w.simulate_keystrokes("ctrl-shift-tab");
    w.run_until_parked();
    assert_eq!(w.window_title().as_deref(), Some("Terust - QA"));
    w.simulate_keystrokes("ctrl-tab");
    w.run_until_parked();
    assert_eq!(w.window_title().as_deref(), Some("Terust - New Tab"));
    w.simulate_keystrokes("ctrl-shift-w");
    w.run_until_parked();
    assert_eq!(w.window_title().as_deref(), Some("Terust - QA"));
    assert!(written().is_empty());
    w.update(|_, cx| {
        preferences::change(cx, |p| p.profile = preferences::Profile::Disabled).unwrap()
    });
    w.simulate_keystrokes("ctrl-shift-t");
    w.run_until_parked();
    assert_eq!(w.window_title().as_deref(), Some("Terust - QA"));
    if !cfg!(target_os = "macos") {
        let button = w.debug_bounds("open-settings").unwrap();
        w.simulate_click(button.center(), Modifiers::default());
        w.run_until_parked();
        w.update(|_, cx| assert_eq!(cx.windows().len(), 2));
    }
    w.simulate_keystrokes("secondary-,");
    w.run_until_parked();
    w.update(|_, cx| assert_eq!(cx.windows().len(), 2));
}

#[gpui::test]
fn terminal_find_uses_scrollback_without_sending_keys_to_shell(cx: &mut TestAppContext) {
    use crate::terminal::{SessionKind, Terminal};
    use gpui::{Focusable, px, size};
    use terust_session::{Command, Event};

    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let ssh = SshClient::new(runtime.handle().clone(), Arc::new(vault.clone()));
    cx.update(gpui_component::init);
    let (session, backend) = terust_session::channel();
    let (other_session, other_backend) = terust_session::channel();
    let mut active = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let hosts = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        let terminal = cx.new(|cx| Terminal::new(session, "QA".into(), SessionKind::Local, w, cx));
        let other =
            cx.new(|cx| Terminal::new(other_session, "Other".into(), SessionKind::Local, w, cx));
        active = Some(terminal.clone());
        let workspace = cx.new(|cx| {
            let mut ws = Workspace::new(hosts, ssh, w, cx);
            ws.tabs.push(("QA".into(), terminal.clone()));
            ws.tabs.push(("Other".into(), other));
            ws.activate(Some(terminal), w, cx);
            ws
        });
        Root::new(workspace, w, cx)
    });
    let active = active.unwrap();
    w.simulate_resize(size(px(1280.), px(800.)));
    let resize = || {
        std::iter::from_fn(|| backend.commands.try_recv().ok())
            .map(|c| match c {
                Command::Resize { columns, rows } => (columns, rows),
                Command::Write(input) => panic!("search sent {input:?} to the terminal"),
            })
            .last()
    };
    backend
        .events
        .try_send(Event::Data(
            format!("Probe-ONE\r\n{}probe-one", "line\r\n".repeat(60)).into_bytes(),
        ))
        .unwrap();
    w.run_until_parked();
    assert_eq!(resize(), Some((157, 41)));
    let input_colors = |w: &mut gpui::VisualTestContext| {
        w.update(|_, cx| {
            let t = cx.global::<gpui_component::Theme>();
            (t.foreground, t.muted_foreground, t.caret)
        })
    };
    let original = input_colors(w);
    w.simulate_keystrokes(native_key("cmd-f", "ctrl-shift-f"));
    w.run_until_parked();
    assert_eq!(
        w.debug_bounds("terminal-tools").unwrap().size,
        size(px(300.), px(739.))
    );
    assert_eq!(resize(), Some((118, 41)));
    let selection = |w: &mut gpui::VisualTestContext| w.update(|_, cx| active.read(cx).selection());
    w.simulate_input("probe-one");
    assert_eq!(input_colors(w), original);
    for dark in [true, false] {
        w.update(|_, cx| crate::theme::apply(dark, cx));
        let expected = input_colors(w);
        w.run_until_parked();
        assert_eq!(input_colors(w), expected);
        w.update(|w, cx| {
            assert!(active.read(cx).search.focus_handle(cx).is_focused(w));
            assert_eq!(active.read(cx).active_theme().name, "Terust Dark");
        });
    }
    assert_eq!(selection(w).as_deref(), Some("probe-one"));
    w.simulate_keystrokes("enter");
    assert_eq!(selection(w).as_deref(), Some("Probe-ONE"));
    let click = |w: &mut gpui::VisualTestContext, name| {
        let button = w.debug_bounds(name).unwrap();
        w.simulate_click(button.center(), Modifiers::default());
        w.run_until_parked();
    };
    click(w, "terminal-next");
    assert_eq!(selection(w).as_deref(), Some("probe-one"));
    click(w, "terminal-previous");
    assert_eq!(selection(w).as_deref(), Some("Probe-ONE"));
    w.simulate_keystrokes("escape");
    w.update(|w, cx| assert!(!active.read(cx).search.focus_handle(cx).is_focused(w)));
    assert_eq!(resize(), None);
    click(w, "terminal-tools-toggle");
    assert_eq!(resize(), Some((157, 41)));
    w.simulate_keystrokes(native_key("cmd-f", "ctrl-shift-f"));
    w.run_until_parked();
    w.update(|_, cx| assert_eq!(active.read(cx).search.read(cx).value(), "probe-one"));
    w.simulate_input("missing");
    w.update(|_, cx| assert_eq!(active.read(cx).search.read(cx).value(), "missing"));
    assert!(selection(w).is_none());
    assert_eq!(resize(), Some((118, 41)));
    w.simulate_keystrokes("escape");
    w.simulate_input("ok");
    let typed = std::iter::from_fn(|| backend.commands.try_recv().ok())
        .flat_map(|c| match c {
            Command::Write(bytes) => bytes,
            _ => vec![],
        })
        .collect::<Vec<_>>();
    assert_eq!(typed, b"ok");

    click(w, "session-tab-1");
    w.simulate_keystrokes(native_key("cmd-f", "ctrl-shift-f"));
    w.run_until_parked();
    w.simulate_input("second");
    w.update(|_, cx| assert_eq!(active.read(cx).search.read(cx).value(), "missing"));
    assert!(
        std::iter::from_fn(|| other_backend.commands.try_recv().ok())
            .all(|command| matches!(command, Command::Resize { .. }))
    );
    click(w, "session-tab-0");
    w.simulate_keystrokes(native_key("cmd-f", "ctrl-shift-f"));
    w.run_until_parked();
    w.update(|w, cx| {
        assert_eq!(active.read(cx).search.read(cx).value(), "missing");
        assert!(active.read(cx).search.focus_handle(cx).is_focused(w));
    });
    click(w, "terminal-snippets");
    w.simulate_input("x");
    assert!(
        std::iter::from_fn(|| backend.commands.try_recv().ok())
            .any(|command| matches!(command, Command::Write(bytes) if bytes == b"x"))
    );
}

#[gpui::test]
fn snippets_paste_only_into_the_active_terminal_and_run_explicitly(cx: &mut TestAppContext) {
    use crate::terminal::{SessionKind, Terminal};
    use terust_session::{Command, Event};

    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let script = "printf 'first\\n'\nprintf 'second\\n'";
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let ssh = SshClient::new(runtime.handle().clone(), Arc::new(vault.clone()));
    cx.update(gpui_component::init);
    let mut workspace = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let hosts = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        let view = cx.new(|cx| Workspace::new(hosts, ssh, w, cx));
        workspace = Some(view.clone());
        Root::new(view, w, cx)
    });
    let workspace = workspace.unwrap();
    w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(800.)));
    let click = |w: &mut gpui::VisualTestContext, selector| {
        let point = w.debug_bounds(selector).expect(selector).center();
        w.simulate_click(point, Modifiers::default());
        w.run_until_parked();
    };
    click(w, "vault-snippets");
    click(w, "new-snippet");
    w.simulate_input("Script QA");
    click(w, "snippet-script");
    w.simulate_input(script);
    click(w, "close-snippet");
    assert_eq!(vault.snippets().unwrap()[0].script, script);

    let (left, left_channel) = terust_session::channel();
    let (right, right_channel) = terust_session::channel();
    w.update(|w, cx| {
        workspace.update(cx, |workspace, cx| {
            let left = cx.new(|cx| Terminal::new(left, "left".into(), SessionKind::Local, w, cx));
            let right =
                cx.new(|cx| Terminal::new(right, "right".into(), SessionKind::Local, w, cx));
            workspace
                .tabs
                .extend([("left".into(), left), ("right".into(), right.clone())]);
            workspace.activate(Some(right), w, cx);
        })
    });
    w.run_until_parked();
    let written = |backend: &terust_session::Backend| {
        std::iter::from_fn(|| backend.commands.try_recv().ok())
            .filter_map(|command| match command {
                Command::Write(bytes) => Some(bytes),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    click(w, "terminal-tools-toggle");
    click(w, "terminal-snippets");
    assert!(w.debug_bounds("paste-snippet").is_none());
    click(w, "snippet-1");
    click(w, "paste-snippet");
    assert!(written(&right_channel).is_empty());
    right_channel
        .events
        .try_send(Event::Data(b"\x1b[?2004h".to_vec()))
        .unwrap();
    w.run_until_parked();
    click(w, "show-snippet-search");
    click(w, "snippet-search");
    w.simulate_input("script QA");
    click(w, "paste-snippet");
    assert_eq!(
        written(&right_channel),
        [format!("\x1b[200~{script}\x1b[201~").into_bytes()]
    );
    assert!(written(&left_channel).is_empty());
    click(w, "run-snippet");
    assert_eq!(
        written(&right_channel),
        [format!("\x1b[200~{script}\x1b[201~\r").into_bytes()]
    );
    assert!(written(&left_channel).is_empty());
}

#[gpui::test]
fn dragging_a_tab_into_a_horizontal_split_preserves_both_sessions(cx: &mut TestAppContext) {
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let ssh = SshClient::new(runtime.handle().clone(), Arc::new(vault.clone()));
    cx.update(gpui_component::init);
    let mut workspace = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let hosts = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        let view = cx.new(|cx| Workspace::new(hosts, ssh, w, cx));
        workspace = Some(view.clone());
        Root::new(view, w, cx)
    });
    let workspace = workspace.unwrap();
    let (first, second) = w.update(|w, cx| {
        workspace.update(cx, |view, cx| {
            view.restore_layout(vault.clone(), w, cx);
            view.open(&super::OpenSession::Local, w, cx);
            view.open(&super::OpenSession::Local, w, cx);
            (view.tabs[0].1.clone(), view.tabs[1].1.clone())
        })
    });
    w.run_until_parked();
    let tab = w.debug_bounds("session-tab-0").unwrap().center();
    w.simulate_mouse_down(tab, MouseButton::Right, Modifiers::default());
    w.simulate_mouse_up(tab, MouseButton::Right, Modifiers::default());
    w.run_until_parked();
    let split = w.debug_bounds("split-horizontally").unwrap().center();
    w.simulate_click(split, Modifiers::default());
    w.run_until_parked();
    let to = w.debug_bounds("split-drop").unwrap().center();
    let from = w.debug_bounds("session-tab-1").unwrap().center();
    w.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    w.simulate_mouse_move(
        from + gpui::point(gpui::px(0.), gpui::px(14.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    w.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    w.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    w.run_until_parked();
    w.update(|_, cx| {
        let view = workspace.read(cx);
        assert_eq!(
            view.split_owner(second.entity_id()),
            Some(first.entity_id())
        );
        assert_eq!(view.active.as_ref(), Some(&second));
        assert_eq!(view.tabs.len(), 2);
    });
    assert!(vault.workspace_split().unwrap().unwrap().lower_focused);
    let vault_tab = w.debug_bounds("vault-tab").unwrap().center();
    w.simulate_click(vault_tab, Modifiers::default());
    w.run_until_parked();
    let split_tab = w.debug_bounds("session-tab-0").unwrap().center();
    w.simulate_click(split_tab, Modifiers::default());
    w.run_until_parked();
    w.update(|_, cx| assert_eq!(workspace.read(cx).active.as_ref(), Some(&second)));
    w.simulate_keystrokes(native_key("cmd-w", "ctrl-shift-w"));
    w.run_until_parked();
    w.update(|_, cx| {
        let view = workspace.read(cx);
        assert_eq!(view.active.as_ref(), Some(&first));
        assert!(view.splits.is_empty());
        assert_eq!(view.tabs.len(), 1);
    });
    assert!(vault.workspace_split().unwrap().is_none());
}

#[gpui::test]
fn restores_a_workspace_from_a_reopened_vault(cx: &mut TestAppContext) {
    use terust_model::{SavedSession, SavedSplit};

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("vault.sqlite3");
    let layout = SavedSplit {
        upper: SavedSession::Local,
        lower: SavedSession::Local,
        upper_ratio: 0.6,
        lower_focused: true,
    };
    Vault::open(&path)
        .unwrap()
        .save_workspace_split(Some(layout))
        .unwrap();
    let vault = Vault::open(&path).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let ssh = SshClient::new(runtime.handle().clone(), Arc::new(vault.clone()));
    cx.update(gpui_component::init);
    let mut workspace = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let hosts = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        let view = cx.new(|cx| Workspace::new(hosts, ssh, w, cx));
        view.update(cx, |view, cx| view.restore_layout(vault.clone(), w, cx));
        workspace = Some(view.clone());
        Root::new(view, w, cx)
    });
    let workspace = workspace.unwrap();
    w.update(|_, cx| {
        let view = workspace.read(cx);
        assert_eq!(view.tabs.len(), 2);
        assert_eq!(view.active.as_ref(), Some(&view.tabs[1].1));
        assert_eq!(
            view.split_owner(view.tabs[1].1.entity_id()),
            Some(view.tabs[0].1.entity_id())
        );
    });
    assert_eq!(vault.workspace_split().unwrap(), Some(layout));
}

#[gpui::test]
fn opening_sftp_keeps_the_current_terminal_open(cx: &mut TestAppContext) {
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let ssh = SshClient::new(runtime.handle().clone(), Arc::new(vault.clone()));
    cx.update(gpui_component::init);
    let mut workspace = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let hosts = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        let view = cx.new(|cx| Workspace::new(hosts, ssh, w, cx));
        workspace = Some(view.clone());
        Root::new(view, w, cx)
    });
    let workspace = workspace.unwrap();
    let mut click = |selector| {
        let bounds = w.debug_bounds(selector).expect(selector);
        w.simulate_click(bounds.center(), Modifiers::default());
        w.run_until_parked();
    };
    click("terminal");
    click("sftp-tab");
    click("agents-tab");
    click("agents-activity");
    click("sftp-tab");
    w.update(|_, cx| {
        let view = workspace.read(cx);
        assert!(view.pinned == Some(super::Pinned::Sftp) && view.active.is_some());
        assert_eq!(view.tabs.len(), 1);
    });
    w.simulate_keystrokes(native_key("cmd-w", "ctrl-shift-w"));
    w.run_until_parked();
    w.update(|_, cx| {
        let view = workspace.read(cx);
        assert!(view.sftp.is_none() && view.active.is_some());
        assert_eq!(view.tabs.len(), 1);
    });
}

#[path = "../../tests/support/auth_server.rs"]
#[allow(dead_code)]
mod auth_server;

#[gpui::test]
fn p1_new_window_workspace_and_telnet(cx: &mut TestAppContext) {
    use crate::hosts::{Destination, HostLaunch};
    use terust_model::{Authentication, Endpoint, HostProfile, SshTarget, TelnetConfig};
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let profile = HostProfile {
        label: "isolated".into(),
        group: String::new(),
        agent_forwarding: false,
        host_chain: Vec::new(),
        ssh_theme: None,
        backspace: Default::default(),
        target: SshTarget {
            username: "fixture".into(),
            auth: Authentication::Password,
            endpoint: Endpoint {
                address: "127.0.0.1".into(),
                port,
            },
        },
        telnet: Some(TelnetConfig {
            port,
            username: String::new(),
            encoding: "UTF-8".into(),
            theme: None,
        }),
    };
    let id = vault.save(None, &profile).unwrap();
    let revision = vault.login(id).unwrap().host.revision;
    let ssh = SshClient::new(runtime.handle().clone(), Arc::new(vault.clone()));
    cx.update(gpui_component::init);
    cx.update(|cx| {
        crate::preferences::install(vault.clone(), cx);
        crate::menus::install(cx);
        crate::sync::install(vault.clone(), cx);
    });
    let mut owner = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let hosts =
            cx.new(|cx| HostsPage::new(vault.clone(), vault.hosts().unwrap(), vec![], w, cx));
        let view = cx.new(|cx| Workspace::new(hosts, ssh, w, cx));
        owner = Some(view.clone());
        Root::new(view, w, cx)
    });
    let owner = owner.unwrap();
    let hosts = w.update(|_, cx| owner.read(cx).hosts.clone());
    let launch = |w: &mut gpui::VisualTestContext, destination| {
        w.update(|_, cx| {
            hosts.update(cx, |_, cx| {
                cx.emit(HostLaunch {
                    hosts: vec![(id, revision)],
                    destination,
                })
            })
        });
        w.run_until_parked();
    };
    launch(w, Destination::Workspace(None));
    let upper = w.update(|w, cx| {
        owner.update(cx, |ws, cx| {
            assert_eq!(ws.tabs.len(), 1);
            let upper = ws.tabs[0].1.entity_id();
            assert!(ws.splits[&upper].companion.is_none());
            ws.activate(None, w, cx);
            assert_eq!(hosts.read(cx).workspace_targets[0].0, upper);
            upper
        })
    });
    launch(w, Destination::Workspace(Some(upper)));
    w.update(|_, cx| {
        let ws = owner.read(cx);
        assert_eq!(ws.splits[&upper].companion, Some(ws.tabs[1].1.entity_id()));
    });
    launch(w, Destination::Telnet);
    w.update(|_, cx| assert_eq!(owner.read(cx).tabs.len(), 3));
    launch(w, Destination::Window);
    w.update(|_, cx| {
        assert_eq!(cx.windows().len(), 2);
        assert_eq!(owner.read(cx).tabs.len(), 3);
    });
    vault.remove_host(id).unwrap();
    launch(w, Destination::Telnet);
    w.update(|_, cx| assert_eq!(owner.read(cx).tabs.len(), 3));
}

#[gpui::test]
fn snippet_target_runs_after_interactive_host_verification(cx: &mut TestAppContext) {
    verify_host_snippet(cx, false);
}

#[gpui::test]
fn hosts_serial_and_startup_after_interactive_verification(cx: &mut TestAppContext) {
    verify_host_snippet(cx, true);
}

fn verify_host_snippet(cx: &mut TestAppContext, startup: bool) {
    use auth_server::{AuthServer, PASSWORD, USER};
    use std::time::{Duration, Instant};
    use terust_model::{Authentication, Endpoint, HostProfile, SshTarget};
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let server = runtime.block_on(AuthServer::start()).unwrap();
    let port = server.port;
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let host = vault
        .save_with_passwords(
            None,
            &HostProfile {
                label: "Isolated SSH".into(),
                group: String::new(),
                target: SshTarget {
                    username: USER.into(),
                    auth: Authentication::Password,
                    endpoint: Endpoint {
                        address: "127.0.0.1".into(),
                        port,
                    },
                },
                agent_forwarding: false,
                host_chain: Vec::new(),
                ssh_theme: None,
                telnet: None,
                backspace: Default::default(),
            },
            Some(PASSWORD),
            None,
        )
        .unwrap();
    vault
        .save_snippet(None, "Probe", "echo snippet-probe")
        .unwrap();
    let ssh = SshClient::new(runtime.handle().clone(), Arc::new(vault.clone()));
    cx.update(gpui_component::init);
    cx.update(|cx| {
        crate::preferences::install(vault.clone(), cx);
        crate::preferences::change(cx, |p| p.logs = true).unwrap();
    });
    let mut owner = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let hosts =
            cx.new(|cx| HostsPage::new(vault.clone(), vault.hosts().unwrap(), vec![], w, cx));
        let view = cx.new(|cx| Workspace::new(hosts, ssh, w, cx));
        owner = Some(view.clone());
        Root::new(view, w, cx)
    });
    let owner = owner.unwrap();
    w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(800.)));
    let click = |w: &mut gpui::VisualTestContext, id: &'static str| {
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            w.executor().advance_clock(Duration::from_millis(20));
            w.run_until_parked();
            if let Some(b) = w.debug_bounds(id) {
                w.simulate_click(b.center(), Modifiers::default());
                w.run_until_parked();
                break;
            }
            assert!(Instant::now() < deadline, "missing {id}");
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    if startup {
        click(w, "hosts-serial");
        w.update(|_, cx| assert_eq!(owner.read(cx).tabs[0].0, "Serial"));
        w.update(|w, cx| {
            owner.update(cx, |ws, cx| {
                let serial = ws.tabs[0].1.entity_id();
                ws.close(serial, w, cx);
            })
        });
        w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(1650.)));
        click(w, "host-1");
        w.simulate_keystrokes("e");
        click(w, "show-more");
        click(w, "Startup snippet");
        click(w, "startup-0");
        click(w, "editor-connect");
    } else {
        click(w, "vault-snippets");
        click(w, "snippet-1");
        w.simulate_keystrokes("enter");
        click(w, "snippet-target-1");
        click(w, "remember-targets");
        click(w, "accept-targets");
    }
    assert!(vault.snippets().unwrap()[0].targets.is_empty());
    let active = w.update(|_, cx| {
        let ws = owner.read(cx);
        assert_eq!(ws.tabs.len(), 1);
        let active = ws.active.clone().unwrap();
        assert!(!active.read(cx).is_active());
        assert_eq!(
            ws.session_sources[&active.entity_id()],
            terust_model::SavedSession::Host(host)
        );
        active
    });
    assert!(!vault.has_logs().unwrap());
    assert!(vault.recent_connections().unwrap().is_empty());
    click(w, "accept");
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        w.executor().advance_clock(Duration::from_millis(20));
        w.run_until_parked();
        let received = w.update(|w, cx| {
            active.update(cx, |t, cx| {
                t.search
                    .update(cx, |s, cx| s.set_value("echo snippet-probe", w, cx));
                t.find(terust_terminal::Find::Newest, cx);
                t.selection().as_deref() == Some("echo snippet-probe")
            })
        });
        if received {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "did not receive script from verified SSH channel"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    w.executor().advance_clock(Duration::from_secs(4));
    w.run_until_parked();
    let logs = vault.session_logs().unwrap();
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0].info.host, "Isolated SSH");
    assert_eq!(logs[0].info.detail, format!("ssh, {USER}"));
    let transcript = vault.session_output(logs[0].id).unwrap().unwrap();
    assert_eq!(transcript.matches("echo snippet-probe").count(), 1);
    assert!(!transcript.contains(PASSWORD));
    assert_eq!(vault.recent_connections().unwrap(), [(host, false)]);
    click(w, "new-tab");
    assert!(w.debug_bounds("recent-host-0").is_some());
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[gpui::test]
fn sftp_file_actions_handle_copy_conflicts_and_tab_switches(cx: &mut TestAppContext) {
    use super::sftp::Side;
    use crate::openssh::{key, start_openssh};
    use gpui::{MouseDownEvent, MouseUpEvent, VisualTestContext};
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
        path::Path,
        time::{Duration, Instant},
    };
    use terust_model::{Authentication, Endpoint, HostProfile, SshTarget};

    let data = tempfile::tempdir().unwrap();
    let local = data.path().join("local");
    let remote = data.path().join("remote");
    fs::create_dir(&local).unwrap();
    fs::create_dir(&remote).unwrap();
    let file = "中文.txt";
    let content = vec![42; 1024 * 1024];
    fs::write(local.join(file), &content).unwrap();
    fs::set_permissions(local.join(file), fs::Permissions::from_mode(0o640)).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let username = std::env::var("USER").unwrap();
    let identity = data.path().join("identity");
    key(&identity, "").unwrap();
    let (_server, port) = runtime
        .block_on(start_openssh(
            data.path(),
            &username,
            &format!(
                "Subsystem sftp internal-sftp -u 0022 -d {}",
                remote.display()
            ),
        ))
        .unwrap();
    let endpoint = Endpoint {
        address: "127.0.0.1".into(),
        port,
    };
    let vault = Vault::open(Path::new(":memory:")).unwrap();
    let host = vault
        .save_with_passwords(
            None,
            &HostProfile {
                label: "Files".into(),
                group: String::new(),
                target: SshTarget {
                    endpoint,
                    username,
                    auth: Authentication::PrivateKey {
                        path: identity.to_string_lossy().into_owned(),
                    },
                },
                ssh_theme: None,
                agent_forwarding: false,
                host_chain: Vec::new(),
                telnet: None,
                backspace: Default::default(),
            },
            None,
            None,
        )
        .unwrap();
    let ssh = SshClient::new(runtime.handle().clone(), Arc::new(vault.clone()));
    cx.update(gpui_component::init);
    let mut workspace = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let hosts =
            cx.new(|cx| HostsPage::new(vault.clone(), vault.hosts().unwrap(), vec![], w, cx));
        let view = cx.new(|cx| Workspace::new(hosts, ssh, w, cx));
        workspace = Some(view.clone());
        Root::new(view, w, cx)
    });
    let workspace = workspace.unwrap();
    w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(900.)));
    let wait = |w: &mut VisualTestContext, selector: &'static str| {
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            w.run_until_parked();
            if let Some(bounds) = w.debug_bounds(selector) {
                break bounds.center();
            }
            assert!(
                Instant::now() < deadline,
                "Timed out waiting for {selector}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let click = |w: &mut VisualTestContext, selector: &'static str| {
        let point = wait(w, selector);
        w.simulate_click(point, Modifiers::default());
        w.run_until_parked();
    };
    let double_click = |w: &mut VisualTestContext, selector: &'static str| {
        let position = wait(w, selector);
        w.simulate_event(MouseDownEvent {
            position,
            modifiers: Modifiers::default(),
            button: MouseButton::Left,
            click_count: 2,
            first_mouse: false,
        });
        w.simulate_event(MouseUpEvent {
            position,
            modifiers: Modifiers::default(),
            button: MouseButton::Left,
            click_count: 2,
        });
        w.run_until_parked();
    };
    let verify_file = |w: &mut VisualTestContext, path: &Path| {
        let deadline = Instant::now() + Duration::from_secs(6);
        while !path.exists() {
            w.run_until_parked();
            assert!(
                Instant::now() < deadline,
                "Transfer did not publish {}",
                path.display()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(fs::read(path).unwrap(), content);
    };

    click(w, "terminal");
    click(w, "sftp-tab");
    assert_eq!(host.0, 1);
    let browser = w.update(|_, cx| workspace.read(cx).sftp.clone().unwrap());
    let local = local.canonicalize().unwrap();
    let right_local = data.path().join("right-local");
    fs::create_dir(&right_local).unwrap();
    let right_local = right_local.canonicalize().unwrap();
    let wait_local = |w: &mut VisualTestContext, side, expected: &Path| {
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            w.run_until_parked();
            if w.update(|_, cx| browser.read(cx).local_path(side) == Some(expected)) {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "Local pane did not list {expected:?}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let home = std::env::home_dir().unwrap().canonicalize().unwrap();
    let remote = remote.canonicalize().unwrap();
    wait_local(w, Side::Left, &home);
    wait_local(w, Side::Right, &home);
    assert!(wait(w, "sftp-left-endpoint").x < wait(w, "sftp-right-endpoint").x);
    w.update(|w, cx| {
        browser.update(cx, |page, cx| {
            page.open_local(Side::Left, local.clone(), w, cx);
            page.open_local(Side::Right, right_local.clone(), w, cx);
        })
    });
    wait_local(w, Side::Left, &local);
    wait_local(w, Side::Right, &right_local);
    click(w, "sftp-right-sort-Name");

    click(w, "sftp-left-endpoint");
    click(w, "sftp-right-endpoint");
    assert!(w.update(|_, cx| {
        let browser = browser.read(cx);
        browser.picker_is_open(Side::Left) && browser.picker_is_open(Side::Right)
    }));
    click(w, "sftp-right-picker-back");
    assert!(w.update(|_, cx| {
        let browser = browser.read(cx);
        browser.picker_is_open(Side::Left) && !browser.picker_is_open(Side::Right)
    }));
    wait_local(w, Side::Right, &right_local);
    click(w, "sftp-left-picker-back");
    click(w, "sftp-right-endpoint");
    click(w, "sftp-right-picker-search");
    w.simulate_input("missing");
    wait(w, "sftp-right-picker-empty");
    click(w, "sftp-right-picker-back");
    click(w, "sftp-right-endpoint");
    click(w, "sftp-right-host-1");
    assert!(w.update(|_, cx| {
        let browser = browser.read(cx);
        browser.picked_host(Side::Right) == Some(host)
            && browser.picker_is_open(Side::Right)
            && browser.remote_directory_on(Side::Right).is_none()
    }));
    double_click(w, "sftp-right-host-1");
    wait(w, "sftp-connection-view");
    click(w, "trust-save");
    let wait_remote = |w: &mut VisualTestContext, side, expected: &Path| {
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            w.run_until_parked();
            if w.update(|_, cx| browser.read(cx).remote_directory_on(side) == Some(expected)) {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "Remote pane did not list {expected:?}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    wait_remote(w, Side::Right, &remote);
    wait_local(w, Side::Left, &local);
    click(w, "sftp-left-entry-0");
    click(w, "sftp-left-actions");
    click(w, "sftp-upload");
    click(w, "session-tab-0");
    w.update(|_, cx| {
        assert!(workspace.read(cx).pinned.is_none());
        assert_eq!(workspace.read(cx).sftp.as_ref(), Some(&browser));
    });
    verify_file(w, &remote.join(file));
    assert_eq!(
        fs::metadata(remote.join(file))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o640
    );
    click(w, "sftp-tab");
    wait(w, "sftp-transfer-job-0");

    click(w, "sftp-right-entry-0");
    click(w, "sftp-right-actions");
    click(w, "sftp-download");
    click(w, "sftp-transfer-skip");
    assert_eq!(fs::read(local.join(file)).unwrap(), content);
    assert!(!local.join(format!("Copy of {file}")).exists());
    click(w, "sftp-right-actions");
    click(w, "sftp-download");
    click(w, "sftp-transfer-duplicate");
    wait(w, "sftp-transfer-job-1");
    verify_file(w, &local.join(format!("Copy of {file}")));

    // Exercise drag-upload of a folder, remote context-menu chmod, and recursive remote delete.
    let upload_dir = local.join("upload-dir");
    fs::create_dir(&upload_dir).unwrap();
    fs::write(upload_dir.join("inside.txt"), b"remote folder payload").unwrap();
    fs::set_permissions(
        upload_dir.join("inside.txt"),
        fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    w.update(|w, cx| {
        browser.update(cx, |page, cx| {
            page.open_local(Side::Left, local.clone(), w, cx);
        });
    });
    let wait_cond =
        |w: &mut VisualTestContext,
         msg: &str,
         mut check: Box<dyn FnMut(&mut VisualTestContext) -> bool>| {
            let deadline = Instant::now() + Duration::from_secs(6);
            loop {
                w.run_until_parked();
                if check(w) {
                    return;
                }
                assert!(Instant::now() < deadline, "{msg}");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
    wait_cond(
        w,
        "upload-dir listed in local pane",
        Box::new(|w| {
            w.debug_bounds("sftp-left-entry-0").is_some()
                && w.debug_bounds("sftp-left-entry-2").is_some()
        }),
    );
    // Left entries: 0 = upload-dir (folder sorts first), 1 = Copy of ..., 2 = note.txt
    let from = wait(w, "sftp-left-entry-0");
    let right_list = w.debug_bounds("sftp-right-list").unwrap();
    let to = gpui::point(right_list.center().x, right_list.bottom() - gpui::px(24.));
    let mid = gpui::point((from.x + to.x) / 2., (from.y + to.y) / 2.);
    w.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    w.simulate_mouse_move(mid, Some(MouseButton::Left), Modifiers::default());
    w.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::default());
    w.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    let remote_inside = remote.join("upload-dir/inside.txt");
    wait_cond(
        w,
        "upload-dir copied recursively to remote",
        Box::new(move |_| {
            fs::read(&remote_inside).ok().as_deref() == Some(b"remote folder payload")
                && fs::metadata(&remote_inside).unwrap().permissions().mode() & 0o777 == 0o755
        }),
    );
    let browser_check = browser.clone();
    wait_cond(
        w,
        "upload-dir listed on remote",
        Box::new(move |w| {
            w.update(|_, cx| browser_check.read(cx).remote_visible_names())
                .first()
                .map(String::as_str)
                == Some("upload-dir")
        }),
    );
    let remote_dir_pos = wait(w, "sftp-right-entry-0");
    w.simulate_mouse_down(remote_dir_pos, MouseButton::Right, Modifiers::default());
    w.simulate_mouse_up(remote_dir_pos, MouseButton::Right, Modifiers::default());
    w.run_until_parked();
    click(w, "sftp-menu-permissions");
    wait(w, "sftp-permissions-dialog");
    click(w, "sftp-permissions-octal");
    w.simulate_keystrokes("secondary-a");
    w.simulate_input("750");
    click(w, "sftp-permissions-save");
    let remote_upload_dir = remote.join("upload-dir");
    let remote_upload_dir_check = remote_upload_dir.clone();
    wait_cond(
        w,
        "remote upload-dir chmod 750",
        Box::new(move |_| {
            fs::metadata(&remote_upload_dir_check)
                .map(|m| m.permissions().mode() & 0o777 == 0o750)
                .unwrap_or(false)
        }),
    );
    let remote_dir_pos = wait(w, "sftp-right-entry-0");
    w.simulate_mouse_down(remote_dir_pos, MouseButton::Right, Modifiers::default());
    w.simulate_mouse_up(remote_dir_pos, MouseButton::Right, Modifiers::default());
    w.run_until_parked();
    click(w, "sftp-menu-delete");
    click(w, "sftp-apply");
    wait_cond(
        w,
        "non-empty remote upload-dir deleted recursively",
        Box::new(move |_| !remote_upload_dir.exists()),
    );
    fs::remove_dir_all(&upload_dir).unwrap();

    // Exercise folder history over the same real SSH connection used for the transfer.
    let child = remote.join("child");
    fs::create_dir(&child).unwrap();
    fs::write(child.join(".hidden.txt"), "hidden").unwrap();
    fs::write(child.join("Large.txt"), "large").unwrap();
    fs::write(child.join("Small.txt"), "s").unwrap();
    let enter_path = |w: &mut VisualTestContext, selector, text| {
        click(w, selector);
        w.simulate_keystrokes("secondary-a");
        w.simulate_input(text);
        w.simulate_keystrokes("enter");
        w.run_until_parked();
    };
    enter_path(w, "sftp-right-path", "child");
    wait_remote(w, Side::Right, &child);
    let names =
        |w: &mut VisualTestContext| w.update(|_, cx| browser.read(cx).remote_visible_names());
    assert_eq!(names(w), ["Small.txt", "Large.txt"]);
    click(w, "sftp-right-sort-Size");
    assert_eq!(names(w), ["Small.txt", "Large.txt"]);
    click(w, "sftp-right-actions");
    click(w, "sftp-right-hidden-files");
    assert_eq!(names(w), ["Small.txt", "Large.txt", ".hidden.txt"]);
    click(w, "sftp-right-actions");
    click(w, "sftp-right-hidden-files");
    assert_eq!(names(w), ["Small.txt", "Large.txt"]);

    click(w, "sftp-right-back");
    wait_remote(w, Side::Right, &remote);
    enter_path(w, "sftp-right-path", "missing");
    wait(w, "sftp-right-error");
    assert_eq!(
        w.update(|_, cx| browser.read(cx).remote_directory_path().map(Path::to_owned)),
        Some(remote.clone())
    );
    click(w, "sftp-right-forward");
    wait_remote(w, Side::Right, &child);
    click(w, "sftp-right-crumb-1");
    wait_remote(w, Side::Right, &remote);
    click(w, "sftp-right-back");
    wait_remote(w, Side::Right, &child);
    click(w, "sftp-right-path");
    assert!(w.update(|_, cx| browser.read(cx).has_remote_path_editor()));
    w.simulate_keystrokes("secondary-a");
    w.simulate_input("discard");
    click(w, "sftp-left-filter");
    assert!(!w.update(|_, cx| browser.read(cx).has_remote_path_editor()));
    assert_eq!(
        w.update(|_, cx| browser.read(cx).remote_directory_path().map(Path::to_owned)),
        Some(child.clone())
    );
    assert_eq!(
        w.update(|_, cx| browser.read(cx).local_directory_path().map(Path::to_owned)),
        Some(local.clone())
    );

    let local_links = local.join("links");
    fs::create_dir_all(local_links.join("target")).unwrap();
    symlink("target", local_links.join("directory-link")).unwrap();
    w.update(|w, cx| {
        browser.update(cx, |page, cx| {
            page.open_local(Side::Left, local_links.clone(), w, cx)
        })
    });
    wait_local(w, Side::Left, &local_links);
    double_click(w, "sftp-left-entry-1");
    wait_local(w, Side::Left, &local_links.join("target"));

    let remote_links = child.join("links");
    fs::create_dir_all(remote_links.join("target")).unwrap();
    symlink("absent-file", remote_links.join("broken-link")).unwrap();
    symlink("target", remote_links.join("directory-link")).unwrap();
    enter_path(w, "sftp-right-path", "links");
    wait_remote(w, Side::Right, &remote_links);
    assert_eq!(
        w.update(|_, cx| browser.read(cx).remote_link_sizes(Side::Right)),
        [Some(6), Some(11)]
    );
    double_click(w, "sftp-right-entry-1");
    wait_remote(w, Side::Right, &remote_links.join("target"));
    assert_eq!(
        w.update(|_, cx| browser
            .read(cx)
            .remote_location_on(Side::Right)
            .map(Path::to_owned)),
        Some(remote_links.join("directory-link"))
    );
    double_click(w, "sftp-right-parent");
    wait_remote(w, Side::Right, &remote_links);
    double_click(w, "sftp-right-parent");
    wait_remote(w, Side::Right, &child);

    // Switching the opposite endpoint to SSH and back to Local leaves this session intact.
    click(w, "sftp-left-sort-Size");
    click(w, "sftp-left-sort-Size");
    click(w, "sftp-left-endpoint");
    double_click(w, "sftp-left-host-1");
    wait_remote(w, Side::Left, &remote);
    click(w, "sftp-left-endpoint");
    click(w, "sftp-left-picker-local");
    wait_local(w, Side::Left, &home);
    wait_remote(w, Side::Right, &remote.join("child"));
    assert_eq!(names(w), ["links", "Small.txt", "Large.txt"]);

    let sorted_local = data.path().join("sort");
    fs::create_dir(&sorted_local).unwrap();
    fs::write(sorted_local.join("A-small.txt"), "s").unwrap();
    fs::write(sorted_local.join("Z-large.txt"), "large").unwrap();
    let sorted_local = sorted_local.canonicalize().unwrap();
    w.update(|w, cx| {
        browser.update(cx, |page, cx| {
            page.open_local(Side::Left, sorted_local.clone(), w, cx)
        })
    });
    wait_local(w, Side::Left, &sorted_local);
    assert!(wait(w, "sftp-left-entry-1").y < wait(w, "sftp-left-entry-0").y);
    w.simulate_keystrokes(native_key("cmd-w", "ctrl-shift-w"));
    w.run_until_parked();
    click(w, "sftp-tab");
    let reopened = w.update(|_, cx| workspace.read(cx).sftp.clone().unwrap());
    assert_ne!(browser, reopened);
    let deadline = Instant::now() + Duration::from_secs(6);
    loop {
        w.run_until_parked();
        if w.update(|_, cx| {
            let page = reopened.read(cx);
            page.local_path(Side::Left) == Some(sorted_local.as_path())
                && page.local_path(Side::Right) == Some(home.as_path())
        }) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "Reopened SFTP did not restore the local folder"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(wait(w, "sftp-left-entry-1").y < wait(w, "sftp-left-entry-0").y);
}

#[gpui::test]
fn sftp_drag_and_drop_context_menu_permissions_and_shortcuts(cx: &mut TestAppContext) {
    use super::sftp::Side;
    use gpui::{MouseButton, VisualTestContext, point};
    use std::{
        fs,
        path::Path,
        time::{Duration, Instant},
    };

    let data = tempfile::tempdir().unwrap();
    let left_dir = data.path().join("left");
    let right_dir = data.path().join("right");
    fs::create_dir_all(left_dir.join("dest_sub")).unwrap();
    fs::create_dir_all(left_dir.join("folder")).unwrap();
    fs::write(left_dir.join("folder/nested.txt"), b"nested payload").unwrap();
    fs::write(left_dir.join("hello.txt"), b"hello payload").unwrap();
    fs::write(left_dir.join("move-me.txt"), b"move payload").unwrap();
    fs::create_dir_all(right_dir.join("inbox")).unwrap();
    let left_dir = left_dir.canonicalize().unwrap();
    let right_dir = right_dir.canonicalize().unwrap();

    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let ssh = SshClient::new(runtime.handle().clone(), Arc::new(vault.clone()));
    cx.update(gpui_component::init);
    let mut workspace = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let hosts = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        let view = cx.new(|cx| Workspace::new(hosts, ssh, w, cx));
        workspace = Some(view.clone());
        Root::new(view, w, cx)
    });
    let workspace = workspace.unwrap();
    w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(900.)));

    let wait_bounds = |w: &mut VisualTestContext, selector: &'static str| {
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            w.run_until_parked();
            if let Some(bounds) = w.debug_bounds(selector) {
                return bounds;
            }
            assert!(Instant::now() < deadline, "Missing {selector}");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let click = |w: &mut VisualTestContext, selector: &'static str| {
        let bounds = wait_bounds(w, selector);
        w.simulate_click(bounds.center(), Modifiers::default());
        w.run_until_parked();
    };
    let right_click_point = |w: &mut VisualTestContext, pos| {
        w.simulate_mouse_down(pos, MouseButton::Right, Modifiers::default());
        w.simulate_mouse_up(pos, MouseButton::Right, Modifiers::default());
        w.run_until_parked();
    };
    let drag_between = |w: &mut VisualTestContext,
                        from: gpui::Point<gpui::Pixels>,
                        to: gpui::Point<gpui::Pixels>| {
        let mid = point((from.x + to.x) / 2., (from.y + to.y) / 2.);
        w.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        w.simulate_mouse_move(mid, Some(MouseButton::Left), Modifiers::default());
        w.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::default());
        w.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        w.run_until_parked();
    };
    let wait_until = |w: &mut VisualTestContext, msg: &str, check: &dyn Fn() -> bool| {
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            w.run_until_parked();
            if check() {
                return;
            }
            assert!(Instant::now() < deadline, "{msg}");
            std::thread::sleep(Duration::from_millis(5));
        }
    };

    click(w, "sftp-tab");
    let browser = w.update(|_, cx| workspace.read(cx).sftp.clone().unwrap());
    let wait_local = |w: &mut VisualTestContext, side, expected: &Path| {
        let deadline = Instant::now() + Duration::from_secs(6);
        loop {
            w.run_until_parked();
            if w.update(|_, cx| browser.read(cx).local_path(side) == Some(expected)) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "Local pane did not list {expected:?}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let home = std::env::home_dir().unwrap().canonicalize().unwrap();
    wait_local(w, Side::Left, &home);
    wait_local(w, Side::Right, &home);
    w.update(|w, cx| {
        browser.update(cx, |page, cx| {
            page.open_local(Side::Left, left_dir.clone(), w, cx);
            page.open_local(Side::Right, right_dir.clone(), w, cx);
        });
    });
    wait_local(w, Side::Left, &left_dir);
    wait_local(w, Side::Right, &right_dir);

    // Left entries sorted by LocalDirectory::open:
    // 0: dest_sub (dir), 1: folder (dir), 2: hello.txt, 3: move-me.txt
    // Right entries:
    // 0: inbox (dir)

    // 1. Cross-pane drag of regular file onto opposite pane list background.
    let hello_bounds = wait_bounds(w, "sftp-left-entry-2");
    let right_list = wait_bounds(w, "sftp-right-list");
    let right_empty = point(right_list.center().x, right_list.bottom() - gpui::px(24.));
    drag_between(w, hello_bounds.center(), right_empty);
    wait_until(w, "hello.txt copied to right pane", &|| {
        fs::read(right_dir.join("hello.txt")).ok().as_deref() == Some(b"hello payload")
    });

    // 2. Cross-pane recursive folder drag onto a subdirectory row in opposite pane.
    let folder_bounds = wait_bounds(w, "sftp-left-entry-1");
    let inbox_bounds = wait_bounds(w, "sftp-right-entry-0");
    drag_between(w, folder_bounds.center(), inbox_bounds.center());
    wait_until(w, "folder copied recursively into inbox", &|| {
        fs::read(right_dir.join("inbox/folder/nested.txt"))
            .ok()
            .as_deref()
            == Some(b"nested payload")
    });

    // 3. Same-pane drag onto a subfolder row moves the file.
    let move_bounds = wait_bounds(w, "sftp-left-entry-3");
    let dest_sub_bounds = wait_bounds(w, "sftp-left-entry-0");
    drag_between(w, move_bounds.center(), dest_sub_bounds.center());
    wait_until(w, "move-me.txt moved into dest_sub", &|| {
        !left_dir.join("move-me.txt").exists()
            && fs::read(left_dir.join("dest_sub/move-me.txt"))
                .ok()
                .as_deref()
                == Some(b"move payload")
    });

    // 4. Right-click context menu on a folder vs file row -> Rename -> Edit Permissions.
    // Verify the bottom transfer bar fits cleanly inside the window without clipping.
    let job_bounds = wait_bounds(w, "sftp-transfer-job-0");
    let dismiss_bounds = wait_bounds(w, "sftp-transfer-dismiss");
    let viewport_width = w.update(|window, _| window.viewport_size().width);
    assert!(dismiss_bounds.right() <= job_bounds.right());
    assert!(job_bounds.right() <= viewport_width);

    // Right pane now has: 0: inbox (dir), 1: hello.txt
    // Folder context menu hides Open / Open with... and omits Actions-only items.
    let right_inbox = wait_bounds(w, "sftp-right-entry-0");
    right_click_point(w, right_inbox.center());
    let folder_menu = wait_bounds(w, "sftp-context-menu");
    assert!(w.debug_bounds("sftp-menu-open").is_none());
    assert!(w.debug_bounds("sftp-menu-open-with").is_none());
    assert!(w.debug_bounds("sftp-right-hidden-files").is_none());
    assert!(w.debug_bounds("sftp-menu-select-all").is_none());
    assert!(w.debug_bounds("sftp-menu-close").is_none());
    w.simulate_keystrokes("escape");
    w.run_until_parked();

    let right_hello = wait_bounds(w, "sftp-right-entry-1");
    right_click_point(w, right_hello.center());
    let file_menu = wait_bounds(w, "sftp-context-menu");
    // Regular file context menu includes Open / Open with... and omits Actions-only items.
    assert!(w.debug_bounds("sftp-menu-open").is_some());
    assert!(w.debug_bounds("sftp-menu-open-with").is_some());
    assert!(file_menu.size.height > folder_menu.size.height + gpui::px(40.));
    assert!(w.debug_bounds("sftp-right-hidden-files").is_none());
    assert!(w.debug_bounds("sftp-menu-select-all").is_none());
    assert!(w.debug_bounds("sftp-menu-close").is_none());
    click(w, "sftp-menu-rename");
    w.simulate_keystrokes("secondary-a");
    w.simulate_input("renamed.txt");
    w.simulate_keystrokes("enter");
    wait_until(w, "hello.txt renamed to renamed.txt", &|| {
        !right_dir.join("hello.txt").exists() && right_dir.join("renamed.txt").exists()
    });

    let right_renamed = wait_bounds(w, "sftp-right-entry-1");
    right_click_point(w, right_renamed.center());
    wait_bounds(w, "sftp-context-menu");
    assert!(w.update(|_, cx| browser.read(cx).has_context_menu()));
    click(w, "sftp-menu-permissions");
    #[cfg(windows)]
    {
        assert!(w.debug_bounds("sftp-permissions-dialog").is_none());
        w.simulate_keystrokes("escape");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        wait_bounds(w, "sftp-permissions-dialog");
        assert!(w.update(|_, cx| !browser.read(cx).has_context_menu()));
        click(w, "sftp-permissions-octal");
        w.simulate_keystrokes("secondary-a");
        w.simulate_input("755");
        click(w, "sftp-permissions-save");
        wait_until(w, "renamed.txt permissions updated to 755", &|| {
            fs::metadata(right_dir.join("renamed.txt"))
                .map(|m| m.permissions().mode() & 0o777 == 0o755)
                .unwrap_or(false)
        });
    }
    // 5. Right-click empty area of list -> New Folder -> Right-click Delete.
    let right_list = wait_bounds(w, "sftp-right-list");
    let right_empty = point(right_list.center().x, right_list.bottom() - gpui::px(24.));
    right_click_point(w, right_empty);
    assert!(w.update(|_, cx| browser.read(cx).has_context_menu()));
    assert_eq!(
        w.update(|_, cx| browser.read(cx).local_selected_count(Side::Right)),
        0
    );
    let empty_menu = wait_bounds(w, "sftp-context-menu");
    assert!(empty_menu.origin.y > right_renamed.bottom());
    assert!(w.debug_bounds("sftp-right-hidden-files").is_none());
    assert!(w.debug_bounds("sftp-menu-select-all").is_none());
    assert!(w.debug_bounds("sftp-menu-close").is_none());
    click(w, "sftp-menu-new-folder");
    w.simulate_input("created-dir");
    w.simulate_keystrokes("enter");
    wait_until(w, "created-dir created from empty-space menu", &|| {
        right_dir.join("created-dir").is_dir()
    });

    // Right pane entries now: 0: created-dir, 1: inbox, 2: renamed.txt
    let created_bounds = wait_bounds(w, "sftp-right-entry-0");
    right_click_point(w, created_bounds.center());
    assert!(w.update(|_, cx| browser.read(cx).has_context_menu()));
    let created_dir_menu = wait_bounds(w, "sftp-context-menu");
    assert_eq!(created_dir_menu.size.height, folder_menu.size.height);
    assert!(w.debug_bounds("sftp-right-hidden-files").is_none());
    assert!(w.debug_bounds("sftp-menu-select-all").is_none());
    assert!(w.debug_bounds("sftp-menu-close").is_none());
    click(w, "sftp-menu-delete");
    click(w, "sftp-apply");
    wait_until(w, "created-dir deleted via context menu", &|| {
        !right_dir.join("created-dir").exists()
    });

    // 6. Multi-selection & keyboard shortcuts: Select All selects all, Escape clears, Backspace goes up.
    click(w, "sftp-left-entry-0");
    w.simulate_keystrokes("secondary-a");
    w.run_until_parked();
    assert_eq!(
        w.update(|_, cx| browser.read(cx).local_selected_count(Side::Left)),
        3
    );
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    assert_eq!(
        w.update(|_, cx| browser.read(cx).local_selected_count(Side::Left)),
        0
    );

    // Down selects first row (`dest_sub`), Enter opens it, Backspace returns to parent.
    w.simulate_keystrokes("down");
    w.run_until_parked();
    assert_eq!(
        w.update(|_, cx| browser.read(cx).local_selected_count(Side::Left)),
        1
    );
    w.simulate_keystrokes("enter");
    wait_local(w, Side::Left, &left_dir.join("dest_sub"));
    w.simulate_keystrokes("backspace");
    wait_local(w, Side::Left, &left_dir);
}

#[gpui::test]
fn returning_from_a_new_host_connection_keeps_that_host_editable(cx: &mut TestAppContext) {
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let ssh = SshClient::new(runtime.handle().clone(), Arc::new(vault.clone()));
    cx.update(gpui_component::init);
    let (_, w) = cx.add_window_view(|w, cx| {
        let hosts = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        let workspace = cx.new(|cx| Workspace::new(hosts, ssh, w, cx));
        Root::new(workspace, w, cx)
    });
    w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(1800.)));
    let click = |w: &mut gpui::VisualTestContext, selector| {
        let bounds = w.debug_bounds(selector).expect(selector);
        w.simulate_click(bounds.center(), Modifiers::default());
        w.run_until_parked();
    };
    click(w, "new");
    w.simulate_input("127.0.0.1");
    click(w, "editor-connect");
    let saved = vault.hosts().unwrap().remove(0);
    click(w, "close-session");
    w.simulate_keystrokes("e");
    w.run_until_parked();
    click(w, "host-user");
    w.simulate_input("corrected-user");
    click(w, "close-editor");
    let hosts = vault.hosts().unwrap();
    assert_eq!(hosts.len(), 1);
    assert_eq!(hosts[0].id, saved.id);
    assert_eq!(hosts[0].profile.target.username, "corrected-user");
}

#[gpui::test]
fn host_form_keeps_keyboard_navigation_and_uses_explicit_connect(cx: &mut TestAppContext) {
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let ssh = SshClient::new(runtime.handle().clone(), Arc::new(vault.clone()));
    cx.update(gpui_component::init);
    cx.update(crate::hosts::init);
    let mut workspace = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let hosts = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        let view = cx.new(|cx| Workspace::new(hosts, ssh, w, cx));
        workspace = Some(view.clone());
        Root::new(view, w, cx)
    });
    let workspace = workspace.unwrap();
    w.simulate_resize(gpui::size(gpui::px(900.), gpui::px(510.)));
    let new = w.debug_bounds("new").unwrap().center();
    w.simulate_click(new, Modifiers::default());
    assert!(vault.hosts().unwrap().is_empty());
    w.simulate_input("127.0.0.1");
    w.simulate_keystrokes("tab");
    w.simulate_input("Keyboard QA");
    w.simulate_keystrokes("tab");
    w.simulate_input("Lab");
    w.simulate_keystrokes("tab");
    w.simulate_input("Test tag");
    assert!(w.debug_bounds("create-tag").is_some());
    w.simulate_keystrokes("enter");
    let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    w.simulate_keystrokes("tab");
    w.simulate_input(&port.to_string());
    w.simulate_keystrokes("tab");
    w.simulate_input("keyboard-user");
    w.simulate_keystrokes("tab");
    w.simulate_input("fixture-password");
    w.run_until_parked();
    let viewport = w.debug_bounds("editor-scroll").unwrap();
    let password = w.debug_bounds("host-password").unwrap();
    assert!(
        viewport.top() <= password.top() && viewport.bottom() >= password.bottom(),
        "viewport {viewport:?}, password {password:?}"
    );

    w.simulate_keystrokes("secondary-enter");
    assert!(vault.hosts().unwrap().is_empty());
    let connect = w.debug_bounds("editor-connect").unwrap().center();
    w.simulate_click(connect, Modifiers::default());
    w.run_until_parked();
    assert!(w.debug_bounds("close-session").is_some());
    let host = vault.hosts().unwrap().remove(0);
    assert_eq!(host.profile.label, "Keyboard QA");
    assert_eq!(vault.host_tags().unwrap()[&host.id], ["Test tag"]);
    assert_eq!(host.profile.group, "Lab");
    assert_eq!(host.profile.target.endpoint.port, port);
    assert_eq!(host.profile.target.username, "keyboard-user");
    assert_eq!(
        vault.password(host.id).unwrap().unwrap().as_str(),
        "fixture-password"
    );

    w.simulate_keystrokes(native_key("cmd-w e", "ctrl-shift-w e"));
    w.run_until_parked();
    assert!(w.debug_bounds("editor").is_some());
    w.simulate_keystrokes("secondary-w");
    w.run_until_parked();
    w.update(|w, cx| {
        let view = workspace.read(cx);
        assert!(view.active.is_none() && view.tabs.is_empty());
        assert!(view.hosts.read(cx).results_focus.is_focused(w));
    });
    assert_eq!(vault.hosts().unwrap(), vec![host]);
}

#[gpui::test]
fn hosts_opens_local_tabs_and_closing_a_background_tab_preserves_focus(cx: &mut TestAppContext) {
    let storage = tempfile::tempdir().unwrap();
    let vault = Vault::open(&storage.path().join("test.sqlite3")).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let ssh = SshClient::new(runtime.handle().clone(), Arc::new(vault.clone()));
    cx.update(gpui_component::init);
    let mut workspace = None;
    let (_root, cx) = cx.add_window_view(|window, cx| {
        let hosts = cx.new(|cx| HostsPage::new(vault, Vec::new(), Vec::new(), window, cx));
        let view = cx.new(|cx| Workspace::new(hosts, ssh, window, cx));
        workspace = Some(view.clone());
        Root::new(view, window, cx)
    });
    let workspace = workspace.unwrap();
    for selector in ["terminal", "vault-tab", "terminal"] {
        let button = cx
            .debug_bounds(selector)
            .expect("Expected visible navigation control");
        cx.simulate_click(button.center(), Modifiers::default());
        cx.run_until_parked();
    }
    cx.update(|window, cx| {
        workspace.update(cx, |workspace, cx| {
            assert_eq!(workspace.tabs.len(), 2);
            let first = workspace.tabs[0].1.entity_id();
            let second = workspace.tabs[1].1.entity_id();
            let focus = window.focused(cx).expect("Active terminal has focus");
            workspace.close(first, window, cx);
            assert_eq!(workspace.active.as_ref().unwrap().entity_id(), second);
            assert_eq!(window.focused(cx).as_ref(), Some(&focus));
        })
    });

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(6);
    loop {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(10));
        cx.run_until_parked();
        if cx.update(|_, cx| {
            workspace
                .read(cx)
                .active
                .as_ref()
                .unwrap()
                .read(cx)
                .has_visible_output()
        }) {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "The local shell did not display a prompt"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    cx.simulate_input("exit 7");
    cx.simulate_keystrokes("enter");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(6);
    loop {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(10));
        cx.run_until_parked();
        if cx.update(|_, cx| workspace.read(cx).tabs.is_empty()) {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "Local exit left a tab open"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    cx.update(|w, cx| {
        let view = workspace.read(cx);
        assert!(view.active.is_none());
        assert!(view.hosts.read(cx).results_focus.is_focused(w));
    });
}

#[gpui::test]
fn reconnect_reuses_the_active_tab_and_rejects_a_changed_endpoint(cx: &mut TestAppContext) {
    use terust_model::{Authentication, Endpoint, HostProfile, SshTarget};

    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut profile = HostProfile {
        label: "Reconnect QA".into(),
        group: String::new(),
        agent_forwarding: false,
        host_chain: Vec::new(),
        ssh_theme: None,
        backspace: Default::default(),
        telnet: None,
        target: SshTarget {
            endpoint: Endpoint {
                address: "127.0.0.1".into(),
                port,
            },
            username: "qa".into(),
            auth: Authentication::Password,
        },
    };
    let id = vault.save(None, &profile).unwrap();
    let hosts = vault.hosts().unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let ssh = SshClient::new(runtime.handle().clone(), Arc::new(vault.clone()));
    cx.update(gpui_component::init);
    let mut workspace = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let hosts = cx.new(|cx| HostsPage::new(vault.clone(), hosts, vec![], w, cx));
        let view = cx.new(|cx| Workspace::new(hosts, ssh, w, cx));
        workspace = Some(view.clone());
        Root::new(view, w, cx)
    });
    let workspace = workspace.unwrap();
    w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(1200.)));
    let card = w.debug_bounds("host-1").unwrap().center();
    w.simulate_click(card, Modifiers::default());
    w.simulate_keystrokes("enter");
    let simulate_disconnect = |w: &mut gpui::VisualTestContext| {
        w.update(|_, cx| {
            let terminal = workspace.read(cx).active.as_ref().unwrap().clone();
            terminal.update(cx, |view, cx| {
                view.report_reconnect_error("Disconnected".into(), cx)
            });
            terminal.entity_id()
        })
    };
    let retry = |w: &mut gpui::VisualTestContext| {
        w.run_until_parked();
        let button = w.debug_bounds("reconnect").unwrap().center();
        w.simulate_click(button, Modifiers::default());
        w.run_until_parked();
    };
    let previous = simulate_disconnect(w);
    retry(w);
    w.update(|_, cx| {
        let view = workspace.read(cx);
        assert_eq!(view.tabs.len(), 1);
        assert_ne!(view.active.as_ref().unwrap().entity_id(), previous);
    });
    let current = simulate_disconnect(w);
    profile.target.endpoint.port = 1;
    vault.save(Some(id), &profile).unwrap();
    retry(w);
    w.update(|_, cx| {
        let view = workspace.read(cx);
        assert_eq!(view.tabs.len(), 1);
        assert_eq!(view.active.as_ref().unwrap().entity_id(), current);
    });

    let click = |w: &mut gpui::VisualTestContext, id| {
        let button = w.debug_bounds(id).unwrap().center();
        w.simulate_click(button, Modifiers::default());
        w.run_until_parked();
    };
    let edit = w.debug_bounds("edit-host").unwrap().center();
    w.simulate_mouse_down(edit, gpui::MouseButton::Left, Modifiers::default());
    let edit_focus = w.update(|w, cx| w.focused(cx).unwrap());
    w.simulate_mouse_up(edit, gpui::MouseButton::Left, Modifiers::default());
    w.run_until_parked();
    assert!(w.debug_bounds("editor").is_some());
    w.update(|w, cx| {
        assert!(edit_focus.is_focused(w));
        assert_eq!(
            workspace.read(cx).active.as_ref().unwrap().entity_id(),
            current
        )
    });
    w.simulate_keystrokes("tab");
    let tab_focus = w.update(|w, cx| w.focused(cx).unwrap());
    assert_ne!(tab_focus, edit_focus);
    let start_over = w.debug_bounds("reconnect").unwrap().center();
    w.simulate_mouse_down(start_over, gpui::MouseButton::Left, Modifiers::default());
    w.update(|w, _| assert!(tab_focus.is_focused(w)));
    w.simulate_mouse_up(edit, gpui::MouseButton::Left, Modifiers::default());
    w.simulate_keystrokes("shift-tab");
    w.update(|w, _| assert!(edit_focus.is_focused(w)));
    click(w, "host-user");
    w.simulate_keystrokes("secondary-a");
    w.simulate_input("corrected-user");
    click(w, "close-editor");
    w.update(|w, cx| {
        let view = workspace.read(cx);
        assert!(view.editing_host.is_none());
        assert!(!view.hosts.read(cx).session_editor_open());
        assert_eq!(view.active.as_ref().unwrap().entity_id(), current);
        assert!(view.active.as_ref().unwrap().read(cx).can_restart());
        assert!(view.session_page_focus.is_focused(w));
    });
    w.simulate_keystrokes("tab");
    w.update(|w, cx| {
        let view = workspace.read(cx);
        assert!(view.session_page_focus.contains_focused(w, cx));
        assert!(!view.session_page_focus.is_focused(w));
    });
    assert_eq!(
        vault.hosts().unwrap()[0].profile.target.username,
        "corrected-user"
    );
    retry(w);
    w.update(|_, cx| {
        let view = workspace.read(cx);
        assert_eq!(view.tabs.len(), 1);
        assert_ne!(view.active.as_ref().unwrap().entity_id(), current);
    });
}

#[gpui::test]
fn terminal_appearance_panel_persists_settings_and_applies_live(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.db");
    let vault = Vault::open(&path).unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let ssh = SshClient::new(runtime.handle().clone(), Arc::new(vault.clone()));
    cx.update(gpui_component::init);
    cx.update(crate::hosts::init);
    let mut workspace = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let page = cx.new(|cx| HostsPage::new(vault.clone(), Vec::new(), Vec::new(), w, cx));
        let view = cx.new(|cx| Workspace::new(page, ssh, w, cx));
        workspace = Some(view.clone());
        Root::new(view, w, cx)
    });
    let workspace = workspace.unwrap();
    w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(800.)));
    w.run_until_parked();

    let click = |w: &mut gpui::VisualTestContext, selector| {
        let target = w.debug_bounds(selector).expect(selector).center();
        w.simulate_click(target, Modifiers::default());
        w.run_until_parked();
    };

    // Open a terminal tab.
    let (session, _backend) = terust_session::channel();
    w.update(|w, cx| {
        workspace.update(cx, |workspace, cx| {
            let view = cx.new(|cx| {
                let mut t = crate::terminal::Terminal::new(
                    session,
                    "local".into(),
                    crate::terminal::SessionKind::Local,
                    w,
                    cx,
                );
                t.apply_settings(&workspace.terminal_settings, cx);
                t
            });
            workspace.tabs.push(("Local terminal".into(), view.clone()));
            workspace.activate(Some(view), w, cx);
        });
    });
    w.run_until_parked();
    click(w, "terminal-tools-toggle");
    assert!(w.debug_bounds("terminal-appearance").is_some());
    click(w, "terminal-appearance");
    assert!(w.debug_bounds("terminal-appearance-panel").is_some());

    // Change font size, behavior toggles, and terminal theme.
    click(w, "terminal-font");
    click(w, "font-size-inc");
    click(w, "toggle-bright-bold");
    click(w, "toggle-option-meta");
    click(w, "toggle-right-click-paste");
    click(w, "terminal-theme-Terust Light");

    w.update(|_, cx| {
        let view = workspace.read(cx);
        let active = view.active.as_ref().unwrap().read(cx);
        assert_eq!(active.effective_font_size(), 15);
        assert_eq!(active.active_theme().name, "Terust Light");
    });

    // Verify persistence across vault reopen.
    let saved = Vault::open(&path).unwrap().terminal_settings().unwrap();
    assert_eq!(saved.theme, "Terust Light");
    assert_eq!(saved.font_size, 15);
    assert!(saved.brighten_bold_text);
    assert!(!saved.option_is_meta);
    assert!(saved.right_click_to_paste);
}
