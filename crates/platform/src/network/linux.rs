use super::{Path, watch};
use std::{
    io,
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
};
use tokio::{io::unix::AsyncFd, task::JoinHandle};

pub(super) struct Subscription(JoinHandle<()>);

impl Drop for Subscription {
    fn drop(&mut self) {
        self.0.abort();
    }
}

pub(super) fn subscribe(tx: watch::Sender<Path>) -> io::Result<Subscription> {
    // SAFETY: bind receives a fully initialized sockaddr_nl. OwnedFd takes
    // the newly created descriptor exactly once, including on bind failure.
    let fd = unsafe {
        let raw = libc::socket(
            libc::AF_NETLINK,
            libc::SOCK_RAW | libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC,
            libc::NETLINK_ROUTE,
        );
        if raw < 0 {
            return Err(io::Error::last_os_error());
        }
        let fd = OwnedFd::from_raw_fd(raw);
        let mut addr: libc::sockaddr_nl = std::mem::zeroed();
        addr.nl_family = libc::AF_NETLINK as _;
        addr.nl_groups = (libc::RTMGRP_LINK
            | libc::RTMGRP_IPV4_IFADDR
            | libc::RTMGRP_IPV6_IFADDR
            | libc::RTMGRP_IPV4_ROUTE
            | libc::RTMGRP_IPV6_ROUTE) as u32;
        if libc::bind(raw, (&raw const addr).cast(), size_of_val(&addr) as _) != 0 {
            return Err(io::Error::last_os_error());
        }
        // OwnedFd keeps the descriptor stable for the lifetime of AsyncFd.
        AsyncFd::register(fd)?
    };
    tx.send_replace(Path::Changed);
    Ok(Subscription(tokio::spawn(async move {
        while let Ok(mut ready) = fd.readable().await {
            // Only the notification matters. Drain each burst before asking
            // connected terminals to re-evaluate their individual routes.
            let mut changed = false;
            loop {
                let mut byte = 0u8;
                // SAFETY: the descriptor stays live and the buffer is one byte.
                let n = unsafe { libc::recv(fd.as_raw_fd(), (&raw mut byte).cast(), 1, 0) };
                if n >= 0 {
                    changed = true;
                    continue;
                }
                let error = io::Error::last_os_error();
                match error.kind() {
                    io::ErrorKind::WouldBlock => break,
                    io::ErrorKind::Interrupted => continue,
                    _ if error.raw_os_error() == Some(libc::ENOBUFS) => changed = true,
                    _ => return,
                }
            }
            ready.clear_ready();
            if changed {
                tx.send_replace(Path::Changed);
            }
        }
    })))
}
