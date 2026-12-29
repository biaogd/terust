//! Rust SDK. Protocol types stay available at their original paths.
use host::Request;
pub use terust_plugin_protocol::{ABI, Frame, LATEST_ABI, MAX_MESSAGE, Message, host};
pub mod components;
pub mod patch;
#[cfg(target_arch = "wasm32")]
pub mod quickjs;
pub mod ui;
pub mod widgets;

use serde::{Serialize, de::DeserializeOwned};
use ui::{Node, Size};

pub trait Plugin: Default {
    type Action: Serialize + DeserializeOwned + PartialEq;
    /// Optional local palette hint for standalone preview renderers.
    fn light(&self) -> Option<bool> {
        None
    }
    fn update(&mut self, message: Message<Self::Action>) -> Vec<Request>;
    fn view(&self, size: Size) -> Node<Self::Action>;
}

/// The host writes into a guest-owned buffer and copies the result before
/// the next call. There are no shared pointers or cross-allocator frees.
#[doc(hidden)]
pub struct Instance<P: Plugin> {
    previous: Option<Node<P::Action>>,
    plugin: P,
    size: Size,
    buffer: Vec<u8>,
}
impl<P: Plugin> Default for Instance<P> {
    fn default() -> Self {
        Self {
            plugin: P::default(),
            previous: None,
            size: Size {
                width: 1200.,
                height: 760.,
            },
            buffer: vec![],
        }
    }
}
impl<P: Plugin> Instance<P> {
    pub fn reserve(&mut self, len: usize) -> *mut u8 {
        assert!(len <= MAX_MESSAGE);
        self.buffer.resize(len, 0);
        self.buffer.as_mut_ptr()
    }
    pub fn dispatch(&mut self) -> u64 {
        let input: Message<patch::Token> =
            postcard::from_bytes(&self.buffer).expect("invalid input");
        let input = input.map_action(|a| postcard::from_bytes(&a).expect("invalid action"));
        if let Message::Resize(size) = &input {
            self.size = *size;
        }
        let requests = self.plugin.update(input);
        let tree = self.plugin.view(self.size);
        let patches = patch::diff(self.previous.as_ref(), &tree);
        self.previous = Some(tree);
        self.buffer = postcard::to_allocvec(&Frame {
            patches,
            requests,
            light: self.plugin.light(),
        })
        .unwrap();
        ((self.buffer.as_ptr() as u64) << 32) | self.buffer.len() as u64
    }
}

#[macro_export]
macro_rules! export_plugin {
    ($ty:ty) => {
        $crate::export_plugin!($ty, $crate::ABI);
    };
    ($ty:ty, $version:expr) => {
        #[cfg(target_arch = "wasm32")]
        mod exports {
            use super::*;
            std::thread_local! {
                static STATE:std::cell::RefCell<$crate::Instance<$ty>>=Default::default();
            }
            #[unsafe(no_mangle)]
            pub extern "C" fn terust_abi() -> u32 {
                $version
            }
            #[unsafe(no_mangle)]
            pub extern "C" fn terust_reserve(len: usize) -> *mut u8 {
                STATE.with_borrow_mut(|p| p.reserve(len))
            }
            #[unsafe(no_mangle)]
            pub extern "C" fn terust_dispatch() -> u64 {
                STATE.with_borrow_mut(|p| p.dispatch())
            }
        }
    };
}
