//! Offline, native preview. Run with cargo run -p terust --example docker_ui.
use gpui::*;
use gpui_component::{Root, Theme, ThemeMode};

mod demo;
#[path = "../../src/plugins/glyphs.rs"]
mod glyphs;
#[path = "../../src/plugins/native.rs"]
mod native;
use terust_plugin_sdk::ui;

actions!(docker_ui, [Quit]);

fn main() {
    Application::new().with_assets(glyphs::Glyphs).run(|cx| {
        gpui_component::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(1350.), px(862.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(840.), px(590.))),
                focus: false,
                is_movable: !cfg!(target_os = "macos"),
                titlebar: Some(TitlebarOptions {
                    title: Some("Terust · Docker UI".into()),
                    appears_transparent: cfg!(target_os = "macos"),
                    traffic_light_position: cfg!(target_os = "macos")
                        .then_some(point(px(16.), px(18.))),
                }),
                ..Default::default()
            },
            |window, cx| {
                let model = demo::Demo::default();
                let preview = cx.new(|cx| native::Renderer::new(model, cx));
                cx.new(|cx| Root::new(preview, window, cx))
            },
        )
        .expect("Open the offline Docker preview");
    });
}
