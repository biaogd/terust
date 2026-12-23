use super::{SessionAction, SessionKind, Terminal};
use gpui::{AppContext, Focusable, KeyDownEvent, KeyUpEvent, Keystroke, TestAppContext};
use gpui_component::Root;
use terust_session::{
    AuthChallenge, AuthPrompt, ChallengeField, Event, ExitReason, HostKey, SecretKind,
    TrustDecision,
};
use tokio::sync::oneshot;

#[gpui::test]
fn failed_ssh_login_retains_stage_and_copies_diagnostics_without_secrets(cx: &mut TestAppContext) {
    let (session, backend) = terust_session::channel();
    cx.update(gpui_component::init);
    let mut terminal = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let view = cx.new(|cx| Terminal::new(session, "qa:22".into(), SessionKind::Ssh, w, cx));
        view.read(cx).take_focus(w, cx);
        terminal = Some(view.clone());
        Root::new(view, w, cx)
    });
    let terminal = terminal.unwrap();
    let (answer, mut reply) = oneshot::channel();
    backend
        .events
        .try_send(Event::JumpHost(Some("gateway:22".into())))
        .unwrap();
    backend
        .events
        .try_send(Event::Prompt(AuthPrompt::Secret(
            SecretKind::Password,
            answer,
        )))
        .unwrap();
    w.run_until_parked();
    w.simulate_input("fixture-secret");
    let accept = w.debug_bounds("accept").unwrap().center();
    w.simulate_click(accept, gpui::Modifiers::default());
    w.run_until_parked();
    assert_eq!(reply.try_recv().unwrap().as_str(), "fixture-secret");
    let failure = "Connection interrupted during SSH authentication.\nCheck SSH server logs.";
    backend
        .events
        .try_send(Event::Finished(ExitReason::Failed(failure.into())))
        .unwrap();
    w.executor()
        .advance_clock(std::time::Duration::from_millis(20));
    w.run_until_parked();
    assert!(w.debug_bounds("connection-failed-log").is_some());
    let copy = w.debug_bounds("copy-logs").unwrap().center();
    w.simulate_click(copy, gpui::Modifiers::default());
    w.run_until_parked();
    w.update(|_, cx| {
        let copied = cx.read_from_clipboard().unwrap().text().unwrap();
        let view = terminal.read(cx);
        assert_eq!(view.connection_stage, 2);
        assert_eq!(copied, view.log_text());
        assert!(copied.contains("gateway:22") && copied.ends_with(failure));
        assert!(!copied.contains("fixture-secret"));
    });
}

#[gpui::test]
fn connection_logs_scroll_to_the_last_column_and_line(cx: &mut TestAppContext) {
    use gpui::{ScrollDelta, ScrollWheelEvent, point, px, size};

    let (session, backend) = terust_session::channel();
    cx.update(gpui_component::init);
    let (_, w) = cx.add_window_view(|w, cx| {
        let view = cx.new(|cx| Terminal::new(session, "qa:22".into(), SessionKind::Ssh, w, cx));
        Root::new(view, w, cx)
    });
    w.simulate_resize(size(px(480.), px(380.)));
    backend
        .events
        .try_send(Event::JumpHost(Some("gateway".repeat(24))))
        .unwrap();
    w.run_until_parked();
    let show = w.debug_bounds("trust-logs").unwrap().center();
    w.simulate_click(show, gpui::Modifiers::default());
    w.run_until_parked();
    let wheel = |position, x, y| ScrollWheelEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(x), px(y))),
        ..Default::default()
    };
    let live = w.debug_bounds("connection-logs-box").unwrap();
    let text = w.debug_bounds("connection-log-text").unwrap();
    assert!(text.right() > live.right());
    w.simulate_click(
        point(live.right() - px(32.), live.bottom() - px(8.)),
        gpui::Modifiers::default(),
    );
    w.run_until_parked();
    let scrolled = w.debug_bounds("connection-log-text").unwrap();
    assert!(scrolled.right() <= live.right(), "{scrolled:?} in {live:?}");

    let failure = format!(
        "{}Check that the port serves SSH and review server logs and access rules.\nDetail: Disconnected",
        "SSH handshake interrupted.\n".repeat(24)
    );
    backend
        .events
        .try_send(Event::Finished(ExitReason::Failed(failure.clone())))
        .unwrap();
    w.executor()
        .advance_clock(std::time::Duration::from_millis(20));
    w.run_until_parked();
    let logs = w.debug_bounds("connection-failed-log").unwrap();
    let start = w.debug_bounds("connection-log-text").unwrap();
    let retry = w.debug_bounds("reconnect").unwrap();
    assert!(start.left() >= logs.left() && start.top() >= logs.top());
    assert!(
        start.right() > logs.right() && start.bottom() > logs.bottom(),
        "{start:?} in {logs:?}"
    );
    w.simulate_event(wheel(logs.center(), -3000., 0.));
    w.run_until_parked();
    w.simulate_event(wheel(logs.center(), 0., -3000.));
    w.run_until_parked();
    let end = w.debug_bounds("connection-log-text").unwrap();
    assert!(
        end.right() <= logs.right() && end.bottom() <= logs.bottom(),
        "{end:?} in {logs:?}"
    );
    assert_eq!(w.debug_bounds("reconnect").unwrap(), retry);
    let copy = w.debug_bounds("copy-logs").unwrap().center();
    w.simulate_click(copy, gpui::Modifiers::default());
    w.run_until_parked();
    w.update(|_, cx| {
        let copied = cx.read_from_clipboard().unwrap().text().unwrap();
        assert!(copied.starts_with("Connecting to qa:22") && copied.ends_with(&failure));
    });
    // At the bottom of the log, keep scrolling to reach the buttons in a short window.
    w.simulate_event(wheel(logs.center(), 0., -100.));
    w.run_until_parked();
    assert!(w.debug_bounds("reconnect").unwrap().top() < retry.top());
}

#[gpui::test]
fn wheel_reaches_vim_and_returns_to_local_history_after_exit(cx: &mut TestAppContext) {
    use gpui::{ScrollDelta, ScrollWheelEvent, point, px};
    use terust_session::Command;

    cx.update(gpui_component::init);
    for kind in [SessionKind::Local, SessionKind::Ssh] {
        let (session, backend) = terust_session::channel();
        let mut view = None;
        let (_, w) = cx.add_window_view(|w, cx| {
            let terminal = cx.new(|cx| Terminal::new(session, "qa".into(), kind, w, cx));
            view = Some(terminal.clone());
            Root::new(terminal, w, cx)
        });
        let terminal = view.unwrap();
        w.update(|w, cx| {
            terminal.update(cx, |t, cx| {
                t.receive(Event::Connected, w, cx);
                t.receive(Event::Data(b"line\r\n".repeat(300)), w, cx);
                t.receive(Event::Data(b"\x1b[?1049h\x1b[?1h".to_vec()), w, cx);
                cx.notify();
            });
        });
        w.simulate_resize(gpui::size(px(800.), px(500.)));
        w.run_until_parked();
        let (position, half_line) = w.update(|_, cx| {
            let t = terminal.read(cx);
            (
                t.bounds.origin + point(px(2.5 * t.cell_width), px(3.5 * t.cell_height)),
                px(0.5 * t.cell_height),
            )
        });
        let written = || {
            std::iter::from_fn(|| backend.commands.try_recv().ok())
                .filter_map(|c| match c {
                    Command::Write(bytes) => Some(bytes),
                    Command::Resize { .. } => None,
                })
                .collect::<Vec<_>>()
        };
        let wheel = |delta| ScrollWheelEvent {
            position,
            delta,
            ..Default::default()
        };
        let down = ScrollDelta::Pixels(point(px(0.), -half_line));
        w.simulate_event(wheel(down));
        w.update(|_, cx| assert_eq!(terminal.read(cx).scroll_remainder, -0.5));
        assert!(written().is_empty());
        w.simulate_event(wheel(down));
        assert_eq!(written(), [b"\x1bOB".to_vec()]);
        w.update(|w, cx| {
            terminal.update(cx, |t, cx| {
                t.receive(Event::Data(b"\x1b[?1002h\x1b[?1006h".to_vec()), w, cx);
            })
        });
        let up = ScrollDelta::Lines(point(0., 1.));
        w.simulate_event(wheel(up));
        assert_eq!(written(), [b"\x1b[<64;3;4M".to_vec()]);
        let bottom = w.update(|w, cx| {
            terminal.update(cx, |t, cx| {
                t.receive(Event::Data(b"\x1b[?1002l\x1b[?1049l".to_vec()), w, cx);
                t.screen.cursor().1
            })
        });
        w.simulate_event(wheel(up));
        w.update(|_, cx| assert_eq!(terminal.read(cx).screen.cursor().1, bottom + 1));
        assert!(written().is_empty());
    }
}

#[gpui::test]
fn terminal_tabs_reach_the_session_with_and_without_suggestions(cx: &mut TestAppContext) {
    use crate::preferences;
    use gpui::EntityInputHandler;
    use terust_session::Command;

    let vault = terust_vault::Vault::open(std::path::Path::new(":memory:")).unwrap();
    cx.update(gpui_component::init);
    cx.update(|cx| preferences::install(vault, cx));
    cx.update(crate::menus::install);
    for kind in [SessionKind::Local, SessionKind::Ssh] {
        let (session, backend) = terust_session::channel();
        let mut terminal = None;
        let (_, w) = cx.add_window_view(|w, cx| {
            let view = cx.new(|cx| Terminal::new(session, "qa".into(), kind, w, cx));
            terminal = Some(view.clone());
            Root::new(view, w, cx)
        });
        let terminal = terminal.unwrap();
        w.update(|w, cx| {
            terminal.update(cx, |t, cx| {
                t.receive(Event::Connected, w, cx);
                t.take_focus(w, cx);
                t.receive(Event::Data(b"qa $ gi".to_vec()), w, cx);
            });
        });
        let written = || {
            std::iter::from_fn(|| backend.commands.try_recv().ok())
                .filter_map(|command| match command {
                    Command::Write(bytes) => Some(bytes),
                    Command::Resize { .. } => None,
                })
                .collect::<Vec<_>>()
        };
        for enabled in [false, true] {
            w.update(|_, cx| preferences::change(cx, |p| p.autocomplete = enabled).unwrap());
            w.run_until_parked();
            w.update(|w, cx| {
                terminal.update(cx, |t, cx| {
                    assert_eq!(t.completion(w, cx).is_some(), enabled);
                });
            });
            w.simulate_keystrokes("tab shift-tab");
            assert_eq!(written(), [b"\t".to_vec(), b"\x1b[Z".to_vec()]);
            w.update(|w, cx| assert!(terminal.read(cx).focus.is_focused(w)));
        }
        w.update(|w, cx| {
            terminal.update(cx, |t, cx| {
                t.replace_and_mark_text_in_range(None, "zhong", None, w, cx);
            });
        });
        w.run_until_parked();
        w.simulate_keystrokes("tab shift-tab");
        assert!(written().is_empty());
        w.update(|w, cx| {
            terminal.update(cx, |t, cx| {
                assert_eq!(t.marked, "zhong");
                t.unmark_text(w, cx);
                t.take_focus(w, cx);
            });
        });
        w.run_until_parked();
        w.simulate_keystrokes("tab");
        assert_eq!(written(), [b"\t".to_vec()]);
    }
}

#[gpui::test]
fn ubuntu_greeting_is_detected_once_across_packets_without_writing_to_ssh(cx: &mut TestAppContext) {
    cx.update(gpui_component::init);
    let (session, backend) = terust_session::channel();
    let mut ssh = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let terminal = cx.new(|cx| Terminal::new(session, "qa".into(), SessionKind::Ssh, w, cx));
        ssh = Some(terminal.clone());
        Root::new(terminal, w, cx)
    });
    let ssh = ssh.unwrap();
    w.update(|w, cx| {
        ssh.update(cx, |t, cx| {
            t.receive(Event::Data(b"Welcome to Ubuntu ".to_vec()), w, cx);
            assert_eq!(t.greeting, (0, 0));
            t.receive(Event::Connected, w, cx);
            t.receive(Event::Data(b"Welcome to Ub".to_vec()), w, cx);
            t.receive(Event::Data(b"untu 24.04".to_vec()), w, cx);
            assert_eq!(t.greeting.0, 4096);
            t.receive(Event::Data(b"unrelated".to_vec()), w, cx);
        })
    });
    assert!(
        !std::iter::from_fn(|| backend.commands.try_recv().ok())
            .any(|c| matches!(c, terust_session::Command::Write(_)))
    );
}

#[gpui::test]
fn manual_and_automatic_copy_omit_concealed_terminal_text(cx: &mut TestAppContext) {
    use gpui::{ClipboardItem, MouseButton, point, px};

    cx.update(gpui_component::init);
    cx.update(crate::menus::install);
    let (session, _backend) = terust_session::channel();
    let mut terminal = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let view = cx.new(|cx| Terminal::new(session, "local".into(), SessionKind::Local, w, cx));
        terminal = Some(view.clone());
        Root::new(view, w, cx)
    });
    let terminal = terminal.unwrap();
    w.update(|w, cx| {
        terminal.update(cx, |t, cx| {
            t.take_focus(w, cx);
            t.receive(Event::Data(b"A\x1b[8mHID".to_vec()), w, cx);
            t.receive(Event::Data(b"DEN\x1b[28mB".to_vec()), w, cx);
            cx.notify();
        });
    });
    w.simulate_resize(gpui::size(px(800.), px(500.)));
    w.run_until_parked();
    for automatic in [false, true] {
        let [start, end] = w.update(|_, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string("initial".into()));
            terminal.update(cx, |t, _| {
                t.settings.right_click_to_paste = automatic;
                [0.1, 7.9]
                    .map(|x| t.bounds.origin + point(px(x * t.cell_width), px(t.cell_height * 0.5)))
            })
        });
        w.simulate_mouse_down(start, MouseButton::Left, Default::default());
        w.simulate_mouse_move(end, MouseButton::Left, Default::default());
        w.simulate_mouse_up(end, MouseButton::Left, Default::default());
        if !automatic {
            w.dispatch_action(gpui_component::input::Copy);
        }
        w.run_until_parked();
        w.update(|_, cx| {
            assert_eq!(
                cx.read_from_clipboard().unwrap().text().unwrap(),
                "A      B"
            );
        });
    }
}

#[gpui::test]
fn unsafe_pastes_never_reach_the_session_or_get_replayed(cx: &mut TestAppContext) {
    use gpui::{ClipboardItem, EntityInputHandler, MouseButton, px};
    use terust_session::Command;

    cx.update(gpui_component::init);
    cx.update(crate::menus::install);
    for kind in [SessionKind::Local, SessionKind::Ssh, SessionKind::Serial] {
        let (session, backend) = terust_session::channel();
        let mut terminal = None;
        let (_, w) = cx.add_window_view(|w, cx| {
            let view = cx.new(|cx| Terminal::new(session, "qa".into(), kind, w, cx));
            terminal = Some(view.clone());
            Root::new(view, w, cx)
        });
        let terminal = terminal.unwrap();
        w.update(|w, cx| {
            terminal.update(cx, |t, cx| {
                t.receive(Event::Connected, w, cx);
                t.settings.right_click_to_paste = true;
                t.take_focus(w, cx);
                cx.notify();
            })
        });
        w.simulate_resize(gpui::size(px(740.), px(510.)));
        w.run_until_parked();
        let written = || {
            std::iter::from_fn(|| backend.commands.try_recv().ok())
                .filter_map(|c| match c {
                    Command::Write(bytes) => Some(bytes),
                    Command::Resize { .. } => None,
                })
                .collect::<Vec<_>>()
        };
        let viewport = w.update(|_, cx| terminal.read(cx).bounds);
        let center = viewport.center();
        assert!(written().is_empty());
        for text in ["one\nsecond", "one\r\nsecond", "one\r", "one\n"] {
            w.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string(text.into())));
            w.dispatch_action(gpui_component::input::Paste);
            w.run_until_parked();
            assert!(w.debug_bounds("terminal-input-notice").is_some());
            w.update(|_, cx| {
                assert_eq!(terminal.read(cx).bounds, viewport);
                assert!(terminal.read(cx).input_notice.is_some());
            });
            assert!(backend.commands.try_recv().is_err());
            w.simulate_mouse_down(center, MouseButton::Right, Default::default());
            w.simulate_mouse_up(center, MouseButton::Right, Default::default());
            #[cfg(target_os = "macos")]
            w.simulate_keystrokes("cmd-v");
            w.update(|w, cx| {
                terminal.update(cx, |t, cx| {
                    assert!(t.send_snippet(text, false, cx).is_err());
                    t.replace_text_in_range(None, text, w, cx);
                    assert!(t.focus.is_focused(w));
                })
            });
            assert!(backend.commands.try_recv().is_err());
            w.simulate_keystrokes("enter");
            w.run_until_parked();
            assert_eq!(written(), [b"\r".to_vec()]);
            w.update(|_, cx| {
                assert!(terminal.read(cx).input_notice.is_none());
                assert_eq!(terminal.read(cx).bounds, viewport);
            });
        }
        w.dispatch_action(gpui_component::input::Paste);
        w.run_until_parked();
        w.update(|_, cx| assert!(terminal.read(cx).input_notice.is_some()));
        w.executor()
            .advance_clock(std::time::Duration::from_secs(5));
        w.run_until_parked();
        w.update(|_, cx| assert!(terminal.read(cx).input_notice.is_none()));
        assert!(backend.commands.try_recv().is_err());
        w.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("single".into())));
        w.dispatch_action(gpui_component::input::Paste);
        w.run_until_parked();
        assert_eq!(written(), [b"single".to_vec()]);
        w.update(|w, cx| {
            terminal.update(cx, |t, cx| {
                t.receive(Event::Data(b"\x1b[?2004h".to_vec()), w, cx)
            });
            cx.write_to_clipboard(ClipboardItem::new_string("one\ntwo".into()));
        });
        w.simulate_mouse_down(center, MouseButton::Right, Default::default());
        w.simulate_mouse_up(center, MouseButton::Right, Default::default());
        assert_eq!(written(), [b"\x1b[200~one\ntwo\x1b[201~".to_vec()]);
    }
}

#[gpui::test]
fn full_input_queue_reports_a_rejected_paste_and_accepts_retry(cx: &mut TestAppContext) {
    cx.update(gpui_component::init);
    let (session, backend) = terust_session::channel();
    let mut terminal = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let view = cx.new(|cx| Terminal::new(session, "local".into(), SessionKind::Local, w, cx));
        terminal = Some(view.clone());
        Root::new(view, w, cx)
    });
    let terminal = terminal.unwrap();
    w.update(|_, cx| {
        terminal.update(cx, |t, _| {
            t.write(vec![1; 8 * 1024 * 1024 + 1]);
            assert_eq!(t.input_notice, Some(super::INPUT_BUSY));
            t.write(b"retry".to_vec());
            assert!(t.input_notice.is_none());
        })
    });
    let writes: Vec<_> = std::iter::from_fn(|| backend.commands.try_recv().ok())
        .filter_map(|c| match c {
            terust_session::Command::Write(bytes) => Some(bytes),
            _ => None,
        })
        .collect();
    assert_eq!(writes, vec![b"retry".to_vec()]);
}

#[gpui::test]
fn logs_require_explicit_opt_in_and_only_record_connected_output(cx: &mut TestAppContext) {
    use crate::preferences::{self, LogsCleared};
    let vault = terust_vault::Vault::open(std::path::Path::new(":memory:")).unwrap();
    vault.save_desktop_preferences(r#"{"logs":true}"#).unwrap();
    cx.update(gpui_component::init);
    cx.update(|cx| preferences::install(vault.clone(), cx));
    let (session, _backend) = terust_session::channel();
    let mut ssh = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let t = cx.new(|cx| Terminal::new(session, "test".into(), SessionKind::Ssh, w, cx));
        ssh = Some(t.clone());
        Root::new(t, w, cx)
    });
    let ssh = ssh.unwrap();
    w.update(|w, cx| {
        assert!(!preferences::get(cx).logs);
        let (local, _backend) = terust_session::channel();
        let _local = cx.new(|cx| Terminal::new(local, "off".into(), SessionKind::Local, w, cx));
        assert!(!vault.has_logs().unwrap());
        preferences::change(cx, |p| p.logs = true).unwrap();
        ssh.update(cx, |t, cx| {
            t.receive(Event::Data(b"pre-auth".to_vec()), w, cx);
            t.receive(Event::Connected, w, cx);
            t.session
                .send(terust_session::Command::Write(b"private-input".to_vec()))
                .unwrap();
            t.receive(Event::Data(b"visible".to_vec()), w, cx);
        });
    });
    w.run_until_parked();
    w.executor()
        .advance_clock(std::time::Duration::from_secs(4));
    w.run_until_parked();
    assert_eq!(*vault.session_output(1).unwrap().unwrap(), "visible");
    w.update(|_, cx| preferences::change(cx, |p| p.logs = false).unwrap());
    w.run_until_parked();
    w.update(|w, cx| {
        ssh.update(cx, |t, cx| {
            t.receive(Event::Data(b"disabled".to_vec()), w, cx);
            t.receive(Event::Finished(ExitReason::Exited(0)), w, cx);
        })
    });
    assert_eq!(*vault.session_output(1).unwrap().unwrap(), "visible");
    assert_eq!(vault.session_logs().unwrap()[0].event, "Stopped");
    let (local, _backend) = terust_session::channel();
    let active = w.update(|w, cx| {
        preferences::change(cx, |p| p.logs = true).unwrap();
        let t = cx.new(|cx| Terminal::new(local, "on".into(), SessionKind::Local, w, cx));
        t.update(cx, |t, cx| {
            t.receive(Event::Data(b"pending".to_vec()), w, cx)
        });
        assert_eq!(vault.session_logs().unwrap().len(), 2);
        vault.clear_connection_events().unwrap();
        cx.set_global(LogsCleared);
        t
    });
    w.run_until_parked();
    w.update(|w, cx| {
        active.update(cx, |t, cx| {
            t.receive(Event::Finished(ExitReason::Exited(0)), w, cx)
        })
    });
    assert!(!vault.has_logs().unwrap());
}

#[gpui::test]
fn logs_flush_pending_text_on_tab_release(cx: &mut TestAppContext) {
    use crate::preferences;
    let vault = terust_vault::Vault::open(std::path::Path::new(":memory:")).unwrap();
    cx.update(gpui_component::init);
    cx.update(|cx| {
        preferences::install(vault.clone(), cx);
        preferences::change(cx, |p| p.logs = true).unwrap();
    });
    let (session, _backend) = terust_session::channel();
    let (_, w) = cx.add_window_view(|w, cx| {
        let local = cx.new(|cx| Terminal::new(session, "local".into(), SessionKind::Local, w, cx));
        Root::new(local, w, cx)
    });
    for kind in [SessionKind::Local, SessionKind::Serial] {
        let (session, _backend) = terust_session::channel();
        w.update(|w, cx| {
            let terminal = cx.new(|cx| Terminal::new(session, "test".into(), kind, w, cx));
            terminal.update(cx, |t, cx| {
                if matches!(kind, SessionKind::Serial) {
                    t.activity.host = "demo-serial".into();
                    t.receive(Event::Connected, w, cx);
                }
                t.receive(Event::Data(b"before close".to_vec()), w, cx);
            });
        });
        w.run_until_parked();
        let logs = vault.session_logs().unwrap();
        let entry = &logs[0];
        assert_eq!(entry.event, "Closed");
        assert_eq!(entry.kind, kind.label());
        assert_eq!(
            *vault.session_output(entry.id).unwrap().unwrap(),
            "before close"
        );
    }
}

#[gpui::test]
fn scrollback_cleanup_waits_for_the_last_resize_and_leaves_the_session_alone(
    cx: &mut TestAppContext,
) {
    use gpui::{px, size};
    use std::time::Duration;
    use terust_session::Command;

    let (session, backend) = terust_session::channel();
    cx.update(gpui_component::init);
    let mut terminal = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let view = cx.new(|cx| Terminal::new(session, "local".into(), SessionKind::Local, w, cx));
        terminal = Some(view.clone());
        Root::new(view, w, cx)
    });
    let terminal = terminal.unwrap();
    w.simulate_resize(size(px(900.), px(520.)));
    w.run_until_parked();
    w.update(|_, cx| {
        terminal.update(cx, |t, _| {
            t.screen.feed(&b"saved history\r\n".repeat(200));
            assert!(t.compact_task.is_none());
        });
    });
    for width in [960., 1000., 940., 900.] {
        w.simulate_resize(size(px(width), px(520.)));
        w.run_until_parked();
        w.executor().advance_clock(Duration::from_millis(200));
        w.run_until_parked();
        w.update(|_, cx| {
            let t = terminal.read(cx);
            assert!(t.compact_task.is_some());
            assert!(t.screen.needs_compaction());
        });
    }
    let mut last = None;
    while let Ok(command) = backend.commands.try_recv() {
        if let Command::Resize { columns, rows } = command {
            last = Some((columns, rows));
        }
    }
    assert!(last.is_some());
    w.update(|_, cx| {
        terminal.update(cx, |t, _| {
            assert_eq!(last, t.session_size);
            t.screen.start_selection(0, 0, false, false);
            t.screen.extend_selection(4, 0, true);
        });
    });
    w.executor().advance_clock(Duration::from_millis(120));
    w.run_until_parked();
    w.update(|_, cx| {
        let t = terminal.read(cx);
        assert!(!t.screen.needs_compaction());
        assert!(t.compact_task.is_none());
        assert_eq!(t.selection().as_deref(), Some("saved"));
    });
    assert!(backend.commands.try_recv().is_err());
}

#[gpui::test]
fn ime_composition_tracks_terminal_resize_and_sends_only_committed_text(cx: &mut TestAppContext) {
    use gpui::{Bounds, EntityInputHandler, point, px, size};
    use terust_session::Command;

    let (session, backend) = terust_session::channel();
    cx.update(gpui_component::init);
    let mut terminal = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let view = cx.new(|cx| Terminal::new(session, "local".into(), SessionKind::Local, w, cx));
        view.read(cx).take_focus(w, cx);
        terminal = Some(view.clone());
        Root::new(view, w, cx)
    });
    let terminal = terminal.unwrap();
    for (width, height) in [(900., 640.), (740., 510.)] {
        w.simulate_resize(size(px(width), px(height)));
        w.run_until_parked();
        w.update(|w, cx| {
            terminal.update(cx, |terminal, cx| {
                let bounds = terminal.bounds;
                terminal.replace_and_mark_text_in_range(None, "zhong", Some(5..5), w, cx);
                assert_eq!(terminal.marked_text_range(w, cx), Some(0..5));
                terminal.replace_and_mark_text_in_range(Some(0..5), "中𠀀", Some(3..3), w, cx);
                assert_eq!(terminal.marked_text_range(w, cx), Some(0..3));
                let anchor = terminal.bounds_for_range(0..3, bounds, w, cx).unwrap();
                assert!(
                    Bounds::new(point(px(0.), px(0.)), size(px(width), px(height)))
                        .contains(&anchor.origin)
                );
                terminal.replace_text_in_range(Some(0..3), "中文𠀀", w, cx);
                assert!(terminal.marked_text_range(w, cx).is_none());
            });
        });
        let writes: Vec<_> = std::iter::from_fn(|| backend.commands.try_recv().ok())
            .filter_map(|command| match command {
                Command::Write(bytes) => Some(bytes),
                Command::Resize { .. } => None,
            })
            .collect();
        assert_eq!(writes, vec!["中文𠀀".as_bytes().to_vec()]);
    }
}

#[gpui::test]
fn host_backspace_mode_selects_the_byte_sent_to_the_session(cx: &mut TestAppContext) {
    use terust_model::BackspaceMode;
    use terust_session::Command;

    let (session, backend) = terust_session::channel();
    cx.update(gpui_component::init);
    let mut terminal = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let view = cx.new(|cx| Terminal::new(session, "loopback".into(), SessionKind::Ssh, w, cx));
        view.read(cx).take_focus(w, cx);
        terminal = Some(view.clone());
        Root::new(view, w, cx)
    });
    let terminal = terminal.unwrap();
    backend.events.try_send(Event::Connected).unwrap();
    w.run_until_parked();
    for (mode, expected) in [(BackspaceMode::Default, 0x7f), (BackspaceMode::CtrlH, 0x08)] {
        w.update(|_, cx| terminal.update(cx, |terminal, _| terminal.set_backspace(mode)));
        w.simulate_keystrokes("backspace");
        let writes: Vec<_> = std::iter::from_fn(|| backend.commands.try_recv().ok())
            .filter_map(|command| match command {
                Command::Write(bytes) => Some(bytes),
                Command::Resize { .. } => None,
            })
            .collect();
        assert_eq!(writes, vec![vec![expected]]);
    }
}

#[gpui::test]
fn authentication_focus_requires_an_explicit_trust_choice(cx: &mut TestAppContext) {
    let (session, _backend) = terust_session::channel();
    cx.update(gpui_component::init);
    cx.update(crate::menus::install);
    let mut terminal = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let view = cx.new(|cx| Terminal::new(session, "loopback".into(), SessionKind::Ssh, w, cx));
        view.read(cx).take_focus(w, cx);
        terminal = Some(view.clone());
        Root::new(view, w, cx)
    });
    let terminal = terminal.unwrap();
    for (button, expected) in [
        ("reject", TrustDecision::Reject),
        ("accept", TrustDecision::Once),
        ("trust-save", TrustDecision::Save),
    ] {
        let (answer, mut reply) = oneshot::channel();
        let details = HostKey {
            endpoint: "127.0.0.1:2222".into(),
            algorithm: "ssh-ed25519".into(),
            fingerprint: "SHA256:fixture".into(),
            previous_fingerprint: None,
        };
        w.update(|w, cx| {
            terminal.update(cx, |t, cx| {
                t.receive(Event::Prompt(AuthPrompt::Trust(details, answer)), w, cx);
                assert!(t.cancel_prompt.is_focused(w));
                cx.notify();
            })
        });
        w.simulate_keystrokes("tab");
        w.update(|w, cx| assert!(!terminal.read(cx).cancel_prompt.is_focused(w)));
        w.simulate_keystrokes("shift-tab");
        w.update(|w, cx| assert!(terminal.read(cx).cancel_prompt.is_focused(w)));
        let target = w.debug_bounds(button).unwrap().center();
        w.simulate_click(target, gpui::Modifiers::default());
        assert_eq!(reply.try_recv().unwrap(), expected);
    }
    let (answer, mut reply) = oneshot::channel();
    w.update(|w, cx| {
        terminal.update(cx, |t, cx| {
            t.receive(
                Event::Prompt(AuthPrompt::Secret(SecretKind::Password, answer)),
                w,
                cx,
            );
            cx.notify();
        })
    });
    w.simulate_input("fixture-password");
    w.simulate_event(KeyDownEvent {
        keystroke: Keystroke::parse("enter").unwrap(),
        is_held: false,
    });
    assert_eq!(reply.try_recv().unwrap().as_str(), "fixture-password");
    w.update(|w, cx| assert!(terminal.read(cx).focus.is_focused(w)));
}

#[gpui::test]
fn password_visibility_toggles_and_a_new_prompt_is_masked(cx: &mut TestAppContext) {
    let (session, _backend) = terust_session::channel();
    cx.update(gpui_component::init);
    let mut terminal = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let view = cx.new(|cx| Terminal::new(session, "loopback".into(), SessionKind::Ssh, w, cx));
        view.read(cx).take_focus(w, cx);
        terminal = Some(view.clone());
        Root::new(view, w, cx)
    });
    let terminal = terminal.unwrap();
    let prompt = |w: &mut gpui::VisualTestContext| {
        let (answer, reply) = oneshot::channel();
        w.update(|w, cx| {
            terminal.update(cx, |terminal, cx| {
                terminal.receive(
                    Event::Prompt(AuthPrompt::Secret(SecretKind::Password, answer)),
                    w,
                    cx,
                );
                cx.notify();
            })
        });
        w.run_until_parked();
        reply
    };
    let revealed =
        |w: &mut gpui::VisualTestContext| w.update(|_, cx| terminal.read(cx).password.revealed);
    let click_visibility = |w: &mut gpui::VisualTestContext| {
        let bounds = w.debug_bounds("auth-secret-visibility").unwrap();
        w.simulate_click(bounds.center(), gpui::Modifiers::default());
        w.run_until_parked();
    };

    let _reply = prompt(w);
    w.simulate_input("visibility-sample");
    assert!(!revealed(w));
    click_visibility(w);
    assert!(revealed(w));
    w.update(|w, cx| terminal.read(cx).password.input.focus_handle(cx).focus(w));
    w.simulate_keystrokes("tab");
    w.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("space").unwrap(),
    });
    assert!(!revealed(w));
    click_visibility(w);
    assert!(revealed(w));
    let _next = prompt(w);
    assert!(!revealed(w));
}

#[gpui::test]
fn challenge_retries_with_empty_fields_and_close_cancels(cx: &mut TestAppContext) {
    let (session, _backend) = terust_session::channel();
    cx.update(gpui_component::init);
    let mut terminal = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let view = cx.new(|cx| Terminal::new(session, "loopback".into(), SessionKind::Ssh, w, cx));
        view.read(cx).take_focus(w, cx);
        terminal = Some(view.clone());
        Root::new(view, w, cx)
    });
    let terminal = terminal.unwrap();
    for retry in [false, true] {
        let (answer, mut reply) = oneshot::channel();
        let details = AuthChallenge {
            name: "Lab sign-in".into(),
            instructions: String::new(),
            fields: vec![
                ChallengeField {
                    label: "Lab identifier".into(),
                    echo: true,
                },
                ChallengeField {
                    label: "Access code".into(),
                    echo: false,
                },
            ],
        };
        w.update(|w, cx| {
            terminal.update(cx, |t, cx| {
                t.receive(Event::Prompt(AuthPrompt::Challenge(details, answer)), w, cx);
                assert!(
                    t.challenge
                        .as_ref()
                        .unwrap()
                        .answers(cx)
                        .iter()
                        .all(|v| v.is_empty())
                );
                cx.notify();
            })
        });
        if retry {
            w.simulate_keystrokes("escape");
            assert!(matches!(
                reply.try_recv(),
                Err(oneshot::error::TryRecvError::Empty)
            ));
            let close = w.debug_bounds("reject").unwrap().center();
            w.simulate_click(close, gpui::Modifiers::default());
            assert!(matches!(
                reply.try_recv(),
                Err(oneshot::error::TryRecvError::Closed)
            ));
        } else {
            w.simulate_input("qa-lab");
            let enter = KeyDownEvent {
                keystroke: Keystroke::parse("enter").unwrap(),
                is_held: false,
            };
            w.simulate_event(enter.clone());
            assert!(matches!(
                reply.try_recv(),
                Err(oneshot::error::TryRecvError::Empty)
            ));
            w.simulate_input("  fixture-code  ");
            w.simulate_event(enter);
            let answers = reply.try_recv().unwrap();
            assert_eq!(answers[0].as_str(), "qa-lab");
            assert_eq!(answers[1].as_str(), "  fixture-code  ");
        }
        w.update(|w, cx| {
            let terminal = terminal.read(cx);
            assert!(terminal.focus.is_focused(w));
            assert!(terminal.challenge.is_none());
        });
    }
}

#[gpui::test]
fn prompted_password_is_saved_only_after_success_and_live_disconnect_restarts(
    cx: &mut TestAppContext,
) {
    use std::{cell::RefCell, rc::Rc};
    let (session, _backend) = terust_session::channel();
    let actions = Rc::new(RefCell::new(Vec::new()));
    cx.update(gpui_component::init);
    let mut terminal = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let view = cx.new(|cx| {
            let mut terminal = Terminal::new(session, "loopback".into(), SessionKind::Ssh, w, cx);
            terminal.enable_host_actions(true);
            terminal
        });
        let actions = actions.clone();
        cx.subscribe(&view, move |_, _, action, _| {
            let action = match action {
                SessionAction::SavePassword(password) => {
                    assert_eq!(password.as_str(), "fixture-pass");
                    "save"
                }
                SessionAction::Restart { automatic: true } => "restart",
                SessionAction::Ended => "end",
                _ => return,
            };
            actions.borrow_mut().push(action);
        })
        .detach();
        view.read(cx).take_focus(w, cx);
        terminal = Some(view.clone());
        Root::new(view, w, cx)
    });
    let terminal = terminal.unwrap();
    let emit = |w: &mut gpui::VisualTestContext, event| {
        w.update(|w, cx| {
            terminal.update(cx, |view, cx| {
                view.receive(event, w, cx);
                cx.notify();
            })
        });
        w.run_until_parked();
    };
    let click = |w: &mut gpui::VisualTestContext, button| {
        let target = w.debug_bounds(button).unwrap().center();
        w.simulate_click(target, gpui::Modifiers::default());
        w.run_until_parked();
    };
    emit(w, Event::JumpHost(Some("gateway:22".into())));
    let (answer, mut reply) = oneshot::channel();
    emit(
        w,
        Event::Prompt(AuthPrompt::Secret(SecretKind::Password, answer)),
    );
    assert!(w.debug_bounds("password-options").is_none());
    w.simulate_input("gateway-only");
    click(w, "accept");
    assert_eq!(reply.try_recv().unwrap().as_str(), "gateway-only");
    emit(w, Event::JumpHost(None));
    let (answer, mut reply) = oneshot::channel();
    emit(
        w,
        Event::Prompt(AuthPrompt::Secret(SecretKind::Password, answer)),
    );
    w.simulate_input("fixture-pass");
    click(w, "password-options");
    click(w, "password-save");
    assert_eq!(reply.try_recv().unwrap().as_str(), "fixture-pass");
    assert!(actions.borrow().is_empty());
    emit(w, Event::Connected);
    emit(w, Event::Finished(ExitReason::Disconnected));
    emit(w, Event::Finished(ExitReason::Disconnected));
    assert_eq!(*actions.borrow(), vec!["save", "restart", "end"]);
}

#[gpui::test]
fn connection_screen_transitions_to_themed_terminal_with_zoom_and_meta(cx: &mut TestAppContext) {
    let (session, backend) = terust_session::channel();
    cx.update(gpui_component::init);
    let mut terminal = None;
    let (_, w) = cx.add_window_view(|w, cx| {
        let view =
            cx.new(|cx| Terminal::new(session, "loopback:22".into(), SessionKind::Ssh, w, cx));
        view.read(cx).take_focus(w, cx);
        terminal = Some(view.clone());
        Root::new(view, w, cx)
    });
    let terminal = terminal.unwrap();
    w.run_until_parked();

    // Before SSH connects, the centered connection view is rendered.
    assert!(w.debug_bounds("ssh-connection-view").is_some());
    w.update(|_, cx| {
        let t = terminal.read(cx);
        assert_eq!(t.active_theme().name, "Terust Dark");
        assert_eq!(t.active_theme().background, 0x101c28);
        assert_eq!(t.active_theme().foreground, 0xacebd2);
        assert_eq!(t.effective_font_size(), 14);
    });

    // Transition to active terminal and apply host theme + Option-as-Meta.
    w.update(|w, cx| {
        terminal.update(cx, |view, cx| {
            view.set_theme_override(Some("Dracula".into()), cx);
            let settings = terust_model::TerminalSettings::default();
            assert!(settings.option_is_meta);
            view.apply_settings(&settings, cx);
            view.receive(Event::Connected, w, cx);
            view.take_focus(w, cx);
            cx.notify();
        });
    });
    w.run_until_parked();
    assert!(w.debug_bounds("ssh-connection-view").is_none());
    w.update(|_, cx| {
        let t = terminal.read(cx);
        assert_eq!(t.active_theme().name, "Night Bloom");
        assert_eq!(t.active_theme().background, 0x221933);
    });

    // Zoom and reset using the platform shortcut.
    w.simulate_keystrokes("secondary-=");
    w.update(|_, cx| assert_eq!(terminal.read(cx).effective_font_size(), 15));
    w.simulate_keystrokes("secondary--");
    w.simulate_keystrokes("secondary--");
    w.update(|_, cx| assert_eq!(terminal.read(cx).effective_font_size(), 13));
    w.simulate_keystrokes("secondary-0");
    w.update(|_, cx| assert_eq!(terminal.read(cx).effective_font_size(), 14));

    // Option-as-Meta sends ESC + key.
    w.simulate_keystrokes("alt-f");
    let mut written = Vec::new();
    while let Ok(command) = backend.commands.try_recv() {
        if let terust_session::Command::Write(bytes) = command {
            written.extend(bytes);
        }
    }
    assert_eq!(written, b"\x1bf");
}
