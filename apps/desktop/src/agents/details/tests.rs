use super::{ActivityPage, Transcript};
use crate::preferences;
use gpui::{AppContext, Modifiers, TestAppContext, VisualTestContext, px, size};
use gpui_component::Root;
use terust_vault::{LogInfo, Vault, mcp::Record};

fn click(ui: &mut VisualTestContext, id: &'static str) {
    let point = ui.debug_bounds(id).expect(id).center();
    ui.simulate_click(point, Modifiers::default());
    ui.run_until_parked();
}

#[gpui::test]
fn activity_details_open_with_or_without_output_and_clear_immediately(cx: &mut TestAppContext) {
    let v = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let record = |outcome, output| {
        v.mcp_record(Record {
            host_label: "Demo",
            client: 1,
            host: 2,
            grant_id: 3,
            operation: "exec",
            outcome,
            duration: 90012,
            output,
        })
        .unwrap()
    };
    record("timed_out", None);
    v.save_desktop_preferences(r#"{"session_logs":true}"#)
        .unwrap();
    let epoch = v.mcp_log_epoch().unwrap().unwrap();
    let snapshot = || LogInfo {
        account: "Original agent".into(),
        host: "Demo".into(),
        scope: "mcp:3".into(),
        detail: "ssh, demo, exec".into(),
        ..Default::default()
    };
    record("completed", Some((epoch, snapshot(), "$ echo test\ntest")));
    record(
        "completed",
        Some((epoch, snapshot(), "$ echo later\nlater")),
    );
    cx.update(gpui_component::init);
    cx.update(|cx| preferences::install(v.clone(), cx));
    let mut view = None;
    let win = cx.add_window(|w, cx| {
        let page = cx.new(|cx| ActivityPage::new(v.clone(), cx));
        view = Some(page.clone());
        Root::new(page, w, cx)
    });
    let view = view.unwrap();
    let mut ui = VisualTestContext::from_window(win.into(), cx);
    ui.simulate_resize(size(px(850.), px(680.)));
    ui.run_until_parked();
    // A progress tick only repaints live jobs. Only a history change loads rows.
    record("completed", None);
    ui.update(|_, cx| cx.set_global(crate::agents::Changed));
    ui.run_until_parked();
    ui.update(|_, cx| assert_eq!(view.read(cx).history.len(), 3));
    ui.update(|_, cx| cx.set_global(preferences::LogsChanged));
    ui.run_until_parked();
    ui.update(|_, cx| {
        let page = view.read(cx);
        assert_eq!(page.history.len(), 4);
        assert_eq!(page.host_label(&page.history[0]), "Demo");
    });
    click(&mut ui, "activity-row-1");
    assert!(ui.debug_bounds("activity-reason").is_some());
    assert!(ui.debug_bounds("activity-no-transcript").is_some());
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    ui.update(|_, cx| assert!(view.read(cx).detail.is_none()));
    click(&mut ui, "activity-row-2");
    let bounds = ui.debug_bounds("activity-transcript").unwrap();
    assert!(bounds.size.height > px(80.));
    ui.update(|_, cx| {
        let detail = view.read(cx).detail.as_ref().unwrap();
        let Transcript::Recorded(info, text) = &detail.transcript else {
            panic!("missing encrypted transcript")
        };
        assert_eq!(info.account, "Original agent");
        assert_eq!(text.read(cx).value(), "$ echo test\ntest");
    });
    click(&mut ui, "activity-back");
    click(&mut ui, "activity-row-3");
    v.clear_connection_events().unwrap();
    ui.update(|_, cx| cx.set_global(preferences::LogsChanged));
    ui.run_until_parked();
    ui.update(|_, cx| {
        let detail = view.read(cx).detail.as_ref().unwrap();
        assert_eq!(detail.audit.id, 3);
        assert!(matches!(detail.transcript, Transcript::Missing));
    });
}
