use super::themes::ThemeProtocol;
use super::{HostsPage, editor::Editor, style::*};
use crate::theme::palette;
use crate::{
    icons::icon,
    ui::{col, row},
};
use gpui::{prelude::*, *};
use gpui_component::menu::{PopupMenu, PopupMenuItem};

impl Editor {
    fn forwarding_menu(&self, cx: &Context<HostsPage>) -> impl IntoElement + use<> {
        let enabled = self.agent_forwarding;
        row()
            .id("agent-forwarding")
            .debug_selector(|| "Agent Forwarding".into())
            .focusable()
            .tab_stop(true)
            .w_full()
            .h(px(36.))
            .px_2()
            .gap_1()
            .rounded_lg()
            .border_1()
            .border_color(rgb(palette().edge))
            .text_size(px(13.))
            .text_color(rgb(if enabled {
                palette().ink
            } else {
                palette().disabled
            }))
            .hover(|s| s.bg(rgb(palette().hover)))
            .child(icon("agent", 14., palette().muted))
            .child("Agent Forwarding")
            .child(div().flex_1())
            .child(if enabled { "Enabled" } else { "Disabled" })
            .on_click(cx.listener(|page, _, w, cx| page.open_forwarding_menu(w, cx)))
            .when_some(self.forwarding_popup.clone(), |row, popup| {
                row.child(
                    div().absolute().left_0().top_0().child(
                        deferred(
                            anchored()
                                .anchor(Corner::BottomLeft)
                                .offset(point(px(0.), px(-4.)))
                                .snap_to_window_with_margin(px(8.))
                                .child(popup),
                        )
                        .with_priority(1),
                    ),
                )
            })
    }

    pub(super) fn advanced_options(&self, page: &HostsPage, cx: &mut Context<HostsPage>) -> Div {
        let panel = col()
            .w_full()
            .pt_2()
            .gap(px(10.5))
            .border_t_1()
            .border_color(rgb(palette().line));
        let panel = panel.when(self.advanced_expanded || self.agent_forwarding, |panel| {
            panel.child(self.forwarding_menu(cx))
        });
        if !self.advanced_expanded {
            return panel
                .when(!self.host_chain.is_empty(), |p| {
                    p.child(self.chain_field(page, cx))
                })
                .when(self.ssh_theme.is_some(), |p| {
                    p.child(self.theme_row(ThemeProtocol::Ssh, cx))
                })
                .child(
                    action("show-more", "Show more")
                        .px_0()
                        .gap_1()
                        .text_size(px(12.))
                        .font_weight(FontWeight::NORMAL)
                        .child(icon("chevron-down", 13., palette().muted))
                        .text_color(rgb(palette().muted))
                        .on_click(cx.listener(|page, _, _, cx| {
                            if let Some(editor) = &mut page.editor {
                                editor.advanced_expanded = true;
                                cx.notify();
                            }
                        })),
                );
        }
        let mut panel = panel;
        for (label, icon_name, value) in [
            ("Startup snippet", "braces", None),
            ("Host Chaining", "groups", None),
            ("Proxy", "proxy", None),
            ("Environment Variable", "terminal", None),
            ("UTF-8", "encoding", None),
            ("Mosh", "bolt", Some("Disabled")),
        ] {
            if label == "Host Chaining" {
                panel = panel.child(self.chain_field(page, cx));
                continue;
            }
            panel = panel.child(
                row()
                    .id(label)
                    .debug_selector(move || label.into())
                    .h(px(36.))
                    .px_2()
                    .gap_1()
                    .rounded_lg()
                    .border_1()
                    .border_color(rgb(palette().edge))
                    .text_color(rgb(palette().placeholder))
                    .child(icon(icon_name, 14., palette().disabled))
                    .child(label)
                    .when_some(value, |s, value| s.child(div().flex_1()).child(value)),
            );
        }
        panel.child(self.theme_row(ThemeProtocol::Ssh, cx))
    }
}

impl HostsPage {
    fn open_forwarding_menu(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let enabled = editor.agent_forwarding;
        let editor_focus = editor.focus.clone();
        let page = cx.weak_entity();
        let menu = PopupMenu::build(w, cx, move |mut menu, _, _| {
            for (label, choice) in [
                ("Agent Forwarding Enabled", true),
                ("Agent Forwarding Disabled", false),
            ] {
                let page = page.clone();
                menu = menu.item(
                    PopupMenuItem::new(label)
                        .checked(enabled == choice)
                        .on_click(move |_, _, cx| {
                            let _ =
                                page.update(cx, |page, cx| page.set_agent_forwarding(choice, cx));
                        }),
                );
            }
            menu.min_w(245.).action_context(editor_focus)
        });
        cx.subscribe(&menu, |page, menu, _: &DismissEvent, cx| {
            if let Some(editor) = &mut page.editor
                && editor.forwarding_popup.as_ref() == Some(&menu)
            {
                editor.forwarding_popup = None;
                cx.notify();
            }
        })
        .detach();
        menu.focus_handle(cx).focus(w);
        editor.forwarding_popup = Some(menu);
        cx.notify();
    }

    fn set_agent_forwarding(&mut self, enabled: bool, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        editor.agent_forwarding = enabled;
        if editor.id.is_some() && !editor.address_missing(cx) {
            self.error = self.persist(cx).err().map(|error| error.to_string());
        }
        cx.notify();
    }
}
