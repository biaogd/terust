//! Optional synchronous view renderer. Importing this API requires a host
//! built with the shared QuickJS runtime. The JS program exports globalThis.render.
use std::cell::Cell;

#[link(wasm_import_module = "terust:quickjs/v1")]
unsafe extern "C" {
    fn render(code: *const u8, len: usize, props: *const u8, size: usize) -> usize;
    fn read(dst: *mut u8, len: usize);
}

/// Reuses one JavaScript program for the lifetime of the plugin window.
#[derive(Default)]
pub struct Renderer {
    initialized: Cell<bool>,
}

impl Renderer {
    /// The result and props are JSON. Only the first call supplies source code.
    pub fn render(&self, program: &'static str, props: &[u8]) -> Vec<u8> {
        let code = if self.initialized.get() { "" } else { program };
        // SAFETY: the host reads the two slices synchronously and copies
        // exactly the length it returned to the following read.
        let size = unsafe { render(code.as_ptr(), code.len(), props.as_ptr(), props.len()) };
        assert!((1..=crate::MAX_MESSAGE).contains(&size));
        let mut output = vec![0; size];
        unsafe { read(output.as_mut_ptr(), size) };
        self.initialized.set(true);
        output
    }
}
