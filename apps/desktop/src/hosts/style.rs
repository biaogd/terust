use crate::theme::palette;
use crate::ui::{col, row};
use gpui::{prelude::*, *};
use gpui_component::input::{Input, InputState};

pub(super) const BLUE: u32 = 0x298aeb;
pub(super) use crate::ui::NAV_WIDTH;
pub(super) const DRAWER_WIDTH: f32 = 340.;
pub(super) const HOST_DRAWER_MAX_RATIO: f32 = 0.45;
pub(super) const DETAILS_TEXT: Pixels = px(14.);
pub(super) const DETAILS_HINT: Pixels = px(12.);

// Inputs and button labels set their own rem-based sizes inside the drawer.
pub(super) fn details_input(state: &Entity<InputState>) -> Input {
    Input::new(state).text_size(DETAILS_TEXT)
}

pub(super) fn action(id: &'static str, label: &'static str) -> Stateful<Div> {
    row()
        .id(id)
        .debug_selector(|| id.into())
        .h(px(30.))
        .px_2()
        .rounded_md()
        .cursor_pointer()
        .font_weight(FontWeight::SEMIBOLD)
        .hover(move |s| {
            if matches!(
                id,
                "editor-connect" | "quick-connect" | "accept-confirmation" | "dismiss-confirmation"
            ) {
                s.opacity(0.85)
            } else {
                s.bg(rgb(palette().hover))
            }
        })
        .child(label)
}

pub(super) fn section() -> Div {
    col()
        .w_full()
        .gap_2()
        .p_5()
        .rounded_lg()
        .bg(rgb(palette().surface))
}

pub(super) fn heading(title: &'static str) -> Div {
    div().font_weight(FontWeight::SEMIBOLD).child(title)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn outlined_field(
    id: &'static str,
    label: &'static str,
    required: bool,
    state: &Entity<InputState>,
    multiline: bool,
    masked: bool,
    error: bool,
    height: f32,
    w: &Window,
    cx: &App,
) -> Stateful<Div> {
    outlined_field_in(
        None, id, label, required, state, multiline, masked, error, height, w, cx,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn outlined_field_in(
    terminal: Option<&crate::theme::Palette>,
    id: &'static str,
    label: &'static str,
    required: bool,
    state: &Entity<InputState>,
    multiline: bool,
    masked: bool,
    error: bool,
    height: f32,
    w: &Window,
    cx: &App,
) -> Stateful<Div> {
    let p = terminal.unwrap_or_else(|| palette());
    let background = if terminal.is_some() {
        p.tools
    } else {
        p.surface
    };
    let focused = state.focus_handle(cx).is_focused(w);
    let has_value = state.read(cx).text().len() > 0;
    let floating = focused || has_value;
    let border = if error {
        p.error
    } else if focused {
        terminal.map_or(BLUE, |p| p.muted)
    } else {
        p.edge
    };
    let label_color = if error {
        p.error
    } else if focused {
        terminal.map_or(BLUE, |p| p.muted)
    } else {
        p.muted
    };
    let label_text = if required {
        format!("{label} *")
    } else {
        label.to_owned()
    };

    let mut input = Input::new(state)
        .appearance(false)
        .bordered(false)
        .text_size(px(14.))
        .line_height(px(18.))
        .px(px(9.))
        .w_full();
    if multiline {
        input = input.h_full().py(px(9.));
    }
    if masked {
        input = input.mask_toggle();
    }

    let box_div = if multiline {
        col()
            .relative()
            .w_full()
            .h(px(height))
            .rounded(px(10.))
            .border_1()
            .border_color(rgb(border))
            .bg(rgb(background))
            .when(!floating, |box_div| {
                box_div.child(
                    div()
                        .absolute()
                        .top(px(10.))
                        .left(px(9.))
                        .text_size(px(14.))
                        .text_color(rgb(p.placeholder))
                        .child(label_text.clone()),
                )
            })
            .child(input)
    } else {
        row()
            .relative()
            .w_full()
            .h(px(height))
            .rounded(px(10.))
            .border_1()
            .border_color(rgb(border))
            .bg(rgb(background))
            .when(!floating, |box_div| {
                box_div.child(
                    div()
                        .absolute()
                        .left(px(9.))
                        .text_size(px(14.))
                        .text_color(rgb(p.placeholder))
                        .child(label_text.clone()),
                )
            })
            .child(input)
    };

    col()
        .id(id)
        .debug_selector(move || id.into())
        .relative()
        .w_full()
        .child(box_div)
        .when(floating, |outer| {
            outer.child(
                div()
                    .absolute()
                    .top(px(-8.))
                    .left(px(6.))
                    .px_1()
                    .bg(rgb(background))
                    .text_size(px(11.))
                    .line_height(px(14.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(label_color))
                    .child(label_text),
            )
        })
}
