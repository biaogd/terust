//! One updater per desktop, independent of terminal and settings lifetimes.
mod feed;
mod install;
mod view;

use crate::preferences;
use feed::{Download, Progress, Update};
use gpui::{
    AnyWindowHandle, App, AppContext, Bounds, Global, TitlebarOptions, WindowBounds, WindowOptions,
    px, size,
};
use semver::Version;
use std::{
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

#[derive(Default)]
enum Phase {
    #[default]
    Idle,
    Checking,
    Current,
    Found(Update),
    Downloading(Update, Arc<Progress>),
    Ready(Update, Download),
    Preparing,
    Failed(String),
}

#[derive(Default)]
struct Updater {
    window: Option<AnyWindowHandle>,
    phase: Phase,
}
impl Global for Updater {}

fn set(cx: &mut App, phase: Phase) {
    cx.global_mut::<Updater>().phase = phase;
    cx.refresh_windows();
}

fn due(p: &preferences::Preferences, now: i64) -> bool {
    p.automatic_updates
        && (now < p.update_checked_at || now.saturating_sub(p.update_checked_at) >= 86400)
}

fn current() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).expect("Cargo version")
}

pub(crate) fn available(cx: &App) -> bool {
    let p = preferences::get(cx);
    if let Some(u) = cx.try_global::<Updater>() {
        match &u.phase {
            Phase::Downloading(..) | Phase::Ready(..) | Phase::Preparing => {
                return true;
            }
            Phase::Current => return false,
            _ => {}
        }
    }
    p.available_update.as_ref().is_some_and(|v| {
        p.skipped_update.as_ref() != Some(v) && Version::parse(v).is_ok_and(|v| v > current())
    })
}

pub(crate) fn start(cx: &mut App) {
    cx.set_global(Updater::default());
    cx.spawn(async |cx| {
        let mut delay = 10;
        loop {
            cx.background_executor()
                .timer(Duration::from_secs(delay))
                .await;
            delay = 900;
            if cx
                .update(|cx| {
                    let now = chrono::Utc::now().timestamp();
                    if due(preferences::get(cx), now)
                        && cx.global::<preferences::Store>().error.is_none()
                        && matches!(
                            cx.global::<Updater>().phase,
                            Phase::Idle | Phase::Found(_) | Phase::Current | Phase::Failed(_)
                        )
                    {
                        check(cx);
                    }
                })
                .is_err()
            {
                break;
            }
        }
    })
    .detach();
}

fn check(cx: &mut App) {
    if !matches!(
        cx.global::<Updater>().phase,
        Phase::Idle | Phase::Found(_) | Phase::Current | Phase::Failed(_)
    ) {
        return;
    }
    if let Err(err) =
        preferences::change(cx, |p| p.update_checked_at = chrono::Utc::now().timestamp())
    {
        set(
            cx,
            Phase::Failed(format!("Could not save update settings. {err}")),
        );
        return;
    }
    set(cx, Phase::Checking);
    cx.spawn(async |cx| {
        let result = cx
            .background_executor()
            .spawn(async { feed::check(&current()) })
            .await;
        let _ = cx.update(|cx| match result {
            Ok(update) => {
                let version = update.as_ref().map(|u| u.version.to_string());
                match preferences::change(cx, |p| p.available_update = version) {
                    Ok(()) => set(cx, update.map(Phase::Found).unwrap_or(Phase::Current)),
                    Err(err) => set(
                        cx,
                        Phase::Failed(format!("Could not save update status. {err}")),
                    ),
                }
            }
            Err(err) => set(
                cx,
                Phase::Failed(format!("Could not check for updates. {err}")),
            ),
        });
    })
    .detach();
}

fn download(update: Update, cx: &mut App) {
    if !matches!(&cx.global::<Updater>().phase, Phase::Found(u) if u.version == update.version) {
        return;
    }
    let progress = Arc::new(Progress::default());
    let monitor = progress.clone();
    set(cx, Phase::Downloading(update.clone(), progress.clone()));
    cx.spawn(async move |cx| {
        let worker = progress.clone();
        let request = update.clone();
        let result = cx
            .background_executor()
            .spawn(async move { feed::download(&request, &worker) })
            .await;
        let _ = cx.update(|cx| {
            if progress.cancelled.load(Ordering::Relaxed) {
                return;
            }
            set(
                cx,
                match result {
                    Ok(file) => Phase::Ready(update, file),
                    Err(err) => Phase::Failed(format!("Could not download the update. {err}")),
                },
            );
        });
    })
    .detach();
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(150))
                .await;
            if !cx
                .update(|cx| {
                    if matches!(&cx.global::<Updater>().phase, Phase::Downloading(_,p) if Arc::ptr_eq(p, &monitor)) {
                        if let Some(window) = cx.global::<Updater>().window {
                            let _ = window.update(cx, |_, w, _| w.refresh());
                        }
                        true
                    } else {
                        false
                    }
                })
                .unwrap_or(false)
            {
                break;
            }
        }
    })
    .detach();
}

fn cancel(cx: &mut App) {
    if let Phase::Downloading(update, progress) = &cx.global::<Updater>().phase {
        progress.cancelled.store(true, Ordering::Relaxed);
        let update = update.clone();
        set(cx, Phase::Found(update));
    }
}

fn may_quit(open: bool, acknowledged: &[&str], current: &[&str]) -> bool {
    open && current.iter().all(|item| acknowledged.contains(item))
}

fn install(acknowledged: Vec<&'static str>, cx: &mut App) {
    let window = cx.global::<Updater>().window;
    if !matches!(cx.global::<Updater>().phase, Phase::Ready(..)) {
        return;
    }
    let Phase::Ready(update, file) = std::mem::take(&mut cx.global_mut::<Updater>().phase) else {
        return;
    };
    set(cx, Phase::Preparing);
    cx.spawn(async move |cx| {
        let result = cx
            .background_executor()
            .spawn(async move {
                install::prepare(&file, &update).map(|prepared| (update, file, prepared))
            })
            .await;
        let _ = cx.update(|cx| {
            let phase = match result {
                Ok((update, file, prepared)) => {
                    // Never quit after the user dismissed the window or new work started.
                    if !may_quit(
                        window.is_some_and(|w| cx.windows().contains(&w)),
                        &acknowledged,
                        &crate::menus::update_activity(cx),
                    ) {
                        Phase::Ready(update, file)
                    } else {
                        match prepared.launch(file) {
                            Ok(()) => return cx.quit(),
                            Err(err) => {
                                Phase::Failed(format!("Could not start the installer. {err}"))
                            }
                        }
                    }
                }
                Err(err) => Phase::Failed(format!("Could not prepare the update. {err}")),
            };
            set(cx, phase);
        });
    })
    .detach();
}

pub(crate) fn show(cx: &mut App) {
    if !cx.has_global::<Updater>() {
        cx.set_global(Updater::default());
    }
    if let Some(window) = cx.global::<Updater>().window
        && window.update(cx, |_, w, _| w.activate_window()).is_ok()
    {
        return;
    }
    let bounds = Bounds::centered(None, size(px(520.), px(430.)), cx);
    let result = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(480.), px(360.))),
            titlebar: Some(TitlebarOptions {
                title: Some("Terust Updates".into()),
                ..Default::default()
            }),
            ..Default::default()
        },
        |w, cx| {
            let panel = cx.new(|_| view::Panel);
            cx.new(|cx| gpui_component::Root::new(panel, w, cx))
        },
    );
    if let Ok(window) = result {
        cx.global_mut::<Updater>().window = Some(window.into());
        if !matches!(cx.global::<Updater>().phase, Phase::Found(_)) {
            check(cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, TestAppContext};
    #[test]
    fn closing_the_window_or_starting_new_work_stops_installation() {
        assert!(may_quit(true, &[], &[]));
        assert!(!may_quit(false, &[], &[]));
        assert!(!may_quit(true, &["terminal"], &["terminal", "SFTP"]));
        assert!(may_quit(true, &["terminal", "SFTP"], &["terminal"]));
        assert!(!may_quit(true, &[], &["MCP"]));
    }

    #[test]
    fn old_preferences_and_daily_cadence() {
        let mut prefs: preferences::Preferences =
            serde_json::from_str(r#"{"bell":true,"history":true}"#).unwrap();
        assert!(prefs.bell && prefs.history && prefs.skipped_update.is_none());
        prefs.automatic_updates = true;
        prefs.update_checked_at = 123456;
        assert!(!due(&prefs, 123456 + 86399));
        assert!(due(&prefs, 123456 + 86400));
        assert!(due(&prefs, 1));
        prefs.automatic_updates = false;
        assert!(!due(&prefs, 123456 + 86400));
    }

    #[gpui::test]
    fn update_window_skips_only_one_version_and_cancels_download(cx: &mut TestAppContext) {
        let vault = terust_vault::Vault::open(std::path::Path::new(":memory:")).unwrap();
        let update = Update {
            version: Version::new(99, 1, 0),
            notes: "Release notes".into(),
            package: None,
        };
        cx.update(gpui_component::init);
        cx.update(|cx| {
            preferences::install(vault.clone(), cx);
            preferences::change(cx, |p| {
                p.available_update = Some(update.version.to_string())
            })
            .unwrap();
            let progress = Arc::new(Progress::default());
            cx.set_global(Updater {
                window: None,
                phase: Phase::Downloading(update.clone(), progress.clone()),
            });
            cancel(cx);
            assert!(progress.cancelled.load(Ordering::Relaxed));
            assert!(matches!(cx.global::<Updater>().phase, Phase::Found(_)));
            assert!(available(cx));
        });
        let (_, w) = cx.add_window_view(|w, cx| {
            let panel = cx.new(|_| view::Panel);
            gpui_component::Root::new(panel, w, cx)
        });
        w.simulate_resize(size(px(520.), px(430.)));
        w.run_until_parked();
        let location = w.debug_bounds("skip-update").unwrap().center();
        w.simulate_click(location, Modifiers::default());
        cx.update(|cx| {
            preferences::install(vault, cx);
            assert!(!available(cx));
            preferences::change(cx, |p| p.available_update = Some("99.2.0".into())).unwrap();
            assert!(available(cx));
        });
    }
}
