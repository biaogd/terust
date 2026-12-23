use super::row;
use crate::theme::palette;
use gpui::{prelude::*, *};
use gpui_component::{
    Sizable,
    checkbox::Checkbox,
    input::{Input, InputState},
};

pub(crate) const CONTROL_TEXT: f32 = 13.;
pub(crate) const CONTROL_HEIGHT: f32 = 28.;
pub(crate) const CONTROL_RADIUS: f32 = 6.;
pub(crate) const CARD_GAP: f32 = 20.;

pub(crate) fn field(state: &Entity<InputState>) -> Input {
    // Input::h only applies to multiline editors.
    Input::new(state)
        .small()
        .min_h(px(CONTROL_HEIGHT))
        .rounded(px(CONTROL_RADIUS))
        .text_size(px(CONTROL_TEXT))
}

pub(crate) fn checkbox(id: impl Into<ElementId>) -> Checkbox {
    Checkbox::new(id).small().text_size(px(CONTROL_TEXT))
}

fn compact_button(id: impl Into<SharedString>, label: &'static str) -> Stateful<Div> {
    let p = palette();
    let id = id.into();
    row()
        .id(id.clone())
        .debug_selector(move || id.to_string())
        .cursor_pointer()
        .flex_none()
        .justify_center()
        .h(px(CONTROL_HEIGHT))
        .px(px(10.))
        .rounded(px(CONTROL_RADIUS))
        .text_size(px(CONTROL_TEXT))
        .line_height(px(18.))
        .border_1()
        .active(|b| b.bg(rgb(p.selected)))
        .child(label)
}

pub(crate) fn button(id: impl Into<SharedString>, label: &'static str) -> Stateful<Div> {
    let p = palette();
    compact_button(id, label)
        .border_color(rgb(p.edge))
        .bg(rgb(p.card))
        .hover(|b| b.bg(rgb(p.hover)))
}

pub(crate) fn primary(id: impl Into<SharedString>, label: &'static str) -> Stateful<Div> {
    let p = palette();
    compact_button(id, label)
        .text_color(rgb(p.info))
        .bg(rgb(p.highlight))
        .border_color(Hsla::from(rgb(p.info)).opacity(0.2))
        .hover(|b| b.bg(rgb(p.highlight_hover)))
}
