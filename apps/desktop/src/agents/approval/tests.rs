use super::{Control, Queue, Report, Shared, queue};
use crate::agents::Changed;
use crate::{HostsPage, SshClient, Workspace, agents, preferences};
use gpui::{
    AppContext, Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px, size,
};
use gpui_component::Root;
use std::{path::Path, sync::Arc, time::Duration};
use terust_automation::ipc::{Activity, ApprovalDetail, ApprovalReason, RiskKind, RiskSpan};
use terust_vault::Vault;

pub(super) fn report(peer: u64, task: u64) -> (u64, Report) {
    (
        peer,
        Report {
            http: false,
            client: 1,
            label: "Agent".into(),
            jobs: vec![Activity {
                task: None,
                command: None,
                id: task,
                host: 1,
                label: "Test".into(),
                operation: "exec".into(),
                status: "awaiting_approval".into(),
                duration: 1000,
                approval: Some("demo@localhost:22\n\nprintf demo".into()),
                approval_detail: None,
                approval_remaining_ms: Some(89_000),
                preview: String::new(),
            }],
            connections: Vec::new(),
            revision: 0,
        },
    )
}

#[test]
fn earlier_reports_without_a_countdown_can_still_be_reviewed() {
    let detail: ApprovalDetail =
        serde_json::from_str(r#"{"reason":"command","risks":[]}"#).unwrap();
    assert!(detail.jev.is_none());
    let mut old = serde_json::to_value(report(7, 3).1).unwrap();
    old["jobs"][0]
        .as_object_mut()
        .unwrap()
        .remove("approval_remaining_ms");
    let report: Report = serde_json::from_value(old).unwrap();
    assert!(report.jobs[0].approval_detail.is_none());
    let mut q = Queue::default();
    q.sync(&[(7, report)]);
    assert!(matches!(q.decide((7, 3), true), Some(Control::Allow(3))));
}

#[test]
fn decisions_are_bound_to_the_visible_peer_and_job() {
    let mut q = Queue::default();
    let one = report(1, 1);
    let two = report(2, 1);
    let both = [one.clone(), two.clone()];
    q.sync(std::slice::from_ref(&one));
    q.hidden = true;
    q.sync(std::slice::from_ref(&one));
    assert!(q.decide((1, 1), true).is_none());
    q.sync(&both);
    assert_eq!(q.current(), Some((2, 1)));
    assert!(q.decide((1, 1), true).is_none());
    assert!(matches!(q.decide((2, 1), false), Some(Control::Deny(1))));
    q.sync(&both);
    assert_eq!(q.pending, vec![(1, 1)]);
    assert!(q.decide((2, 1), true).is_none());
    q.sync(&[two]);
    assert!(q.decide((1, 1), true).is_none());
    assert!(q.pending.is_empty());
    let mut expired = report(3, 1);
    expired.1.jobs[0].approval_remaining_ms = Some(0);
    q.sync(&[expired]);
    assert!(q.pending.is_empty());
}

fn click(ui: &mut VisualTestContext, id: &'static str) {
    let pos = ui.debug_bounds(id).expect(id).center();
    ui.simulate_click(pos, Modifiers::default());
    ui.run_until_parked();
}

pub(super) fn workspace(
    cx: &mut TestAppContext,
    v: &Vault,
    rt: &tokio::runtime::Runtime,
    path: &Path,
) -> (Entity<Workspace>, VisualTestContext) {
    let ssh = SshClient::new(rt.handle().clone(), Arc::new(v.clone()));
    cx.update(gpui_component::init);
    cx.update(|cx| {
        preferences::install(v.clone(), cx);
        agents::install(v.clone(), path, rt.handle().clone(), cx);
    });
    let mut owner = None;
    let win = cx.add_window(|w, cx| {
        let hosts = cx.new(|cx| HostsPage::new(v.clone(), vec![], vec![], w, cx));
        let ws = cx.new(|cx| Workspace::new(hosts, ssh, w, cx));
        owner = Some(ws.clone());
        Root::new(ws, w, cx)
    });
    let ui = VisualTestContext::from_window(win.into(), cx);
    ui.simulate_resize(size(px(1080.), px(710.)));
    ui.run_until_parked();
    (owner.unwrap(), ui)
}

pub(super) fn publish(ui: &mut VisualTestContext, reports: Vec<(u64, Report)>) {
    ui.update(|_, cx| {
        cx.global::<Shared>().0.clone().update(cx, |s, cx| {
            s.approvals.sync(&reports);
            s.reports = reports;
            cx.set_global(Changed);
        });
    });
    ui.run_until_parked();
}

#[gpui::test]
fn upload_retry_clears_attention_but_keeps_all_ten_operations(cx: &mut TestAppContext) {
    use terust_vault::mcp::{Record, TaskContext};
    let v = Vault::open(Path::new(":memory:")).unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let (_, mut ui) = workspace(cx, &v, &rt, &dir.path().join("retry"));
    let record = |job| {
        let (operation, outcome) = match job {
            3 => ("upload_file", "local_file_unavailable"),
            6 => ("upload_file", "completed"),
            _ => ("exec", "success"),
        };
        v.mcp_record_task(
            Record {
                host_label: "Test",
                client: 1,
                host: 1,
                grant_id: 1,
                operation,
                outcome,
                error: None,
                exit_code: None,
                duration: 100,
                output: None,
            },
            Some(&TaskContext {
                group: Some([1; 32]),
                retry_key: None,
                name: Some("Deploy".into()),
                job,
                started_ms: job as i64 * 100,
            }),
        )
        .unwrap();
    };
    (1..=5).for_each(record);
    click(&mut ui, "agents-tab");
    assert!(ui.debug_bounds("saved-task-1").is_some());
    (6..=10).for_each(record);
    ui.update(|_, cx| cx.set_global(preferences::LogsChanged));
    ui.run_until_parked();
    assert!(ui.debug_bounds("saved-task-1").is_none());
    click(&mut ui, "agents-activity");
    click(&mut ui, "saved-task-1");
    assert!(ui.debug_bounds("activity-row-3").is_some());
    assert!(ui.debug_bounds("activity-row-6").is_some());
    let history = v.recent_activity().unwrap();
    let groups = agents::groups::collect(&history, &[]);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].steps.len(), 10);
    assert_eq!(groups[0].steps[2].status(), agents::Status::Failed);
    assert_eq!(groups[0].status, agents::Status::Done);
    assert!(!groups[0].attention());
}

#[gpui::test]
fn agents_tab_keeps_short_steps_across_hosts_and_deduplicates_finish(cx: &mut TestAppContext) {
    use terust_vault::mcp::{Record, TaskContext};
    let v = Vault::open(Path::new(":memory:")).unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let (_, mut ui) = workspace(cx, &v, &rt, &dir.path().join("test"));
    let context = |job, group| TaskContext {
        group,
        retry_key: None,
        name: Some("Deployment".into()),
        job,
        started_ms: 1000 + job as i64,
    };
    let record = |job, host, group, outcome| {
        v.mcp_record_task(
            Record {
                host_label: if host == 1 { "Build" } else { "Web" },
                client: 1,
                host,
                grant_id: host,
                operation: "exec",
                outcome,
                error: None,
                exit_code: None,
                duration: 1,
                output: None,
            },
            Some(&context(job, group)),
        )
        .unwrap();
    };
    let group = Some([4; 32]);
    record(1, 1, group, "success");
    record(3, 1, None, "success");
    record(4, 1, None, "success");
    let mut live = report(1, 2);
    let j = &mut live.1.jobs[0];
    j.task = Some(context(2, group));
    j.duration = 1;
    j.host = 2;
    j.label = "Web".into();
    j.approval = None;
    j.status = "running".into();
    publish(&mut ui, vec![live.clone()]);
    click(&mut ui, "agents-tab");
    assert!(
        ui.debug_bounds("agents-running").unwrap().top()
            < ui.debug_bounds("agents-attention").unwrap().top()
    );
    click(&mut ui, "saved-task-1");
    assert!(ui.debug_bounds("activity-row-1").is_some());
    click(&mut ui, "recent-agent-host-2");
    assert!(ui.debug_bounds("activity-row-1").is_some());
    assert!(ui.debug_bounds("saved-task-3").is_none());
    record(2, 2, group, "unknown");
    ui.update(|_, cx| cx.set_global(preferences::LogsChanged));
    ui.run_until_parked();
    let history = v.recent_activity().unwrap();
    let reports = [live.clone()];
    let tasks = agents::groups::collect(&history, &reports);
    assert_eq!(tasks.len(), 3);
    let task = tasks.iter().find(|g| g.hosts.len() == 2).unwrap();
    assert_eq!(task.steps.len(), 2);
    assert!(task.attention() && !task.live());
    assert_eq!(task.title(), "Deployment");
    assert!(task.matches(Some(2), "build", "Agent"));
    live.1.client = 2;
    assert_eq!(agents::groups::collect(&history, &[live]).len(), 4);
    publish(&mut ui, vec![]);
    click(&mut ui, "agents-overview");
    // The fourth audit records job #2. The drawer is keyed by audit, not job.
    click(&mut ui, "activity-row-4");
    assert!(ui.debug_bounds("activity-detail").is_some());
    click(&mut ui, "activity-back");
    click(&mut ui, "review-issues");
    assert!(ui.debug_bounds("saved-task-1").is_some());
    assert!(ui.debug_bounds("saved-task-3").is_none());
    click(&mut ui, "clear-agent-filters");
    assert!(ui.debug_bounds("saved-task-3").is_some());
    assert!(ui.debug_bounds("saved-task-2").is_some());
    ui.simulate_resize(size(px(740.), px(510.)));
    ui.run_until_parked();
    let header = ui.debug_bounds("clear-agent-filters").unwrap();
    let position = ui.debug_bounds("agent-activity").unwrap().center();
    ui.simulate_event(gpui::ScrollWheelEvent {
        position,
        delta: gpui::ScrollDelta::Pixels(point(px(0.), px(-600.))),
        ..Default::default()
    });
    ui.run_until_parked();
    assert!(ui.debug_bounds("clear-agent-filters").unwrap().top() < header.top());
    ui.simulate_keystrokes("secondary-f");
    ui.run_until_parked();
    assert_eq!(ui.debug_bounds("clear-agent-filters").unwrap(), header);
    ui.simulate_input("no-such-task");
    ui.run_until_parked();
    assert!(ui.debug_bounds("activity-matches-0-0").is_some());
    click(&mut ui, "clear-agent-filters");
    ui.simulate_keystrokes("secondary-f");
    ui.run_until_parked();
    ui.simulate_input("Web");
    ui.run_until_parked();
    assert!(ui.debug_bounds("activity-matches-1-2").is_some());
    assert!(ui.debug_bounds("activity-row-1").is_some());
}

#[gpui::test]
fn floating_approvals_preserve_focus_and_share_decisions(cx: &mut TestAppContext) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let vault = Vault::open(Path::new(":memory:")).unwrap();
    let (ws, mut ui) = workspace(cx, &vault, &rt, Path::new("unused"));
    click(&mut ui, "terminal");
    let focused = ui.update(|w, cx| w.focused(cx).unwrap());
    let mut first = report(1, 1);
    first.1.jobs[0].approval_detail = Some(ApprovalDetail {
        reason: ApprovalReason::Command,
        risks: vec![],
        jev: Some(terust_automation::ipc::JevIssue::LowConfidence),
    });
    publish(&mut ui, vec![first, report(2, 1)]);
    assert!(ui.debug_bounds("approval-jev").is_some());
    assert!(ui.debug_bounds("approval-card").is_some());
    ui.simulate_keystrokes("enter");
    ui.run_until_parked();
    assert_eq!(ui.update(|_, cx| queue(cx).unwrap().pending.len()), 2);
    click(&mut ui, "approval-hide");
    assert!(ui.update(|_, cx| queue(cx).unwrap().hidden));
    click(&mut ui, "approval-badge");
    click(&mut ui, "approval-next");
    assert_eq!(
        ui.update(|_, cx| queue(cx).unwrap().current()),
        Some((2, 1))
    );
    ui.executor().advance_clock(Duration::from_millis(500));
    ui.run_until_parked();
    click(&mut ui, "approval-allow");
    click(&mut ui, "approval-allow");
    assert_eq!(
        ui.update(|_, cx| queue(cx).unwrap().current()),
        Some((1, 1))
    );
    assert_eq!(ui.update(|w, cx| w.focused(cx)), Some(focused));
    for page in ["sftp-tab", "vault-tab", "new-tab"] {
        click(&mut ui, page);
        click(&mut ui, "approval-hide");
        assert!(ui.update(|_, cx| queue(cx).unwrap().hidden));
        click(&mut ui, "approval-badge");
        assert_eq!(
            ui.update(|_, cx| queue(cx).unwrap().current()),
            Some((1, 1))
        );
    }

    let settings = ui.update(|_, cx| Workspace::settings_window(ws, cx).unwrap());
    let mut panel = VisualTestContext::from_window(settings, cx);
    panel.simulate_resize(size(px(900.), px(610.)));
    panel.run_until_parked();
    click(&mut panel, "approval-deny");
    ui.run_until_parked();
    assert!(ui.update(|_, cx| queue(cx).unwrap().current().is_none()));
    assert!(panel.update(|_, cx| super::badge(cx).is_none()));
    publish(&mut ui, vec![report(1, 1), report(2, 1)]);
    assert!(ui.update(|_, cx| queue(cx).unwrap().pending.is_empty()));
}

#[gpui::test]
fn long_requests_scroll_and_drag_inside_the_window(cx: &mut TestAppContext) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let v = Vault::open(Path::new(":memory:")).unwrap();
    let (_, mut ui) = workspace(cx, &v, &rt, Path::new("unused"));
    let mut request = report(4, 8);
    let header = "qa@demo:22\n\n";
    let cmd = "systemctl restart web";
    request.1.jobs[0].approval = Some(format!("{header}{cmd}\n{}", "printf demo\n".repeat(500)));
    request.1.jobs[0].approval_detail = Some(ApprovalDetail {
        reason: ApprovalReason::Command,
        jev: None,
        risks: vec![RiskSpan {
            range: header.len()..header.len() + cmd.len(),
            kind: RiskKind::Service,
        }],
    });
    publish(&mut ui, vec![request]);
    assert!(ui.debug_bounds("approval-risk").is_some());
    assert!(
        ui.debug_bounds("approval-reason").unwrap().bottom()
            <= ui.debug_bounds("approval-command").unwrap().top()
    );
    let before = ui.debug_bounds("approval-card").unwrap();
    let text = ui.debug_bounds("approval-request").unwrap();
    let command = ui.debug_bounds("approval-command").unwrap();
    let mods = Modifiers::default();
    // A misplaced track used to intercept clicks below the floating card.
    ui.simulate_click(
        point(text.right() - px(8.), before.bottom() + px(40.)),
        mods,
    );
    ui.run_until_parked();
    assert_eq!(ui.debug_bounds("approval-command").unwrap(), command);
    let grip = ui.debug_bounds("approval-grip").unwrap().center();
    let end = grip - point(px(210.), px(0.));
    ui.simulate_mouse_down(grip, MouseButton::Left, mods);
    ui.simulate_mouse_move(grip - point(px(20.), px(0.)), MouseButton::Left, mods);
    ui.simulate_mouse_move(end, MouseButton::Left, mods);
    ui.simulate_mouse_up(end, MouseButton::Left, mods);
    ui.run_until_parked();
    assert!(ui.debug_bounds("approval-card").unwrap().left() < before.left());
    ui.simulate_resize(size(px(480.), px(380.)));
    ui.run_until_parked();
    let card = ui.debug_bounds("approval-card").unwrap();
    assert!(
        card.left() >= px(0.) && card.right() <= px(480.),
        "{card:?}"
    );
    assert!(
        card.top() >= px(0.) && card.bottom() <= px(380.),
        "{card:?}"
    );
    let text = ui.debug_bounds("approval-request").unwrap();
    let with_risk = ui.debug_bounds("approval-reason").unwrap().size.height;
    assert!(text.size.height > px(90.), "{text:?}");
    let allow = ui.debug_bounds("approval-allow").unwrap();
    assert!(text.bottom() <= allow.top());
    let command = ui.debug_bounds("approval-command").unwrap();
    assert!(command.size.height > text.size.height, "{command:?}");
    // The track follows the viewport after moving the card and resizing the window.
    let track_x = text.right() - px(8.);
    assert!(command.right() < track_x);
    ui.simulate_click(point(track_x, text.bottom() - px(8.)), mods);
    ui.run_until_parked();
    let last = ui.debug_bounds("approval-command").unwrap();
    assert!(last.bottom() <= text.bottom(), "{last:?} in {text:?}");
    assert_eq!(ui.debug_bounds("approval-allow").unwrap(), allow);
    ui.simulate_click(point(track_x, text.top() + px(8.)), mods);
    ui.run_until_parked();
    assert_eq!(ui.debug_bounds("approval-command").unwrap(), command);
    ui.simulate_event(gpui::ScrollWheelEvent {
        position: text.center(),
        delta: gpui::ScrollDelta::Pixels(point(px(0.), px(-100.))),
        ..Default::default()
    });
    ui.run_until_parked();
    assert!(ui.debug_bounds("approval-command").unwrap().top() < command.top());
    publish(&mut ui, vec![report(4, 9)]);
    // GPUI retains old debug selectors across frames. Measure the reason
    // block that is repainted in both requests instead.
    assert!(ui.debug_bounds("approval-reason").unwrap().size.height < with_risk);
    let next = ui.debug_bounds("approval-command").unwrap();
    assert!(next.top() >= ui.debug_bounds("approval-request").unwrap().top());
    publish(&mut ui, Vec::new());
    assert!(ui.update(|_, cx| super::badge(cx).is_none()));
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[gpui::test]
fn card_decisions_reach_the_ssh_job_over_ipc(cx: &mut TestAppContext) {
    use crate::openssh;
    use serde_json::json;
    use terust_automation::{Engine, ipc};
    use terust_model::{Authentication, Endpoint, HostProfile, KnownHosts, SshTarget};
    use terust_vault::mcp::{Access, Policy};

    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.sqlite3");
    let user = std::env::var("USER").unwrap();
    let key = dir.path().join("identity");
    openssh::key(&key, "").unwrap();
    let (_server, port) = rt
        .block_on(openssh::start_openssh(dir.path(), &user, "LogLevel ERROR"))
        .unwrap();
    let vault = Vault::open(Path::new(":memory:")).unwrap();
    let profile = HostProfile {
        label: "Local test".into(),
        group: String::new(),
        agent_forwarding: false,
        host_chain: Vec::new(),
        ssh_theme: None,
        telnet: None,
        backspace: Default::default(),
        target: SshTarget {
            username: user,
            auth: Authentication::PrivateKey {
                path: key.to_string_lossy().into(),
            },
            endpoint: Endpoint {
                address: "127.0.0.1".into(),
                port,
            },
        },
    };
    let id = vault.save(None, &profile).unwrap().0;
    let pin = russh::keys::load_public_key(dir.path().join("server.pub"))
        .unwrap()
        .fingerprint(russh::keys::HashAlg::Sha256)
        .to_string();
    vault.trust(&profile.target.endpoint, &pin).unwrap();
    vault.enable_mcp(true).unwrap();
    let client = vault.add_mcp_client("Demo").unwrap();
    vault
        .grant_mcp(
            client.id,
            &vault.mcp_targets().unwrap(),
            &Policy {
                access: Access::Ask,
                ..Default::default()
            },
        )
        .unwrap();
    let engine = Engine::new(vault.clone());
    let session = engine
        .open_session(&vault.mcp_token(&client).unwrap())
        .unwrap();
    let (_, mut ui) = workspace(cx, &vault, &rt, &path);
    let publisher = session.clone();
    let control = rt.spawn(async move { publisher.publish(&ipc::socket_path(&path)).await });
    for allow in [false, true] {
        let client = session.clone();
        let result = rt.spawn(async move {
            client
                .call(
                    "exec",
                    json!({"host_id":id,"command":"printf approved"}),
                    Default::default(),
                )
                .await
        });
        let deadline = std::time::Instant::now() + Duration::from_secs(8);
        while ui.update(|_, cx| queue(cx).unwrap().current().is_none()) {
            assert!(std::time::Instant::now() < deadline, "no approval request");
            std::thread::sleep(Duration::from_millis(25));
            ui.executor().advance_clock(Duration::from_millis(100));
            ui.run_until_parked();
        }
        assert!(!result.is_finished());
        ui.update(|_, cx| {
            let job = &agents::reports(cx)[0].1.jobs[0];
            assert!(matches!(job.approval_remaining_ms, Some(1..=90_000)));
            let detail = job.approval_detail.as_ref().unwrap();
            assert_eq!(detail.reason, ApprovalReason::EveryCommand);
            assert!(detail.risks.is_empty());
        });
        click(
            &mut ui,
            if allow {
                "approval-allow"
            } else {
                "approval-deny"
            },
        );
        let result = rt
            .block_on(async { tokio::time::timeout(Duration::from_secs(8), result).await })
            .unwrap()
            .unwrap()
            .unwrap();
        if allow {
            assert_eq!(result["stdout"], "approved", "{result}");
            assert_eq!(result["exit_code"], 0);
        } else {
            assert_eq!(result["error"], "approval_denied");
        }
    }
    control.abort();
    assert!(!vault.has_logs().unwrap());
}
