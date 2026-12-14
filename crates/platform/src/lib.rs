//! OS services shared by the desktop and its independently launched MCP process.
pub mod keys;
mod paths;

pub use paths::{desktop_lock, setup_path, vault_path};
