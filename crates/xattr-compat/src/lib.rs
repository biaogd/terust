//! The only xattr API used by zed-async-tar. Keep non-dereferencing semantics.
#[cfg(unix)]
pub use current_xattr::set;
