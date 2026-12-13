use crate::theme::palette;
use gpui::*;

pub fn row() -> Div {
    div().flex().items_center()
}
pub fn col() -> Div {
    div().flex().flex_col()
}
pub fn caption(label: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.))
        .text_color(rgb(palette().muted))
        .child(label.into())
}

pub fn button(id: &'static str, label: &'static str, primary: bool) -> Stateful<Div> {
    let (bg, fg, hover) = if primary {
        (0x2688f4, 0xffffff, 0x1b7ae4)
    } else {
        (palette().control, palette().ink, palette().hover)
    };
    colored_button(id, label, bg, fg, hover)
}

pub(crate) fn colored_button(
    id: &'static str,
    label: &'static str,
    bg: u32,
    fg: u32,
    hover: u32,
) -> Stateful<Div> {
    row()
        .id(id)
        .debug_selector(|| id.to_owned())
        .h(px(32.))
        .px_3()
        .justify_center()
        .rounded_md()
        .border_1()
        .border_color(rgb(bg))
        .cursor_pointer()
        .bg(rgb(bg))
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(fg))
        .hover(move |s| s.bg(rgb(hover)))
        .child(label)
}
