use super::{Panel, Renderer, Tree, ui};
use gpui::{AppContext, Modifiers, TestAppContext, VisualTestContext, px, size};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use terust_model::{Authentication, Endpoint, SshTarget};
use terust_session::{AuthPrompt, Event, TrustDecision};
use terust_ssh::SshClient;
use terust_vault::Vault;
use zeroize::Zeroizing;

#[path = "../../tests/support/auth_server.rs"]
#[allow(dead_code)]
mod auth_server;

fn includes(tree: &Tree, label: &str) -> bool {
    matches!(&tree.kind,ui::Kind::Text(t) if t.contains(label))
        || tree.children.iter().any(|c| includes(c, label))
}

#[test]
fn window_caption_is_separate_from_guest_actions() {
    let guest = ui::col([ui::row([ui::text("Pause")]), ui::text("Body")]);
    let frame = super::with_titlebar(guest.clone(), Some("Sample · host".into()));
    let bar = &frame.children[0];
    assert!(bar.children[0].style.drag);
    assert!(includes(&bar.children[0], "Sample · host"));
    assert!(!bar.style.drag);
    assert!(Arc::ptr_eq(
        &bar.children[1],
        &guest.children[0].children[0]
    ));
    assert!(Arc::ptr_eq(&frame.children[1], &guest.children[1]));
    assert!(!includes(&guest, "host"));
    let separate = super::with_titlebar(guest, None);
    assert!(!separate.children[0].children[0].style.drag);
    assert!(includes(&separate.children[0], "Pause"));
    let loading = super::with_titlebar(super::notice("Loading".into()), Some("Sample".into()));
    assert!(includes(&loading.children[0], "Sample"));
    assert!(includes(&loading.children[1], "Loading"));
}

fn button(tree: &Tree, label: &str) -> Option<Vec<u8>> {
    fn labelled(tree: &Tree, label: &str) -> bool {
        if label == "@plot" {
            return matches!(tree.kind, ui::Kind::Plot(_) | ui::Kind::Chart { .. });
        }
        tree.style.tooltip.as_deref() == Some(label)
            || matches!(&tree.kind,ui::Kind::Text(t) if t==label)
            || tree.children.iter().any(|child| labelled(child, label))
    }
    tree.children
        .iter()
        .find_map(|c| button(c, label))
        .or_else(|| {
            tree.press
                .as_ref()
                .filter(|_| labelled(tree, label))
                .cloned()
        })
}

#[track_caller]
fn wait(w: &mut VisualTestContext, mut done: impl FnMut(&mut VisualTestContext) -> bool) {
    let start = Instant::now();
    loop {
        w.executor().advance_clock(Duration::from_millis(10));
        w.run_until_parked();
        if done(w) {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(45),
            "plugin window stalled"
        );
        std::thread::sleep(Duration::from_millis(12));
    }
}

fn connecting() -> (
    tokio::runtime::Runtime,
    auth_server::AuthServer,
    terust_session::Session,
    tokio::sync::oneshot::Receiver<terust_ssh::ShellProbe>,
) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let server = rt.block_on(auth_server::AuthServer::start()).unwrap();
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let ssh = SshClient::new(rt.handle().clone(), Arc::new(vault));
    let (session, probe) = ssh.open_interactive(
        SshTarget {
            endpoint: Endpoint {
                address: "127.0.0.1".into(),
                port: server.port,
            },
            username: auth_server::USER.into(),
            auth: Authentication::Password,
        },
        Some(Zeroizing::new(auth_server::PASSWORD.into())),
        "xterm-256color",
    );
    let next = |s: &terust_session::Session| {
        rt.block_on(async {
            tokio::time::timeout(Duration::from_secs(5), s.events().recv())
                .await
                .unwrap()
                .unwrap()
        })
    };
    let Event::Prompt(AuthPrompt::Trust(_, accept)) = next(&session) else {
        panic!("Expected host key prompt")
    };
    accept.send(TrustDecision::Once).unwrap();
    (rt, server, session, probe)
}

fn connect() -> (
    tokio::runtime::Runtime,
    auth_server::AuthServer,
    terust_session::Session,
    terust_ssh::ShellLease,
) {
    let (rt, server, session, probe) = connecting();
    let next = || rt.block_on(session.events().recv()).unwrap();
    assert!(matches!(next(), Event::Connected));
    assert!(matches!(next(), Event::Data(_)));
    let lease = rt.block_on(probe).unwrap().lease;
    (rt, server, session, lease)
}

#[test]
fn denied_pty_does_not_execute_and_nonzero_exit_preserves_output() {
    use terust_session::ExitReason;
    let (rt, server, _session, lease) = connect();
    let ssh = lease.connection().unwrap();
    let next = |s: &terust_session::Session| {
        rt.block_on(async {
            tokio::time::timeout(Duration::from_secs(5), s.events().recv())
                .await
                .unwrap()
                .unwrap()
        })
    };
    server.responses.lock().unwrap().push_back((
        "unused".into(),
        auth_server::CommandOutput::Stdout(String::new()),
    ));
    let denied = ssh.open_terminal("fixture-denied", "unused".into());
    assert!(matches!(next(&denied), Event::Finished(ExitReason::Failed(s)) if s.contains("PTY")));
    let failed = ssh.open_terminal("xterm-256color", "fixture-output".into());
    assert!(matches!(next(&failed), Event::Connected));
    assert!(matches!(next(&failed), Event::Data(s) if s == b"stdout"));
    assert!(matches!(next(&failed), Event::Data(s) if s == b"stderr"));
    assert!(matches!(
        next(&failed),
        Event::Finished(ExitReason::Exited(7))
    ));
    assert_eq!(server.responses.lock().unwrap().len(), 1);
    assert!(lease.connection().is_some());
}

#[derive(serde::Deserialize)]
struct Scenario {
    folder: String,
    reopen_after: Option<String>,
    responses: std::collections::VecDeque<(String, auth_server::CommandOutput)>,
    steps: Vec<(String, String)>,
}

#[gpui::test]
#[ignore = "supply TERUST_PLUGIN_SCENARIO and build the specified plugin package first"]
fn installed_plugin_on_interactive_ssh(cx: &mut TestAppContext) {
    let scenario: Scenario = serde_json::from_slice(
        &std::fs::read(std::env::var_os("TERUST_PLUGIN_SCENARIO").expect("scenario path")).unwrap(),
    )
    .unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let mut panel = offline_settings(cx, &runtime);
    let (rt, server, session, probe) = connecting();
    *server.responses.lock().unwrap() = scenario.responses.clone();
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let ssh = SshClient::new(rt.handle().clone(), Arc::new(vault.clone()));
    let mut workspace = None;
    let bar = cx.add_window(|w, cx| {
        let hosts = cx.new(|cx| crate::HostsPage::new(vault, vec![], vec![], w, cx));
        let owner = cx.new(|cx| crate::Workspace::new(hosts, ssh, w, cx));
        owner.update(cx, |ws, cx| ws.attach_fixture(session, probe, w, cx));
        workspace = Some(owner.clone());
        gpui_component::Root::new(owner, w, cx)
    });
    let workspace = workspace.unwrap();
    let mut terminal = VisualTestContext::from_window(bar.into(), cx);
    terminal.simulate_resize(size(px(1200.), px(720.)));
    let screen = |t: &mut VisualTestContext, s: &str| {
        t.update(|_, cx| workspace.read(cx).active_contains(s, cx))
    };
    let close = |t: &mut VisualTestContext| {
        t.update(|w, cx| workspace.update(cx, |ws, cx| ws.close_fixture(w, cx)))
    };
    let mut connected = true;
    wait(&mut terminal, |t| t.debug_bounds("plugins").is_some());
    let key: &'static str = format!("open-{}", scenario.folder).leak();
    if terminal.debug_bounds(key).is_none() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/plugins")
            .join(&scenario.folder);
        panel.update(|w, cx| {
            w.spawn(cx, async move |cx| {
                super::manager::install_from(dir, cx).await.unwrap()
            })
            .detach()
        });
        wait(&mut panel, |_| cx.has_pending_prompt());
        cx.simulate_prompt_answer("Install");
    }
    wait(&mut terminal, |t| t.debug_bounds(key).is_some());
    let previous = cx.windows();
    let pt = terminal.debug_bounds(key).unwrap().center();
    terminal.simulate_click(pt, Modifiers::default());
    wait(&mut terminal, |_| {
        assert!(!cx.has_pending_prompt(), "unexpected permission prompt");
        cx.windows().len() > previous.len()
    });
    if let Some(text) = scenario.reopen_after {
        let first = cx
            .windows()
            .into_iter()
            .find(|w| !previous.contains(w))
            .unwrap();
        let mut initial = VisualTestContext::from_window(first, cx);
        initial.simulate_resize(size(px(1250.), px(750.)));
        wait(&mut initial, |w| {
            assert!(!cx.has_pending_prompt(), "unexpected command prompt");
            w.update(|w, cx| {
                let view = w
                    .root::<gpui_component::Root>()
                    .unwrap()
                    .unwrap()
                    .read(cx)
                    .view()
                    .clone();
                let panel = view.downcast::<Renderer<Panel>>().ok().unwrap();
                includes(&panel.read(cx).model.tree, &text)
            })
        });
        initial.update(|w, _| w.remove_window());
        wait(&mut terminal, |_| cx.windows().len() == previous.len());
        *server.responses.lock().unwrap() = scenario.responses;
        terminal.simulate_click(pt, Modifiers::default());
        wait(&mut terminal, |_| {
            assert!(
                !cx.has_pending_prompt(),
                "unexpected permission prompt on reopen"
            );
            cx.windows().len() > previous.len()
        });
    }
    let window = cx
        .windows()
        .into_iter()
        .find(|w| !previous.contains(w))
        .unwrap();
    let mut w = VisualTestContext::from_window(window, cx);
    w.simulate_resize(size(px(1250.), px(750.)));
    let page = w.update(|w, cx| {
        w.root::<gpui_component::Root>()
            .unwrap()
            .unwrap()
            .read(cx)
            .view()
            .clone()
            .downcast::<Renderer<Panel>>()
            .ok()
            .unwrap()
    });
    let shows = |w: &mut VisualTestContext, s: &str| {
        w.update(|_, cx| {
            let node = &page.read(cx).model.tree;
            if includes(node, "Plugin stopped") {
                for c in &node.children {
                    if let ui::Kind::Text(t) = &c.kind {
                        eprintln!("{t}")
                    }
                }
                panic!("Guest failed")
            }
            includes(node, s)
        })
    };

    for (action, value) in scenario.steps {
        match action.as_str() {
            "disconnect" => {
                close(&mut terminal);
                connected = false;
                wait(&mut w, |w| shows(w, &value));
            }
            "terminal" => {
                let inside = |w: &mut VisualTestContext, text: &str| {
                    w.update(|_, cx| {
                        page.read(cx).terminals.values().any(|(view, _)| {
                            view.clone()
                                .downcast::<crate::terminal::Terminal>()
                                .ok()
                                .unwrap()
                                .read(cx)
                                .contains_text(text)
                        })
                    })
                };
                wait(&mut w, |w| inside(w, &value));
                assert!(screen(&mut terminal, "PASSWORD_AUTH_READY"));
                let split: &'static str = w.update(|_, cx| {
                    let ui::Kind::Native(ui::Native::VerticalSplit { id, .. }) =
                        &page.read(cx).model.tree.kind
                    else {
                        panic!("Expected split")
                    };
                    format!("{id}-0").leak()
                });
                let height = |w: &mut VisualTestContext| {
                    w.debug_bounds(split).map(|b| f32::from(b.size.height))
                };
                let initial = height(&mut w).unwrap();
                let grip = gpui::point(px(500.), px(initial));
                let mods = Modifiers::default();
                let left = gpui::MouseButton::Left;
                w.simulate_mouse_down(grip, left, mods);
                for dy in [10., 25., 45., 60.] {
                    w.simulate_mouse_move(grip + gpui::point(px(0.), px(dy)), left, mods);
                    w.run_until_parked();
                }
                w.simulate_mouse_up(grip + gpui::point(px(0.), px(60.)), left, mods);
                w.run_until_parked();
                assert!(height(&mut w).unwrap() > initial + 20.);
                w.simulate_input("echo-test");
                wait(&mut w, |w| inside(w, "echo-test"));
                w.simulate_resize(size(px(980.), px(600.)));
                wait(&mut w, |w| inside(w, "PTY_RESIZED"));
                wait(&mut w, |w| height(w).is_some_and(|h| h < 500.));
                let split_visible = |w: &mut VisualTestContext| {
                    w.update(|_, cx| {
                        matches!(
                            page.read(cx).model.tree.kind,
                            ui::Kind::Native(ui::Native::VerticalSplit { .. })
                        )
                    })
                };
                for (collapsed, label) in
                    [(true, "Collapse terminals"), (false, "Expand terminals")]
                {
                    let token = w
                        .update(|_, cx| button(&page.read(cx).model.tree, label))
                        .unwrap();
                    let pt = w
                        .debug_bounds(format!("{token:?}").leak())
                        .unwrap()
                        .center();
                    w.simulate_click(pt, Modifiers::default());
                    wait(&mut w, |w| split_visible(w) != collapsed);
                }
                assert!(inside(&mut w, "echo-test"));
                w.simulate_input("exit");
                wait(&mut w, |w| inside(w, "exit"));
                w.simulate_keystrokes("enter");
                wait(&mut w, |w| {
                    w.update(|_, cx| page.read(cx).terminals.is_empty())
                });
                wait(&mut w, |w| !split_visible(w));
                w.simulate_resize(size(px(1250.), px(750.)));
                w.run_until_parked();
            }
            "answer" => {
                wait(&mut w, |_| cx.has_pending_prompt());
                cx.simulate_prompt_answer(&value);
            }
            "show" => wait(&mut w, |w| shows(w, &value)),
            "hide" => wait(&mut w, |w| !shows(w, &value)),
            "resize" => {
                let (width, height) = value.split_once('x').expect("WIDTHxHEIGHT");
                w.simulate_resize(size(
                    px(width.parse().unwrap()),
                    px(height.parse().unwrap()),
                ));
                w.run_until_parked();
            }
            "min-width" => {
                let (selector, minimum) = value.split_once(' ').expect("selector pixels");
                let minimum = px(minimum.parse().unwrap());
                let selector = selector.to_owned().leak();
                wait(&mut w, |w| {
                    w.debug_bounds(selector)
                        .is_some_and(|b| b.size.width >= minimum)
                });
            }
            "input" | "click" => {
                let key = if action == "input" {
                    value.clone()
                } else {
                    let token = w
                        .update(|_, cx| button(&page.read(cx).model.tree, &value))
                        .expect(&value);
                    format!("{token:?}")
                };
                let point = w.debug_bounds(key.leak()).expect(&value).center();
                w.simulate_click(point, Modifiers::default());
                w.run_until_parked();
            }
            "type" => w.simulate_input(&value),
            _ => panic!("Unknown scenario action {action}"),
        }
    }
    assert!(server.responses.lock().unwrap().is_empty());
    assert!(!cx.has_pending_prompt());
    let uninstall: &'static str = format!("{}-Uninstall", scenario.folder).leak();
    wait(&mut panel, |w| w.debug_bounds(uninstall).is_some());
    let point = panel.debug_bounds(uninstall).unwrap().center();
    panel.simulate_click(point, Modifiers::default());
    wait(&mut panel, |_| cx.has_pending_prompt());
    cx.simulate_prompt_answer("Uninstall");
    wait(&mut w, |w| shows(w, "Plugin disabled"));
    terminal.update(|_, cx| {
        assert!(
            cx.global::<super::Catalog>()
                .shortcuts
                .iter()
                .all(|p| p.info.id != scenario.folder)
        );
    });
    if connected {
        terminal.simulate_click(gpui::point(px(200.), px(200.)), Modifiers::default());
        terminal.run_until_parked();
        terminal.simulate_input("still-open");
        wait(&mut terminal, |t| screen(t, "still-open"));
        close(&mut terminal);
    }
}

fn offline_settings(cx: &mut TestAppContext, rt: &tokio::runtime::Runtime) -> VisualTestContext {
    use crate::{HostsPage, Workspace};
    cx.update(gpui_component::init);
    let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
    let ssh = SshClient::new(rt.handle().clone(), Arc::new(vault.clone()));
    cx.update(|cx| crate::preferences::install(vault.clone(), cx));
    let mut owner = None;
    cx.add_window(|w, cx| {
        let hosts = cx.new(|cx| HostsPage::new(vault, vec![], vec![], w, cx));
        let workspace = cx.new(|cx| Workspace::new(hosts, ssh, w, cx));
        owner = Some(workspace.clone());
        gpui_component::Root::new(workspace, w, cx)
    });
    let handle = cx.update(|cx| Workspace::settings_window(owner.unwrap(), cx).unwrap());
    let mut panel = VisualTestContext::from_window(handle, cx);
    panel.simulate_resize(size(px(1100.), px(680.)));
    panel.run_until_parked();
    let plugins = panel.debug_bounds("Plugins").unwrap().center();
    panel.simulate_click(plugins, Modifiers::default());
    panel.run_until_parked();
    panel
}

#[gpui::test]
fn settings_can_manage_plugins_without_ssh(cx: &mut TestAppContext) {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let mut panel = offline_settings(cx, &runtime);
    assert!(panel.debug_bounds("install").is_some());
    let entries = panel.update(|_, cx| cx.global::<super::Catalog>().registry.list().unwrap());
    assert_eq!(
        panel.debug_bounds("plugins-empty").is_some(),
        entries.is_empty()
    );
    #[cfg(not(feature = "bundled-plugins"))]
    assert!(entries.is_empty());
    #[cfg(feature = "bundled-plugins")]
    {
        assert_eq!(
            entries
                .iter()
                .map(|p| (p.info.id.as_str(), p.info.name.as_str()))
                .collect::<Vec<_>>(),
            [("docker", "Docker"), ("monitor", "Monitor")]
        );
        for p in entries {
            assert!(p.enabled && p.info.toolbar && p.info.javascript);
            let bytes =
                panel.update(|_, cx| cx.global::<super::Catalog>().registry.module(&p).unwrap());
            terust_plugin_runtime::Guest::load_package(&p.info, &bytes).unwrap();
        }
    }
}

#[gpui::test]
#[ignore = "run sh scripts/build-plugin-examples.sh first"]
fn install_open_revoke(cx: &mut TestAppContext) {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let mut panel = offline_settings(cx, &runtime);
    let click = |w: &mut VisualTestContext, label: &'static str| {
        wait(w, |w| w.debug_bounds(label).is_some());
        let pt = w.debug_bounds(label).unwrap().center();
        w.simulate_click(pt, Modifiers::default());
        w.run_until_parked();
    };

    // TestPlatform has no folder picker. Supply its result and exercise the
    // real validation, prompts, registry, buttons and guest after that point.
    let folder =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/plugins/session-info");
    panel.update(|w, cx| {
        w.spawn(cx, async move |cx| {
            super::manager::install_from(folder, cx).await.unwrap()
        })
        .detach()
    });
    wait(&mut panel, |_| cx.has_pending_prompt());
    cx.simulate_prompt_answer("Install");
    wait(&mut panel, |p| {
        p.debug_bounds("session-info-Disable").is_some()
    });
    assert!(panel.debug_bounds("session-info-Open").is_none());
    let (_rt, _server, _session, lease) = connect();
    let offline = cx.windows();
    cx.update(|cx| super::manager::open(lease, cx).unwrap());
    let manager = cx
        .windows()
        .into_iter()
        .find(|w| !offline.contains(w))
        .unwrap();
    let mut w = VisualTestContext::from_window(manager, cx);
    w.simulate_resize(size(px(840.), px(550.)));
    click(&mut w, "session-info-Open");
    wait(&mut w, |_| cx.windows().len() == offline.len() + 2);
    assert!(!cx.has_pending_prompt());
    let plugin = cx
        .windows()
        .into_iter()
        .find(|w| !offline.contains(w) && *w != manager)
        .unwrap();
    let mut view = VisualTestContext::from_window(plugin, cx);
    view.simulate_resize(size(px(1200.), px(720.)));
    let page = view.update(|w, cx| {
        w.root::<gpui_component::Root>()
            .unwrap()
            .unwrap()
            .read(cx)
            .view()
            .clone()
            .downcast::<Renderer<Panel>>()
            .ok()
            .unwrap()
    });
    let shows = |w: &mut VisualTestContext, label: &str| {
        w.update(|_, cx| includes(&page.read(cx).model.tree, label))
    };
    wait(&mut view, |v| {
        shows(v, "Plugin opens · 1") && shows(v, auth_server::USER)
    });
    click(&mut view, "[]");
    wait(&mut view, |v| shows(v, "Copied"));
    assert!(
        cx.read_from_clipboard()
            .unwrap()
            .text()
            .unwrap()
            .contains("127.0.0.1")
    );
    click(&mut w, "session-info-Open");
    wait(&mut w, |_| cx.windows().len() == offline.len() + 3);
    assert!(!cx.has_pending_prompt());
    click(&mut panel, "session-info-Disable");
    wait(&mut view, |v| shows(v, "Plugin disabled"));
    wait(&mut w, |w| w.debug_bounds("session-info-Enable").is_some());
    let installed = |w: &mut VisualTestContext| {
        w.update(|_, cx| {
            cx.global::<super::Catalog>()
                .registry
                .list()
                .unwrap()
                .into_iter()
                .find(|p| p.info.id == "session-info")
        })
    };
    assert!(!installed(&mut w).unwrap().enabled);
    click(&mut w, "session-info-Enable");
    wait(&mut w, |w| installed(w).unwrap().enabled);
    let before = cx.windows().len();
    click(&mut w, "session-info-Open");
    wait(&mut w, |_| cx.windows().len() > before);
    assert!(!cx.has_pending_prompt());
    click(&mut panel, "session-info-Uninstall");
    cx.simulate_prompt_answer("Uninstall");
    wait(&mut w, |w| installed(w).is_none());
}

#[gpui::test]
fn terminal_mounts_in_a_side_column_and_survives_reparenting(cx: &mut TestAppContext) {
    use super::{
        Access,
        terminal::{Mounts, publish},
    };
    use terust_plugin_runtime::registry::{Installed, Manifest};
    use terust_plugin_sdk::host::TerminalOptions;
    let (_rt, server, _session, lease) = connect();
    server.responses.lock().unwrap().push_back((
        "test-shell".into(),
        auth_server::CommandOutput::Stdout("ready".into()),
    ));
    cx.update(gpui_component::init);
    let (_live, revoked) = async_channel::bounded(1);
    let info = Manifest::parse(
        r#"id="example"
name="Example"
abi=8
version="1.0.0"
permissions=["terminal.open"]
[commands]
click=["test-shell"]
"#,
    )
    .unwrap();
    let access = Access {
        target: super::target(&lease).unwrap(),
        lease,
        revoked,
        plugin: std::rc::Rc::new(Installed {
            generation: 1,
            info,
            enabled: true,
        }),
    };
    let (tx, _events) = async_channel::bounded(64);
    let (commands, rx) = async_channel::bounded::<(Tree, bool)>(4);
    let handle = cx.add_window(|w, cx| {
        let pump = cx.spawn_in(w, async move |owner, cx| {
            let mut mounts = Mounts::new();
            while let Ok((tree, pressed)) = rx.recv().await {
                publish(&owner, cx, &mut mounts, tree, pressed).unwrap();
            }
        });
        Renderer::new(
            Panel {
                tree: ui::text("Loading"),
                tx,
                _pump: pump,
                access,
                size: std::cell::Cell::new(None),
            },
            cx,
        )
    });
    let mut w = VisualTestContext::from_window(handle.into(), cx);
    w.simulate_resize(size(px(800.), px(560.)));
    let term = ui::terminal(
        42,
        TerminalOptions {
            title: "Example".into(),
            command: "test-shell".into(),
        },
        true,
        vec![1],
    )
    .flex();
    commands
        .try_send((
            ui::stretch_row([ui::text("Sidebar").width(240.), term.clone()]),
            true,
        ))
        .unwrap();
    wait(&mut w, |w| w.debug_bounds("terminal-42").is_some());
    assert_eq!(w.debug_bounds("terminal-42").unwrap().left(), px(240.));
    commands
        .try_send((ui::col([ui::text("Header").height(80.), term]), false))
        .unwrap();
    wait(&mut w, |w| {
        w.debug_bounds("terminal-42")
            .is_some_and(|b| b.top() == px(80.))
    });
    assert!(!cx.has_pending_prompt());
    assert!(server.responses.lock().unwrap().is_empty());
}

#[gpui::test]
fn requests_are_scoped_and_cancellable(cx: &mut TestAppContext) {
    use super::{Input, host::Host};
    use terust_plugin_sdk::host::{Op, Reply, Request};
    let (_rt, _server, _session, lease) = connect();
    cx.update(gpui_component::init);
    cx.update(|cx| super::manager::open(lease.clone(), cx).unwrap());
    let mut w = VisualTestContext::from_window(cx.windows()[0], cx);
    let (done, rx) = async_channel::bounded(1);
    w.update(|w, cx| {
        super::Catalog::init(cx).unwrap();
        use terust_plugin_runtime::registry::{Installed,Manifest};
        let info=Manifest::parse(r#"id="example"
name="Example"
abi=5
version="1.0.0"
permissions=["timer","session","clipboard.write","ssh.exec","ssh.stream"]
[commands]
reuse=["fixture-output"]
click=["hostname"]
"#).unwrap();
        let (live,revoked)=async_channel::bounded(1);
        let access=super::Access{target:super::target(&lease).unwrap(),lease,revoked,
            plugin:std::rc::Rc::new(Installed{generation:1,info,enabled:true})};
        let mut host=Host::new(access);
        w.spawn(cx, async move |cx| {
            host.submit(Request::after(1, 5000), false, cx).unwrap();
            host.submit(Request::new(2, Op::ClipboardRead), true, cx)
                .unwrap();
            host.submit(Request::new(3, Op::ClipboardWrite("bad".into())), false, cx)
                .unwrap();
            assert!(
                host.submit(Request::new(1, Op::Session), false, cx)
                    .is_err()
            );
            host.submit(Request::cancel(1), false, cx).unwrap();
            host.submit(Request::new(1, Op::Session), false, cx)
                .unwrap();
            let mut ids = vec![];
            for _ in 0..3 {
                match host.next().await {
                    Input::Reply(1, Ok(Reply::Session { username, .. }))
                        if username == auth_server::USER =>
                    {
                        ids.push(1)
                    }
                    Input::Reply(2, Err(s)) if s.contains("Permission denied") => ids.push(2),
                    Input::Reply(3, Err(s)) if s.contains("click") => ids.push(3),
                    _ => panic!("Unexpected completion"),
                }
            }
            ids.sort();
            assert_eq!(ids, [1, 2, 3]);
            host.submit(Request::exec(4, "hostname"), false, cx)
                .unwrap();
            assert!(matches!(host.next().await,Input::Reply(4,Err(s)) if s.contains("click")));
            for (cmd, allowed) in [("fixture-output", true), ("hostname", false), ("other", false)] {
                host.submit(Request::new(8, Op::CanRepeat(cmd.into())), false, cx).unwrap();
                assert!(matches!(host.next().await,Input::Reply(8,Ok(Reply::Confirmed(value))) if value == allowed));
            }
            host.submit(Request::exec(9, "other"), true, cx).unwrap();
            assert!(matches!(host.next().await,Input::Reply(9,Err(s)) if s.contains("outside declared scope")));
            host.submit(Request::after(5, 25), false, cx).unwrap();
            assert!(matches!(
                host.next().await,
                Input::Reply(5, Ok(Reply::Done))
            ));
            host.submit(Request::exec(6,"fixture-output"),false,cx).unwrap();
            assert!(matches!(host.next().await,Input::Reply(6,Ok(Reply::Exit{code:7,stdout,stderr})) if stdout==b"stdout" && stderr==b"stderr"));
            host.submit(Request::stream(7,"fixture-output"),false,cx).unwrap();
            assert!(matches!(host.next().await,Input::Chunk{id:7,stderr:false,data} if data==b"stdout"));
            assert!(matches!(host.next().await,Input::Chunk{id:7,stderr:true,data} if data==b"stderr"));
            assert!(matches!(host.next().await,Input::Reply(7,Ok(Reply::Exit{code:7,stdout,stderr})) if stdout.is_empty() && stderr.is_empty()));
            drop(live);
            done.send(()).await.unwrap();
        })
        .detach();
    });
    wait(&mut w, |_| rx.try_recv().is_ok());
    assert!(!cx.has_pending_prompt());
}
