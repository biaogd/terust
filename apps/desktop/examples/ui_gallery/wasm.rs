//! Only the gallery runs this synchronous, local harness. Docker uses its
//! background executor and SSH grants in src/plugins/mod.rs.
use super::*;
use anyhow::{Context, Result};
use std::cell::{Cell, RefCell};
use terust_plugin_runtime::Guest;
use terust_plugin_sdk::patch::Token;

pub(super) struct Wasm {
    guest: RefCell<Guest>,
    tree: RefCell<Node<Token>>,
    size: Cell<Option<ui::Size>>,
    stopped: Cell<bool>,
    light: Cell<bool>,
}

impl Wasm {
    pub(super) fn load() -> Result<Self> {
        let exe = std::env::current_exe()?;
        let dir = exe.parent().context("Missing executable directory")?;
        let path = if dir.ends_with("Contents/MacOS") {
            dir.join("../Resources/gallery.wasm")
        } else {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/wasm32-unknown-unknown/release/terust_ui_gallery.wasm")
        };
        let mut guest = Guest::load(
            &std::fs::read(&path).with_context(|| format!("Build {} first", path.display()))?,
        )?;
        let tree = guest
            .send(&Message::Open("WebAssembly".into()))?
            .tree
            .context("Missing initial gallery")?;
        Ok(Self {
            guest: RefCell::new(guest),
            tree: RefCell::new(tree),
            size: Cell::new(None),
            stopped: Cell::new(false),
            light: Cell::new(false),
        })
    }
    fn send(&self, msg: Message<Token>) {
        if self.stopped.get() {
            return;
        }
        match self.guest.borrow_mut().send(&msg) {
            Ok(frame) => {
                if let Some(light) = frame.light {
                    self.light.set(light);
                }
                if let Some(tree) = frame.tree {
                    self.tree.replace(tree);
                }
            }
            Err(error) => {
                self.stopped.set(true);
                self.tree.replace(
                    ui::text(format!("Gallery stopped · {error:#}"))
                        .wrap()
                        .color(0xf28a91),
                );
            }
        }
    }
}

impl Preview for Wasm {
    fn light(&self) -> bool {
        self.light.get()
    }
}

impl Program for Wasm {
    type Action = Token;
    fn view(&self, size: ui::Size) -> Node<Token> {
        if self.size.replace(Some(size)) != Some(size) {
            self.send(Message::Resize(size));
        }
        self.tree.borrow().clone()
    }
    fn update(&mut self, action: Token, event: ui::Event) {
        self.send(Message::Input(action, event));
    }
    fn escape(&mut self) {
        self.send(Message::Escape);
    }
}
