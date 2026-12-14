//! One OS subscription per desktop. A change is a hint, not evidence that
//! every SSH connection broke. Even an online-to-online change wakes subscribers.
use std::net::{SocketAddr, UdpSocket};
use tokio::sync::watch;

#[cfg(target_os = "linux")]
#[path = "network/linux.rs"]
mod native;
#[cfg(target_os = "macos")]
#[path = "network/macos.rs"]
mod native;
#[cfg(windows)]
#[path = "network/windows.rs"]
mod native;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Path {
    Unavailable,
    Changed,
}

impl Path {
    pub fn available(self, peer: SocketAddr) -> bool {
        if peer.ip().is_loopback() {
            return true;
        }
        if self == Self::Unavailable {
            return false;
        }
        // Ask the kernel for a route to this specific peer (including VPNs
        // and LANs). UDP connect sends no packet and requires no DNS lookup.
        let bind = if peer.is_ipv4() {
            "0.0.0.0:0"
        } else {
            "[::]:0"
        };
        match UdpSocket::bind(bind).and_then(|s| s.connect(peer)) {
            Err(e) => !matches!(
                e.kind(),
                std::io::ErrorKind::NetworkUnreachable
                    | std::io::ErrorKind::HostUnreachable
                    | std::io::ErrorKind::NetworkDown
                    | std::io::ErrorKind::AddrNotAvailable
            ),
            Ok(()) => true,
        }
    }
}

pub struct Monitor {
    _subscription: native::Subscription,
    changes: watch::Receiver<Path>,
}

impl Monitor {
    /// Start inside the desktop runtime. Dropping the monitor stops callbacks.
    pub fn start() -> std::io::Result<Self> {
        let (tx, changes) = watch::channel(Path::Changed);
        Ok(Self {
            _subscription: native::subscribe(tx)?,
            changes,
        })
    }

    pub fn subscribe(&self) -> watch::Receiver<Path> {
        let mut rx = self.changes.clone();
        rx.mark_unchanged();
        rx
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn native_monitor_publishes_initial_state_and_releases_callbacks() {
        let monitor = Monitor::start().unwrap();
        let mut rx = monitor.changes.clone();
        let mut other = rx.clone();
        let wait = std::time::Duration::from_secs(5);
        tokio::time::timeout(wait, rx.changed())
            .await
            .unwrap()
            .unwrap();
        assert!(other.has_changed().unwrap());
        drop(monitor);
        tokio::time::timeout(wait, async { while other.changed().await.is_ok() {} })
            .await
            .unwrap();
        for host in ["127.0.0.1:22", "[::1]:22"] {
            assert!(Path::Unavailable.available(host.parse().unwrap()));
        }
        assert!(!Path::Unavailable.available("192.0.2.1:22".parse().unwrap()));
    }
}
