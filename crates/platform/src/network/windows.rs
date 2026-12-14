use super::{Path, watch};
use std::{ffi::c_void, io, ptr};
use windows_sys::Win32::{
    Foundation::HANDLE,
    NetworkManagement::IpHelper::{
        CancelMibChangeNotify2, MIB_IPFORWARD_ROW2, MIB_NOTIFICATION_TYPE, NotifyRouteChange2,
    },
    Networking::WinSock::AF_UNSPEC,
};

type Sender = watch::Sender<Path>;
pub(super) struct Subscription {
    handle: HANDLE,
    context: *mut Sender,
}

unsafe extern "system" fn changed(
    context: *const c_void,
    _: *const MIB_IPFORWARD_ROW2,
    _: MIB_NOTIFICATION_TYPE,
) {
    // SAFETY: the context is retained until cancellation drains callbacks.
    let tx = unsafe { &*context.cast::<Sender>() };
    tx.send_replace(Path::Changed);
}

pub(super) fn subscribe(tx: Sender) -> io::Result<Subscription> {
    let context = Box::into_raw(Box::new(tx));
    let mut handle = ptr::null_mut();
    // SAFETY: registration holds the stable boxed sender for both families.
    // Request an initial notification to cover routes established during startup.
    unsafe {
        let result =
            NotifyRouteChange2(AF_UNSPEC, Some(changed), context.cast(), true, &mut handle);
        if result != 0 {
            drop(Box::from_raw(context));
            return Err(io::Error::from_raw_os_error(result as i32));
        }
    }
    Ok(Subscription { handle, context })
}

impl Drop for Subscription {
    fn drop(&mut self) {
        // SAFETY: only the desktop owner cancels, never the callback. If
        // Windows fails cancellation, the callback still needs its context.
        unsafe {
            if CancelMibChangeNotify2(self.handle) == 0 {
                drop(Box::from_raw(self.context));
            }
        }
    }
}
