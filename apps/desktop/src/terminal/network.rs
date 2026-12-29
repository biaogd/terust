//! Desktop-only policy. Network notifications never write to the shell and
//! never give a replacement session the previous session's command queue.
use super::{SessionAction, State, Terminal};
use crate::preferences;
use gpui::{App, Context, Global, Task};
use std::{net::SocketAddr, time::Duration};
use terust_platform::network::{Monitor, Path};
use terust_ssh::ShellProbe;
use tokio::sync::{oneshot, watch};

struct Network {
    _monitor: Option<Monitor>,
    paths: watch::Receiver<Path>,
    reachable: fn(Path, SocketAddr) -> bool,
}
impl Global for Network {}

pub(crate) fn install(runtime: &tokio::runtime::Handle, cx: &mut App) {
    let _guard = runtime.enter();
    match Monitor::start() {
        Ok(monitor) => cx.set_global(Network {
            paths: monitor.subscribe(),
            _monitor: Some(monitor),
            reachable: Path::available,
        }),
        Err(e) => eprintln!("Network monitoring unavailable, using SSH keepalives: {e}"),
    }
}

#[cfg(test)]
pub(crate) fn simulate(cx: &mut App) -> watch::Sender<Path> {
    let (tx, paths) = watch::channel(Path::Changed);
    cx.set_global(Network {
        _monitor: None,
        paths,
        reachable: |path, _| path != Path::Unavailable,
    });
    tx
}

#[derive(Default, PartialEq, Eq)]
enum Link {
    #[default]
    Online,
    Offline,
    Checking,
}

#[derive(Default)]
pub(super) struct Connection {
    #[cfg(feature = "plugins")]
    lease: Option<terust_ssh::ShellLease>,
    link: Link,
    peer: Option<SocketAddr>,
    task: Option<Task<()>>,
}

impl Connection {
    pub(super) fn ready(&self) -> bool {
        self.link == Link::Online
    }

    pub(super) fn finished(&mut self, retry: bool, cx: &App) {
        // A TCP error can arrive before the corresponding OS notification.
        if retry
            && let Some(peer) = self.peer
            && let Some(network) = cx.try_global::<Network>()
            && network.paths.has_changed().is_ok()
            && !(network.reachable)(*network.paths.borrow(), peer)
        {
            self.link = Link::Offline;
        } else {
            *self = Self::default();
        }
    }
}

impl Terminal {
    #[cfg(feature = "plugins")]
    pub(crate) fn plugin_session(&self) -> Option<terust_ssh::ShellLease> {
        let lease = self.network.lease.as_ref()?;
        (self.is_active() && lease.connection().is_some()).then(|| lease.clone())
    }

    pub(crate) fn network_message(&self) -> Option<&'static str> {
        match self.network.link {
            Link::Offline => Some("Network unavailable"),
            Link::Checking => Some("Checking SSH connection…"),
            Link::Online if self.was_active && matches!(self.state, State::Connecting) => {
                Some("Reconnecting…")
            }
            Link::Online => None,
        }
    }

    fn set_link(&mut self, link: Link, cx: &mut Context<Self>) {
        if self.network.link != link {
            self.network.link = link;
            self.marked.clear();
            self.marked_selection = 0..0;
            cx.emit(SessionAction::NetworkChanged);
            cx.notify();
        }
    }

    pub(crate) fn watch_network(
        &mut self,
        probe: oneshot::Receiver<ShellProbe>,
        cx: &mut Context<Self>,
    ) {
        let Some(network) = cx.try_global::<Network>() else {
            #[cfg(feature = "plugins")]
            {
                self.network.task = Some(cx.spawn(async move |view, cx| {
                    if let Ok(probe) = probe.await {
                        let _ = view.update(cx, |t, cx| {
                            t.network.lease = Some(probe.lease);
                            cx.notify();
                        });
                    }
                }));
            }
            return;
        };
        let mut paths = network.paths.clone();
        paths.mark_unchanged();
        let reachable = network.reachable;
        self.network.task = Some(cx.spawn(async move |view, cx| {
            let Ok(probe) = probe.await else { return };
            let peer = probe.peer;
            if view
                .update(cx, |t, _cx| {
                    t.network.peer = Some(peer);
                    #[cfg(feature = "plugins")]
                    {
                        t.network.lease = Some(probe.lease.clone());
                        _cx.notify();
                    }
                })
                .is_err()
            {
                return;
            }
            let mut probe = Some(probe);
            while paths.changed().await.is_ok() {
                let available = reachable(*paths.borrow_and_update(), peer);
                let check = view.update(cx, |t, cx| t.path_changed(available, cx));
                let (Ok(true), Some(active)) = (check, probe.as_ref()) else {
                    continue;
                };
                // A newer path supersedes the in-flight probe. Leave its
                // notification unconsumed for the next iteration.
                let result = tokio::select! {
                    biased;
                    change = paths.changed() => {
                        if change.is_err() {
                            break;
                        }
                        paths.mark_changed();
                        continue;
                    }
                    alive = active.ping() => alive,
                    _ = cx.background_executor().timer(Duration::from_secs(3)) => false,
                };
                if result {
                    let _ = view.update(cx, |t, cx| {
                        if matches!(t.state, State::Active) {
                            t.set_link(Link::Online, cx);
                        }
                    });
                } else if available && let Some(stale) = probe.take() {
                    stale.expire();
                }
            }
            // A failed OS subscription must not strand a session offline.
            let _ = view.update(cx, |t, cx| {
                t.path_changed(true, cx);
                t.set_link(Link::Online, cx);
            });
        }));
    }

    fn path_changed(&mut self, available: bool, cx: &mut Context<Self>) -> bool {
        match self.state {
            State::Closed(_) => {
                if available && self.network.link == Link::Offline {
                    self.set_link(Link::Online, cx);
                    if preferences::get(cx).reconnect {
                        cx.emit(SessionAction::Restart { automatic: true });
                    }
                }
                false
            }
            State::Active => {
                if !available {
                    self.set_link(Link::Offline, cx);
                } else if self.network.link == Link::Offline {
                    self.set_link(Link::Checking, cx);
                }
                true
            }
            State::Connecting => false,
        }
    }
}
