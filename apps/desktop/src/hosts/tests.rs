use super::{HostsPage, OpenSession};
use gpui::{AppContext, Focusable, Modifiers, TestAppContext, VisualTestContext};
use gpui_component::Root;
use terust_model::{Authentication, Endpoint, HostProfile, SshTarget};
use terust_vault::Vault;

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing control {selector}"));
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.run_until_parked();
}

fn right_click(cx: &mut VisualTestContext, selector: &'static str) {
    use gpui::{MouseButton, MouseDownEvent, MouseUpEvent};
    let position = cx.debug_bounds(selector).unwrap().center();
    cx.simulate_event(MouseDownEvent {
        position,
        button: MouseButton::Right,
        modifiers: Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    });
    cx.simulate_event(MouseUpEvent {
        position,
        button: MouseButton::Right,
        modifiers: Modifiers::default(),
        click_count: 1,
    });
}

struct TitleProbe(
    terust_model::HostId,
    std::cell::RefCell<Option<gpui::TextLayout>>,
);
impl gpui::Global for TitleProbe {}

pub(super) fn observe_title(
    id: terust_model::HostId,
    title: String,
    cx: &gpui::App,
) -> gpui::StyledText {
    let text = gpui::StyledText::new(title);
    if let Some(probe) = cx.try_global::<TitleProbe>()
        && probe.0 == id
    {
        probe.1.replace(Some(text.layout().clone()));
    }
    text
}

#[gpui::test]
fn host_card_resize_keeps_the_full_text_run(cx: &mut TestAppContext) {
    use gpui::{px, size};
    use std::sync::Arc;
    const LABEL: &str = "qa-cluster-online1";
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let profile = HostProfile {
        label: LABEL.into(),
        group: "Lab".into(),
        agent_forwarding: false,
        host_chain: Vec::new(),
        ssh_theme: None,
        backspace: Default::default(),
        telnet: None,
        target: SshTarget {
            endpoint: Endpoint {
                address: "example.test".into(),
                port: 22,
            },
            username: "ops".into(),
            auth: Authentication::Password,
        },
    };
    let id = vault.save(None, &profile).unwrap();
    for _ in 0..4 {
        vault.duplicate_host(id).unwrap();
    }
    cx.update(gpui_component::init);
    cx.update(|cx| cx.set_global(TitleProbe(id, Default::default())));
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let ssh = terust_ssh::SshClient::new(runtime.handle().clone(), Arc::new(vault.clone()));
    // The workspace performs an extra narrow layout pass that HostsPage alone skips.
    let mut page = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let hosts =
            cx.new(|cx| HostsPage::new(vault.clone(), vault.hosts().unwrap(), vec![], w, cx));
        page = Some(hosts.clone());
        let workspace = cx.new(|cx| crate::workspace::Workspace::new(hosts, ssh, w, cx));
        Root::new(workspace, w, cx)
    });
    let resize = |w: &mut VisualTestContext, width, fits| {
        w.simulate_resize(size(px(width), px(700.)));
        w.run_until_parked();
        w.update(|win, cx| {
            let probe = cx.global::<TitleProbe>().1.borrow();
            let layout = probe.as_ref().unwrap();
            if fits {
                assert_eq!(layout.wrapped_text(), LABEL);
                // GPUI's mock shaper ignores run lengths. Check the cached layout
                // against a full run, since the source string can still be intact.
                let line = layout.line_layout_for_index(0).unwrap();
                let run = win.text_style().to_run(LABEL.len());
                let full = win
                    .text_system()
                    .shape_text(
                        LABEL.into(),
                        line.font_size(),
                        &[run],
                        line.wrap_width,
                        Some(1),
                    )
                    .unwrap();
                assert!(
                    Arc::ptr_eq(&line.unwrapped_layout, &full[0].unwrapped_layout),
                    "short text run at window width {width}, label width {:?}",
                    line.wrap_width
                );
                assert!(line.unwrapped_layout.width <= layout.bounds().size.width);
            } else {
                assert!(layout.text().ends_with('…'));
            }
        });
    };
    for width in [900., 1280., 1394., 720., 1264.] {
        resize(w, width, true);
    }
    click(w, "new");
    resize(w, 720., false);
    resize(w, 1280., true);
    click(w, "close-editor");
    let page = page.unwrap();
    for list in [true, false] {
        w.update(|_, cx| {
            page.update(cx, |p, cx| {
                p.list = list;
                cx.notify();
            })
        });
        resize(w, 1280., true);
    }
}

#[gpui::test]
fn split_add_control_keeps_new_host_separate_from_group_and_import(cx: &mut TestAppContext) {
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    cx.update(gpui_component::init);
    let mut hosts_page = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let page = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        hosts_page = Some(page.clone());
        Root::new(page, w, cx)
    });
    let page = hosts_page.unwrap();
    w.simulate_resize(gpui::size(gpui::px(1000.), gpui::px(700.)));
    let new_host = w.debug_bounds("new").unwrap();
    let arrow = w.debug_bounds("create-menu").unwrap();
    assert!(arrow.left() - new_host.right() <= gpui::px(2.));
    assert_eq!(new_host.center().y, arrow.center().y);

    click(w, "create-menu");
    click(w, "new-group");
    w.simulate_input("Test Group");
    click(w, "close-group");
    assert_eq!(vault.groups().unwrap(), ["Test Group"]);
    assert!(vault.hosts().unwrap().is_empty());

    click(w, "create-menu");
    click(w, "hosts-import-entry");
    w.update(|_, cx| assert!(page.read(cx).host_import.is_some()));
    click(w, "close-import");
    click(w, "new");
    w.update(|_, cx| assert!(page.read(cx).editor.is_some()));
}

#[gpui::test]
fn new_host_preview_autosaves_and_keeps_the_original_in_the_drawer(cx: &mut TestAppContext) {
    use gpui::{px, size};
    use std::time::Duration;
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    cx.update(gpui_component::init);
    cx.update(super::init);
    let mut page = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let view = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        page = Some(view.clone());
        Root::new(view, w, cx)
    });
    let page = page.unwrap();
    w.simulate_resize(size(px(1280.), px(750.)));
    click(w, "search");
    w.simulate_input("unmatched");
    click(w, "new");
    let draft = w.debug_bounds("host-draft").unwrap();
    assert_eq!(draft.size, size(px(350.), px(60.)));
    assert_eq!(
        draft.top() - w.debug_bounds("results").unwrap().top(),
        px(53.)
    );
    for name in ["host-label", "host-tags", "host-backspace"] {
        assert_eq!(
            w.debug_bounds(name).unwrap().size,
            size(px(269.), px(36.)),
            "{name}"
        );
    }
    assert_eq!(
        w.debug_bounds("host-label").unwrap().right()
            - w.debug_bounds("host-backspace-value").unwrap().right(),
        px(10.)
    );
    assert_eq!(
        w.debug_bounds("host-port").unwrap().size,
        size(px(78.), px(28.))
    );
    click(w, "host-label");
    w.simulate_input("Draft only");
    w.executor().advance_clock(Duration::from_secs(1));
    w.run_until_parked();
    click(w, "host-editor-more");
    w.simulate_keystrokes("escape");
    w.update(|_, cx| assert!(page.read(cx).editor.is_none()));
    assert!(vault.hosts().unwrap().is_empty());

    click(w, "new");
    w.simulate_input("qa.example.test");
    w.executor().advance_clock(Duration::from_secs(1));
    w.run_until_parked();
    let original = vault.hosts().unwrap()[0].id;
    assert_eq!(w.debug_bounds("host-1").unwrap(), draft);
    w.update(|w, cx| {
        let editor = page.read(cx).editor.as_ref().unwrap();
        assert_eq!(editor.id, Some(original));
        assert!(editor.address.focus_handle(cx).is_focused(w));
    });
    click(w, "host-label");
    w.simulate_input("Review");
    click(w, "host-editor-more");
    click(w, "host-menu-Add Telnet");
    let saved = vault.hosts().unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].profile.telnet.as_ref().unwrap().port, 23);
    click(w, "host-editor-more");
    click(w, "host-menu-Duplicate");
    let copies = vault.hosts().unwrap();
    assert_eq!(copies.len(), 2);
    assert!(copies.iter().any(|h| h.profile.label == "Review copy"));
    click(w, "host-editor-more");
    click(w, "host-menu-Remove");
    w.update(|_, cx| assert!(page.read(cx).dialog.is_some()));
    w.simulate_keystrokes("escape");
    w.update(|_, cx| {
        let page = page.read(cx);
        assert!(page.dialog.is_none());
        assert_eq!(page.editor.as_ref().unwrap().id, Some(original));
    });
    click(w, "host-editor-more");
    click(w, "host-menu-Remove");
    click(w, "accept-confirmation");
    w.update(|_, cx| {
        let page = page.read(cx);
        assert!(page.editor.is_none());
        assert_eq!(page.search.read(cx).value(), "unmatched");
    });
    assert_eq!(vault.hosts().unwrap()[0].profile.label, "Review copy");
}

#[gpui::test]
fn bulk_ssh_uses_selection_in_display_order(cx: &mut TestAppContext) {
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let opened = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    cx.update(gpui_component::init);
    let (_, w) = cx.add_window_view(|w, cx| {
        let page = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        let opened = opened.clone();
        cx.subscribe(&page, move |_, _, action, _| {
            if let OpenSession::Ssh(_, _, Some(id)) = action {
                opened.borrow_mut().push(id.0);
            }
        })
        .detach();
        Root::new(page, w, cx)
    });
    w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(900.)));
    for address in ["a.invalid", "b.invalid", "c.invalid"] {
        click(w, "new");
        w.simulate_input(address);
        click(w, "close-editor");
    }
    click(w, "host-3");
    w.simulate_keystrokes("shift-right enter");
    assert_eq!(*opened.borrow(), [3, 2]);
    right_click(w, "host-2");
    click(w, "host-menu-Quick Connect");
    assert_eq!(*opened.borrow(), [3, 2, 3, 2]);
}

#[gpui::test]
fn ssh_host_options_save_cancel_reopen_and_clear(cx: &mut TestAppContext) {
    use terust_model::{HostId, ProxyKind};
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    vault.save_snippet(None, "Welcome", "echo hello").unwrap();
    cx.update(gpui_component::init);
    let mut owner = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let page = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        owner = Some(page.clone());
        Root::new(page, w, cx)
    });
    let owner = owner.unwrap();
    w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(1650.)));
    click(w, "new");
    w.simulate_input("ssh.invalid");
    w.run_until_parked();
    click(w, "Startup snippet");
    w.update(|w, cx| {
        let editor = owner.read(cx).editor.as_ref().unwrap();
        let Some(super::options::Draft::Startup(query, _)) = &editor.option_draft else {
            panic!("missing startup selector")
        };
        assert!(query.focus_handle(cx).is_focused(w));
    });
    w.simulate_input("none");
    w.run_until_parked();
    assert!(w.debug_bounds("startup-empty").is_some());
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    click(w, "Startup snippet");
    w.simulate_input("wel");
    w.run_until_parked();
    click(w, "startup-0");
    click(w, "Proxy");
    click(w, "option-save");
    click(w, "proxy-host");
    w.simulate_input("proxy.invalid");
    w.run_until_parked();
    click(w, "option-save");
    click(w, "Environment Variable");
    click(w, "add-variable");
    click(w, "var-name-0");
    w.simulate_input("LC_TEST");
    click(w, "var-value-0");
    w.simulate_input("value");
    w.run_until_parked();
    click(w, "option-save");
    click(w, "close-editor");
    let saved = || vault.login(HostId(1)).unwrap().credentials.options;
    let options = saved();
    assert_eq!(options.startup.as_ref().unwrap().script, "echo hello");
    let proxy = options.proxy.as_ref().unwrap();
    assert_eq!(proxy.kind, ProxyKind::Http);
    assert_eq!(proxy.endpoint.to_string(), "proxy.invalid:3128");
    assert_eq!(options.environment, [("LC_TEST".into(), "value".into())]);
    click(w, "host-1");
    w.simulate_keystrokes("e");
    w.run_until_parked();
    click(w, "Environment Variable");
    click(w, "remove-var-0");
    click(w, "option-back");
    assert!(saved() == options);
    click(w, "Environment Variable");
    click(w, "remove-var-0");
    click(w, "option-save");
    click(w, "Proxy");
    click(w, "proxy-clear");
    click(w, "Startup snippet");
    click(w, "startup-clear");
    click(w, "close-editor");
    assert!(saved() == Default::default());
}

#[gpui::test]
fn bulk_duplicate_copies_the_selection_atomically(cx: &mut TestAppContext) {
    use terust_model::HostId;
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    cx.update(gpui_component::init);
    let (_, w) = cx.add_window_view(|w, cx| {
        let view = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        Root::new(view, w, cx)
    });
    w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(800.)));
    click(w, "new");
    w.simulate_input("bulk.test");
    click(w, "close-editor");
    assert!(vault.duplicate_hosts(&[HostId(1), HostId(999)]).is_err());
    assert_eq!(vault.hosts().unwrap().len(), 1);
    right_click(w, "host-1");
    click(w, "host-menu-Duplicate");
    click(w, "host-2");
    w.simulate_keystrokes("shift-right");
    right_click(w, "host-2");
    click(w, "host-menu-Duplicate");
    let mut hosts = vault.hosts().unwrap();
    hosts.sort_by_key(|host| host.id.0);
    assert_eq!(hosts.len(), 4);
    assert_eq!(hosts[2].profile.label, "bulk.test copy 2");
    assert_eq!(hosts[3].profile.label, "bulk.test copy 3");
    assert!(w.debug_bounds("host-4").unwrap().left() < w.debug_bounds("host-3").unwrap().left());
}

#[gpui::test]
fn tag_filter_intersects_host_search_and_persists_after_dismissal(cx: &mut TestAppContext) {
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    cx.update(gpui_component::init);
    let mut hosts_page = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let page = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        hosts_page = Some(page.clone());
        Root::new(page, w, cx)
    });
    let page = hosts_page.unwrap();
    w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(1350.)));
    click(w, "new");
    w.simulate_input("tagged.test");
    click(w, "host-tags");
    w.simulate_input("Synthetic QA");
    click(w, "create-tag");
    w.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    w.run_until_parked();
    click(w, "remove-tag-0");
    assert!(vault.host_tags().unwrap().is_empty());
    assert_eq!(vault.tags().unwrap(), ["Synthetic QA"]);
    click(w, "host-tags");
    w.simulate_input("Synthetic QA");
    w.simulate_keystrokes("enter");
    assert_eq!(
        vault.host_tags().unwrap()[&terust_model::HostId(1)],
        ["Synthetic QA"]
    );
    click(w, "close-editor");
    assert_eq!(
        vault.host_tags().unwrap()[&terust_model::HostId(1)],
        ["Synthetic QA"]
    );
    click(w, "new");
    w.simulate_input("untagged.test");
    click(w, "close-editor");
    click(w, "filter-tags");
    click(w, "tag-search");
    w.simulate_input("synthetic");
    click(w, "filter-tag-Synthetic QA");
    w.update(|_, cx| assert!(!page.read(cx).tags.matches(terust_model::HostId(2))));
    assert!(w.debug_bounds("tag-search").is_some());
    w.simulate_keystrokes("escape");
    assert!(w.debug_bounds("host-1").is_some());
    w.update(|_, cx| {
        let page = page.read(cx);
        assert!(!page.tags.open);
        assert_eq!(page.visible_hosts("").count(), 1);
    });
    click(w, "search");
    w.simulate_input("untagged");
    assert!(w.debug_bounds("no-results").is_some());
    click(w, "filter-tags");
    click(w, "clear-tags");
    w.simulate_keystrokes("escape");
    w.update(|_, cx| {
        let page = page.read(cx);
        let visible: Vec<_> = page
            .visible_hosts("untagged")
            .map(|host| host.id.0)
            .collect();
        assert_eq!(visible, [2]);
    });
}

#[gpui::test]
fn keychain_import_can_be_cancelled_and_the_saved_key_can_be_bound(cx: &mut TestAppContext) {
    use gpui::ClipboardItem;
    use russh::keys::{Algorithm, PrivateKey};

    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519)
        .unwrap()
        .encrypt(&mut rand::rng(), "test private key")
        .unwrap()
        .to_openssh(Default::default())
        .unwrap();
    cx.update(gpui_component::init);
    let mut hosts_page = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let page = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        hosts_page = Some(page.clone());
        Root::new(page, w, cx)
    });
    let page = hosts_page.unwrap();
    w.simulate_resize(gpui::size(gpui::px(1150.), gpui::px(720.)));
    click(w, "keychain");
    w.update(|_, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string("invalid key fixture".into()))
    });
    click(w, "new-key");
    let label = w.debug_bounds("key-label").unwrap();
    let private = w.debug_bounds("key-private-input").unwrap();
    let public = w.debug_bounds("key-public-preview").unwrap();
    let cert = w.debug_bounds("key-certificate-input").unwrap();
    let drop = w.debug_bounds("key-file-drop").unwrap();
    let choose = w.debug_bounds("choose-key-file").unwrap();
    assert!(w.debug_bounds("new-key-draft-card").is_some());
    assert!(w.debug_bounds("key-passphrase-input").is_none());
    assert_eq!(label.origin.x, private.origin.x);
    assert_eq!(private.size.width, public.size.width);
    assert_eq!(public.size.width, cert.size.width);
    assert!(label.bottom() < private.top() && private.bottom() < public.top());
    assert!(public.bottom() < cert.top() && cert.bottom() < drop.top());
    assert!(drop.bottom() < choose.top());
    w.simulate_keystrokes("secondary-v");
    w.run_until_parked();
    assert!(w.debug_bounds("key-private-error").is_some());
    assert!(vault.keys().unwrap().is_empty());
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    assert!(w.update(|_, cx| page.read(cx).key_draft.is_none()));

    w.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string(key.to_string())));
    click(w, "new-key");
    w.simulate_keystrokes("secondary-v");
    w.run_until_parked();
    assert!(w.update(|_, cx| {
        matches!(
            &page.read(cx).key_draft,
            Some(super::keychain::KeyDraft::Form(form)) if form.private_error.is_none()
        )
    }));
    assert!(w.debug_bounds("key-passphrase-input").is_some());
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    assert!(vault.keys().unwrap().is_empty());

    click(w, "new-key");
    w.simulate_keystrokes("secondary-v");
    w.run_until_parked();
    click(w, "key-label");
    w.simulate_input("Shared key");
    click(w, "key-certificate-input");
    w.simulate_input("ssh-ed25519-cert-v01@openssh.com AAAA");
    click(w, "close-key-drawer");
    let keys = vault.keys().unwrap();
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0].label, "Shared key");
    assert_eq!(
        vault.key_details(keys[0].id).unwrap().certificate,
        "ssh-ed25519-cert-v01@openssh.com AAAA"
    );
    click(w, "saved-key-1");
    w.simulate_keystrokes("e");
    w.run_until_parked();
    click(w, "key-more-menu");
    click(w, "menu-copy-public-key");
    let copied = w.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap());
    let public = russh::keys::PublicKey::from_openssh(&copied).unwrap();
    assert_eq!(
        public.key_data(),
        PrivateKey::from_openssh(&*key)
            .unwrap()
            .public_key()
            .key_data()
    );

    w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(1350.)));
    click(w, "all-hosts");
    assert!(vault.key_details(keys[0].id).unwrap().public_key.is_empty());
    click(w, "new");
    w.simulate_input("127.0.0.1");
    click(w, "add-credential");
    w.simulate_keystrokes("down down enter");
    w.run_until_parked();
    click(w, "managed-key-1");
    click(w, "close-editor");
    assert_eq!(
        vault.hosts().unwrap()[0].profile.target.auth,
        Authentication::ManagedKey { id: keys[0].id }
    );
    click(w, "host-1");
    w.simulate_keystrokes("e");
    w.run_until_parked();
    assert!(w.debug_bounds("attached-key").is_some());
    assert!(w.update(|_, cx| !page.read(cx).editor.as_ref().unwrap().show_password));

    // Clicking the attached key row opens the key picker directly; Escape keeps the bound key.
    click(w, "attached-key");
    assert!(w.update(|_, cx| {
        matches!(
            page.read(cx).editor.as_ref().unwrap().credential,
            Some(super::credentials::Kind::Key)
        )
    }));
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    assert!(w.update(|_, cx| page.read(cx).editor.as_ref().unwrap().credential.is_none()));
    assert_eq!(
        vault.hosts().unwrap()[0].profile.target.auth,
        Authentication::ManagedKey { id: keys[0].id }
    );

    // Password can be added alongside the bound key from the credentials menu.
    click(w, "add-credential");
    w.simulate_keystrokes("down down enter");
    w.run_until_parked();
    assert!(w.update(|_, cx| page.read(cx).editor.as_ref().unwrap().show_password));

    click(w, "detach-key");
    assert_eq!(
        vault.hosts().unwrap()[0].profile.target.auth,
        Authentication::Password
    );
    assert_eq!(vault.keys().unwrap(), keys);
}

#[gpui::test]
fn keychain_edit_preserves_empty_public_key_and_guards_incomplete_changes(cx: &mut TestAppContext) {
    use super::keychain::KeyDraft;
    use gpui::{px, size};
    use std::time::Duration;

    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let private = terust_ssh::generate_ed25519_key("", 4).unwrap();
    let id = vault
        .import_key("Pasted", &private, Some("Ed25519"), "", "fixture")
        .unwrap();
    cx.update(gpui_component::init);
    cx.update(super::init);
    let mut page = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let view = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        page = Some(view.clone());
        Root::new(view, w, cx)
    });
    let page = page.unwrap();
    w.simulate_resize(size(px(1280.), px(800.)));
    click(w, "keychain");
    click(w, "saved-key-1");
    assert!(w.debug_bounds("key-drawer").is_none());
    click(w, "key-pencil-1");
    assert_eq!(w.debug_bounds("key-drawer").unwrap().size.width, px(340.));
    let private_box = w.debug_bounds("key-private-input").unwrap();
    let public_box = w.debug_bounds("key-public-preview").unwrap();
    assert_eq!(private_box.size.height, px(270.));
    assert_eq!(public_box.size.height, px(90.));
    assert_eq!(public_box.top() - private_box.bottom(), px(10.));
    assert!(w.debug_bounds("key-file-drop").is_none());
    assert!(w.debug_bounds("copy-public-key").is_none());
    w.update(|w, cx| {
        let Some(KeyDraft::Form(form)) = &page.read(cx).key_draft else {
            panic!("Expected Edit Key");
        };
        assert!(form.private_key.focus_handle(cx).is_focused(w));
    });

    click(w, "key-label");
    w.simulate_keystrokes("secondary-a backspace");
    w.executor().advance_clock(Duration::from_secs(1));
    w.run_until_parked();
    assert_eq!(vault.key_details(id).unwrap().label, "Pasted");
    click(w, "close-key-drawer");
    click(w, "dismiss-confirmation");
    click(w, "key-label");
    w.simulate_input("Renamed");
    w.simulate_keystrokes("enter");
    w.executor().advance_clock(Duration::from_secs(1));
    w.run_until_parked();
    let saved = vault.key_details(id).unwrap();
    assert_eq!(saved.label, "Renamed");
    assert!(saved.public_key.is_empty());
    assert_eq!(saved.certificate, "fixture");
    click(w, "key-private-input");
    w.simulate_keystrokes("secondary-a backspace");
    w.run_until_parked();
    assert_eq!(
        w.debug_bounds("key-private-input").unwrap().size.height,
        px(126.)
    );
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    click(w, "accept-confirmation");
    assert!(w.update(|_, cx| page.read(cx).key_draft.is_none()));
    assert!(vault.key_details(id).unwrap().private_key == private);
    w.simulate_keystrokes("e");
    w.run_until_parked();
    assert!(w.debug_bounds("key-certificate-input").is_some());
    w.simulate_keystrokes("secondary-a");
    w.simulate_input("incomplete");
    click(w, "new-key");
    click(w, "dismiss-confirmation");
    assert!(w.debug_bounds("key-private-error").is_some());
    click(w, "all-hosts");
    click(w, "accept-confirmation");
    assert!(vault.key_details(id).unwrap().private_key == private);
}

#[gpui::test]
fn keychain_edit_flushes_pending_fields_on_navigation(cx: &mut TestAppContext) {
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let private = terust_ssh::generate_ed25519_key("", 4).unwrap();
    let id = vault.import_private_key("Pasted", &private).unwrap();
    cx.update(gpui_component::init);
    cx.update(super::init);
    let mut page = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let view = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        page = Some(view.clone());
        Root::new(view, w, cx)
    });
    let page = page.unwrap();
    w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(800.)));
    click(w, "keychain");
    right_click(w, "saved-key-1");
    w.run_until_parked();
    click(w, "edit-key");
    assert!(w.update(|w, cx| {
        matches!(&page.read(cx).key_draft, Some(super::keychain::KeyDraft::Form(form))
            if form.private_key.focus_handle(cx).is_focused(w))
    }));
    w.simulate_keystrokes("tab");
    w.simulate_input("fixture public");
    w.simulate_keystrokes("tab");
    w.simulate_input("fixture certificate");
    click(w, "all-hosts");
    let saved = vault.key_details(id).unwrap();
    assert_eq!(saved.public_key, "fixture public");
    assert_eq!(saved.certificate, "fixture certificate");
    assert!(saved.private_key == private);
    click(w, "keychain");
    click(w, "saved-key-1");
    w.simulate_keystrokes("e");
    w.run_until_parked();
    click(w, "key-public-preview");
    w.simulate_keystrokes("secondary-a backspace escape");
    w.run_until_parked();
    assert!(vault.key_details(id).unwrap().public_key.is_empty());
    assert!(w.update(|_, cx| page.read(cx).key_draft.is_none()));
}

#[gpui::test]
fn keychain_generates_filters_renames_and_removes_the_selected_key(cx: &mut TestAppContext) {
    use std::time::{Duration, Instant};

    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let existing = terust_ssh::generate_ed25519_key("", 100).unwrap();
    let existing = vault.import_private_key("Shared key", &existing).unwrap();
    cx.update(gpui_component::init);
    cx.update(super::init);
    let mut hosts_page = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let page = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        hosts_page = Some(page.clone());
        Root::new(page, w, cx)
    });
    let page = hosts_page.unwrap();
    w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(800.)));
    click(w, "keychain");
    click(w, "key-add-menu");
    click(w, "generate-key-menu");
    w.simulate_input("Shared key");
    click(w, "generate-and-save-key");
    let deadline = Instant::now() + Duration::from_secs(5);
    while w.debug_bounds("key-private-input").is_none() {
        assert!(Instant::now() < deadline, "The generated key did not open");
        std::thread::sleep(Duration::from_millis(5));
        w.run_until_parked();
    }
    let keys = vault.keys().unwrap();
    assert_eq!(keys.len(), 2);
    let generated = keys[1].id;
    click(w, "close-key-drawer");
    let search = w.debug_bounds("keychain-search").unwrap();
    let toolbar = w.debug_bounds("keychain-toolbar").unwrap();
    assert!(search.center().y >= toolbar.top() && search.center().y <= toolbar.bottom());
    let first_card = w.debug_bounds("saved-key-1").unwrap();
    let second_card = w.debug_bounds("saved-key-2").unwrap();
    assert_eq!(first_card.top(), second_card.top());
    assert!(first_card.right() < second_card.left());
    click(w, "keychain-search");
    w.simulate_input("absent");
    w.run_until_parked();
    assert_eq!(w.update(|_, cx| page.read(cx).visible_keys(cx).count()), 0);
    w.simulate_keystrokes("secondary-a");
    w.simulate_input("shared");
    w.run_until_parked();
    click(w, "saved-key-2");
    w.simulate_keystrokes("e");
    w.run_until_parked();
    click(w, "key-label");
    w.simulate_keystrokes("secondary-a");
    w.simulate_input("Renamed shared key");
    click(w, "close-key-drawer");
    let keys = vault.keys().unwrap();
    assert!(
        keys.iter()
            .any(|key| key.id == generated && key.label == "Renamed shared key")
    );
    assert!(
        keys.iter()
            .any(|key| key.id == existing && key.label == "Shared key")
    );

    right_click(w, "saved-key-2");
    w.run_until_parked();
    click(w, "remove-key");
    click(w, "dismiss-confirmation");
    assert_eq!(vault.keys().unwrap().len(), 2);
    right_click(w, "saved-key-2");
    w.run_until_parked();
    click(w, "remove-key");
    click(w, "accept-confirmation");
    assert_eq!(
        vault
            .keys()
            .unwrap()
            .iter()
            .map(|key| key.id)
            .collect::<Vec<_>>(),
        [existing]
    );
}

#[gpui::test]
fn known_host_grid_list_search_and_batch_actions(cx: &mut TestAppContext) {
    use terust_model::KnownHosts;
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    for (address, port) in [
        ("keep.test", 22),
        ("127.0.0.1", 53435),
        ("127.0.0.1", 53436),
    ] {
        vault
            .trust(
                &Endpoint {
                    address: address.into(),
                    port,
                },
                &format!("SHA256:{port}"),
            )
            .unwrap();
    }
    cx.update(gpui_component::init);
    cx.update(super::init);
    let mut page = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let view = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        page = Some(view.clone());
        Root::new(view, w, cx)
    });
    let page = page.unwrap();
    w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(800.)));
    w.run_until_parked();
    click(w, "known-hosts");
    let first = "known-host-127.0.0.1:53436";
    let second = "known-host-127.0.0.1:53435";
    let b = w.debug_bounds(first).unwrap();
    assert_eq!(b.size, gpui::size(gpui::px(350.), gpui::px(60.)));
    assert!(b.left() < w.debug_bounds(second).unwrap().left());
    click(w, "host-sort");
    click(w, "host-sort-A-z");
    assert!(w.debug_bounds(first).unwrap().left() > w.debug_bounds(second).unwrap().left());
    click(w, "layout");
    click(w, "layout-list");
    assert_eq!(w.debug_bounds(first).unwrap().size.height, gpui::px(63.));
    w.update(|w, cx| assert!(page.read(cx).results_focus.is_focused(w)));
    w.simulate_keystrokes("secondary-f");
    w.run_until_parked();
    w.update(|w, cx| {
        assert!(
            page.read(cx)
                .known_host_search
                .focus_handle(cx)
                .is_focused(w)
        )
    });
    w.simulate_input("no-match");
    w.run_until_parked();
    assert!(w.debug_bounds("known-empty").is_some());
    w.simulate_keystrokes("escape");
    w.simulate_input("127.0.0.1");
    w.run_until_parked();
    click(w, first);
    let pos = w.debug_bounds(second).unwrap().center();
    w.simulate_click(pos, Modifiers::secondary_key());
    w.run_until_parked();
    w.update(|_, cx| assert_eq!(page.read(cx).known.selected.len(), 2));
    right_click(w, first);
    click(w, "known-collaborate");
    w.simulate_keystrokes("escape");
    w.update(|_, cx| assert!(page.read(cx).dialog.is_some()));
    click(w, "cancel-team");
    right_click(w, second);
    click(w, "convert-known-host");
    let mut ports = vault
        .hosts()
        .unwrap()
        .iter()
        .map(|h| h.profile.target.endpoint.port)
        .collect::<Vec<_>>();
    ports.sort_unstable();
    assert_eq!(ports, [53435, 53436]);
    click(w, "all-hosts");
    w.update(|_, cx| assert!(!page.read(cx).list));
    click(w, "known-hosts");
    w.update(|_, cx| {
        let s = page.read(cx);
        assert!(s.known.list);
        assert_eq!(s.known_host_search.read(cx).value().as_str(), "127.0.0.1");
    });
    w.simulate_keystrokes("secondary-a");
    w.run_until_parked();
    w.update(|_, cx| assert_eq!(page.read(cx).known.selected.len(), 2));
    right_click(w, second);
    click(w, "remove-known-host");
    let stale = vault.known_hosts().unwrap()[0].clone();
    vault.replace_trusted_key(&stale, "SHA256:changed").unwrap();
    w.simulate_keystrokes("enter");
    w.run_until_parked();
    assert_eq!(vault.known_hosts().unwrap().len(), 3);
    w.update(|_, cx| assert!(page.read(cx).error.is_some()));
    w.simulate_keystrokes("secondary-a");
    w.run_until_parked();
    right_click(w, second);
    click(w, "remove-known-host");
    w.simulate_keystrokes("enter");
    w.run_until_parked();
    let pins = vault.known_hosts().unwrap();
    assert_eq!(pins.len(), 1);
    assert_eq!(pins[0].endpoint.address, "keep.test");
    assert_eq!(vault.hosts().unwrap().len(), 2);
}

#[gpui::test]
fn known_hosts_forget_is_confirmed_and_scoped_to_the_selected_port(cx: &mut TestAppContext) {
    use terust_model::KnownHosts;

    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let first = Endpoint {
        address: "127.0.0.1".into(),
        port: 2222,
    };
    let second = Endpoint {
        address: first.address.clone(),
        port: 2223,
    };
    vault.trust(&first, "SHA256:first").unwrap();
    vault.trust(&second, "SHA256:second").unwrap();
    cx.update(gpui_component::init);
    cx.update(super::init);
    let (_, w) = cx.add_window_view(|w, cx| {
        let page = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        Root::new(page, w, cx)
    });
    click(w, "known-hosts");
    right_click(w, "known-host-127.0.0.1:2222");
    click(w, "remove-known-host");
    w.simulate_keystrokes("escape");
    assert_eq!(vault.known_hosts().unwrap().len(), 2);
    right_click(w, "known-host-127.0.0.1:2222");
    click(w, "remove-known-host");
    w.simulate_keystrokes("enter");
    assert_eq!(vault.fingerprint(&first).unwrap(), None);
    assert_eq!(
        vault.fingerprint(&second).unwrap().as_deref(),
        Some("SHA256:second")
    );
}

#[gpui::test]
fn known_host_conversion_creates_same_name_profiles_without_changing_the_filter_or_pins(
    cx: &mut TestAppContext,
) {
    use terust_model::KnownHosts;

    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let target = Endpoint {
        address: "127.0.0.1".into(),
        port: 2223,
    };
    vault.trust(&target, "SHA256:chosen").unwrap();
    vault
        .trust(
            &Endpoint {
                port: 2222,
                ..target.clone()
            },
            "SHA256:other",
        )
        .unwrap();
    let pins = vault.known_hosts().unwrap();

    cx.update(gpui_component::init);
    cx.update(super::init);
    let mut page = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let view = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        cx.subscribe(&view, |_, _, _: &OpenSession, _| {
            panic!("Conversion opened a session")
        })
        .detach();
        page = Some(view.clone());
        Root::new(view, w, cx)
    });
    let page = page.unwrap();
    click(w, "known-hosts");
    click(w, "known-host-search");
    w.simulate_input("[127.0.0.1]:2223");

    right_click(w, "known-host-127.0.0.1:2223");
    w.simulate_keystrokes("escape");
    assert!(vault.hosts().unwrap().is_empty());

    for expected_count in [1, 2] {
        right_click(w, "known-host-127.0.0.1:2223");
        click(w, "convert-known-host");
        assert_eq!(vault.hosts().unwrap().len(), expected_count);
        assert_eq!(vault.known_hosts().unwrap(), pins);
        w.update(|w, cx| {
            let page = page.read(cx);
            assert_eq!(page.known_hosts.as_ref(), Some(&pins));
            assert_eq!(
                page.known_host_search.read(cx).value().as_ref(),
                "[127.0.0.1]:2223"
            );
            assert!(page.results_focus.is_focused(w));
            assert!(page.editor.is_none() && page.dialog.is_none());
        });
    }

    let hosts = vault.hosts().unwrap();
    assert_ne!(hosts[0].id, hosts[1].id);
    for host in &hosts {
        assert_eq!(host.profile.label, target.address);
        assert_eq!(host.profile.target.endpoint, target);
        assert!(host.profile.group.is_empty() && host.profile.target.username.is_empty());
        assert_eq!(host.profile.target.auth, Authentication::Password);
        assert!(vault.password(host.id).unwrap().is_none());
    }
    click(w, "all-hosts");
    w.update(|_, cx| assert_eq!(page.read(cx).hosts, hosts));
    assert!(w.debug_bounds("host-1").is_some());
    assert!(w.debug_bounds("host-2").is_some());
}

#[gpui::test]
fn quick_ssh_port_is_used_for_both_temporary_and_saved_connections(cx: &mut TestAppContext) {
    use std::{cell::RefCell, rc::Rc};
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let connections = Rc::new(RefCell::new(Vec::new()));
    cx.update(gpui_component::init);
    let (_, w) = cx.add_window_view(|w, cx| {
        let page = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        let connections = connections.clone();
        cx.subscribe(&page, move |_, _, action, _| {
            if let OpenSession::Ssh(profile, _, id) = action {
                connections.borrow_mut().push((profile.target.clone(), *id));
            }
        })
        .detach();
        Root::new(page, w, cx)
    });
    click(w, "search");
    w.simulate_input("ssh loopback-qa@127.0.0.1 -p 64690");
    click(w, "quick-connect");
    assert!(connections.borrow().is_empty());
    click(w, "quick-options");
    click(w, "quick-continue");
    assert_eq!(connections.borrow()[0].0.endpoint.port, 64690);
    assert_eq!(connections.borrow()[0].1, None);
    assert!(vault.hosts().unwrap().is_empty());

    click(w, "quick-connect");
    click(w, "quick-save");
    let host = vault.hosts().unwrap().remove(0);
    assert_eq!(
        connections.borrow()[1],
        (host.profile.target, Some(host.id))
    );
}

#[gpui::test]
fn host_context_menu_uses_the_clicked_id_and_preserves_other_records(cx: &mut TestAppContext) {
    use std::{cell::RefCell, rc::Rc};
    use terust_model::KnownHosts;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault");
    let vault = Vault::open(&path).unwrap();
    let mut profile = HostProfile {
        label: "Atlas".into(),
        agent_forwarding: false,
        host_chain: Vec::new(),
        ssh_theme: None,
        backspace: Default::default(),
        telnet: None,
        group: "Lab".into(),
        target: SshTarget {
            endpoint: Endpoint {
                address: "first.example.test".into(),
                port: 2222,
            },
            username: "ops".into(),
            auth: Authentication::PrivateKey {
                path: "~/.ssh/test-key".into(),
            },
        },
    };
    let first = vault.save(None, &profile).unwrap();
    profile.target.endpoint.address = "second.example.test".into();
    let second = vault.save(None, &profile).unwrap();
    vault
        .trust(&profile.target.endpoint, "fixture-pin")
        .unwrap();
    let connections = Rc::new(RefCell::new(Vec::new()));
    cx.update(gpui_component::init);
    let mut page = None;
    let (_root, cx) = cx.add_window_view(|w, cx| {
        let view = cx.new(|cx| {
            HostsPage::new(
                vault.clone(),
                vault.hosts().unwrap(),
                vault.host_groups().unwrap(),
                w,
                cx,
            )
        });
        let connections = connections.clone();
        cx.subscribe(&view, move |_, _, event, _| {
            if let OpenSession::Ssh(profile, ..) = event {
                connections.borrow_mut().push(profile.as_ref().clone());
            }
        })
        .detach();
        page = Some(view.clone());
        Root::new(view, w, cx)
    });
    let page = page.unwrap();
    click(cx, "host-1");
    right_click(cx, "host-2");
    cx.update(|_, cx| assert_eq!(page.read(cx).selected, Some(second)));
    let background = cx.debug_bounds("results").unwrap().bottom_right()
        - gpui::point(gpui::px(8.), gpui::px(8.));
    cx.simulate_click(background, Modifiers::default());
    cx.run_until_parked();
    cx.update(|w, cx| {
        assert!(page.read(cx).menu.is_none());
        assert_eq!(page.read(cx).selected, Some(second));
        assert!(page.read(cx).card_focus.is_focused(w));
    });
    right_click(cx, "host-2");
    cx.simulate_keystrokes("escape");
    cx.update(|w, cx| {
        assert!(page.read(cx).menu.is_none());
        assert!(page.read(cx).card_focus.is_focused(w));
    });
    right_click(cx, "host-2");
    cx.simulate_keystrokes("e");
    cx.update(|w, cx| {
        let editor = page.read(cx).editor.as_ref().unwrap();
        assert_eq!(editor.id, Some(second));
        assert!(editor.focus.is_focused(w));
    });
    click(cx, "close-editor");
    right_click(cx, "host-2");
    click(cx, "host-menu-Quick Connect");
    assert_eq!(*connections.borrow(), vec![profile.clone()]);
    click(cx, "layout");
    cx.simulate_keystrokes("down down enter");
    cx.run_until_parked();
    right_click(cx, "host-2");
    cx.simulate_keystrokes("enter");
    assert_eq!(connections.borrow().len(), 2);
    right_click(cx, "host-2");
    let quick = cx.debug_bounds("host-menu-Quick Connect").unwrap();
    let connect = gpui::point(quick.center().x, quick.bottom() + gpui::px(13.));
    cx.simulate_mouse_move(connect, None, Modifiers::default());
    cx.run_until_parked();
    click(cx, "host-menu-with SSH");
    assert_eq!(*connections.borrow(), vec![profile.clone(); 3]);
    right_click(cx, "host-2");
    click(cx, "host-menu-Duplicate");
    let copy = vault
        .hosts()
        .unwrap()
        .into_iter()
        .find(|h| h.id != first && h.id != second)
        .unwrap();
    assert_eq!(copy.profile.target, profile.target);
    assert_eq!(copy.profile.group, profile.group);
    assert_eq!(copy.profile.label, "Atlas copy");
    cx.update(|_, cx| assert_eq!(page.read(cx).selected, Some(second)));
    for answer in ["escape", "dismiss-confirmation", "accept-confirmation"] {
        right_click(cx, "host-2");
        click(cx, "host-menu-Remove");
        assert!(cx.debug_bounds("host-confirmation").is_some());
        if answer == "escape" {
            cx.simulate_keystrokes("escape");
        } else {
            click(cx, answer);
        }
        cx.run_until_parked();
        assert_eq!(
            vault.hosts().unwrap().iter().any(|h| h.id == second),
            answer != "accept-confirmation"
        );
    }
    let reopened = Vault::open(&path).unwrap();
    assert_eq!(
        reopened
            .hosts()
            .unwrap()
            .iter()
            .map(|h| h.id)
            .collect::<Vec<_>>(),
        [first, copy.id]
    );
    assert_eq!(
        reopened
            .fingerprint(&profile.target.endpoint)
            .unwrap()
            .as_deref(),
        Some("fixture-pin")
    );
}

#[gpui::test]
fn duplicate_keeps_keyboard_actions_on_the_selected_record(cx: &mut TestAppContext) {
    use std::{cell::RefCell, rc::Rc};
    use terust_model::HostId;
    cx.update(gpui_component::init);
    // Filtered grid after insertion: [6, 4, 3] / [2, 1]. Record 5 is hidden.
    for (key, list, source, focus, expected) in [
        ("e", false, 4, 6, 4),
        ("enter", false, 4, 6, 4),
        ("left", false, 4, 6, 6),
        ("right", false, 4, 6, 3),
        ("down", false, 4, 6, 1),
        ("up", false, 1, 2, 4),
        ("right", true, 4, 6, 3),
    ] {
        let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
        let mut profile = HostProfile {
            label: "KeyProbe".into(),
            agent_forwarding: false,
            host_chain: Vec::new(),
            ssh_theme: None,
            backspace: Default::default(),
            telnet: None,
            group: String::new(),
            target: SshTarget {
                endpoint: Endpoint {
                    address: "127.0.0.1".into(),
                    port: 1,
                },
                username: "probe".into(),
                auth: Authentication::Password,
            },
        };
        let original = vault.save(None, &profile).unwrap();
        for _ in 0..3 {
            vault.duplicate_host(original).unwrap();
        }
        profile.label = "Filtered out".into();
        vault.save(None, &profile).unwrap();
        let connections = Rc::new(RefCell::new(Vec::new()));
        let mut page = None;
        let (_, window) = cx.add_window_view(|w, cx| {
            let hosts =
                cx.new(|cx| HostsPage::new(vault.clone(), vault.hosts().unwrap(), vec![], w, cx));
            let connections = connections.clone();
            cx.subscribe(&hosts, move |_, _, event, _| {
                if let OpenSession::Ssh(profile, ..) = event {
                    connections.borrow_mut().push(profile.as_ref().clone());
                }
            })
            .detach();
            page = Some(hosts.clone());
            Root::new(hosts, w, cx)
        });
        let page = page.unwrap();
        window.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(800.)));
        window.simulate_keystrokes("secondary-f");
        window.simulate_input("KeyProbe");
        if list {
            click(window, "layout");
            window.simulate_keystrokes("down down enter");
        }
        window.run_until_parked();
        right_click(window, if source == 1 { "host-1" } else { "host-4" });
        click(window, "host-menu-Duplicate");
        let assert_focus = |window: &mut VisualTestContext| {
            window.update(|w, cx| {
                assert!(page.read(cx).card_focus.is_focused(w));
                assert!(
                    w.context_stack().iter().any(|c| c
                        .get("host")
                        .is_some_and(|id| id.as_ref() == focus.to_string())),
                    "focus for {key}"
                );
            })
        };
        assert_focus(window);
        window.update(|_, cx| assert_eq!(page.read(cx).selected, Some(HostId(source))));
        window.simulate_keystrokes(key);
        window.run_until_parked();
        window.update(|_, cx| {
            let state = page.read(cx);
            assert_eq!(
                state.selected,
                Some(HostId(expected)),
                "selection after {key}"
            );
            match key {
                "e" => assert_eq!(state.editor.as_ref().unwrap().id, Some(HostId(source))),
                "enter" => {
                    let source_profile = &state
                        .hosts
                        .iter()
                        .find(|h| h.id == HostId(source))
                        .unwrap()
                        .profile;
                    assert_eq!(
                        connections.borrow().as_slice(),
                        std::slice::from_ref(source_profile)
                    );
                }
                _ => assert!(state.editor.is_none() && connections.borrow().is_empty()),
            }
        });
        if !matches!(key, "e" | "enter") {
            assert_focus(window);
        }
    }
}

#[gpui::test]
fn layout_menu_reflows_filtered_hosts_and_keeps_the_selected_record(cx: &mut TestAppContext) {
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let mut host = HostProfile {
        label: "Atlas".into(),
        agent_forwarding: false,
        host_chain: Vec::new(),
        ssh_theme: None,
        backspace: Default::default(),
        telnet: None,
        group: "Lab".into(),
        target: SshTarget {
            endpoint: Endpoint {
                address: "first.example.test".into(),
                port: 22,
            },
            username: "dev".into(),
            auth: Authentication::Password,
        },
    };
    vault.save(None, &host).unwrap();
    host.target.endpoint.address = "second.example.test".into();
    let second = vault.save(None, &host).unwrap();
    cx.update(gpui_component::init);
    let mut page = None;
    let (_root, cx) = cx.add_window_view(|w, cx| {
        let view = cx.new(|cx| {
            HostsPage::new(
                vault.clone(),
                vault.hosts().unwrap(),
                vault.host_groups().unwrap(),
                w,
                cx,
            )
        });
        page = Some(view.clone());
        Root::new(view, w, cx)
    });
    let page = page.unwrap();
    cx.simulate_keystrokes("secondary-f");
    cx.simulate_input("Atlas");
    cx.run_until_parked();
    click(cx, "host-2");
    click(cx, "layout");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    cx.update(|_, cx| assert!(!page.read(cx).list));
    click(cx, "layout");
    cx.simulate_keystrokes("down down enter");
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert!(page.read(cx).list);
        assert_eq!(page.read(cx).selected, Some(second));
        assert_eq!(page.read(cx).search.read(cx).value().as_ref(), "Atlas");
    });
    let results = cx.debug_bounds("results").unwrap();
    let first_row = cx.debug_bounds("host-1").unwrap();
    let second_row = cx.debug_bounds("host-2").unwrap();
    assert_eq!(first_row.size.width, results.size.width);
    assert_eq!(first_row.size.height, gpui::px(62.));
    assert_eq!(second_row.bottom(), first_row.origin.y);
    click(cx, "edit");
    cx.update(|_, cx| assert_eq!(page.read(cx).editor.as_ref().unwrap().id, Some(second)));
    click(cx, "close-editor");
    cx.update(|w, cx| assert!(page.read(cx).results_focus.is_focused(w)));
    click(cx, "layout");
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked();
    cx.update(|_, cx| assert!(!page.read(cx).list));
}

#[gpui::test]
fn stale_host_editor_keeps_the_draft_and_never_replaces_another_host(cx: &mut TestAppContext) {
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    cx.update(gpui_component::init);
    let mut page = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let view = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        page = Some(view.clone());
        Root::new(view, w, cx)
    });
    let page = page.unwrap();
    click(w, "new");
    w.simulate_input("old.invalid");
    click(w, "close-editor");
    click(w, "host-1");
    w.simulate_keystrokes("e");
    let mut host = vault.hosts().unwrap().remove(0);
    host.profile.target.endpoint.address = "edited.invalid".into();
    vault
        .save_with_password(Some(host.id), &host.profile, Some("new fixture"))
        .unwrap();
    w.update(|_, cx| {
        page.update(cx, |page, cx| {
            page.after_sync(cx);
            assert!(page.persist(cx).is_err());
            assert_eq!(
                page.editor
                    .as_ref()
                    .unwrap()
                    .address
                    .read(cx)
                    .value()
                    .as_str(),
                "old.invalid"
            );
        })
    });
    click(w, "close-editor");
    click(w, "dismiss-confirmation");
    w.update(|_, cx| assert!(page.read(cx).editor.is_some()));
    vault.remove_host(host.id).unwrap();
    let replacement = vault
        .save_with_password(None, &host.profile, Some("replacement"))
        .unwrap();
    assert_ne!(replacement, host.id);
    click(w, "editor-connect");
    w.update(|_, cx| assert!(page.read(cx).error.is_some()));
    click(w, "close-editor");
    click(w, "accept-confirmation");
    w.update(|_, cx| {
        let state = page.read(cx);
        assert!(state.editor.is_none());
        assert_eq!(state.hosts[0].id, replacement);
    });
    assert_eq!(vault.hosts().unwrap()[0].profile, host.profile);
    assert_eq!(
        vault.password(replacement).unwrap().unwrap().as_str(),
        "replacement"
    );
}

#[gpui::test]
fn invalid_address_can_be_corrected_or_discarded_without_losing_a_saved_host(
    cx: &mut TestAppContext,
) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault");
    let vault = Vault::open(&path).unwrap();
    cx.update(gpui_component::init);
    let mut page = None;
    let (_root, cx) = cx.add_window_view(|w, cx| {
        let view = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        page = Some(view.clone());
        Root::new(view, w, cx)
    });
    let page = page.unwrap();
    click(cx, "new");
    cx.simulate_input("original.example.test");
    click(cx, "close-editor");
    let original = vault.hosts().unwrap().remove(0);
    let clear_address = |cx: &mut VisualTestContext| {
        click(cx, "host-1");
        cx.simulate_keystrokes("e");
        click(cx, "host-address");
        cx.simulate_keystrokes("secondary-a backspace");
    };
    clear_address(cx);
    for action in ["editor-connect", "close-editor"] {
        click(cx, action);
        cx.update(|_, cx| {
            let state = page.read(cx);
            assert_eq!(state.editor.as_ref().unwrap().id, Some(original.id));
            assert!(state.error.is_none());
            assert_eq!(state.dialog.is_some(), action == "close-editor");
        });
        assert_eq!(vault.hosts().unwrap(), vec![original.clone()]);
    }
    click(cx, "dismiss-confirmation");
    click(cx, "host-address");
    cx.simulate_input("bad host");
    click(cx, "close-editor");
    let mut corrected = original;
    corrected.profile.target.endpoint.address = "bad host".into();
    corrected.revision = vault.hosts().unwrap()[0].revision;
    assert_eq!(vault.hosts().unwrap(), vec![corrected.clone()]);

    clear_address(cx);
    click(cx, "close-editor");
    cx.simulate_keystrokes("enter");
    cx.update(|w, cx| {
        let state = page.read(cx);
        assert!(state.results_focus.is_focused(w));
        assert!(state.error.is_none() && state.editor.is_none());
    });
    assert_eq!(
        Vault::open(&path).unwrap().hosts().unwrap(),
        vec![corrected]
    );
}

#[gpui::test]
fn ssh_drawer_edits_ports_and_switches_credentials(cx: &mut TestAppContext) {
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let profile = HostProfile {
        label: "PortProbe".into(),
        agent_forwarding: false,
        host_chain: Vec::new(),
        ssh_theme: None,
        backspace: Default::default(),
        telnet: None,
        group: String::new(),
        target: SshTarget {
            endpoint: Endpoint {
                address: "127.0.0.1".into(),
                port: 2227,
            },
            username: String::new(),
            auth: Authentication::Password,
        },
    };
    let id = vault.save(None, &profile).unwrap();
    cx.update(gpui_component::init);
    let mut page = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let view =
            cx.new(|cx| HostsPage::new(vault.clone(), vault.hosts().unwrap(), vec![], w, cx));
        page = Some(view.clone());
        Root::new(view, w, cx)
    });
    let page = page.unwrap();
    w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(1350.)));
    let edit = |w: &mut VisualTestContext| {
        click(w, "host-1");
        w.simulate_keystrokes("e");
        w.run_until_parked();
    };
    for (keys, expected, port) in [
        ("secondary-a backspace a b c", "", 22),
        ("secondary-a 6 5 5 3 6", "6553", 6553),
        ("secondary-a 0", "0", 0),
        ("secondary-a 2 2 2 7", "2227", 2227),
    ] {
        edit(w);
        click(w, "host-port");
        w.simulate_keystrokes(keys);
        w.update(|_, cx| {
            assert_eq!(
                page.read(cx)
                    .editor
                    .as_ref()
                    .unwrap()
                    .port
                    .read(cx)
                    .value()
                    .as_ref(),
                expected
            )
        });
        click(w, "close-editor");
        assert_eq!(vault.hosts().unwrap()[0].profile.target.endpoint.port, port);
        edit(w);
        w.update(|_, cx| {
            assert_eq!(
                page.read(cx)
                    .editor
                    .as_ref()
                    .unwrap()
                    .port
                    .read(cx)
                    .value()
                    .as_ref(),
                expected
            )
        });
        click(w, "close-editor");
    }
    edit(w);
    click(w, "host-user");
    w.simulate_input("probe");
    click(w, "host-password");
    w.simulate_input("synthetic password");
    click(w, "show-password");
    w.update(|_, cx| assert!(page.read(cx).editor.as_ref().unwrap().reveal_password));
    click(w, "close-editor");
    assert_eq!(
        vault.password(id).unwrap().unwrap().as_str(),
        "synthetic password"
    );
    edit(w);
    w.update(|_, cx| {
        let e = page.read(cx).editor.as_ref().unwrap();
        assert!(!e.reveal_password);
        assert_eq!(e.password.read(cx).value().as_ref(), "synthetic password");
    });
    click(w, "add-credential");
    w.simulate_keystrokes("down down enter");
    w.run_until_parked();
    let key_path = if cfg!(windows) {
        r"C:\Temp\PortProbe-key"
    } else {
        "/tmp/PortProbe-key"
    };
    w.simulate_input(key_path);
    w.simulate_keystrokes("enter");
    w.run_until_parked();
    assert!(w.debug_bounds("attached-key").is_some());
    click(w, "close-editor");
    edit(w);
    assert_eq!(
        vault.hosts().unwrap()[0].profile.target.auth.key_path(),
        Some(key_path)
    );
    click(w, "detach-key");
    click(w, "add-credential");
    w.simulate_keystrokes("down down down enter");
    w.run_until_parked();
    w.simulate_input("test-cert");
    w.update(|_, cx| {
        assert!(matches!(
            page.read(cx).editor.as_ref().unwrap().credential,
            Some(super::credentials::Kind::Certificate)
        ))
    });
    click(w, "add-credential");
    w.simulate_keystrokes("down down down enter");
    w.run_until_parked();
    w.update(|_, cx| {
        let e = page.read(cx).editor.as_ref().unwrap();
        assert!(matches!(e.credential, Some(super::credentials::Kind::Fido)));
        assert!(e.query.read(cx).value().is_empty());
    });
    click(w, "close-editor");
    edit(w);
    w.update(|_, cx| {
        let e = page.read(cx).editor.as_ref().unwrap();
        assert!(e.credential.is_none());
        assert_eq!(e.password.read(cx).value().as_ref(), "synthetic password");
    });
    assert_eq!(
        vault.hosts().unwrap()[0].profile.target.auth,
        Authentication::Password
    );
}

#[gpui::test]
fn telnet_theme_distinguishes_selection_from_inheritance_after_reopen(cx: &mut TestAppContext) {
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    cx.update(gpui_component::init);
    let (_, w) = cx.add_window_view(|w, cx| {
        let page = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        Root::new(page, w, cx)
    });
    w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(2200.)));
    click(w, "new");
    w.simulate_input("127.0.0.1");
    click(w, "add-telnet");
    click(w, "close-editor");
    let reopen = |w: &mut VisualTestContext| {
        click(w, "host-1");
        w.simulate_keystrokes("e");
        w.run_until_parked();
    };
    let saved = || {
        vault
            .hosts()
            .unwrap()
            .remove(0)
            .profile
            .telnet
            .unwrap()
            .theme
    };
    reopen(w);
    click(w, "telnet-more");
    click(w, "telnet-theme");
    click(w, "theme-back");
    assert_eq!(saved(), None);
    for (selector, expected) in [
        ("theme-Terust Light", "Terust Light"),
        ("theme-Terust Dark", "Terust Dark"),
    ] {
        click(w, "telnet-theme");
        click(w, selector);
        assert_eq!(saved().as_deref(), Some(expected));
        click(w, "close-editor");
        reopen(w);
        let swatch = w.debug_bounds("telnet-theme").unwrap();
        assert!(swatch.bottom() <= w.debug_bounds("telnet-more").unwrap().top());
    }
    click(w, "clear-telnet-theme");
    assert_eq!(saved(), None);
    click(w, "close-editor");
    reopen(w);
    let password = w.debug_bounds("telnet-password").unwrap();
    assert!(w.debug_bounds("telnet-more").unwrap().top() - password.bottom() < gpui::px(36.));
}

#[gpui::test]
fn backspace_menu_cancels_or_persists_the_selected_mode(cx: &mut TestAppContext) {
    use terust_model::BackspaceMode;

    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    cx.update(gpui_component::init);
    let (_, w) = cx.add_window_view(|w, cx| {
        let page = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        Root::new(page, w, cx)
    });
    click(w, "new");
    w.simulate_input("127.0.0.1");
    click(w, "close-editor");

    let mode = || vault.hosts().unwrap()[0].profile.backspace;
    let reopen = |w: &mut VisualTestContext| {
        click(w, "host-1");
        w.simulate_keystrokes("e");
        w.run_until_parked();
        click(w, "host-backspace-value");
    };
    reopen(w);
    assert_eq!(mode(), BackspaceMode::Default);
    w.simulate_keystrokes("escape");
    assert!(w.debug_bounds("host-backspace").is_some());
    assert_eq!(mode(), BackspaceMode::Default);
    click(w, "host-backspace");
    click(w, "host-backspace-Ctrl+H");
    click(w, "close-editor");
    reopen(w);
    assert_eq!(mode(), BackspaceMode::CtrlH);
    click(w, "host-backspace-Backspace Default");
    click(w, "close-editor");
    reopen(w);
    assert_eq!(mode(), BackspaceMode::Default);
}

#[gpui::test]
fn protocol_theme_actions_change_only_the_open_gallery_target(cx: &mut TestAppContext) {
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    cx.update(gpui_component::init);
    let (_, w) = cx.add_window_view(|w, cx| {
        let page = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        Root::new(page, w, cx)
    });
    w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(2200.)));
    let reopen = |w: &mut VisualTestContext| {
        click(w, "close-editor");
        click(w, "host-1");
        w.simulate_keystrokes("e");
        w.run_until_parked();
    };
    let check = |ssh: Option<&str>, telnet: Option<&str>| {
        let profile = vault.hosts().unwrap().remove(0).profile;
        assert_eq!(profile.ssh_theme.as_deref(), ssh);
        assert_eq!(profile.telnet.unwrap().theme.as_deref(), telnet);
    };
    click(w, "new");
    w.simulate_input("127.0.0.1");
    click(w, "terminal-theme");
    click(w, "theme-Blue Laser");
    click(w, "add-telnet");
    click(w, "telnet-theme");
    click(w, "theme-Green Laser");
    reopen(w);
    check(Some("Blue Laser"), Some("Green Laser"));
    click(w, "terminal-theme");
    click(w, "theme-back");
    check(Some("Blue Laser"), Some("Green Laser"));
    click(w, "clear-ssh-theme");
    reopen(w);
    check(None, Some("Green Laser"));
    click(w, "show-more");
    click(w, "terminal-theme");
    click(w, "theme-Terust Dark");
    click(w, "clear-telnet-theme");
    reopen(w);
    check(Some("Terust Dark"), None);
    assert!(
        w.debug_bounds("terminal-theme").unwrap().bottom()
            <= w.debug_bounds("show-more").unwrap().top()
    );
}

#[gpui::test]
fn p2_mosh_command_and_fido_picker(cx: &mut TestAppContext) {
    use russh::keys::ssh_key::{PrivateKey, private, public};
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let public = public::SkEd25519::new(public::Ed25519PublicKey([1; 32]), "ssh:");
    let handle = private::SkEd25519::new(public, 1, vec![7; 32]).unwrap();
    let key = PrivateKey::new(private::KeypairData::SkEd25519(handle), "fixture")
        .unwrap()
        .to_openssh(Default::default())
        .unwrap();
    let info = terust_ssh::inspect_private_key(&key).unwrap();
    assert_eq!(info.algorithm, Some("FIDO2"));
    let id = vault
        .import_key("security key", &key, info.algorithm, "", "")
        .unwrap();
    cx.update(gpui_component::init);
    let (_, w) = cx.add_window_view(|w, cx| {
        let page = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        Root::new(page, w, cx)
    });
    w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(1650.)));
    click(w, "new");
    w.simulate_input("p2.invalid");
    w.run_until_parked();
    assert!(w.debug_bounds("mosh-command").is_none());
    click(w, "Mosh");
    w.simulate_keystrokes("down enter");
    w.run_until_parked();
    click(w, "mosh-command");
    w.simulate_input("mosh-server new -s");
    w.run_until_parked();
    click(w, "add-credential");
    w.simulate_keystrokes("down down down down enter");
    w.run_until_parked();
    click(w, "managed-key-1");
    click(w, "close-editor");
    let saved = || vault.login(terust_model::HostId(1)).unwrap();
    assert_eq!(
        saved().host.profile.target.auth,
        Authentication::ManagedKey { id }
    );
    assert_eq!(
        saved().credentials.options.mosh.as_deref(),
        Some("mosh-server new -s")
    );
    assert!(
        vault
            .mosh_hosts()
            .unwrap()
            .contains(&terust_model::HostId(1))
    );
    click(w, "host-1");
    w.simulate_keystrokes("e");
    w.run_until_parked();
    assert!(w.debug_bounds("mosh-command").is_some());
    click(w, "Mosh");
    w.simulate_keystrokes("down down enter");
    w.run_until_parked();
    click(w, "close-editor");
    assert!(saved().credentials.options.mosh.is_none());
    assert!(vault.mosh_hosts().unwrap().is_empty());
}

#[cfg(unix)]
#[gpui::test]
fn p2_certificate_form_validates_and_attaches(cx: &mut TestAppContext) {
    use std::process::Command;
    let dir = tempfile::tempdir().unwrap();
    for name in ["ca", "client"] {
        assert!(
            Command::new("/usr/bin/ssh-keygen")
                .current_dir(dir.path())
                .args(["-q", "-t", "ed25519", "-N", "", "-f", name])
                .status()
                .unwrap()
                .success()
        );
    }
    assert!(
        Command::new("/usr/bin/ssh-keygen")
            .current_dir(dir.path())
            .args([
                "-q",
                "-s",
                "ca",
                "-I",
                "fixture",
                "-n",
                "fixture",
                "client.pub"
            ])
            .status()
            .unwrap()
            .success()
    );
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    cx.update(gpui_component::init);
    let (_, w) = cx.add_window_view(|w, cx| {
        let page = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        Root::new(page, w, cx)
    });
    w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(1650.)));
    click(w, "new");
    w.simulate_input("cert.invalid");
    click(w, "add-credential");
    w.simulate_keystrokes("down down down enter");
    w.run_until_parked();
    w.simulate_input("test cert");
    w.run_until_parked();
    click(w, "create-credential");
    let paste = |w: &mut VisualTestContext, file: &str| {
        let value = std::fs::read_to_string(dir.path().join(file)).unwrap();
        w.update(|_, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string(value)));
        w.simulate_keystrokes("secondary-v");
    };
    paste(w, "client");
    w.run_until_parked();
    click(w, "key-certificate-input");
    w.simulate_input("invalid");
    w.run_until_parked();
    click(w, "save-certificate");
    assert!(vault.keys().unwrap().is_empty());
    click(w, "key-certificate-input");
    w.simulate_keystrokes("secondary-a");
    paste(w, "client-cert.pub");
    w.run_until_parked();
    click(w, "save-certificate");
    assert!(w.debug_bounds("attached-key").is_some());
    click(w, "close-editor");
    let keys = vault.keys().unwrap();
    assert_eq!(keys[0].label, "test cert");
    assert!(keys[0].has_certificate);
    assert_eq!(
        vault.hosts().unwrap()[0].profile.target.auth.key_id(),
        Some(keys[0].id)
    );
}

#[gpui::test]
fn p1_ssh_encoding_and_host_link(cx: &mut TestAppContext) {
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let opened = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    cx.update(gpui_component::init);
    let (_, w) = cx.add_window_view(|w, cx| {
        let page = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        let opened = opened.clone();
        cx.subscribe(&page, move |_, _, action, _| {
            if let OpenSession::Ssh(_, _, Some(id)) = action {
                opened.borrow_mut().push(id.0);
            }
        })
        .detach();
        Root::new(page, w, cx)
    });
    w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(2200.)));
    click(w, "new");
    w.simulate_input("p1.invalid");
    click(w, "add-telnet");
    click(w, "UTF-8");
    w.simulate_input("gb");
    w.run_until_parked();
    click(w, "encoding-GBK");
    click(w, "close-editor");
    let saved = || {
        vault
            .login(terust_model::HostId(1))
            .unwrap()
            .credentials
            .options
            .encoding
    };
    assert_eq!(saved().as_deref(), Some("GBK"));
    assert_eq!(
        vault.hosts().unwrap()[0]
            .profile
            .telnet
            .as_ref()
            .unwrap()
            .encoding,
        "UTF-8"
    );
    click(w, "host-1");
    w.simulate_keystrokes("e");
    w.run_until_parked();
    click(w, "UTF-8");
    click(w, "clear-encoding");
    click(w, "close-editor");
    assert_eq!(saved(), None);
    right_click(w, "host-1");
    click(w, "host-menu-Copy Link");
    let link = w.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap());
    assert!(link.starts_with("terust://host/"));
    assert!(opened.borrow().is_empty());
    click(w, "search");
    w.simulate_input(&link);
    w.run_until_parked();
    click(w, "quick-connect");
    assert_eq!(*opened.borrow(), [1]);
}

#[gpui::test]
fn telnet_encoding_filters_and_restores_its_collapsed_row(cx: &mut TestAppContext) {
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    cx.update(gpui_component::init);
    let (_, w) = cx.add_window_view(|w, cx| {
        let page = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        Root::new(page, w, cx)
    });
    w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(2200.)));
    click(w, "new");
    w.simulate_input("127.0.0.1");
    click(w, "add-telnet");
    click(w, "close-editor");
    let reopen = |w: &mut VisualTestContext| {
        click(w, "host-1");
        w.simulate_keystrokes("e");
        w.run_until_parked();
    };
    let saved = || {
        vault
            .hosts()
            .unwrap()
            .remove(0)
            .profile
            .telnet
            .unwrap()
            .encoding
    };
    assert_eq!(saved(), "UTF-8");
    reopen(w);
    click(w, "telnet-more");
    click(w, "telnet-encoding");
    w.simulate_input("bIg");
    w.run_until_parked();
    let first = w.debug_bounds("encoding-Big5").unwrap();
    let second = w.debug_bounds("encoding-Big5-HKSCS").unwrap();
    let field = w.debug_bounds("telnet-encoding").unwrap();
    assert!(second.bottom() <= field.top() + gpui::px(2.));
    assert!(first.bottom() <= second.top());
    click(w, "encoding-Big5");
    assert_eq!(saved(), "Big5");
    click(w, "close-editor");
    reopen(w);
    let field = w.debug_bounds("telnet-encoding").unwrap();
    assert!(field.bottom() <= w.debug_bounds("telnet-more").unwrap().top());
    click(w, "telnet-encoding");
    w.simulate_keystrokes("escape");
    assert_eq!(saved(), "Big5");
    click(w, "telnet-encoding");
    click(w, "clear-encoding");
    assert_eq!(saved(), "UTF-8");
    click(w, "telnet-more");
    click(w, "telnet-encoding");
    w.simulate_input("windows-874");
    w.simulate_keystrokes("enter");
    assert_eq!(saved(), "windows-874");
    click(w, "telnet-encoding");
    w.simulate_keystrokes("secondary-a");
    w.simulate_input("utf");
    w.simulate_keystrokes("enter");
    assert_eq!(saved(), "UTF-8");
    click(w, "close-editor");
    reopen(w);
    // In the default collapsed layout this disclosure immediately follows Credentials.
    let password = w.debug_bounds("telnet-password").unwrap();
    let more = w.debug_bounds("telnet-more").unwrap();
    assert!(more.top() - password.bottom() < gpui::px(36.));
}

#[gpui::test]
fn telnet_add_edit_reopen_and_remove_preserve_the_ssh_configuration(cx: &mut TestAppContext) {
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    cx.update(gpui_component::init);
    let mut observed = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let page = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        observed = Some(page.clone());
        Root::new(page, w, cx)
    });
    let page = observed.unwrap();
    w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(2200.)));
    click(w, "new");
    w.simulate_input("127.0.0.1");
    click(w, "host-user");
    w.simulate_input("ssh-probe");
    click(w, "host-password");
    w.simulate_input("ssh test secret");
    click(w, "close-editor");
    let ssh = vault.hosts().unwrap().remove(0);
    let reopen = |w: &mut VisualTestContext| {
        click(w, "host-1");
        w.simulate_keystrokes("e");
        w.run_until_parked();
    };
    reopen(w);
    click(w, "add-telnet");
    assert!(w.debug_bounds("telnet-theme").is_some());
    assert_eq!(
        vault.hosts().unwrap()[0]
            .profile
            .telnet
            .as_ref()
            .unwrap()
            .port,
        23
    );
    click(w, "telnet-port");
    w.simulate_input("2323");
    click(w, "telnet-user");
    w.simulate_input("telnet-probe");
    click(w, "telnet-password");
    w.simulate_input("telnet test secret");
    click(w, "telnet-eye");
    click(w, "close-editor");
    reopen(w);
    w.update(|_, cx| {
        let t = &page.read(cx).editor.as_ref().unwrap().telnet;
        assert!(!t.expanded && !t.revealed);
        assert_eq!(t.password.read(cx).value().as_ref(), "telnet test secret");
    });
    assert!(w.debug_bounds("show-more").is_some());
    click(w, "telnet-more");
    assert!(w.debug_bounds("telnet-theme").is_some());
    assert!(w.debug_bounds("show-more").is_some());
    let host = vault.hosts().unwrap().remove(0);
    assert_eq!(host.profile.target, ssh.profile.target);
    assert_eq!(
        host.profile.telnet.unwrap(),
        terust_model::TelnetConfig {
            theme: None,
            encoding: "UTF-8".into(),
            port: 2323,
            username: "telnet-probe".into()
        }
    );
    assert_eq!(
        vault.telnet_password(ssh.id).unwrap().unwrap().as_str(),
        "telnet test secret"
    );
    click(w, "telnet-menu");
    w.simulate_keystrokes("down enter");
    w.run_until_parked();
    assert!(w.debug_bounds("add-telnet").is_some());
    let restored = vault.hosts().unwrap().remove(0);
    assert_eq!(restored.id, ssh.id);
    assert_eq!(restored.profile, ssh.profile);
    assert!(vault.telnet_password(ssh.id).unwrap().is_none());
    click(w, "add-telnet");
    let config = vault.hosts().unwrap().remove(0).profile.telnet.unwrap();
    assert_eq!(config.port, 23);
    assert!(config.username.is_empty());
    assert!(vault.telnet_password(ssh.id).unwrap().is_none());
    assert_eq!(
        vault.password(ssh.id).unwrap().unwrap().as_str(),
        "ssh test secret"
    );
}

#[gpui::test]
fn host_chaining_drafts_order_reopen_and_clear(cx: &mut TestAppContext) {
    use terust_model::HostId;
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    cx.update(gpui_component::init);
    let mut page = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let view = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        page = Some(view.clone());
        Root::new(view, w, cx)
    });
    let page = page.unwrap();
    w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(1650.)));
    for address in ["a.invalid", "b.invalid"] {
        click(w, "new");
        w.simulate_input(address);
        click(w, "close-editor");
    }
    let edit = |w: &mut VisualTestContext| {
        click(w, "host-2");
        w.simulate_keystrokes("e");
        w.run_until_parked();
    };
    let saved = || vault.login(HostId(2)).unwrap().host.profile.host_chain;
    edit(w);
    click(w, "show-more");
    click(w, "Host Chaining");
    click(w, "chain-save");
    click(w, "chain-add");
    assert!(w.debug_bounds("forward-host-2").is_none());
    click(w, "forward-host-1");
    click(w, "chain-back");
    assert!(saved().is_empty());
    click(w, "Host Chaining");
    click(w, "chain-add");
    click(w, "forward-host-1");
    click(w, "chain-save");
    assert_eq!(saved(), [HostId(1)]);
    click(w, "close-editor");
    assert_eq!(saved(), [HostId(1)]);
    edit(w);
    w.update(|_, cx| {
        let editor = page.read(cx).editor.as_ref().unwrap();
        assert_eq!(editor.id, Some(HostId(2)));
        assert_eq!(editor.host_chain, [HostId(1)]);
    });
    click(w, "Host Chaining");
    click(w, "chain-add");
    assert!(w.debug_bounds("forward-empty-hosts").is_some());
    click(w, "forward-new-host");
    w.simulate_input("outer.invalid");
    click(w, "editor-connect");
    assert_eq!(saved(), [HostId(1)]);
    click(w, "chain-save");
    assert_eq!(saved(), [HostId(3), HostId(1)]);
    w.update(|_, cx| {
        let OpenSession::Ssh(_, credentials, _) =
            page.read(cx).saved_connection(HostId(2)).unwrap()
        else {
            panic!("Expected SSH")
        };
        assert_eq!(
            credentials.jumps[0].target.endpoint.address,
            "outer.invalid"
        );
        assert_eq!(credentials.jumps[1].target.endpoint.address, "a.invalid");
    });
    click(w, "Host Chaining");
    click(w, "chain-clear");
    assert_eq!(saved(), [HostId(3), HostId(1)]);
    click(w, "chain-save");
    assert!(saved().is_empty());
}

#[derive(Default)]
struct DetailLabels(std::cell::RefCell<std::collections::HashMap<&'static str, gpui::TextLayout>>);
impl gpui::Global for DetailLabels {}

pub(super) fn observe_detail(label: &'static str, cx: &gpui::App) -> gpui::StyledText {
    let text = gpui::StyledText::new(label);
    if let Some(labels) = cx.try_global::<DetailLabels>() {
        labels.0.borrow_mut().insert(label, text.layout().clone());
    }
    text
}

#[gpui::test]
fn ssh_advanced_options_match_the_new_and_saved_host_drawers(cx: &mut TestAppContext) {
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    cx.update(gpui_component::init);
    cx.update(|cx| cx.set_global(DetailLabels::default()));
    let mut page = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let view = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        page = Some(view.clone());
        Root::new(view, w, cx)
    });
    let page = page.unwrap();
    w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(1650.)));
    let check_telnet = |w: &mut VisualTestContext| {
        let ssh = w.debug_bounds("ssh-section").unwrap();
        let telnet = w.debug_bounds("add-telnet").unwrap();
        assert_eq!(telnet.left(), ssh.left());
        assert_eq!(telnet.right(), ssh.right());
        assert_eq!(telnet.top() - ssh.bottom(), gpui::px(15.));
        assert_eq!(telnet.size.height, gpui::px(36.));
    };
    let check_rows = |w: &mut VisualTestContext| {
        let mut last = gpui::px(0.);
        for label in [
            "Agent Forwarding",
            "Startup snippet",
            "Host Chaining",
            "Proxy",
            "Environment Variable",
            "UTF-8",
            "Mosh",
            "terminal-theme",
        ] {
            let bounds = w.debug_bounds(label).expect(label);
            assert!(bounds.top() >= last, "{label} is out of order");
            last = bounds.bottom();
        }
        let forwarding = w.debug_bounds("Agent Forwarding").unwrap();
        let snippet = w.debug_bounds("Startup snippet").unwrap();
        // Inspect the shaped text, including the nested label inside GPUI's button.
        w.update(|_, cx| {
            let labels = cx.global::<DetailLabels>().0.borrow();
            for label in ["Agent Forwarding", "Mosh"] {
                let line = labels[label].line_layout_for_index(0).unwrap();
                assert_eq!(line.font_size(), gpui::px(14.), "{label}");
            }
        });
        assert_eq!(forwarding.left(), snippet.left());
        assert_eq!(forwarding.right(), snippet.right());
        check_telnet(w);
    };
    click(w, "new");
    check_rows(w);
    w.simulate_resize(gpui::size(gpui::px(740.), gpui::px(1650.)));
    check_rows(w);
    w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(1650.)));
    w.simulate_input("127.0.0.1");
    click(w, "close-editor");
    let before = vault.hosts().unwrap();
    click(w, "host-1");
    w.simulate_keystrokes("e");
    w.run_until_parked();
    w.update(|_, cx| assert!(!page.read(cx).editor.as_ref().unwrap().advanced_expanded));
    let disclosure_gap = |w: &mut VisualTestContext| {
        let more = w.debug_bounds("show-more").unwrap();
        let credentials = w.debug_bounds("add-credential").unwrap();
        let ssh = w.debug_bounds("ssh-section").unwrap();
        assert_eq!(more.left(), credentials.left());
        assert_eq!(ssh.bottom() - more.center().y, gpui::px(25.));
        check_telnet(w);
        more.top() - credentials.bottom()
    };
    let default_gap = disclosure_gap(w);
    click(w, "show-more");
    w.update(|_, cx| assert!(page.read(cx).editor.as_ref().unwrap().advanced_expanded));
    check_rows(w);
    click(w, "close-editor");
    assert_eq!(vault.hosts().unwrap(), before);
    let reopen = |w: &mut VisualTestContext| {
        click(w, "host-1");
        w.simulate_keystrokes("e");
        w.run_until_parked();
    };
    reopen(w);
    click(w, "show-more");
    click(w, "Agent Forwarding");
    w.simulate_keystrokes("down enter");
    w.run_until_parked();
    assert!(vault.hosts().unwrap()[0].profile.agent_forwarding);
    click(w, "close-editor");
    reopen(w);
    w.update(|_, cx| {
        let editor = page.read(cx).editor.as_ref().unwrap();
        assert!(editor.agent_forwarding);
        assert!(!editor.advanced_expanded);
    });
    assert!(
        w.debug_bounds("Agent Forwarding").unwrap().bottom()
            <= w.debug_bounds("show-more").unwrap().top()
    );
    assert!(disclosure_gap(w) > default_gap);
    click(w, "Agent Forwarding");
    w.simulate_keystrokes("down down enter");
    w.run_until_parked();
    assert!(!vault.hosts().unwrap()[0].profile.agent_forwarding);
    click(w, "close-editor");
    reopen(w);
    w.update(|_, cx| {
        let editor = page.read(cx).editor.as_ref().unwrap();
        assert!(!editor.agent_forwarding);
        assert!(!editor.advanced_expanded);
    });
    assert_eq!(disclosure_gap(w), default_gap);

    // Switching off from the expanded form keeps the row until the drawer is closed.
    click(w, "show-more");
    let field = w.debug_bounds("Agent Forwarding").unwrap();
    let trailing_edge = gpui::point(field.right() - gpui::px(3.), field.center().y);
    w.simulate_click(trailing_edge, Modifiers::default());
    w.run_until_parked();
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    w.update(|window, cx| {
        let editor = page.read(cx).editor.as_ref().unwrap();
        assert!(editor.forwarding_popup.is_none());
        assert!(editor.focus.is_focused(window));
    });
    w.simulate_click(trailing_edge, Modifiers::default());
    w.run_until_parked();
    w.simulate_keystrokes("down enter");
    w.run_until_parked();
    assert!(vault.hosts().unwrap()[0].profile.agent_forwarding);
    click(w, "Agent Forwarding");
    w.simulate_keystrokes("down down enter");
    w.run_until_parked();
    assert!(!vault.hosts().unwrap()[0].profile.agent_forwarding);
    w.update(|_, cx| assert!(page.read(cx).editor.as_ref().unwrap().advanced_expanded));
    check_rows(w);
    click(w, "close-editor");
    w.update(|_, cx| assert!(page.read(cx).editor.is_none()));
    reopen(w);
    assert_eq!(disclosure_gap(w), default_gap);
    click(w, "show-more");
    check_rows(w);
    w.update(|_, cx| assert!(!page.read(cx).editor.as_ref().unwrap().agent_forwarding));
}

#[gpui::test]
fn creates_first_host_from_empty_vault(cx: &mut TestAppContext) {
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    cx.update(gpui_component::init);
    let mut page = None;
    let (_root, cx) = cx.add_window_view(|w, cx| {
        let view = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        page = Some(view.clone());
        Root::new(view, w, cx)
    });
    let page = page.unwrap();
    assert!(cx.debug_bounds("empty-vault").is_some());
    click(cx, "new");
    cx.update(|w, cx| {
        assert!(
            page.read(cx)
                .editor
                .as_ref()
                .unwrap()
                .address
                .focus_handle(cx)
                .is_focused(w)
        )
    });
    cx.simulate_input("beacon.example.test");
    click(cx, "close-editor");
    assert_eq!(
        vault.hosts().unwrap()[0].profile.label,
        "beacon.example.test"
    );
    assert!(cx.debug_bounds("host-1").is_some());
    cx.update(|w, cx| assert!(page.read(cx).results_focus.is_focused(w)));
}

#[gpui::test]
fn removing_filtered_hosts_uses_the_confirmed_selection_only(cx: &mut TestAppContext) {
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let mut profile = HostProfile {
        label: "Other host".into(),
        agent_forwarding: false,
        host_chain: Vec::new(),
        ssh_theme: None,
        backspace: Default::default(),
        telnet: None,
        group: String::new(),
        target: SshTarget {
            endpoint: Endpoint {
                address: "127.0.0.1".into(),
                port: 22,
            },
            username: String::new(),
            auth: Authentication::Password,
        },
    };
    let hidden = vault.save(None, &profile).unwrap();
    profile.label = "Bulk unselected".into();
    let unselected = vault.save(None, &profile).unwrap();
    profile.label = "Bulk first".into();
    let first = vault.save(None, &profile).unwrap();
    profile.label = "Bulk second".into();
    let second = vault.save(None, &profile).unwrap();
    cx.update(gpui_component::init);
    cx.update(super::init);
    let mut page = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let view =
            cx.new(|cx| HostsPage::new(vault.clone(), vault.hosts().unwrap(), vec![], w, cx));
        page = Some(view.clone());
        Root::new(view, w, cx)
    });
    let page = page.unwrap();
    page.update_in(w, |page, w, cx| {
        page.search
            .update(cx, |search, cx| search.set_value("Bulk", w, cx));
    });
    w.run_until_parked();
    assert!(w.debug_bounds("host-1").is_none());
    click(w, "host-4");
    let other = w.debug_bounds("host-3").unwrap().center();
    w.simulate_click(other, Modifiers::secondary_key());
    w.run_until_parked();
    let check_selection = |w: &mut VisualTestContext| {
        w.update(|_, cx| {
            let page = page.read(cx);
            assert!(page.is_selected(first) && page.is_selected(second));
            assert!(!page.is_selected(hidden) && !page.is_selected(unselected));
        });
    };
    check_selection(w);
    right_click(w, "host-4");
    click(w, "host-menu-Remove");
    assert!(w.debug_bounds("remove-host-previews").is_some());
    w.simulate_keystrokes("escape");
    w.update(|w, cx| assert!(page.read(cx).results_focus.is_focused(w)));
    assert_eq!(vault.hosts().unwrap().len(), 4);
    check_selection(w);

    click(w, "host-4");
    w.simulate_keystrokes("shift-right");
    check_selection(w);
    w.simulate_keystrokes("shift-left");
    w.update(|_, cx| assert!(page.read(cx).additional_selection.is_empty()));
    w.simulate_keystrokes("shift-right");
    right_click(w, "host-3");
    click(w, "host-menu-Remove");
    w.simulate_keystrokes("tab tab enter");
    let mut remaining: Vec<_> = vault
        .hosts()
        .unwrap()
        .into_iter()
        .map(|host| host.id.0)
        .collect();
    remaining.sort_unstable();
    assert_eq!(remaining, vec![hidden.0, unselected.0]);
    w.update(|w, cx| {
        let page = page.read(cx);
        assert!(page.results_focus.is_focused(w));
        assert_eq!(page.search.read(cx).value().as_ref(), "Bulk");
    });
}

#[gpui::test]
fn changing_host_order_keeps_the_filtered_selection_and_keyboard_target(cx: &mut TestAppContext) {
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let mut profile = HostProfile {
        label: "Order alpha".into(),
        agent_forwarding: false,
        host_chain: Vec::new(),
        ssh_theme: None,
        backspace: Default::default(),
        telnet: None,
        group: String::new(),
        target: SshTarget {
            endpoint: Endpoint {
                address: "127.0.0.1".into(),
                port: 22,
            },
            username: String::new(),
            auth: Authentication::Password,
        },
    };
    let first = vault.save(None, &profile).unwrap();
    profile.label = "Excluded".into();
    vault.save(None, &profile).unwrap();
    profile.label = "Order zulu".into();
    let last = vault.save(None, &profile).unwrap();
    cx.update(gpui_component::init);
    let mut page = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let view =
            cx.new(|cx| HostsPage::new(vault.clone(), vault.hosts().unwrap(), vec![], w, cx));
        page = Some(view.clone());
        Root::new(view, w, cx)
    });
    let page = page.unwrap();
    page.update_in(w, |page, w, cx| {
        page.search
            .update(cx, |search, cx| search.set_value("Order", w, cx));
    });
    w.run_until_parked();
    assert!(w.debug_bounds("host-2").is_none());
    let first_is_alpha = |w: &mut VisualTestContext| {
        let alpha = w.debug_bounds("host-1").unwrap().origin;
        let zulu = w.debug_bounds("host-3").unwrap().origin;
        (alpha.y, alpha.x) < (zulu.y, zulu.x)
    };
    assert!(!first_is_alpha(w));
    click(w, "host-3");
    click(w, "host-sort");
    click(w, "host-sort-A-z");
    assert!(first_is_alpha(w));
    click(w, "host-sort");
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    w.update(|w, cx| {
        let page = page.read(cx);
        assert_eq!(page.selected, Some(last));
        assert!(page.card_focus.is_focused(w));
        assert_eq!(page.search.read(cx).value().as_ref(), "Order");
    });
    w.simulate_keystrokes("e");
    w.update(|_, cx| assert_eq!(page.read(cx).editor.as_ref().unwrap().id, Some(last)));
    click(w, "close-editor");
    click(w, "host-1");
    click(w, "host-sort");
    click(w, "host-sort-Z-a");
    assert!(!first_is_alpha(w));
    click(w, "host-sort");
    click(w, "host-sort-Oldest to newest");
    assert!(first_is_alpha(w));
    click(w, "host-sort");
    click(w, "host-sort-Newest to oldest");
    assert!(!first_is_alpha(w));
    w.update(|_, cx| assert_eq!(page.read(cx).selected, Some(first)));
}

#[gpui::test]
fn filtered_edit_restores_results_focus_and_retains_query(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.sqlite3");
    let vault = Vault::open(&path).unwrap();
    let mut host = HostProfile {
        label: "Beacon".into(),
        agent_forwarding: false,
        host_chain: Vec::new(),
        ssh_theme: None,
        backspace: Default::default(),
        telnet: None,
        group: "Empty".into(),
        target: SshTarget {
            endpoint: Endpoint {
                address: "beacon.example.test".into(),
                port: 22,
            },
            username: "dev".into(),
            auth: Authentication::Password,
        },
    };
    let id = vault.save(None, &host).unwrap();
    host.group.clear();
    vault.save(Some(id), &host).unwrap();
    cx.update(gpui_component::init);
    let mut page = None;
    let (_root, cx) = cx.add_window_view(|w, cx| {
        let view = cx.new(|cx| {
            HostsPage::new(
                vault.clone(),
                vault.hosts().unwrap(),
                vault.host_groups().unwrap(),
                w,
                cx,
            )
        });
        page = Some(view.clone());
        Root::new(view, w, cx)
    });
    let page = page.unwrap();
    click(cx, "group-0");
    assert!(cx.debug_bounds("empty-group").is_some());
    click(cx, "back");
    cx.simulate_keystrokes("secondary-f");
    cx.simulate_input("terust-parity-041");
    cx.run_until_parked();
    assert!(cx.debug_bounds("no-results").is_some());
    cx.update(|w, cx| assert!(page.read(cx).search.focus_handle(cx).is_focused(w)));
    cx.simulate_keystrokes("secondary-a backspace");
    cx.simulate_input("Beacon");
    cx.run_until_parked();
    click(cx, "host-1");
    cx.update(|w, cx| {
        assert_eq!(page.read(cx).selected, Some(id));
        assert!(page.read(cx).card_focus.is_focused(w));
    });
    let full_width = cx.debug_bounds("results").unwrap().size.width;
    click(cx, "edit");
    assert!(cx.debug_bounds("results").unwrap().size.width < full_width);
    assert!(cx.debug_bounds("host-label").unwrap().size.width > gpui::px(150.));
    cx.simulate_keystrokes("escape");
    cx.update(|_, cx| assert!(page.read(cx).editor.is_some()));
    click(cx, "host-label");
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("Beacon updated");
    click(cx, "close-editor");
    cx.update(|w, cx| {
        let state = page.read(cx);
        assert!(state.editor.is_none());
        assert!(state.results_focus.is_focused(w));
        assert_eq!(state.selected, None);
        assert_eq!(state.search.read(cx).value().as_ref(), "Beacon");
    });
    assert_eq!(
        Vault::open(&path).unwrap().hosts().unwrap()[0]
            .profile
            .label,
        "Beacon updated"
    );
    cx.simulate_keystrokes("e");
    cx.run_until_parked();
    cx.update(|_, cx| assert!(page.read(cx).editor.is_none()));
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    cx.update(|w, cx| {
        let state = page.read(cx);
        assert!(state.card_focus.is_focused(w));
        assert_eq!(state.selected, Some(id));
    });
    cx.simulate_keystrokes("e");
    cx.run_until_parked();
    cx.update(|_, cx| {
        let editor = page.read(cx).editor.as_ref().expect("Selected host editor");
        assert_eq!(editor.id, Some(id));
    });
}

#[gpui::test]
fn group_drawer_creates_nests_renames_navigates_and_removes_groups(cx: &mut TestAppContext) {
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    cx.update(gpui_component::init);
    let mut hosts_page = None;
    let (_root, w) = cx.add_window_view(|w, cx| {
        let page = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
        hosts_page = Some(page.clone());
        Root::new(page, w, cx)
    });
    let page = hosts_page.unwrap();
    w.simulate_resize(gpui::size(gpui::px(1100.), gpui::px(720.)));

    // 1. Open New Group drawer: Label spans full width, and SSH starts behind "Add protocol".
    click(w, "create-menu");
    click(w, "new-group");
    assert!(w.debug_bounds("group-label-input").unwrap().size.width > gpui::px(180.));
    assert!(w.debug_bounds("group-add-protocol").is_some());
    w.simulate_input("Cloud");
    click(w, "group-add-protocol");
    click(w, "group-add-ssh");
    click(w, "group-port");
    w.simulate_input("2222");
    click(w, "close-group");
    assert_eq!(vault.groups().unwrap(), ["Cloud"]);
    assert_eq!(vault.group_ssh_port("Cloud").unwrap(), 2222);

    // 2. Create a nested subgroup via the Parent Group dropdown picker.
    click(w, "create-menu");
    click(w, "new-group");
    w.simulate_input("Prod");
    click(w, "group-parent-picker");
    click(w, "group-parent-option-0");
    click(w, "close-group");
    assert_eq!(vault.group_ssh_port("Prod").unwrap(), 2222);

    // 3. Navigate Cloud -> Prod and verify full breadcrumb trail (All hosts > Cloud > Prod).
    click(w, "group-0");
    w.update(|_, cx| assert_eq!(page.read(cx).group.as_deref(), Some("Cloud")));
    click(w, "group-0");
    w.update(|_, cx| assert_eq!(page.read(cx).group.as_deref(), Some("Prod")));
    assert!(w.debug_bounds("breadcrumb-root").is_some());
    assert!(w.debug_bounds("back").is_some());
    assert!(w.debug_bounds("edit-current-group").is_some());

    // 4. Edit current group via breadcrumb pencil: rename Prod -> Production and clear parent.
    click(w, "edit-current-group");
    w.simulate_keystrokes("secondary-a");
    w.simulate_input("Production");
    click(w, "group-parent-clear");
    click(w, "close-group");
    w.update(|_, cx| assert_eq!(page.read(cx).group.as_deref(), Some("Production")));
    assert_eq!(vault.group_ssh_port("Production").unwrap(), 22);

    // Return to All hosts and add a host inside Cloud, then remove Cloud via drawer menu.
    click(w, "back");
    w.update(|_, cx| assert_eq!(page.read(cx).group, None));
    let host_in_cloud = HostProfile {
        label: "cloud-box".into(),
        agent_forwarding: false,
        host_chain: Vec::new(),
        ssh_theme: None,
        backspace: Default::default(),
        telnet: None,
        group: "Cloud".into(),
        target: SshTarget {
            endpoint: Endpoint {
                address: "cloud.example.test".into(),
                port: 2222,
            },
            username: "ops".into(),
            auth: Authentication::Password,
        },
    };
    vault.save(None, &host_in_cloud).unwrap();
    w.update(|_, cx| {
        page.update(cx, |page, cx| {
            page.hosts = vault.hosts().unwrap();
            page.groups = vault.host_groups().unwrap();
            cx.notify();
        });
    });
    w.run_until_parked();

    // Group 0 is "Cloud" (alphabetical before "Production"); hover to reveal edit button, then open Group Details.
    let group_center = w.debug_bounds("group-0").unwrap().center();
    w.simulate_mouse_move(group_center, None, Modifiers::default());
    w.run_until_parked();
    click(w, "edit-group-0");
    w.update(|_, cx| {
        assert_eq!(
            page.read(cx)
                .group_editor
                .as_ref()
                .and_then(|editor| editor.existing_name()),
            Some("Cloud")
        );
    });
    click(w, "group-more-menu");
    click(w, "group-drawer-remove");
    click(w, "accept-confirmation");
    assert_eq!(vault.groups().unwrap(), ["Production"]);
    assert!(vault.hosts().unwrap().is_empty());
}
