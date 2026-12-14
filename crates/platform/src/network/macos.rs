use super::{Path, watch};
use block2::{Block, RcBlock};
use dispatch2::DispatchQueue;
use std::{ffi::c_void, io, ptr::NonNull};

#[link(name = "Network", kind = "framework")]
unsafe extern "C" {
    fn nw_path_monitor_create() -> *mut c_void;
    fn nw_path_monitor_set_update_handler(m: *mut c_void, handler: &Block<dyn Fn(*mut c_void)>);
    fn nw_path_monitor_set_queue(m: *mut c_void, queue: &DispatchQueue);
    fn nw_path_monitor_start(m: *mut c_void);
    fn nw_path_monitor_cancel(m: *mut c_void);
    fn nw_path_get_status(path: *mut c_void) -> u32;
    fn nw_release(object: *mut c_void);
}

pub(super) struct Subscription(NonNull<c_void>);

pub(super) fn subscribe(tx: watch::Sender<Path>) -> io::Result<Subscription> {
    let queue = DispatchQueue::new("dev.terust.network", None);
    let update = RcBlock::new(move |path: *mut c_void| {
        // SAFETY: Network.framework lends this path for the callback duration.
        let status = unsafe { nw_path_get_status(path) };
        tx.send_replace(if status == 2 {
            Path::Unavailable
        } else {
            Path::Changed
        });
    });
    // SAFETY: The monitor retains its queue and copies the block. Its only
    // capture is an owned, thread-safe sender, independent of GPUI lifetimes.
    unsafe {
        let m = NonNull::new(nw_path_monitor_create())
            .ok_or_else(|| io::Error::other("Could not create network path monitor"))?;
        nw_path_monitor_set_queue(m.as_ptr(), &queue);
        nw_path_monitor_set_update_handler(m.as_ptr(), &update);
        nw_path_monitor_start(m.as_ptr());
        Ok(Subscription(m))
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        // SAFETY: This is the sole owner of the retained monitor.
        unsafe {
            nw_path_monitor_cancel(self.0.as_ptr());
            nw_release(self.0.as_ptr());
        }
    }
}
