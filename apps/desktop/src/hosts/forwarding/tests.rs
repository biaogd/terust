use super::{Endpoint, ForwardTarget, ForwardingPage, HostId, HostsPage, SshClient, Step, Vault};
use gpui::{AppContext, Entity, Focusable, Modifiers, TestAppContext, VisualTestContext, px, size};
use std::time::Duration;

fn setup(
    cx: &mut TestAppContext,
) -> (
    Vault,
    tokio::runtime::Runtime,
    Entity<ForwardingPage>,
    &mut VisualTestContext,
) {
    use crate::workspace::Workspace;
    use gpui_component::Root;
    use std::sync::Arc;
    use terust_model::{Authentication, HostProfile, SshTarget};

    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let profile = HostProfile {
        label: "Forwarding test host".into(),
        target: SshTarget {
            endpoint: Endpoint {
                address: "127.0.0.1".into(),
                port: 2222,
            },
            username: "lab".into(),
            auth: Authentication::Password,
        },
        group: String::new(),
        agent_forwarding: false,
        host_chain: Vec::new(),
        ssh_theme: None,
        telnet: None,
        backspace: Default::default(),
    };
    let host = vault.save(None, &profile).unwrap();
    assert_eq!(host, terust_model::HostId(1));
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let ssh = SshClient::new(runtime.handle().clone(), Arc::new(vault.clone()));
    cx.update(gpui_component::init);
    let mut forwarding = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let hosts =
            cx.new(|cx| HostsPage::new(vault.clone(), vault.hosts().unwrap(), vec![], w, cx));
        let workspace = cx.new(|cx| Workspace::new(hosts.clone(), ssh, w, cx));
        forwarding = hosts.read(cx).forwarding.clone();
        Root::new(workspace, w, cx)
    });
    let forwarding = forwarding.unwrap();
    w.simulate_resize(size(px(1280.), px(800.)));

    click(w, "port-forwarding");
    (vault, runtime, forwarding, w)
}

fn click(w: &mut VisualTestContext, selector: &'static str) {
    let point = w
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"))
        .center();
    w.simulate_click(point, Modifiers::default());
    w.run_until_parked();
}

#[gpui::test]
fn drawer_geometry_and_host_picker_navigation(cx: &mut TestAppContext) {
    let (vault, _runtime, forwarding, w) = setup(cx);
    let mut profile = vault.hosts().unwrap()[0].profile.clone();
    profile.label = "Grouped".into();
    profile.group = "Sandbox".into();
    profile.target.endpoint.address = "127.0.0.2".into();
    let grouped = vault
        .save_host_edit(None, &profile, false, None, None, Some(&["lab".to_owned()]))
        .unwrap();
    click(w, "new-forward");
    w.simulate_input("Kept");
    click(w, "forward-port");
    w.simulate_input("41001");
    for width in [960., 1280.] {
        w.simulate_resize(size(px(width), px(800.)));
        w.run_until_parked();
        let label = w.debug_bounds("forward-label").unwrap();
        let port = w.debug_bounds("forward-port").unwrap();
        assert_eq!(label.left() - port.left(), px(36.));
        assert_eq!(label.right(), port.right());
        assert_eq!(label.size.height, px(36.));
        assert_eq!(label.size.width, px(243.));
        let field = w.debug_bounds("forward-host-placeholder").unwrap();
        let link = w.debug_bounds("forward-host-link").unwrap();
        assert_eq!(link.left() - field.right(), px(10.));
        assert_eq!(link.right(), port.right());
        assert_eq!(
            w.debug_bounds("forward-diagram").unwrap().size.height,
            px(190.)
        );
    }
    click(w, "forward-host-link");
    let pane = w.debug_bounds("forward-host-picker").unwrap();
    assert_eq!(pane.right(), px(1280.));
    assert_eq!(pane.size.width, px(340.));
    click(w, "forward-group-0");
    w.update(|_, cx| {
        assert_eq!(
            forwarding
                .read(cx)
                .picker
                .as_ref()
                .unwrap()
                .group
                .as_deref(),
            Some("Sandbox")
        )
    });
    click(w, "forward-cancel-picker");
    click(w, "forward-cancel-picker");
    w.update(|_, cx| {
        let page = forwarding.read(cx);
        assert!(page.picker.is_none());
        assert!(page.draft.as_ref().unwrap().host.is_none());
    });
    click(w, "forward-host-placeholder");
    w.simulate_input("127.0.0.2");
    click(w, "forward-host-2");
    w.update(|_, cx| {
        let page = forwarding.read(cx);
        assert!(page.picker.is_none());
        let d = page.draft.as_ref().unwrap();
        assert_eq!(d.label.read(cx).value().as_str(), "Kept");
        assert_eq!(d.port.read(cx).value().as_str(), "41001");
        assert_eq!(d.host, Some(grouped));
    });
}

#[gpui::test]
fn picker_sort_and_tag_filters_are_independent_of_rule_search(cx: &mut TestAppContext) {
    let (vault, _runtime, forwarding, w) = setup(cx);
    let mut profile = vault.hosts().unwrap()[0].profile.clone();
    profile.label = "Zulu".into();
    vault
        .save_host_edit(None, &profile, false, None, None, Some(&["lab".to_owned()]))
        .unwrap();
    click(w, "forward-search");
    w.simulate_input("separate");
    click(w, "new-forward");
    click(w, "forward-host");
    let above = |w: &mut VisualTestContext| {
        w.debug_bounds("forward-host-1").unwrap().top()
            < w.debug_bounds("forward-host-2").unwrap().top()
    };
    assert!(!above(w));
    click(w, "forward-host-sort");
    click(w, "forward-az");
    assert!(above(w));
    let first = w.debug_bounds("forward-host-1").unwrap().top();
    click(w, "forward-host-filter");
    click(w, "forward-tag-0");
    assert_eq!(first, w.debug_bounds("forward-host-2").unwrap().top());
    click(w, "forward-host-2");
    w.update(|_, cx| {
        let p = forwarding.read(cx);
        assert_eq!(p.search.read(cx).value().as_str(), "separate");
        assert_eq!(p.sort, super::Sort::Newest);
        assert_eq!(p.draft.as_ref().unwrap().host, Some(HostId(2)));
    });
}

#[gpui::test]
fn create_host_from_picker_returns_to_the_rule_without_connecting(cx: &mut TestAppContext) {
    let (vault, _runtime, forwarding, w) = setup(cx);
    click(w, "new-forward");
    click(w, "forward-host");
    click(w, "forward-new-host");
    let save = w.debug_bounds("editor-connect").unwrap();
    assert_eq!(
        save.center().y,
        w.debug_bounds("close-editor").unwrap().center().y
    );
    click(w, "editor-connect");
    assert!(w.debug_bounds("editor").is_some());
    w.simulate_input("127.0.0.3");
    click(w, "close-editor");
    assert_eq!(vault.hosts().unwrap().len(), 1);
    click(w, "forward-new-host");
    w.simulate_input("127.0.0.2");
    click(w, "editor-connect");
    let hosts = vault.hosts().unwrap();
    assert_eq!(hosts.len(), 2);
    w.update(|_, cx| {
        let page = forwarding.read(cx);
        assert!(page.picker.is_none());
        assert_eq!(page.draft.as_ref().unwrap().host, Some(HostId(2)));
        assert!(page.login.is_none());
    });
}

#[gpui::test]
fn local_autosave_edit_discard_and_reopen(cx: &mut TestAppContext) {
    let (vault, _runtime, forwarding, w) = setup(cx);
    click(w, "new-forward");
    w.update(|w, cx| {
        let d = forwarding.read(cx).draft.as_ref().unwrap();
        assert!(d.label.focus_handle(cx).is_focused(w));
        assert!(d.label.read(cx).value().is_empty());
        assert!(d.bind.read(cx).value().is_empty());
    });
    w.simulate_input("Database");
    click(w, "forward-port");
    w.simulate_input("99999");
    w.update(|_, cx| {
        assert_eq!(
            forwarding
                .read(cx)
                .draft
                .as_ref()
                .unwrap()
                .port
                .read(cx)
                .value()
                .as_str(),
            "9999"
        )
    });
    w.simulate_keystrokes("secondary-a");
    w.simulate_input("15432");
    click(w, "forward-host");
    let compact_width = w.debug_bounds("forward-host-search").unwrap().size.width;
    w.simulate_input("127.0.0.1");
    w.run_until_parked();
    w.update(|w, cx| {
        let picker = forwarding.read(cx).picker.as_ref().unwrap();
        assert!(picker.search.focus_handle(cx).is_focused(w));
        assert_eq!(picker.search.read(cx).value().as_str(), "127.0.0.1");
    });
    assert!(w.debug_bounds("forward-host-search").unwrap().size.width > compact_width + px(70.));
    click(w, "forward-host-1");
    let remove = w.debug_bounds("forward-clear-host").unwrap();
    assert_eq!(
        remove.right(),
        w.debug_bounds("forward-port").unwrap().right()
    );
    assert!(remove.size.width > px(65.));
    click(w, "forward-destination");
    w.simulate_input("db.test");
    click(w, "forward-destination-port");
    w.simulate_input("5432");
    w.executor().advance_clock(Duration::from_secs(1));
    w.run_until_parked();
    let saved = vault.local_forwards().unwrap().remove(0);
    assert!(w.debug_bounds("forward-saved").is_some());
    assert!(w.debug_bounds("forward-Local").is_some());
    let new_label_top = w.debug_bounds("forward-label").unwrap().top();
    assert_eq!(saved.profile.label, "Database");
    assert_eq!(saved.profile.host, Some(HostId(1)));
    assert_eq!(saved.profile.bind, "127.0.0.1:15432".parse().unwrap());
    assert_eq!(saved.profile.destination.address, "db.test");
    assert_eq!(saved.profile.destination.port, 5432);
    click(w, "all-hosts");
    click(w, "port-forwarding");
    click(w, "forward-1");
    w.simulate_keystrokes("e");
    assert_eq!(
        new_label_top - w.debug_bounds("forward-label").unwrap().top(),
        px(36.)
    );
    w.update(|_, cx| assert!(!forwarding.read(cx).draft.as_ref().unwrap().creating));
    click(w, "forward-clear-host");
    click(w, "all-hosts");
    click(w, "dismiss-confirmation");
    w.simulate_keystrokes("escape");
    click(w, "accept-confirmation");
    w.update(|_, cx| assert!(forwarding.read(cx).draft.is_none()));
    assert_eq!(vault.local_forwards().unwrap(), [saved]);
}

#[gpui::test]
fn dynamic_wizard_and_rule_menu(cx: &mut TestAppContext) {
    let (vault, _runtime, forwarding, w) = setup(cx);
    click(w, "forward-types");
    click(w, "add-dynamic");
    click(w, "forward-wizard");
    click(w, "forward-next");
    w.update(|w, cx| {
        let d = forwarding.read(cx).draft.as_ref().unwrap();
        assert_eq!(d.step, Step::Port);
        assert!(d.port.focus_handle(cx).is_focused(w));
        assert!(!d.can_advance(cx));
    });
    w.simulate_input("1080");
    click(w, "forward-next");
    click(w, "forward-back");
    click(w, "forward-next");
    click(w, "forward-host");
    click(w, "forward-host-1");
    assert!(vault.forwards().unwrap().is_empty());
    w.simulate_input("Proxy");
    click(w, "forward-next");
    let saved = vault.forwards().unwrap().remove(0);
    assert_eq!(saved.profile.target, ForwardTarget::Dynamic);
    assert_eq!(saved.profile.label, "Proxy");
    assert_eq!(saved.profile.bind.port(), 1080);
    click(w, "forward-more");
    click(w, "forward-duplicate");
    assert_eq!(vault.forwards().unwrap()[0].profile.label, "Proxy copy");
    click(w, "forward-layout");
    click(w, "forward-sort");
    click(w, "forward-oldest");
    assert!(
        w.debug_bounds("forward-1").unwrap().top() < w.debug_bounds("forward-2").unwrap().top()
    );
    click(w, "forward-2");
    click(w, "forward-action-2");
    click(w, "forward-more");
    click(w, "forward-remove");
    click(w, "accept-confirmation");
    assert_eq!(vault.forwards().unwrap(), [saved]);
    click(w, "forward-search");
    w.simulate_input("missing");
    assert!(w.debug_bounds("forward-no-results").is_some());
}

#[gpui::test]
fn starts_with_username_prompt_and_does_not_overwrite_changed_host(cx: &mut TestAppContext) {
    let (vault, _runtime, forwarding, w) = setup(cx);
    let mut host = vault.hosts().unwrap().remove(0);
    host.profile.target.username.clear();
    vault.save(Some(host.id), &host.profile).unwrap();
    vault
        .save_forward(
            None,
            &super::ForwardProfile {
                host: Some(host.id),
                label: "proxy".into(),
                bind: "127.0.0.1:45124".parse().unwrap(),
                target: ForwardTarget::Dynamic,
            },
        )
        .unwrap();
    click(w, "port-forwarding");
    click(w, "forward-1");
    click(w, "forward-action-1");
    click(w, "forward-more");
    click(w, "forward-connect");
    let drawer = w.debug_bounds("forward-login").unwrap();
    assert_eq!(drawer.size.width, px(340.));
    assert!(w.debug_bounds("forward-1").unwrap().right() <= drawer.left());
    click(w, "save-forward-username");
    w.update(|_, cx| assert!(forwarding.read(cx).username.is_some()));
    w.simulate_input("test-only");
    w.run_until_parked();
    w.update(|_, cx| {
        let input = &forwarding.read(cx).username.as_ref().unwrap().3;
        assert_eq!(input.read(cx).value().as_str(), "test-only");
    });
    let original = host.profile.target.clone();
    vault
        .save_prompted_username(host.id, &original, "another-user")
        .unwrap();
    click(w, "save-forward-username");
    w.update(|_, cx| assert!(forwarding.read(cx).error.is_some()));
    click(w, "forward-login-close");
    assert_eq!(
        vault.hosts().unwrap()[0].profile.target.username,
        "another-user"
    );
    w.update(|_, cx| assert!(forwarding.read(cx).login.is_none()));
}

#[gpui::test]
fn local_wizard_port_enter_and_escape_leave_no_rule(cx: &mut TestAppContext) {
    let (vault, _runtime, forwarding, w) = setup(cx);
    click(w, "new-forward");
    click(w, "forward-wizard");
    w.simulate_keystrokes("enter");
    w.simulate_input("45128");
    w.simulate_keystrokes("enter");
    w.update(|_, cx| {
        let d = forwarding.read(cx).draft.as_ref().unwrap();
        assert_eq!(d.step, Step::Host);
        assert!(d.bind.read(cx).value().is_empty());
    });
    w.simulate_keystrokes("escape");
    w.update(|_, cx| assert!(forwarding.read(cx).draft.is_none()));
    assert!(vault.forwards().unwrap().is_empty());
}

#[gpui::test]
fn remote_host_first_and_optional_label(cx: &mut TestAppContext) {
    let (vault, _runtime, forwarding, w) = setup(cx);
    click(w, "new-forward");
    click(w, "forward-Remote");
    click(w, "forward-wizard");
    click(w, "forward-next");
    click(w, "forward-host");
    click(w, "forward-host-1");
    w.update(|_, cx| {
        let d = forwarding.read(cx).draft.as_ref().unwrap();
        assert_eq!(d.step, Step::Port);
        assert_eq!(d.bind.read(cx).value().as_str(), "127.0.0.1");
    });
    w.simulate_input("45125");
    click(w, "forward-next");
    w.simulate_input("127.0.0.1");
    click(w, "forward-destination-port");
    w.simulate_input("45126");
    click(w, "forward-next");
    click(w, "forward-next");
    let rule = vault.forwards().unwrap().remove(0);
    assert!(rule.profile.label.is_empty());
    assert_eq!(rule.profile.bind.port(), 45125);
    assert_eq!(
        rule.profile.target,
        ForwardTarget::Remote(Endpoint {
            address: "127.0.0.1".into(),
            port: 45126
        })
    );
    click(w, "close-forward");
    click(w, "new-forward");
    click(w, "forward-skip");
    w.update(|_, cx| {
        let d = forwarding.read(cx).draft.as_ref().unwrap();
        assert_eq!(d.label.read(cx).value().as_str(), "Local Rule");
        assert_eq!(d.bind.read(cx).value().as_str(), "127.0.0.1");
    });
}
