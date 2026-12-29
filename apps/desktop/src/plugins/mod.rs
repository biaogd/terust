//! The active SSH terminal supplies one revocable lease. Nothing resolves a host from the vault.
pub(crate) mod glyphs;
mod host;
mod manager;
mod native;
mod terminal;
#[cfg(test)]
mod tests;

use anyhow::{Context as _, Result, ensure};
use async_channel::Sender;
use gpui::{prelude::*, *};
use manager::Catalog;
pub(crate) use manager::settings_panel;
use native::Renderer;
use std::{cell::Cell, rc::Rc, sync::Arc};
use terust_plugin_runtime::Guest;
use terust_plugin_runtime::registry::Installed;
use terust_plugin_sdk::patch::Token;
use terust_plugin_sdk::{
    Message,
    host::Op,
    ui::{self, Node, Program},
    widgets,
};
use terust_ssh::ShellLease;

type Input = Message<Token>;
type Tree = Node<Token>;

pub(crate) fn observe_shortcuts<T: 'static>(cx: &mut Context<T>) {
    cx.observe_global::<Catalog>(|_, cx| cx.notify()).detach();
}

pub(crate) fn entry(lease: ShellLease, ink: u32, hover: u32, cx: &mut App) -> AnyElement {
    let button = |id: String| {
        div()
            .id(SharedString::from(id.clone()))
            .debug_selector(move || id)
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .h(px(30.))
            .rounded_md()
            .cursor_pointer()
            .text_color(rgb(ink))
            .text_size(px(13.))
            .hover(move |s| s.bg(rgb(hover)))
    };
    let mut bar = div().flex().items_center();
    if Catalog::init(cx).is_ok() {
        for plugin in cx.global::<Catalog>().shortcuts.iter().take(3) {
            let entry = plugin.clone();
            let session = lease.clone();
            bar = bar.child(
                button(format!("open-{}", entry.info.id))
                    .when_some(entry.info.icon.as_ref(), |d, icon| {
                        d.child(
                            svg()
                                .path(format!("plugin/{icon}"))
                                .size(px(20.))
                                .text_color(rgb(ink)),
                        )
                    })
                    .child(
                        div()
                            .max_w(px(104.))
                            .truncate()
                            .child(entry.info.name.clone()),
                    )
                    .on_click(move |_, w, cx| {
                        manager::launch(session.clone(), entry.clone(), w, cx)
                    }),
            );
        }
    }
    bar.child(
        button("plugins".into())
            .child("Plugins")
            .on_click(move |_, w, cx| report(manager::open(lease.clone(), cx), w, cx)),
    )
    .into_any_element()
}

fn report(result: Result<()>, w: &mut Window, cx: &mut App) {
    if let Err(e) = result {
        let _answer = w.prompt(
            PromptLevel::Warning,
            "Plugins",
            Some(&format!("{e:#}")),
            &["OK"],
            cx,
        );
    }
}
fn target(lease: &ShellLease) -> Result<String> {
    let ssh = lease.connection().context("SSH session closed")?;
    let id = ssh.identity();
    Ok(format!("{}@{}", id.username, id.endpoint))
}
#[derive(Clone)]
struct Access {
    lease: ShellLease,
    target: String,
    plugin: Rc<Installed>,
    revoked: async_channel::Receiver<()>,
}
impl Access {
    fn window_title(&self) -> String {
        format!("{} · {}", self.plugin.info.name, self.target)
    }

    fn check(&self) -> Result<()> {
        ensure!(!self.revoked.is_closed(), "Plugin access revoked");
        ensure!(self.lease.connection().is_some(), "SSH session closed");
        Ok(())
    }
}
fn open(access: Access, module: Vec<u8>, cx: &mut App) -> Result<()> {
    access.check()?;
    let integrated = cfg!(target_os = "macos") && access.plugin.info.titlebar_actions;
    let bounds = Bounds::centered(None, size(px(1280.), px(790.)), cx);
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(880.), px(540.))),
            // AppKit must leave action clicks to GPUI. Only the title initiates a drag.
            is_movable: !integrated,
            titlebar: Some(TitlebarOptions {
                title: Some(access.window_title().into()),
                appears_transparent: integrated,
                traffic_light_position: integrated.then_some(point(px(14.), px(14.))),
            }),
            ..Default::default()
        },
        move |w, cx| {
            let panel = cx.new(|cx| Panel::start(access, module, w, cx));
            cx.new(|cx| gpui_component::Root::new(panel, w, cx))
        },
    )?;
    Ok(())
}

// WindowFrame reserves its first row for actions. Decorate only the display
// tree, so title text and native insets never enter guest state or patch paths.
fn with_titlebar(mut tree: Tree, title: Option<String>) -> Tree {
    let bar = if matches!(tree.kind, ui::Kind::Column)
        && let Some(first) = tree.children.first_mut()
        && matches!(first.kind, ui::Kind::Row)
    {
        Arc::make_mut(first)
    } else {
        // Loading and failure notices still need a draggable window.
        let Some(title) = title else { return tree };
        return ui::col([ui::row([window_caption(title)]).height(42.), tree])
            .bg(widgets::BG)
            .color(widgets::FG);
    };
    bar.children
        .insert(0, Arc::new(title.map_or_else(ui::spacer, window_caption)));
    tree
}

fn window_caption(title: String) -> Tree {
    ui::row([
        ui::col([]).width(84.),
        ui::text(title).bold().font(13.).flex(),
    ])
    .height(42.)
    .flex()
    .draggable()
}

fn notice(message: String) -> Tree {
    ui::col([
        ui::text("Terust Plugins").bold().font(22.),
        ui::text(message).color(widgets::DIM),
    ])
    .center()
    .gap(14.)
    .bg(widgets::BG)
    .color(widgets::FG)
    .flex()
}

struct Panel {
    tree: Tree,
    tx: Sender<Input>,
    size: Cell<Option<ui::Size>>,
    _pump: Task<()>,
    access: Access,
}

impl Panel {
    fn start(
        access: Access,
        module: Vec<u8>,
        w: &mut Window,
        cx: &mut Context<Renderer<Self>>,
    ) -> Renderer<Self> {
        let (tx, rx) = async_channel::bounded(64);
        let target = if access.plugin.info.allows(&Op::Session) {
            access.target.clone()
        } else {
            String::new()
        };
        tx.try_send(Input::Open(target)).unwrap();
        if access.plugin.info.allows(&Op::Theme) {
            cx.observe_global::<gpui_component::Theme>(|r, cx| {
                let dark = gpui_component::Theme::global(cx).is_dark();
                let _ = r.model.tx.try_send(Input::ThemeChanged { dark });
            })
            .detach();
        }
        let run = access.clone();
        let pump = cx.spawn_in(w, async move |owner, cx| {
            let error = tokio::select! {
                biased;
                _ = run.lease.closed(), if run.plugin.info.abi < 6 => "SSH session closed. Reopen from a connected terminal.".to_string(),
                _ = run.revoked.recv()=> "Plugin disabled, updated or uninstalled.".to_owned(),
                result = drive(&owner,cx,rx,run.clone(),module) => match result {
                    Err(e) => format!("Plugin stopped · {e:#}"),
                    Ok(()) => return,
                },
            };
            let _ = owner.update(cx, |r, cx| {
                r.terminals.clear();
                r.model.tree = notice(error);
                cx.notify();
            });
        });
        Renderer::new(
            Self {
                tree: notice("Loading WebAssembly…".into()),
                tx,
                size: Cell::new(None),
                _pump: pump,
                access,
            },
            cx,
        )
    }
}
async fn drive(
    owner: &WeakEntity<Renderer<Panel>>,
    cx: &mut AsyncWindowContext,
    rx: async_channel::Receiver<Input>,
    access: Access,
    module: Vec<u8>,
) -> Result<()> {
    let info = access.plugin.info.clone();
    let mut guest = cx
        .background_executor()
        .spawn(async move { Guest::load_package(&info, &module) })
        .await?;
    let mut connected = true;
    let mut host = host::Host::new(access.clone());
    let mut mounts = terminal::Mounts::default();
    while !rx.is_closed() {
        let message = tokio::select! {
            biased;
            _=access.lease.closed(), if connected && access.plugin.info.abi >= 6 => {
                connected=false;
                host.disconnect();
                mounts.clear();
                owner.update(cx, |r, cx| { r.terminals.clear(); cx.notify(); })?;
                Input::Disconnected
            },
            input=rx.recv()=>input?,
            next=host.next()=>next,
        };
        let pressed = matches!(&message, Input::Input(_, ui::Event::Press(..)));
        let (returned, frame) = cx
            .background_executor()
            .spawn(async move {
                let result = guest.send(&message);
                (guest, result)
            })
            .await;
        guest = returned;
        let frame = frame?;
        if let Some(tree) = frame.tree {
            terminal::publish(owner, cx, &mut mounts, tree, pressed)?;
        }
        for req in frame.requests {
            ensure!(connected, "SSH session closed");
            host.submit(req, pressed, cx)?;
        }
    }
    Ok(())
}

impl Program for Panel {
    type Action = Token;
    fn icon_path(&self, name: String) -> String {
        if name == "plugin-logo"
            && let Some(icon) = &self.access.plugin.info.icon
        {
            return format!("plugin/{icon}");
        }
        format!("plugin/{name}")
    }
    fn allow_copy(&self) -> bool {
        self.access.check().is_ok()
            && self
                .access
                .plugin
                .info
                .allows(&Op::ClipboardWrite(String::new()))
    }
    fn deferred(&self) -> bool {
        true
    }
    fn view(&self, size: ui::Size) -> Tree {
        if self.size.get() != Some(size) && self.tx.try_send(Input::Resize(size)).is_ok() {
            self.size.set(Some(size))
        }
        let tree = self.tree.clone();
        let tree = if self.access.plugin.info.titlebar_actions {
            with_titlebar(
                tree,
                cfg!(target_os = "macos").then(|| self.access.window_title()),
            )
        } else {
            tree
        };
        tree.width(size.width).height(size.height)
    }
    fn update(&mut self, a: Token, e: ui::Event) {
        let _ = self.tx.try_send(Input::Input(a, e));
    }
    fn escape(&mut self) {
        let _ = self.tx.try_send(Input::Escape);
    }
}
