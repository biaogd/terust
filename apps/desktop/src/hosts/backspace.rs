use super::{HostsPage, editor::Editor};
use crate::theme::palette;
use crate::ui::row;
use gpui::{prelude::*, *};
use gpui_component::{
    Side,
    button::{Button, ButtonVariants},
    menu::{DropdownMenu, PopupMenuItem},
};
use terust_model::BackspaceMode;

impl Editor {
    pub(super) fn backspace_menu(&self, cx: &Context<HostsPage>) -> impl IntoElement + use<> {
        let selected = self.backspace;
        let page = cx.weak_entity();
        let editor_focus = self.focus.clone();
        div()
            .id("host-backspace")
            .debug_selector(|| "host-backspace".into())
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .child(
                row()
                    .absolute()
                    .inset_0()
                    .px(px(9.))
                    .gap_1()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(rgb(palette().edge))
                    .text_color(rgb(palette().placeholder))
                    .child(crate::icons::icon("backspace", 14., palette().placeholder))
                    .child("Backspace")
                    .child(div().flex_1())
                    .child(
                        div()
                            .debug_selector(|| "host-backspace-value".into())
                            .when(selected == BackspaceMode::CtrlH, |s| {
                                s.text_color(rgb(palette().ink))
                            })
                            .child(match selected {
                                BackspaceMode::Default => "Default",
                                BackspaceMode::CtrlH => "Ctrl+H",
                            }),
                    ),
            )
            .child(
                Button::new("backspace-mode")
                    .ghost()
                    .tab_stop(false)
                    .w_full()
                    .h(px(36.))
                    .opacity(0.)
                    .dropdown_menu(move |mut menu, _, _| {
                        for (label, mode) in [
                            ("Ctrl+H", BackspaceMode::CtrlH),
                            ("Backspace Default", BackspaceMode::Default),
                        ] {
                            let page = page.clone();
                            menu = menu.item(
                                PopupMenuItem::element(move |_, _| {
                                    div()
                                        .id(label)
                                        .debug_selector(move || format!("host-backspace-{label}"))
                                        .child(label)
                                })
                                .checked(mode == selected)
                                .on_click(move |_, _, cx| {
                                    let _ = page.update(cx, |page, cx| {
                                        page.set_backspace(mode, cx);
                                    });
                                }),
                            );
                        }
                        menu.min_w(180.)
                            .action_context(editor_focus.clone())
                            .check_side(Side::Right)
                    }),
            )
    }
}

impl HostsPage {
    fn set_backspace(&mut self, mode: BackspaceMode, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        editor.backspace = mode;
        if editor.id.is_some() && !editor.address_missing(cx) {
            self.error = self.persist(cx).err().map(|error| error.to_string());
        }
        cx.notify();
    }
}
