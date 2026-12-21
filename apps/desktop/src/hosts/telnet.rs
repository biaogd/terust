use super::themes::ThemeProtocol;
use super::{
    HostsPage,
    editor::{Editor, field, password_field, port_field},
    encoding::EncodingPicker,
    style::*,
};
use crate::theme::palette;
use crate::{icons::icon, ui::row};
use anyhow::Result;
use gpui::{prelude::*, *};
use gpui_component::{
    button::{Button, ButtonVariants},
    input::{Input, InputState},
    menu::{DropdownMenu, PopupMenuItem},
};
use terust_model::TelnetConfig;

pub(super) struct TelnetEditor {
    pub(super) theme: Option<String>,
    pub(super) encoding: EncodingPicker,
    pub(super) enabled: bool,
    pub(super) port: Entity<InputState>,
    pub(super) user: Entity<InputState>,
    pub(super) password: Entity<InputState>,
    pub(super) password_changed: bool,
    pub(super) revealed: bool,
    pub(super) expanded: bool,
}

impl TelnetEditor {
    pub(super) fn new(
        config: Option<&TelnetConfig>,
        password: &str,
        w: &mut Window,
        cx: &mut Context<HostsPage>,
    ) -> Self {
        Self {
            theme: config.and_then(|c| c.theme.clone()),
            encoding: EncodingPicker::new(config.map(|c| c.encoding.as_str()), false, w, cx),
            enabled: config.is_some(),
            port: port_field(config.map_or(23, |t| t.port), 23, w, cx),
            user: field(config.map_or("", |t| &t.username), "Username", w, cx),
            password: password_field(password, w, cx),
            password_changed: false,
            revealed: false,
            expanded: false,
        }
    }

    pub(super) fn profile(&self, cx: &App) -> Result<Option<TelnetConfig>> {
        if !self.enabled {
            return Ok(None);
        }
        let port = self.port.read(cx).value();
        Ok(Some(TelnetConfig {
            theme: self.theme.clone(),
            encoding: self.encoding.value.clone(),
            port: if port.is_empty() { 23 } else { port.parse()? },
            username: self.user.read(cx).value().trim().to_owned(),
        }))
    }
}

impl HostsPage {
    pub(super) fn enable_telnet(&mut self, enabled: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let telnet = &mut editor.telnet;
        telnet.enabled = enabled;
        telnet.expanded = enabled;
        if !enabled {
            telnet.theme = None;
            telnet.encoding.reset();
            telnet.revealed = false;
            for input in [&telnet.port, &telnet.user, &telnet.password] {
                input.update(cx, |i, cx| i.set_value("", w, cx));
            }
            telnet
                .password
                .update(cx, |i, cx| i.set_masked(true, w, cx));
            // A remove followed by an add in an unsaved draft must also clear the secret.
            telnet.password_changed = true;
        }
        if editor.id.is_some() && !editor.address_missing(cx) {
            self.error = self.persist(cx).err().map(|e| e.to_string());
        }
        cx.notify();
    }
}

impl Editor {
    pub(super) fn telnet_section(&self, cx: &mut Context<HostsPage>) -> AnyElement {
        if !self.telnet.enabled {
            return row()
                .id("add-telnet")
                .debug_selector(|| "add-telnet".into())
                .w_full()
                .h(px(36.))
                .flex_shrink_0()
                .justify_center()
                .gap_2()
                .rounded_lg()
                .bg(rgb(palette().surface))
                .text_size(px(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .hover(|s| s.bg(rgb(palette().hover)))
                .child(icon("plus-circle", 16., palette().ink))
                .child("Add Telnet")
                .on_click(cx.listener(|s, _, w, cx| s.enable_telnet(true, w, cx)))
                .into_any_element();
        }
        let page = cx.weak_entity();
        section()
            .id("telnet-section")
            .debug_selector(|| "telnet-section".into())
            .group("telnet")
            .when(!self.telnet.expanded, |s| s.pb(px(10.)))
            .child(
                row()
                    .gap_2()
                    .child(heading("Telnet on"))
                    .child(
                        div()
                            .id("telnet-port")
                            .debug_selector(|| "telnet-port".into())
                            .w(px(78.))
                            .child(Input::new(&self.telnet.port)),
                    )
                    .child("port")
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("telnet-menu")
                            .debug_selector(|| "telnet-menu".into())
                            .opacity(0.)
                            .group_hover("telnet", |s| s.opacity(1.))
                            .child(
                                Button::new("telnet-protocol-menu")
                                    .ghost()
                                    .label("•••")
                                    .dropdown_menu_with_anchor(
                                        Corner::TopRight,
                                        move |menu, _, _| {
                                            let page = page.clone();
                                            menu.item(
                                                PopupMenuItem::new("Remove Protocol").on_click(
                                                    move |_, w, cx| {
                                                        let _ = page.update(cx, |s, cx| {
                                                            s.enable_telnet(false, w, cx)
                                                        });
                                                    },
                                                ),
                                            )
                                        },
                                    ),
                            ),
                    ),
            )
            .child(self.login_fields(true, cx))
            .child(
                crate::ui::col()
                    .border_t_1()
                    .border_color(rgb(palette().line))
                    .pt_2()
                    .gap_2()
                    .when(
                        self.telnet.expanded
                            || self.telnet.encoding.value != TelnetConfig::DEFAULT_ENCODING,
                        |s| s.child(self.telnet.encoding.render(cx)),
                    )
                    .when(self.telnet.expanded || self.telnet.theme.is_some(), |s| {
                        s.child(self.theme_row(ThemeProtocol::Telnet, cx))
                    })
                    .when(!self.telnet.expanded, |s| {
                        s.child(
                            action("telnet-more", "Show more")
                                .px_0()
                                .gap_1()
                                .text_size(px(12.))
                                .font_weight(FontWeight::NORMAL)
                                .text_color(rgb(palette().muted))
                                .child(icon("chevron-down", 13., palette().muted))
                                .on_click(cx.listener(|p, _, _, cx| {
                                    if let Some(e) = &mut p.editor {
                                        e.telnet.expanded = true;
                                        cx.notify();
                                    }
                                })),
                        )
                    }),
            )
            .into_any_element()
    }
}
