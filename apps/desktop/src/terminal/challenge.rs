use super::{Terminal, prompt::PromptField};
use crate::theme::palette;
use crate::ui::*;
use gpui::{prelude::*, *};
use gpui_component::input::{Input, InputEvent, InputState};
use terust_session::{AuthChallenge, TrustDecision};
use zeroize::Zeroizing;

pub(super) struct ChallengeInputs {
    fields: Vec<PromptField>,
    scroll: ScrollHandle,
}

impl ChallengeInputs {
    pub(super) fn new(prompt: &AuthChallenge, w: &mut Window, cx: &mut Context<Terminal>) -> Self {
        let scroll = ScrollHandle::new();
        let fields = prompt
            .fields
            .iter()
            .enumerate()
            .map(|(index, field)| {
                let input = cx.new(|cx| InputState::new(w, cx).masked(!field.echo));
                cx.subscribe_in(&input, w, move |terminal, input, event, w, cx| {
                    let Some(challenge) = &terminal.challenge else {
                        return;
                    };
                    if challenge
                        .fields
                        .get(index)
                        .is_none_or(|field| &field.input != input)
                    {
                        return;
                    }
                    match event {
                        InputEvent::Focus => {
                            challenge.scroll.scroll_to_item(index + 1);
                            cx.notify();
                        }
                        InputEvent::PressEnter { .. } => {
                            if let Some(next) = challenge.fields.get(index + 1) {
                                next.input.focus_handle(cx).focus(w);
                            } else {
                                terminal.answer(TrustDecision::Once, w, cx);
                            }
                        }
                        _ => {}
                    }
                })
                .detach();
                PromptField::new(input)
            })
            .collect();
        Self { fields, scroll }
    }

    pub(super) fn focus(&self, w: &mut Window, cx: &App) -> bool {
        if let Some(field) = self.fields.first() {
            field.input.focus_handle(cx).focus(w);
            true
        } else {
            false
        }
    }

    pub(super) fn answers(&self, cx: &App) -> Vec<Zeroizing<String>> {
        self.fields
            .iter()
            .map(|field| Zeroizing::new(field.input.read(cx).value().to_string()))
            .collect()
    }

    pub(super) fn render(&self, prompt: &AuthChallenge, cx: &Context<Terminal>) -> Stateful<Div> {
        col()
            .id("challenge-fields")
            .gap_3()
            .max_h(px(260.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .when(!prompt.name.is_empty(), |form| {
                form.child(
                    div()
                        .text_size(px(15.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(palette().ink))
                        .child(prompt.name.clone()),
                )
            })
            .when(!prompt.instructions.is_empty(), |form| {
                form.child(
                    div()
                        .flex_shrink_0()
                        .rounded_lg()
                        .border_1()
                        .border_color(rgb(palette().edge))
                        .bg(rgb(palette().card))
                        .p_3()
                        .text_size(px(13.))
                        .text_color(rgb(palette().ink))
                        .child(prompt.instructions.clone()),
                )
            })
            .children(prompt.fields.iter().zip(&self.fields).enumerate().map(
                |(index, (field, input))| {
                    let id = input.input.entity_id();
                    col()
                        .flex_shrink_0()
                        .gap_1()
                        .child(
                            div()
                                .text_size(px(12.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(palette().muted))
                                .child(if field.label.is_empty() {
                                    "Response".to_owned()
                                } else {
                                    field.label.clone()
                                }),
                        )
                        .child(
                            div()
                                .rounded_md()
                                .bg(rgb(palette().card))
                                .child(if field.echo {
                                    Input::new(&input.input)
                                } else {
                                    input.secret_input(cx, move |terminal, w, cx| {
                                        if let Some(input) = terminal
                                            .challenge
                                            .as_mut()
                                            .and_then(|challenge| challenge.fields.get_mut(index))
                                            && input.input.entity_id() == id
                                        {
                                            input.toggle(w, cx);
                                        }
                                    })
                                }),
                        )
                },
            ))
    }
}
