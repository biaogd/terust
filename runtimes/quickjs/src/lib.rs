//! No host imports. One private JS context per Wasm instance.
#![cfg(target_arch = "wasm32")]

use std::{
    alloc::{Layout, alloc, dealloc},
    cell::RefCell,
    ffi::CStr,
};

const LICENSE: &[u8] = include_bytes!(concat!(env!("QJS_SRC"), "/LICENSE"));
#[used]
#[unsafe(link_section = "quickjs.license")]
static NOTICE: [u8; LICENSE.len()] = *include_bytes!(concat!(env!("QJS_SRC"), "/LICENSE"));

#[unsafe(no_mangle)]
unsafe extern "C" fn reserve_bytes(n: usize) -> *mut u8 {
    match Layout::from_size_align(n, 16) {
        Ok(layout) => unsafe { alloc(layout) },
        Err(_) => std::ptr::null_mut(),
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn release_bytes(ptr: *mut u8, n: usize) {
    unsafe { dealloc(ptr, Layout::from_size_align(n, 16).unwrap()) }
}

unsafe extern "C" {
    fn render(code: *const u8, len: usize, input: *const u8, size: usize) -> *const i8;
    fn start_bundle(code: *const u8, len: usize, check: u32) -> u32;
    fn dispatch_bundle(input: *const u8, size: usize) -> u64;
    fn last_error() -> u64;
}

#[unsafe(no_mangle)]
pub extern "C" fn terust_abi() -> u32 {
    8
}

#[unsafe(no_mangle)]
pub extern "C" fn terust_reserve(n: u32) -> *mut u8 {
    js_reserve(n as usize, 0)
}

#[unsafe(no_mangle)]
pub extern "C" fn js_start(check: u32) -> u32 {
    INPUT.with_borrow(|data| unsafe { start_bundle(data.as_ptr(), data.len() - 2, check) })
}

#[unsafe(no_mangle)]
pub extern "C" fn terust_dispatch() -> u64 {
    INPUT.with_borrow(|data| unsafe { dispatch_bundle(data.as_ptr(), data.len() - 2) })
}

#[unsafe(no_mangle)]
pub extern "C" fn js_error() -> u64 {
    unsafe { last_error() }
}

thread_local! {
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

// The host writes [program, NUL, props, NUL]. No guest controls pointers
// into this module. The C bridge retains its output until the next call.
#[unsafe(no_mangle)]
pub extern "C" fn js_reserve(code: usize, props: usize) -> *mut u8 {
    INPUT.with_borrow_mut(|data| {
        data.resize(code + props + 2, 0);
        data[code] = 0;
        data[code + props + 1] = 0;
        data.as_mut_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn js_render(code: usize, props: usize) -> u64 {
    INPUT.with_borrow(|data| {
        let (source, json) = data.split_at(code + 1);
        assert_eq!(json.len(), props + 1);
        let result = unsafe { render(source.as_ptr(), code, json.as_ptr(), props) };
        if result.is_null() {
            return 0;
        }
        let len = unsafe { CStr::from_ptr(result) }.to_bytes().len();
        ((result as u64) << 32) | (len as u64)
    })
}
