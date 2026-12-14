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
    w.simulate_keystrokes("secondary-4");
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
fn new_tab_navigation_survives_overflow_and_sftp(cx: &mut TestAppContext) {
    let (ws, w, _runtime) = setup(cx, Vault::open(std::path::Path::new(":memory:")).unwrap());
    w.simulate_resize(size(px(740.), px(510.)));
    for dark in [true, false] {
        w.update(|_, cx| crate::theme::apply(dark, cx));
        for _ in 0..4 {
            click(w, "new-tab");
        }
        let search = w.debug_bounds("new-tab-search").unwrap();
        let plus = w.debug_bounds("new-tab").unwrap();
        assert!(search.left() >= px(10.) && search.right() <= px(730.));
        assert!(plus.right() <= px(740.));
    }
    w.simulate_keystrokes("secondary-2");
    w.run_until_parked();
    w.update(|_, cx| assert_eq!(ws.read(cx).current_tab(), Tab::Sftp));
    w.simulate_keystrokes(native_key("cmd-w", "ctrl-shift-w"));
    w.run_until_parked();
    w.update(|_, cx| assert_eq!(ws.read(cx).current_tab(), Tab::New(7)));
    w.simulate_keystrokes("secondary-3");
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
fn recent_rows_show_saved_targets_and_recheck_before_connecting(cx: &mut TestAppContext) {
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mut profile = HostProfile {
        label: "Loopback QA".into(),
        group: "Lab".into(),
        agent_forwarding: false,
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
