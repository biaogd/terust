//! Shared protocol for WebAssembly guests, the desktop host and TSX bindings.
pub mod host;
pub mod patch;
pub mod ui;

use host::{Id, Reply, Request};
use serde::{Deserialize, Serialize};
use ui::{Event, Size};

pub const ABI: u32 = 5;
/// Opt in with `export_plugin!(MyPlugin, 9)`. Existing crates default to ABI 5.
pub const LATEST_ABI: u32 = 9;
pub const MAX_MESSAGE: usize = 2 * 1024 * 1024;

#[derive(Clone, Serialize, Deserialize)]
pub enum Message<A> {
    Open(String),
    Resize(Size),
    Input(A, Event),
    Escape,
    Reply(Id, Result<Reply, String>),
    Chunk { id: Id, stderr: bool, data: Vec<u8> },
    ThemeChanged { dark: bool },
    Disconnected,
}

impl<A> Message<A> {
    pub fn map_action<B>(self, f: impl FnOnce(A) -> B) -> Message<B> {
        match self {
            Self::Disconnected => Message::Disconnected,
            Self::Open(target) => Message::Open(target),
            Self::Resize(size) => Message::Resize(size),
            Self::Input(action, event) => Message::Input(f(action), event),
            Self::Escape => Message::Escape,
            Self::Reply(id, reply) => Message::Reply(id, reply),
            Self::Chunk { id, stderr, data } => Message::Chunk { id, stderr, data },
            Self::ThemeChanged { dark } => Message::ThemeChanged { dark },
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct Frame {
    pub patches: Vec<patch::Patch>,
    pub requests: Vec<Request>,
    pub light: Option<bool>,
}
