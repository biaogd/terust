//! Offline preview for the shared declarative component library.
use gpui::*;
use gpui_component::{Root, Theme, ThemeMode};
use terust_plugin_sdk::{
    Message, Plugin,
    ui::{self, Node, Program},
};
use terust_ui_gallery::{Action, Gallery};

#[path = "../../src/plugins/glyphs.rs"]
mod glyphs;
#[path = "../../src/plugins/native.rs"]
mod native;
#[cfg(test)]
mod tests;
#[cfg(feature = "plugins")]
mod wasm;

trait Preview: Program {
    fn light(&self) -> bool;
}

struct Local(Gallery);
impl Preview for Local {
    fn light(&self) -> bool {
        self.0.light
    }
}
impl Program for Local {
    type Action = Action;
    fn view(&self, size: ui::Size) -> Node<Action> {
        self.0.view(size)
    }
    fn update(&mut self, action: Action, event: ui::Event) {
        self.0.update(Message::Input(action, event));
    }
    fn escape(&mut self) {
        self.0.update(Message::Escape);
    }
}

actions!(gallery, [Quit]);
fn mount<P: Preview>(model: P, w: &mut Window, cx: &mut App) -> Entity<Root> {
    let preview = cx.new(|cx| native::Renderer::new(model, cx));
    cx.new(|cx| {
        // Only this standalone example may switch its process-wide input theme.
        cx.observe(&preview, |_, preview, cx| {
            let light = preview.read(cx).model.light();
            if cx.global::<Theme>().mode.is_dark() == light {
                Theme::change(
                    if light {
                        ThemeMode::Light
                    } else {
                        ThemeMode::Dark
                    },
                    None,
                    cx,
                );
                cx.refresh_windows();
            }
        })
        .detach();
        Root::new(preview, w, cx)
    })
}

fn show<P: Preview>(model: P) {
    Application::new()
        .with_assets(glyphs::Glyphs)
        .run(move |cx| {
            gpui_component::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
            cx.on_action(|_: &Quit, cx| cx.quit());
            cx.on_window_closed(|cx| {
                if cx.windows().is_empty() {
                    cx.quit()
                }
            })
            .detach();
            let bounds = Bounds::centered(None, size(px(1130.), px(760.)), cx);
            cx.open_window(
                WindowOptions {
                    focus: false,
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(970.), px(650.))),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Terust · Component library".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                move |w, cx| mount(model, w, cx),
            )
            .expect("Open the component library");
        });
}

fn main() -> anyhow::Result<()> {
    let bundled = std::env::current_exe()?
        .parent()
        .is_some_and(|dir| dir.ends_with("Contents/MacOS"));
    if std::env::args().any(|arg| arg == "--wasm")
        || (bundled && !std::env::args().any(|arg| arg == "--native"))
    {
        #[cfg(feature = "plugins")]
        show(wasm::Wasm::load()?);
        #[cfg(not(feature = "plugins"))]
        anyhow::bail!("Build the example with --features plugins for Wasmtime");
    } else {
        show(Local(Gallery::default()));
    }
    Ok(())
}
