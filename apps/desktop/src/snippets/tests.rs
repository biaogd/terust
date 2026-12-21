use super::{Duration, SnippetLibrary, Vault};
use gpui::Focusable;
use gpui::{
    AppContext, Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, px, size,
};
use gpui_component::Root;

fn setup(
    cx: &mut TestAppContext,
    terminal: bool,
) -> (Vault, Entity<SnippetLibrary>, &mut VisualTestContext) {
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    cx.update(gpui_component::init);
    let mut view = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let lib = cx.new(|cx| SnippetLibrary::new(vault.clone(), terminal, w, cx));
        lib.update(cx, |s, cx| s.open(w, cx));
        view = Some(lib.clone());
        Root::new(lib, w, cx)
    });
    w.simulate_resize(size(px(if terminal { 300. } else { 1096. }), px(750.)));
    w.run_until_parked();
    (vault, view.unwrap(), w)
}

fn click(w: &mut VisualTestContext, id: &'static str) {
    let pos = w.debug_bounds(id).expect(id).center();
    w.simulate_click(pos, Modifiers::default());
    w.run_until_parked();
}
fn context(w: &mut VisualTestContext, id: &'static str) {
    let pos = w.debug_bounds(id).expect(id).center();
    w.simulate_mouse_down(pos, MouseButton::Right, Modifiers::default());
    w.simulate_mouse_up(pos, MouseButton::Right, Modifiers::default());
    w.run_until_parked();
}
fn settle(w: &mut VisualTestContext) {
    w.run_until_parked();
    w.executor().advance_clock(Duration::from_secs(1));
    w.run_until_parked();
}

#[gpui::test]
fn vault_snippet_discard_autosave_menu_and_search(cx: &mut TestAppContext) {
    let (vault, view, w) = setup(cx, false);
    click(w, "new-snippet");
    w.simulate_input("Check");
    settle(w);
    assert!(vault.snippets().unwrap().is_empty());
    w.simulate_keystrokes("escape");
    click(w, "cancel-snippet-confirm");
    click(w, "snippet-script");
    w.simulate_input("echo test\necho More");
    settle(w);
    assert_eq!(vault.snippets().unwrap()[0].label, "Check");
    assert_eq!(
        w.debug_bounds("snippet-script").unwrap().size.height,
        px(126.)
    );
    click(w, "close-snippet");
    w.update(|_, cx| assert!(view.read(cx).draft.is_none(), "editor open after close"));
    click(w, "snippet-1");
    w.update(|_, cx| {
        assert!(
            view.read(cx).draft.is_none(),
            "editor reopened by single click"
        )
    });
    w.simulate_keystrokes("e");
    w.run_until_parked();
    w.update(|_, cx| assert!(view.read(cx).draft.is_some()));
    click(w, "close-snippet");
    context(w, "snippet-1");
    click(w, "duplicate-snippet");
    assert_eq!(vault.snippets().unwrap()[0].label, "Check copy");
    click(w, "show-snippet-search");
    w.simulate_input("MORE");
    w.run_until_parked();
    assert!(w.debug_bounds("snippet-1").is_some() && w.debug_bounds("snippet-2").is_some());
    w.simulate_input("xxx");
    w.run_until_parked();
    w.update(|_, cx| assert!(view.read(cx).cards(cx).1.is_empty()));
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    click(w, "snippet-layout");
    click(w, "snippet-list-mode");
    assert_eq!(w.debug_bounds("snippet-1").unwrap().size.height, px(63.));
    click(w, "snippet-sort");
    click(w, "Oldest to newest");
    assert!(
        w.debug_bounds("snippet-1").unwrap().top() < w.debug_bounds("snippet-2").unwrap().top()
    );
    context(w, "snippet-2");
    click(w, "remove-snippet");
    click(w, "confirm-snippet");
    assert_eq!(vault.snippets().unwrap().len(), 1);
    w.update(|_, cx| assert!(!view.read(cx).editing()));
}

#[gpui::test]
fn snippet_package_selection_and_saved_targets(cx: &mut TestAppContext) {
    use terust_model::{Authentication, Endpoint, HostProfile, SshTarget};
    let (vault, view, w) = setup(cx, false);
    let id = vault
        .save(
            None,
            &HostProfile {
                label: "QA".into(),
                group: String::new(),
                target: SshTarget {
                    username: "demo".into(),
                    auth: Authentication::Password,
                    endpoint: Endpoint {
                        address: "local.invalid".into(),
                        port: 2222,
                    },
                },
                ssh_theme: None,
                telnet: None,
                backspace: Default::default(),
                agent_forwarding: false,
                host_chain: Vec::new(),
            },
        )
        .unwrap();
    click(w, "snippet-add-menu");
    click(w, "new-package");
    w.simulate_input("QA Package");
    settle(w);
    click(w, "close-snippet");
    click(w, "package-1");
    w.simulate_keystrokes("enter");
    w.run_until_parked();
    click(w, "new-snippet");
    assert!(w.debug_bounds("unassign-package").is_some());
    click(w, "snippet-script");
    w.simulate_input("echo second");
    settle(w);
    assert_eq!(vault.snippets().unwrap()[0].package, Some(1));
    click(w, "snippet-run-targets");
    click(w, "accept-targets");
    assert!(w.debug_bounds("target-search").is_some());
    click(w, "target-search");
    w.simulate_input("local.invalid");
    w.run_until_parked();
    click(w, "snippet-target-1");
    click(w, "accept-targets");
    assert_eq!(vault.snippets().unwrap()[0].targets, [id]);
    click(w, "unassign-package");
    click(w, "close-snippet");
    click(w, "all-snippets");
    click(w, "snippet-1");
    w.simulate_keystrokes("e");
    w.run_until_parked();
    click(w, "snippet-package");
    w.simulate_input("Fresh");
    w.simulate_keystrokes("enter");
    settle(w);
    assert_eq!(vault.snippet_packages().unwrap()[0].label, "Fresh");
    assert_eq!(vault.snippets().unwrap()[0].package, Some(2));
    w.update(|_, cx| assert!(view.read(cx).error.is_none()));
    vault.remove_host(id).unwrap();
    assert!(vault.snippets().unwrap()[0].targets.is_empty());
    assert!(vault.remove_snippets(&[], &[2]).is_err());
    click(w, "close-snippet");
    context(w, "package-2");
    click(w, "remove-snippet");
    w.update(|_, cx| assert_eq!(view.read(cx).ids(), (vec![1], vec![2])));
    let added = vault
        .save_snippet_details(None, "Another", "date", Some(2), &[])
        .unwrap();
    click(w, "confirm-snippet");
    assert_eq!(vault.snippets().unwrap().len(), 2);
    vault.remove_snippets(&[added], &[]).unwrap();
    w.update(|_, cx| view.update(cx, |s, cx| s.reload(cx)));
    w.run_until_parked();
    context(w, "package-2");
    click(w, "remove-snippet");
    click(w, "confirm-snippet");
    assert!(vault.snippets().unwrap().is_empty());
    assert_eq!(vault.snippet_packages().unwrap().len(), 1);
}

#[gpui::test]
fn snippet_shell_history_imports_only_the_chosen_command(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    std::fs::write(
        home.path().join(".zsh_history"),
        ": 1700000000:0;pwd\necho qa\npwd\n",
    )
    .unwrap();
    std::fs::write(
        home.path().join(".bash_history"),
        "#1700000001\necho qa\nwhoami\n",
    )
    .unwrap();
    let commands = super::editor::shell_history(home.path());
    assert_eq!(commands, ["pwd", "echo qa", "whoami"]);
    let (vault, view, w) = setup(cx, false);
    w.update(|_, cx| {
        view.update(cx, |s, cx| {
            s.history = Some(commands);
            cx.notify();
        })
    });
    settle(w);
    assert!(vault.snippets().unwrap().is_empty());
    click(w, "snippet-history-1");
    settle(w);
    let saved = vault.snippets().unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].script, "echo qa");
    w.update(|_, cx| assert!(!view.read(cx).editing()));
    vault
        .save_snippet(Some(saved[0].id), "updated", "echo new")
        .unwrap();
    w.update(|_, cx| {
        view.update(cx, |s, cx| {
            s.reload(cx);
            assert!(s.draft.is_none());
            assert_eq!(s.items[0].script, "echo new");
        })
    });
}

#[gpui::test]
fn terminal_snippet_explicit_save_and_copy(cx: &mut TestAppContext) {
    let (vault, view, w) = setup(cx, true);
    click(w, "new-snippet");
    click(w, "snippet-script");
    w.simulate_input("echo ready");
    settle(w);
    assert!(vault.snippets().unwrap().is_empty());
    click(w, "save-snippet");
    assert_eq!(vault.snippets().unwrap().len(), 1);
    context(w, "snippet-1");
    click(w, "copy-snippet");
    w.update(|_, cx| {
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().unwrap(),
            "echo ready"
        )
    });
    click(w, "new-snippet");
    w.simulate_input("Discard");
    w.update(|w, cx| {
        assert!(
            view.read(cx)
                .draft
                .as_ref()
                .unwrap()
                .label
                .focus_handle(cx)
                .is_focused(w)
        )
    });
    w.simulate_keystrokes("escape");
    w.run_until_parked();
    w.update(|_, cx| assert!(!view.read(cx).editing()));
    assert_eq!(vault.snippets().unwrap().len(), 1);
}
