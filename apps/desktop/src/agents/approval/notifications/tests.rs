use super::super::{
    change,
    tests::{publish, report, workspace},
};
use super::{
    Backend, Event, Permission, Preview, handle, install, queue, refresh, setting, toggle,
};
use gpui::{Modifiers, TestAppContext, VisualTestContext, px, size};
use std::{
    cell::{Cell, RefCell},
    path::Path,
    rc::Rc,
};
use terust_vault::Vault;

#[derive(Default)]
struct Fake {
    enabled: Cell<bool>,
    foreground: Cell<bool>,
    checks: RefCell<Vec<(u64, bool)>>,
    posted: RefCell<Vec<Preview>>,
    removed: RefCell<Vec<String>>,
}

impl Backend for Rc<Fake> {
    fn enabled(&self) -> bool {
        self.enabled.get()
    }
    fn save(&self, enabled: bool) {
        self.enabled.set(enabled);
    }
    fn foreground(&self) -> bool {
        self.foreground.get()
    }
    fn check(&self, generation: u64, request: bool) {
        self.checks.borrow_mut().push((generation, request));
    }
    fn post(&self, preview: Preview) -> String {
        let mut posted = self.posted.borrow_mut();
        posted.push(preview);
        posted.len().to_string()
    }
    fn remove(&self, id: &str) {
        self.removed.borrow_mut().push(id.into());
    }
}

#[test]
fn preview_uses_readable_actions_and_single_line_labels() {
    for (op, action) in [
        ("exec", "Run command"),
        ("run_snippet", "Run snippet"),
        ("upload_file", "Upload file"),
        ("write_file", "Write file"),
        ("rename_file", "Rename file"),
        ("unknown /private/file", "Review operation"),
    ] {
        let preview = Preview::new(" Claude   Code ", op, Some("  重启\n服务  "), 7);
        assert_eq!(preview.title, "Claude Code · Approval required");
        assert_eq!(preview.body, format!("{action} · 重启 服务"));
    }
    for missing in [None, Some(" "), Some("test\u{202e}name"), Some("\0")] {
        let preview = Preview::new("", "exec", missing, 7);
        assert_eq!(preview.title, "MCP agent · Approval required");
        assert_eq!(preview.body, "Run command · Task #7");
    }
    let long = Preview::new("Codex", "exec", Some(&"测".repeat(128)), 7);
    assert_eq!(long.body, format!("Run command · {}…", "测".repeat(80)));
}

#[gpui::test]
fn mcp_settings_and_workspace_share_one_notification(cx: &mut TestAppContext) {
    let v = Vault::open(Path::new(":memory:")).unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (ws, mut main) = workspace(cx, &v, &rt, Path::new("unused"));
    let fake = Rc::new(Fake::default());
    cx.update(|cx| install(fake.clone(), cx));
    let settings = cx.update(|cx| crate::Workspace::settings_window(ws, cx).unwrap());
    let mut ui = VisualTestContext::from_window(settings, cx);
    ui.simulate_resize(size(px(1100.), px(680.)));
    ui.run_until_parked();
    for name in ["MCP", "mcp-notifications"] {
        let bounds = ui.debug_bounds(name).expect(name);
        ui.simulate_click(bounds.center(), Modifiers::default());
        ui.run_until_parked();
    }
    assert!(fake.enabled.get());
    assert_eq!(*fake.checks.borrow(), [(2, true)]);
    cx.update(|cx| handle(Event::Permission(2, Permission::Ready), cx));
    publish(&mut main, vec![report(1, 1)]);
    ui.run_until_parked();
    assert!(ui.debug_bounds("approval-card").is_some());
    assert!(main.debug_bounds("approval-card").is_some());
    assert_eq!(fake.posted.borrow().len(), 1);
    cx.update(|cx| {
        handle(Event::Posted("1".into(), false), cx);
        assert!(setting(cx).unwrap().1.contains("could not deliver"));
    });
    publish(&mut main, vec![report(1, 1), report(2, 1)]);
    assert_eq!(fake.posted.borrow().len(), 2);
    cx.update(|cx| {
        handle(Event::Posted("2".into(), true), cx);
        assert!(!setting(cx).unwrap().1.contains("could not deliver"));
    });
    publish(&mut main, vec![]);
    assert_eq!(*fake.removed.borrow(), ["1", "2"]);
    assert!(!v.mcp_enabled().unwrap());
}

#[gpui::test]
fn permissions_are_opt_in_and_late_callbacks_cannot_reenable_alerts(cx: &mut TestAppContext) {
    let fake = Rc::new(Fake::default());
    cx.update(|cx| install(fake.clone(), cx));
    cx.update(|cx| {
        assert!(!setting(cx).unwrap().0);
        refresh(cx);
        assert!(fake.checks.borrow().is_empty());
        toggle(true, cx);
        refresh(cx);
        assert_eq!(*fake.checks.borrow(), [(2, true)]);
        handle(Event::Permission(2, Permission::Blocked), cx);
        assert!(setting(cx).unwrap().1.contains("System Settings"));
        refresh(cx);
        assert_eq!(fake.checks.borrow()[1], (3, false));
        toggle(false, cx);
        handle(Event::Permission(3, Permission::Ready), cx);
        assert!(!setting(cx).unwrap().0);
        assert!(!fake.enabled.get());
    });
}

#[gpui::test]
fn background_approvals_route_by_peer_and_expire_without_replaying(cx: &mut TestAppContext) {
    let v = Vault::open(Path::new(":memory:")).unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let (_, mut ui) = workspace(cx, &v, &rt, &dir.path().join("notify"));
    let fake = Rc::new(Fake::default());
    fake.enabled.set(true);
    cx.update(|cx| install(fake.clone(), cx));
    assert_eq!(*fake.checks.borrow(), [(1, false)]);
    let mut first = report(1, 3);
    first.1.label = "Claude Code".into();
    first.1.jobs[0].command = Some("cat /secret".into());
    first.1.jobs[0].preview = "PRIVATE OUTPUT".into();
    let second = report(2, 3);
    let mut third = report(3, 3);
    third.1.label = "Codex".into();
    third.1.jobs[0].operation = "upload_file".into();
    third.1.jobs[0].task = Some(terust_vault::mcp::TaskContext {
        group: None,
        retry_key: None,
        name: Some("部署 web-service".into()),
        job: 3,
        started_ms: 1,
    });
    publish(&mut ui, vec![first.clone()]);
    assert!(fake.posted.borrow().is_empty());
    cx.update(|cx| handle(Event::Permission(1, Permission::Ready), cx));
    assert_eq!(
        fake.posted.borrow()[0],
        Preview {
            title: "Claude Code · Approval required".into(),
            body: "Run command · Task #3".into(),
        }
    );
    fake.foreground.set(true);
    publish(&mut ui, vec![first.clone(), second.clone()]);
    fake.foreground.set(false);
    let all = vec![first.clone(), second.clone(), third.clone()];
    publish(&mut ui, all.clone());
    publish(&mut ui, all.clone());
    assert_eq!(fake.posted.borrow().len(), 2);
    assert_eq!(
        fake.posted.borrow()[1],
        Preview {
            title: "Codex · Approval required".into(),
            body: "Upload file · 部署 web-service".into(),
        }
    );
    cx.update(|cx| change(cx, |q| q.hidden = true));
    cx.update(|cx| handle(Event::Open("2".into()), cx));
    cx.update(|cx| {
        let q = queue(cx).unwrap();
        assert_eq!(q.current(), Some((3, 3)));
        assert_eq!(q.pending.len(), 3);
        assert!(q.answered.is_empty());
        change(cx, |q| {
            q.decide((3, 3), false).unwrap();
        });
    });
    assert_eq!(*fake.removed.borrow(), ["2"]);
    publish(&mut ui, all);
    assert_eq!(fake.posted.borrow().len(), 2);
    let mut expired = first;
    expired.1.jobs[0].approval_remaining_ms = Some(0);
    publish(&mut ui, vec![expired, second.clone()]);
    assert_eq!(*fake.removed.borrow(), ["2", "1"]);
    cx.update(|cx| {
        handle(Event::Posted("1".into(), true), cx);
        handle(Event::Open("1".into()), cx);
        assert_eq!(queue(cx).unwrap().current(), Some((2, 3)));
    });
    assert_eq!(*fake.removed.borrow(), ["2", "1", "1"]);
    publish(&mut ui, vec![second.clone(), report(4, 3)]);
    cx.update(|cx| toggle(false, cx));
    assert_eq!(fake.removed.borrow().last().unwrap(), "3");
    publish(&mut ui, vec![second, report(4, 3), report(5, 3)]);
    assert_eq!(fake.posted.borrow().len(), 3);
}
