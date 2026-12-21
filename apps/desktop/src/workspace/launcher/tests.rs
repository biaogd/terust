use super::super::tests::native_key;
use super::{
    HostProfile, HostsPage, SavedSession, SshClient, SshTarget, Tab, Target, Vault, Workspace,
};
use gpui::{AppContext, Entity, Focusable, Modifiers, px, size};
use gpui::{TestAppContext, VisualTestContext};
use gpui_component::Root;
use std::sync::Arc;
use terust_model::{Authentication, Endpoint};

fn click(w: &mut VisualTestContext, selector: &'static str) {
    let bounds = w.debug_bounds(selector).expect(selector);
    w.simulate_click(bounds.center(), Modifiers::default());
    w.run_until_parked();
}

fn setup(
    cx: &mut TestAppContext,
    vault: Vault,
) -> (
    Entity<Workspace>,
    &mut VisualTestContext,
    tokio::runtime::Runtime,
) {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let ssh = SshClient::new(runtime.handle().clone(), Arc::new(vault.clone()));
    cx.update(gpui_component::init);
    let mut workspace = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let hosts = cx.new(|cx| {
            HostsPage::new(
                vault.clone(),
                vault.hosts().unwrap(),
                vault.host_groups().unwrap(),
                w,
                cx,
            )
        });
        let ws = cx.new(|cx| Workspace::new(hosts, ssh, w, cx));
        workspace = Some(ws.clone());
        Root::new(ws, w, cx)
    });
    w.simulate_resize(size(px(1280.), px(800.)));
    w.run_until_parked();
    (workspace.unwrap(), w, runtime)
}

#[gpui::test]
fn new_pages_replace_in_place_and_jump_preserves_existing_sessions(cx: &mut TestAppContext) {
    let (ws, w, _runtime) = setup(cx, Vault::open(std::path::Path::new(":memory:")).unwrap());
    click(w, "new-tab");
    w.update(|w, cx| {
        let ws = ws.read(cx);
        assert_eq!(ws.current_tab(), Tab::New(0));
        assert!(ws.launcher.input.focus_handle(cx).is_focused(w));
        assert!(ws.tabs.is_empty());
    });
    let search = w.debug_bounds("new-tab-search").unwrap();
    assert_eq!(search.size.width, px(720.));
    assert_eq!(search.top(), px(90.));
    w.simulate_keystrokes(native_key("cmd-t", "ctrl-shift-t"));
    w.run_until_parked();
    click(w, "new-page-0");
    w.simulate_input("Local Terminal");
    w.run_until_parked();
    w.update(|_, cx| {
        let l = &ws.read(cx).launcher;
        assert!(l.open);
        assert!(l.choices[0].target == Target::Quick);
        assert!(l.choices[1].target == Target::Local);
    });
    w.simulate_keystrokes("down enter");
    w.run_until_parked();
    let first = w.update(|_, cx| {
        let ws = ws.read(cx);
        let first = ws.active.as_ref().unwrap().entity_id();
        assert_eq!(ws.visible_tabs(), [Tab::Session(first), Tab::New(1)]);
        first
    });
    w.simulate_keystrokes("secondary-5");
    w.run_until_parked();
    w.simulate_input("local ter");
    w.run_until_parked();
    w.update(|_, cx| {
        assert!(ws.read(cx).launcher.choices[0].target == Target::Tab(Tab::Session(first)))
    });
    w.simulate_keystrokes("enter");
    w.run_until_parked();
    w.update(|_, cx| {
        let ws = ws.read(cx);
        assert_eq!(ws.current_tab(), Tab::Session(first));
        assert_eq!(ws.launcher.pages.len(), 1);
    });
    let focus = w.update(|w, cx| w.focused(cx));
    w.simulate_keystrokes(native_key("cmd-k", "ctrl-shift-k"));
    w.run_until_parked();
    w.simulate_keystrokes(native_key("cmd-j", "ctrl-shift-j"));
    w.run_until_parked();
    w.update(|_, cx| assert!(ws.read(cx).launcher.jump));
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    w.update(|w, cx| assert_eq!(w.focused(cx), focus));
    click(w, "new-page-1");
    w.simulate_input("no-match-test");
    w.run_until_parked();
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    w.update(|w, cx| {
        let ws = ws.read(cx);
        assert_eq!(ws.current_tab(), Tab::New(1));
        assert!(!ws.launcher.open);
        assert!(ws.launcher.input.read(cx).value().is_empty());
        assert!(ws.launcher.input.focus_handle(cx).is_focused(w));
    });
    w.simulate_keystrokes(native_key("cmd-w", "ctrl-shift-w"));
    w.run_until_parked();
    w.update(|_, cx| assert_eq!(ws.read(cx).current_tab(), Tab::Session(first)));
    w.simulate_keystrokes(native_key("cmd-w", "ctrl-shift-w"));
    w.run_until_parked();
    w.update(|_, cx| assert_eq!(ws.read(cx).current_tab(), Tab::Vaults));
}

#[gpui::test]
fn sftp_tab_clicks_work_across_the_titlebar(cx: &mut TestAppContext) {
    let (ws, w, _runtime) = setup(cx, Vault::open(std::path::Path::new(":memory:")).unwrap());
    for compact in [false, true] {
        if compact {
            w.simulate_resize(size(px(740.), px(510.)));
            for _ in 0..4 {
                w.simulate_keystrokes(native_key("cmd-t", "ctrl-shift-t"));
                w.run_until_parked();
            }
        }
        for offset in [3., 14., 26.] {
            let bounds = w.debug_bounds("sftp-tab").unwrap();
            assert_eq!(bounds.size.width == px(30.), compact);
            let point = gpui::point(bounds.center().x, bounds.top() + px(offset));
            w.simulate_click(point, Modifiers::default());
            w.run_until_parked();
            w.update(|_, cx| assert_eq!(ws.read(cx).current_tab(), Tab::Sftp));
            click(w, "vault-tab");
            w.update(|_, cx| assert_eq!(ws.read(cx).current_tab(), Tab::Vaults));
        }
    }
}

#[gpui::test]
fn new_tab_navigation_survives_overflow_and_sftp(cx: &mut TestAppContext) {
    let (ws, w, _runtime) = setup(cx, Vault::open(std::path::Path::new(":memory:")).unwrap());
    w.simulate_resize(size(px(740.), px(510.)));
    for dark in [true, false] {
        w.update(|_, cx| crate::theme::apply(dark, cx));
        for _ in 0..4 {
            w.simulate_keystrokes(native_key("cmd-t", "ctrl-shift-t"));
            w.run_until_parked();
        }
        let search = w.debug_bounds("new-tab-search").unwrap();
        let jump = w.debug_bounds("jump-tabs").unwrap();
        let viewport = w.debug_bounds("tab-viewport").unwrap();
        let active = w
            .debug_bounds(if dark { "new-page-3" } else { "new-page-7" })
            .unwrap();
        assert!(search.left() >= px(10.) && search.right() <= px(730.));
        assert!(jump.right() <= px(740.) && jump.left() >= viewport.right());
        assert_eq!(active.size.width, px(240.));
        assert!(active.left() >= viewport.left() && active.right() <= viewport.right());
        assert_eq!(w.debug_bounds("vault-tab").unwrap().size.width, px(30.));
        assert_eq!(w.debug_bounds("sftp-tab").unwrap().size.width, px(30.));
        click(w, "jump-tabs");
        w.update(|_, cx| assert!(ws.read(cx).launcher.jump));
        w.simulate_keystrokes("escape");
        w.run_until_parked();
        w.update(|w, cx| assert!(ws.read(cx).launcher.input.focus_handle(cx).is_focused(w)));
    }
    w.simulate_keystrokes("secondary-2");
    w.run_until_parked();
    w.update(|_, cx| assert_eq!(ws.read(cx).current_tab(), Tab::Sftp));
    w.simulate_keystrokes(native_key("cmd-w", "ctrl-shift-w"));
    w.run_until_parked();
    w.update(|_, cx| assert_eq!(ws.read(cx).current_tab(), Tab::New(7)));
    w.simulate_keystrokes("secondary-3");
    w.run_until_parked();
    w.update(|_, cx| assert_eq!(ws.read(cx).current_tab(), Tab::Agents));
    w.simulate_keystrokes("secondary-4");
    w.run_until_parked();
    click(w, "close-new-0");
    w.update(|_, cx| {
        assert_eq!(ws.read(cx).current_tab(), Tab::New(1));
        assert_eq!(ws.read(cx).launcher.pages.len(), 7);
    });
    w.simulate_input("ssh test@localhost -p bad");
    w.run_until_parked();
    w.simulate_keystrokes("enter");
    w.run_until_parked();
    w.update(|_, cx| {
        assert!(ws.read(cx).launcher.error.is_some());
        assert!(ws.read(cx).tabs.is_empty());
    });
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    w.simulate_keystrokes(native_key("cmd-j", "ctrl-shift-j"));
    w.run_until_parked();
    click(w, "palette-choice-0");
    w.update(|_, cx| assert_eq!(ws.read(cx).current_tab(), Tab::Vaults));
}

#[gpui::test]
fn session_strip_keeps_selection_visible_across_resize_and_jump(cx: &mut TestAppContext) {
    use crate::terminal::{SessionKind, Terminal};

    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    cx.update(|cx| crate::sync::install(vault.clone(), cx));
    let (ws, w, _runtime) = setup(cx, vault);
    let mut backends = Vec::new();
    let open = |w: &mut VisualTestContext, title: &str| {
        let (session, backend) = terust_session::channel();
        w.update(|w, cx| {
            let view = cx.new(|cx| Terminal::new(session, title.into(), SessionKind::Local, w, cx));
            ws.update(cx, |ws, cx| ws.open_tab((title.to_owned(), view), w, cx));
        });
        w.run_until_parked();
        backend
    };
    let long = "a-very-long-name-终端".repeat(5);
    for title in ["first", "second", &long] {
        backends.push(open(w, title));
    }
    let check = |w: &mut VisualTestContext, selector| {
        let viewport = w.debug_bounds("tab-viewport").unwrap();
        let active = w.debug_bounds(selector).unwrap();
        assert_eq!(active.size.width, px(240.));
        assert!(active.left() >= viewport.left() && active.right() <= viewport.right());
        assert!(w.debug_bounds("sftp-tab").unwrap().right() <= viewport.left());
        assert!(viewport.right() <= w.debug_bounds("sync-indicator").unwrap().left());
    };
    check(w, "session-frame-2");
    assert_eq!(
        w.debug_bounds("session-frame-0").unwrap().size.width,
        px(180.)
    );
    for width in [1016., 853., 740., 1280.] {
        w.simulate_resize(size(px(width), px(640.)));
        w.run_until_parked();
        check(w, "session-frame-2");
        let inactive = w.debug_bounds("session-frame-1").unwrap().size.width;
        assert!((px(140.)..=px(180.)).contains(&inactive));
    }
    for title in ["fourth", "fifth", "sixth", "seventh"] {
        backends.push(open(w, title));
    }
    w.simulate_resize(size(px(740.), px(510.)));
    w.run_until_parked();
    check(w, "session-frame-6");
    let nav = w.debug_bounds("sftp-tab").unwrap();
    let before = w.debug_bounds("session-frame-6").unwrap();
    let position = w.debug_bounds("tab-viewport").unwrap().center();
    w.simulate_event(gpui::ScrollWheelEvent {
        position,
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(90.), px(0.))),
        ..Default::default()
    });
    w.run_until_parked();
    assert_eq!(w.debug_bounds("sftp-tab").unwrap(), nav);
    assert!(w.debug_bounds("session-frame-6").unwrap().left() > before.left());
    w.simulate_resize(size(px(853.), px(510.)));
    w.run_until_parked();
    check(w, "session-frame-6");
    click(w, "jump-tabs");
    w.simulate_input("first");
    w.run_until_parked();
    w.simulate_keystrokes("enter");
    w.run_until_parked();
    check(w, "session-frame-0");
    w.update(|_, cx| {
        let s = ws.read(cx);
        assert_eq!(s.current_tab(), Tab::Session(s.tabs[0].1.entity_id()));
    });
    w.simulate_resize(size(px(2000.), px(700.)));
    w.run_until_parked();
    assert_eq!(w.debug_bounds("vault-tab").unwrap().size.width, px(80.));
    click(w, "new-tab");
    check(w, "new-page-0");
}

#[gpui::test]
fn recent_rows_show_saved_targets_and_recheck_before_connecting(cx: &mut TestAppContext) {
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mut profile = HostProfile {
        label: "Loopback QA".into(),
        group: "Lab".into(),
        agent_forwarding: false,
        host_chain: Vec::new(),
        ssh_theme: None,
        backspace: Default::default(),
        telnet: None,
        target: SshTarget {
            username: "qa".into(),
            auth: Authentication::Password,
            endpoint: Endpoint {
                address: "127.0.0.1".into(),
                port: listener.local_addr().unwrap().port(),
            },
        },
    };
    let id = vault.save(None, &profile).unwrap();
    vault.record_connection(id).unwrap();
    vault.mark_ubuntu(id).unwrap();
    let (ws, w, _runtime) = setup(cx, vault.clone());
    click(w, "new-tab");
    let recent = w.debug_bounds("recent-host-0").unwrap();
    assert_eq!(recent.size.height, px(42.));
    assert_eq!(recent.size.width, px(690.));
    w.update(|_, cx| {
        let l = &ws.read(cx).launcher;
        assert_eq!(l.destinations[0].path, "Personal / Lab");
        assert!(l.destinations[0].ubuntu);
    });
    click(w, "new-tab-search");
    w.simulate_input("127.0.");
    w.run_until_parked();
    w.update(|_, cx| assert!(ws.read(cx).launcher.choices[0].target == Target::Host(id)));
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    profile.target.username = "changed".into();
    vault.save(Some(id), &profile).unwrap();
    click(w, "recent-host-0");
    w.update(|_, cx| {
        let ws = ws.read(cx);
        assert!(ws.launcher.error.is_some());
        assert!(ws.tabs.is_empty());
    });
    click(w, "recent-host-0");
    w.update(|_, cx| {
        let ws = ws.read(cx);
        assert_eq!(ws.tabs.len(), 1);
        assert!(ws.launcher.pages.is_empty());
        assert_eq!(
            ws.session_sources.get(&ws.tabs[0].1.entity_id()),
            Some(&SavedSession::Host(id))
        );
    });
}
