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
    let record = |outcome, error, exit_code, output| {
        v.mcp_record(Record {
            host_label: "Demo",
            client: 1,
            host: 2,
            grant_id: 3,
            operation: "exec",
            outcome,
            error,
            exit_code,
            duration: 90012,
            output,
        })
        .unwrap()
    };
    record("unknown", Some("timed_out"), None, None);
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
    record(
        "success",
        None,
        Some(0),
        Some((epoch, snapshot(), "$ echo test\ntest")),
    );
    record(
        "completed",
        None,
        None,
        Some((epoch, snapshot(), "$ echo later\nlater")),
    );
    cx.update(gpui_component::init);
    cx.update(|cx| preferences::install(v.clone(), cx));
    let mut view = None;
    let win = cx.add_window(|w, cx| {
        let page = cx.new(|cx| ActivityPage::new(v.clone(), w, cx));
        view = Some(page.clone());
        Root::new(page, w, cx)
    });
    let view = view.unwrap();
    let mut ui = VisualTestContext::from_window(win.into(), cx);
    ui.simulate_resize(size(px(850.), px(680.)));
    ui.run_until_parked();
    // A progress tick only repaints live jobs. Only a history change loads rows.
    record("nonzero_exit", None, Some(7), None);
    ui.update(|_, cx| cx.set_global(crate::agents::Changed));
    ui.run_until_parked();
    ui.update(|_, cx| assert_eq!(view.read(cx).history.len(), 3));
    ui.update(|_, cx| cx.set_global(preferences::LogsChanged));
    ui.run_until_parked();
    ui.update(|_, cx| {
        let page = view.read(cx);
        assert_eq!(page.history.len(), 4);
        assert_eq!(page.host_label(&page.history[0]), "Demo");
        assert_eq!(super::result_label(&page.history[0]), "Exit 7");
        assert_eq!(super::result_label(&page.history[1]), "completed");
        let mut audit = page.history[3].clone();
        audit.outcome = "not_executed".into();
        assert!(
            super::outcome_note(&audit)
                .unwrap()
                .contains("before execution")
        );
        audit.outcome = "unknown".into();
        assert!(
            super::outcome_note(&audit)
                .unwrap()
                .contains("may still be running")
        );
    });
    click(&mut ui, "agents-activity");
    click(&mut ui, "saved-task-1");
    click(&mut ui, "activity-row-1");
    assert!(ui.debug_bounds("activity-reason").is_some());
    assert!(ui.debug_bounds("activity-error-1").unwrap().size.height > px(0.));
    assert!(ui.debug_bounds("activity-exit-code-1").is_none());
    assert!(ui.debug_bounds("activity-no-transcript").is_some());
    ui.simulate_keystrokes("escape");
    ui.run_until_parked();
    ui.update(|_, cx| assert!(view.read(cx).detail.is_none()));
    click(&mut ui, "saved-task-2");
    click(&mut ui, "activity-row-2");
    assert!(ui.debug_bounds("activity-exit-code-2").unwrap().size.height > px(0.));
    assert!(ui.debug_bounds("activity-error-2").is_none());
    let bounds = ui.debug_bounds("activity-transcript").unwrap();
    assert!(bounds.size.height > px(80.));
    for (width, height, expected) in [(740., 510., 340.), (915., 700., 366.), (1440., 900., 420.)] {
        ui.simulate_resize(size(px(width), px(height)));
        ui.run_until_parked();
        let drawer = ui.debug_bounds("activity-drawer").unwrap();
        assert_eq!(drawer.size.width, px(expected));
        assert_eq!(drawer.right(), px(width));
        let output = ui.debug_bounds("activity-transcript").unwrap();
        assert!(output.left() >= drawer.left() && output.right() <= drawer.right());
        assert!(output.size.height > px(80.));
    }
    ui.update(|_, cx| {
        let detail = view.read(cx).detail.as_ref().unwrap();
        let Transcript::Recorded(info, text) = &detail.transcript else {
            panic!("missing encrypted transcript")
        };
        assert_eq!(info.account, "Original agent");
        assert_eq!(text.read(cx).value(), "$ echo test\ntest");
    });
    click(&mut ui, "activity-back");
    click(&mut ui, "saved-task-3");
    click(&mut ui, "activity-row-3");
    assert!(ui.debug_bounds("activity-exit-code-3").is_none());
    ui.update(|_, cx| {
        let detail = view.read(cx).detail.as_ref().unwrap();
        assert_eq!(detail.audit.id, 3);
        assert_eq!(detail.audit.exit_code, None);
    });
    v.clear_connection_events().unwrap();
    ui.update(|_, cx| cx.set_global(preferences::LogsChanged));
    ui.run_until_parked();
    ui.update(|_, cx| {
        let detail = view.read(cx).detail.as_ref().unwrap();
        assert_eq!(detail.audit.id, 3);
        assert!(matches!(detail.transcript, Transcript::Missing));
    });
}
