use crate::ui::{Kind, Style};
use serde::{Deserialize, Serialize};

/// The host only echoes these Postcard bytes back to the originating guest.
pub type Token = Vec<u8>;

#[derive(Serialize, Deserialize)]
pub struct Patch {
    pub path: Vec<usize>,
    pub children: usize,
    /// Empty for positional updates. Otherwise each new slot names its old
    /// index, or None for a new subtree sent in the following patches.
    pub order: Vec<Option<usize>>,
    pub kind: Kind<Token>,
    pub style: Style,
    pub press: Option<Token>,
    pub context: Option<Token>,
    pub clipboard: Option<String>,
}
