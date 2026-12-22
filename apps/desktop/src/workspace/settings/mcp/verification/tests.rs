use super::{Access, ClientPlan, HostProfile, Panel, Root, SshTarget, Vault, preferences};
use crate::openssh::start_openssh;
use gpui::{AppContext, Modifiers, TestAppContext, VisualTestContext, px, size};
use std::time::{Duration, Instant};
use terust_model::{Authentication, Endpoint, KnownHosts};
use terust_vault::sync::Record;

fn click(ui: &mut VisualTestContext, id: &'static str) {
    let point = ui.debug_bounds(id).expect(id).center();
    ui.simulate_click(point, Modifiers::default());
    ui.run_until_parked();
}

fn candidate(vault: &Vault, endpoint: &Endpoint, fingerprint: &str) {
    let before = vault.snapshot(false).unwrap();
    let mut after = before.clone();
    after.insert(
        format!("pin:{endpoint}"),
        Record::Fingerprint {
            address: endpoint.address.clone(),
            port: endpoint.port,
            fingerprint: fingerprint.into(),
        },
    );
    vault.apply_sync(&before, &after, false, "test").unwrap();
}

#[gpui::test]
fn verify_host_before_granting_access(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let (server, port) = runtime
        .block_on(start_openssh(
            dir.path(),
            &std::env::var("USER").unwrap(),
            "LogLevel VERBOSE",
        ))
        .unwrap();
    let endpoint = Endpoint {
        address: "127.0.0.1".into(),
        port,
    };
    let public = std::fs::read_to_string(dir.path().join("server.pub")).unwrap();
    let key: russh::keys::PublicKey = public.parse().unwrap();
    let fp = key.fingerprint(russh::keys::HashAlg::Sha256).to_string();
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let profile = HostProfile {
        label: "Local test".into(),
        group: String::new(),
        agent_forwarding: false,
        host_chain: Vec::new(),
        ssh_theme: None,
        telnet: None,
        backspace: Default::default(),
        target: SshTarget {
            username: "no-login".into(),
            auth: Authentication::Password,
            endpoint: endpoint.clone(),
        },
    };
    let host = vault.save(None, &profile).unwrap();
    let path = dir.path().join("config.toml");
    let client = ClientPlan::automatic(&path, &vault)
        .unwrap()
        .apply(&vault)
        .unwrap();
    cx.update(gpui_component::init);
    cx.update(|cx| preferences::install(vault.clone(), cx));
    let mut view = None;
    let win = cx.add_window(|w, cx| {
        let panel = cx.new(|cx| {
            let mut panel = Panel::new(Some(host), runtime.handle().clone(), w, cx);
            panel.codex_path = Ok(path.clone());
            panel.reload(w, cx);
            panel.policy.access = Access::Ask;
            panel
        });
        view = Some(panel.clone());
        Root::new(panel, w, cx)
    });
    let panel = view.unwrap();
    let mut ui = VisualTestContext::from_window(win.into(), cx);
    ui.simulate_resize(size(px(720.), px(900.)));
    ui.run_until_parked();
    let wait = |ui: &mut VisualTestContext| {
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            ui.run_until_parked();
            if ui.has_pending_prompt() || ui.update(|_, cx| panel.read(cx).verification.is_none()) {
                return;
            }
            assert!(Instant::now() < end, "verification did not finish");
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    click(&mut ui, "mcp-save");
    assert!(!cx.has_pending_prompt());
    candidate(&vault, &endpoint, "SHA256:wrong");
    click(&mut ui, "mcp-verify-host");
    wait(&mut ui);
    let (title, detail) = cx.pending_prompt().unwrap();
    assert!(title.contains("mismatch"));
    assert!(detail.contains("SHA256:wrong") && detail.contains(&fp));
    cx.simulate_prompt_answer("Close");
    ui.run_until_parked();
    assert_eq!(vault.fingerprint(&endpoint).unwrap(), None);
    candidate(&vault, &endpoint, &fp);
    for answer in ["Cancel", "Trust Host"] {
        click(&mut ui, "mcp-verify-host");
        wait(&mut ui);
        let (title, detail) = cx.pending_prompt().unwrap();
        assert_eq!(title, "Trust this SSH host?");
        assert!(detail.contains(&endpoint.to_string()) && detail.contains("ssh-ed25519"));
        assert_eq!(detail.matches(&fp).count(), 2);
        assert_eq!(vault.fingerprint(&endpoint).unwrap(), None);
        cx.simulate_prompt_answer(answer);
        ui.run_until_parked();
        assert!(vault.mcp_grants(client.id).unwrap().is_empty());
    }
    assert_eq!(vault.fingerprint(&endpoint).unwrap().as_ref(), Some(&fp));
    assert!(ui.debug_bounds("mcp-fingerprint").is_some());
    click(&mut ui, "mcp-save");
    assert!(
        cx.pending_prompt()
            .unwrap()
            .1
            .contains("Ask Before Changes · Every command")
    );
    cx.simulate_prompt_answer("Save Access");
    ui.run_until_parked();
    assert_eq!(vault.mcp_grants(client.id).unwrap()[0].fingerprint, fp);
    vault
        .forget_known_host(&vault.known_hosts().unwrap()[0])
        .unwrap();
    click(&mut ui, "mcp-check");
    assert!(vault.mcp_grants(client.id).unwrap().is_empty());
    assert_eq!(
        ui.update(|_, cx| panel.read(cx).policy.access),
        Access::Disabled
    );
    drop(server);
    click(&mut ui, "mcp-verify-host");
    wait(&mut ui);
    assert!(!cx.has_pending_prompt());
    assert!(ui.update(|_, cx| panel.read(cx).verification_error.is_some()));
    assert_eq!(vault.fingerprint(&endpoint).unwrap(), None);
    vault.trust(&endpoint, &fp).unwrap();
    ui.update(|_, cx| cx.set_global(crate::hosts::KnownHostsChanged));
    ui.run_until_parked();
    ui.update(|_, cx| {
        let panel = panel.read(cx);
        assert!(panel.verification_error.is_none());
        assert_eq!(panel.targets[0].1.as_ref().unwrap().fingerprint, fp);
        assert!(panel.can_save(&panel.targets[0], false));
    });
    let log = std::fs::read_to_string(dir.path().join("server.log")).unwrap();
    assert!(!log.contains("no-login"));

    // A missing hop pin must never offer a direct probe to the destination.
    let mut gateway = profile.clone();
    gateway.target.endpoint.port = 2222;
    gateway.label = "Gateway".into();
    let jump = vault.save(None, &gateway).unwrap();
    let mut destination = profile;
    destination.host_chain.push(jump);
    vault.save(Some(host), &destination).unwrap();
    // Use a fresh window because GPUI retains debug bounds from earlier frames.
    let mut view = None;
    let win = cx.add_window(|w, cx| {
        let panel = cx.new(|cx| {
            let mut panel = Panel::new(Some(host), runtime.handle().clone(), w, cx);
            panel.codex_path = Ok(path.clone());
            panel.reload(w, cx);
            panel.policy.access = Access::Ask;
            panel
        });
        view = Some(panel.clone());
        Root::new(panel, w, cx)
    });
    let panel = view.unwrap();
    let mut ui = VisualTestContext::from_window(win.into(), cx);
    ui.simulate_resize(size(px(720.), px(1100.)));
    ui.run_until_parked();
    assert!(ui.debug_bounds("mcp-route").is_some());
    assert!(ui.debug_bounds("mcp-verify-host").is_none());
    click(&mut ui, "mcp-save");
    assert!(!cx.has_pending_prompt());
    vault
        .trust(&gateway.target.endpoint, "gateway-pin")
        .unwrap();
    ui.update(|_, cx| cx.set_global(crate::hosts::KnownHostsChanged));
    ui.run_until_parked();
    assert_eq!(ui.update(|_, cx| panel.read(cx).policy.access), Access::Ask);
    click(&mut ui, "mcp-save");
    let (_, detail) = cx.pending_prompt().unwrap();
    assert!(detail.contains("gateway-pin") && detail.contains("127.0.0.1:2222"));
    cx.simulate_prompt_answer("Save Access");
    ui.run_until_parked();
    let grants = vault.mcp_grants(client.id).unwrap();
    assert_eq!(grants.len(), 1);
    assert_eq!(grants[0].host.id, host);
    assert_eq!(grants[0].jumps[0].id, jump);
}
