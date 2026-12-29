use super::*;
use crate::{preferences, terminal::network};
use gpui::{Entity, VisualTestContext};
use std::{net::Ipv4Addr, time::Duration};
use terust_model::{Authentication, Endpoint, HostProfile, KnownHosts, SshTarget};
use terust_platform::network::Path;
use tokio::{io::copy_bidirectional, net, sync::oneshot};

#[track_caller]
fn wait_for(w: &mut VisualTestContext, mut done: impl FnMut(&mut VisualTestContext) -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(12);
    loop {
        w.executor().advance_clock(Duration::from_millis(10));
        w.run_until_parked();
        if done(w) {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "network transition stalled"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[gpui::test]
fn ssh_outage_and_path_switch_keep_one_tab_and_never_replay_input(cx: &mut TestAppContext) {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let key = auth_server::AuthServer::new_key().unwrap();
    let pin = key
        .public_key()
        .fingerprint(russh::keys::HashAlg::Sha256)
        .to_string();
    let server = runtime
        .block_on(auth_server::AuthServer::start_on(0, key))
        .unwrap();
    let upstream = (Ipv4Addr::LOCALHOST, server.port);
    let listener = runtime
        .block_on(net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)))
        .unwrap();
    let port = listener.local_addr().unwrap().port();
    let (pause, paused) = oneshot::channel();
    let (ack, wait) = oneshot::channel();
    let (disconnect, disconnected) = oneshot::channel();
    let (last, last_disconnect) = oneshot::channel();
    let relay = runtime.spawn(async move {
        let (mut original, _) = listener.accept().await.unwrap();
        let mut remote = net::TcpStream::connect(upstream).await.unwrap();
        tokio::select! {
            _ = paused => (),
            _ = copy_bidirectional(&mut original, &mut remote) => panic!("healthy session dropped"),
        }
        // Keep the first pair open but black-hole all traffic.
        ack.send(()).unwrap();
        for stop in [disconnected, last_disconnect] {
            let (mut client, _) = listener.accept().await.unwrap();
            let mut remote = net::TcpStream::connect(upstream).await.unwrap();
            tokio::select! {
                _ = stop => (),
                _ = copy_bidirectional(&mut client, &mut remote) => panic!("unexpected disconnect"),
            }
        }
    });

    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let host = HostProfile {
        label: "Link test".into(),
        group: String::new(),
        agent_forwarding: false,
        host_chain: Vec::new(),
        ssh_theme: None,
        backspace: Default::default(),
        telnet: None,
        target: SshTarget {
            endpoint: Endpoint {
                address: "127.0.0.1".into(),
                port,
            },
            username: auth_server::USER.into(),
            auth: Authentication::Password,
        },
    };
    vault.trust(&host.target.endpoint, &pin).unwrap();
    let id = vault
        .save_with_password(None, &host, Some(auth_server::PASSWORD))
        .unwrap();
    let ssh = SshClient::new(runtime.handle().clone(), Arc::new(vault.clone()));
    cx.update(gpui_component::init);
    cx.update(|cx| preferences::install(vault.clone(), cx));
    let paths = cx.update(network::simulate);
    let mut workspace = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let hosts =
            cx.new(|cx| HostsPage::new(vault.clone(), vault.hosts().unwrap(), vec![], w, cx));
        let request = hosts.read(cx).saved_connection(id).unwrap();
        let ws = cx.new(|cx| Workspace::new(hosts, ssh, w, cx));
        ws.update(cx, |ws, cx| ws.open(&request, w, cx));
        workspace = Some(ws.clone());
        Root::new(ws, w, cx)
    });
    let workspace = workspace.unwrap();
    w.simulate_resize(gpui::size(gpui::px(1280.), gpui::px(800.)));
    let current = |w: &mut VisualTestContext| -> Entity<crate::terminal::Terminal> {
        w.update(|_, cx| {
            let ws = workspace.read(cx);
            assert_eq!(ws.tabs.len(), 1);
            ws.active.clone().unwrap()
        })
    };
    let active = |w: &mut VisualTestContext| {
        let view = current(w);
        w.update(|_, cx| view.read(cx).is_active())
    };
    wait_for(w, &active);
    let first = current(w);
    #[cfg(feature = "plugins")]
    let original = {
        wait_for(w, |w| w.debug_bounds("plugins").is_some());
        w.update(|_, cx| first.read(cx).plugin_session().unwrap())
    };
    // Even an incorrect offline hint must be reversible if SSH still responds.
    paths.send_replace(Path::Unavailable);
    w.run_until_parked();
    wait_for(w, &active);
    paths.send_replace(Path::Changed);
    w.run_until_parked();
    assert_eq!(current(w), first);

    // The loopback fixture echoes bytes. Interrupt a full-screen program
    // with a non-default charset and a restricted scroll region.
    w.simulate_input("primary-saved\x1b[E\x1b(0\x1b[?1049h\x1b[?7l\x1b[1;2r\x1b[?2004hALT");
    wait_for(w, |w| w.update(|_, cx| first.read(cx).contains_text("ALT")));
    pause.send(()).unwrap();
    runtime.block_on(wait).unwrap();
    paths.send_replace(Path::Unavailable);
    wait_for(w, |w| w.debug_bounds("ssh-network-status").is_some());
    assert!(!active(w));
    w.simulate_input("never-replay");
    w.simulate_keystrokes("enter");
    w.update(|_, cx| {
        first.update(cx, |t, cx| {
            assert!(t.send_snippet("never-replay", true, cx).is_err());
        })
    });
    paths.send_replace(Path::Changed);
    w.run_until_parked();
    w.executor().advance_clock(Duration::from_secs(4));
    wait_for(w, |w| current(w) != first && active(w));
    let second = current(w);
    #[cfg(feature = "plugins")]
    {
        assert!(original.connection().is_none());
        wait_for(w, |w| {
            w.update(|_, cx| second.read(cx).plugin_session().is_some())
        });
    }
    w.update(|_, cx| assert_eq!(second.read(cx).network_message(), None));
    w.simulate_input("after-reconnect");
    wait_for(w, |w| {
        w.update(|_, cx| second.read(cx).contains_text("after-reconnect"))
    });
    w.update(|_, cx| {
        assert!(!second.read(cx).contains_text("never-replay"));
        assert!(second.read(cx).contains_text("primary-saved"));
        assert!(!second.read(cx).contains_text("ALT"));
        assert!(second.read(cx).contains_text("PASSWORD_AUTH_READY"));
    });

    // A TCP close while offline must wait for a usable route. A burst of
    // restore notifications should only create one new authenticated shell.
    paths.send_replace(Path::Unavailable);
    disconnect.send(()).unwrap();
    wait_for(w, |w| w.update(|_, cx| !second.read(cx).has_live_session()));
    w.update(|_, cx| {
        assert_eq!(
            second.read(cx).network_message(),
            Some("Network unavailable")
        )
    });
    assert_eq!(current(w), second);
    assert!(w.debug_bounds("ssh-network-status").is_some());
    paths.send_replace(Path::Changed);
    paths.send_replace(Path::Changed);
    wait_for(w, |w| current(w) != second && active(w));
    let third = current(w);
    w.update(|_, cx| preferences::change(cx, |p| p.reconnect = false).unwrap());
    last.send(()).unwrap();
    wait_for(w, |w| w.debug_bounds("reconnect").is_some());
    paths.send_replace(Path::Changed);
    w.run_until_parked();
    assert_eq!(current(w), third);
    assert!(!active(w));
    assert_eq!(vault.fingerprint(&host.target.endpoint).unwrap(), Some(pin));
    runtime.block_on(relay).unwrap();
}
