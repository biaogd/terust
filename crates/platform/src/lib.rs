//! OS services shared by the desktop and its independently launched MCP process.
pub mod keys;
pub mod network;
mod paths;
#[cfg(windows)]
pub mod windows;

pub use paths::{desktop_lock, setup_path, vault_path};

/// Default for local session labels and quick connections without a username.
pub fn local_user() -> Option<String> {
    let name = if cfg!(windows) { "USERNAME" } else { "USER" };
    std::env::var(name).ok().filter(|v| !v.is_empty())
}
