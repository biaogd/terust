use super::*;
use crate::theme::palette;
use gpui_component::{
    Icon,
    button::{Button, ButtonVariants},
    menu::{DropdownMenu, PopupMenuItem},
};

const GREEN: u32 = 0x1cb776;

fn server(led: u32) -> Div {
    col()
        .w(px(38.))
        .items_center()
        .child(col().gap(px(1.)).children((0..4).map(|i| {
            div()
                .w(px(38.))
                .h(px(10.))
                .rounded(px(2.5))
                .bg(rgb(STEEL))
                .when(i == 0, |s| {
                    s.child(
                        div()
                            .mt(px(2.))
                            .ml(px(2.))
                            .w(px(10.))
                            .h(px(3.))
                            .rounded_full()
                            .bg(rgb(led)),
                    )
                })
        })))
        .child(
            div()
                .mt(px(1.))
                .w(px(4.))
                .h(px(4.))
                .rounded_t_md()
                .bg(rgb(STEEL)),
        )
        .child(div().w(px(30.)).h(px(4.)).rounded_full().bg(rgb(STEEL)))
}

fn firewall() -> Div {
    col()
        .relative()
        .w(px(36.))
        .h(px(65.))
        .gap(px(1.))
        .children((0..6).map(|i| {
            row().gap(px(2.)).children((0..2).map(move |j| {
                div()
                    .w(px(if (i + j) % 2 == 0 { 26. } else { 8. }))
                    .h(px(10.))
                    .rounded(px(3.))
                    .bg(rgb(0xf74e55))
            }))
        }))
        .child(div().absolute().left(px(6.)).top(px(20.)).child(icon(
            "forward-flame",
            24.,
            0xffffff,
        )))
        .child(div().absolute().left(px(9.)).top(px(25.)).child(icon(
            "forward-flame",
            18.,
            0xf04c0b,
        )))
        .child(div().absolute().left(px(13.)).top(px(33.)).child(icon(
            "forward-flame",
            10.,
            0xffc009,
        )))
}

fn diagram(kind: Kind) -> Div {
    let terminal = || {
        row()
            .size(px(46.))
            .rounded(px(10.))
            .justify_center()
            .bg(rgb(STEEL))
            .child(icon("forward-terminal", 35., 0xffffff))
    };
    let line = || div().w(px(36.)).h(px(3.)).rounded_full().bg(rgb(0xf36067));
    let link = |rail, path| {
        div()
            .relative()
            .size(px(48.))
            .child(div().absolute().child(icon(rail, 48., STEEL)))
            .child(div().absolute().child(icon(path, 48., GREEN)))
    };
    let remote = kind == Kind::Remote;
    col()
        .debug_selector(|| "forward-diagram".into())
        .flex_none()
        .w_full()
        .h(px(190.))
        .items_center()
        .justify_center()
        .child(
            col()
                .relative()
                .w(px(248.))
                .max_w_full()
                .h(px(150.))
                .child(
                    row()
                        .w_full()
                        .h(px(65.))
                        .justify_between()
                        .child(row().w(px(46.)).justify_center().child(if remote {
                            server(GREEN)
                        } else {
                            terminal()
                        }))
                        .child(if remote { div().w(px(36.)) } else { line() })
                        .child(firewall())
                        .child(if remote { line() } else { div().w(px(36.)) })
                        .child(
                            row().w(px(46.)).justify_center().child(match kind {
                                Kind::Remote => terminal(),
                                Kind::Local => server(GREEN),
                                Kind::Dynamic => row()
                                    .size(px(46.))
                                    .rounded_lg()
                                    .justify_center()
                                    .bg(rgb(STEEL))
                                    .child(icon("proxy", 29., 0xffffff)),
                            }),
                        ),
                )
                .child(
                    row()
                        .absolute()
                        .top(px(75.))
                        .w_full()
                        .justify_center()
                        .gap(px(56.))
                        .child(link("forward-rails", "forward-secure"))
                        .child(link("forward-dashes", "forward-direct")),
                )
                .child(
                    row()
                        .absolute()
                        .bottom_0()
                        .w_full()
                        .justify_center()
                        .child(server(BLUE)),
                ),
        )
}

impl ForwardingPage {
    fn types(&self, d: &Draft, cx: &Context<Self>) -> Div {
        row()
            .h(px(26.))
            .flex_none()
            .rounded_md()
            .border_1()
            .border_color(rgb(palette().separator))
            .bg(rgb(palette().segment))
            .text_color(rgb(palette().segment_text))
            .children(
                [Kind::Local, Kind::Remote, Kind::Dynamic]
                    .into_iter()
                    .map(|kind| {
                        let name = kind.name();
                        row()
                            .id(name)
                            .debug_selector(move || format!("forward-{name}"))
                            .justify_center()
                            .h_full()
                            .flex_1()
                            .text_size(px(14.))
                            .relative()
                            .when(
                                matches!(
                                    (d.kind, kind),
                                    (Kind::Local, Kind::Dynamic) | (Kind::Dynamic, Kind::Remote)
                                ),
                                |s| {
                                    s.child(
                                        div()
                                            .absolute()
                                            .left_0()
                                            .h(px(16.))
                                            .w(px(1.))
                                            .bg(rgb(palette().separator)),
                                    )
                                },
                            )
                            .cursor_pointer()
                            .rounded_md()
                            .child(name)
                            .when(kind == d.kind, |s| {
                                s.bg(rgb(BLUE)).text_color(rgb(0xffffff))
                            })
                            .on_click(cx.listener(move |p, _, _, cx| {
                                if let Some(d) = &mut p.draft
                                    && d.creating
                                    && d.kind != kind
                                {
                                    d.kind = kind;
                                    p.changed(cx);
                                }
                            }))
                    }),
            )
    }

    fn host_field(&self, d: &Draft, cx: &Context<Self>) -> Stateful<Div> {
        let wizard = d.step == Step::Host;
        let label = if d.kind == Kind::Remote {
            "Remote host *"
        } else {
            "Intermediate host *"
        };
        let base = row()
            .id("forward-host")
            .debug_selector(|| "forward-host".into())
            .h(px(36.))
            .w_full()
            .flex_none()
            .gap(px(10.));
        if let Some(host) = d.host
            && !wizard
        {
            return base
                .child(
                    div()
                        .relative()
                        .min_w_0()
                        .flex_1()
                        .h_full()
                        .child(
                            row()
                                .size_full()
                                .rounded(px(10.))
                                .border_1()
                                .border_dashed()
                                .border_color(rgb(palette().edge))
                                .px(px(9.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .line_clamp(1)
                                        .text_ellipsis()
                                        .child(self.host_label(host).to_owned()),
                                ),
                        )
                        .child(
                            div()
                                .absolute()
                                .top(px(-8.))
                                .left(px(6.))
                                .px_1()
                                .bg(rgb(palette().surface))
                                .text_size(px(11.))
                                .line_height(px(14.))
                                .text_color(rgb(palette().muted))
                                .child(label),
                        ),
                )
                .child(
                    action("forward-clear-host", "Remove Host")
                        .px_0()
                        .flex_none()
                        .text_color(rgb(palette().muted))
                        .on_click(cx.listener(|p, _, w, cx| p.set_host(None, w, cx))),
                );
        }
        if let Some(host) = d.host {
            return base
                .px_2()
                .rounded(px(10.))
                .border_1()
                .border_color(rgb(palette().edge))
                .child(icon("server", 16., palette().muted))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(self.host_label(host).to_owned()),
                )
                .child(
                    action("forward-clear-host", "")
                        .child(icon("close", 13., palette().muted))
                        .on_click(cx.listener(|p, _, w, cx| p.set_host(None, w, cx))),
                );
        }
        base.cursor_pointer()
            .when(wizard, |s| {
                s.track_focus(&self.next)
                    .rounded(px(10.))
                    .border_1()
                    .border_color(rgb(palette().edge))
                    .focus(|s| s.border_color(rgb(BLUE)))
                    .justify_center()
            })
            .when(!wizard, |s| {
                s.child(
                    row()
                        .debug_selector(|| "forward-host-placeholder".into())
                        .min_w_0()
                        .flex_1()
                        .h_full()
                        .border_1()
                        .border_dashed()
                        .rounded(px(10.))
                        .border_color(rgb(palette().edge))
                        .px(px(9.))
                        .text_color(rgb(palette().placeholder))
                        .child(div().truncate().child(label)),
                )
            })
            .child(
                div()
                    .debug_selector(|| "forward-host-link".into())
                    .flex_none()
                    .text_color(rgb(BLUE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(if wizard { "Select a host" } else { "Hosts" }),
            )
            .on_click(cx.listener(|p, _, w, cx| p.choose_host(w, cx)))
    }

    fn fields(&self, d: &Draft, w: &Window, cx: &Context<Self>) -> Div {
        let remote = d.kind == Kind::Remote;
        let mut card = col()
            .flex_none()
            .gap(px(10.))
            .rounded_xl()
            .p(px(15.))
            .bg(rgb(palette().surface));
        let field = |id, title, required, input, invalid| {
            outlined_field(
                id, title, required, input, false, false, invalid, 36., w, cx,
            )
        };
        let label = || {
            row()
                .w_full()
                .flex_none()
                .h(px(36.))
                .gap(px(10.))
                .child(view::badge(d.kind, 26., false))
                .child(
                    field("forward-label", "Label", false, &d.label, false)
                        .flex_1()
                        .min_w_0(),
                )
        };
        if d.step == Step::Type {
            let description = match d.kind {
                Kind::Local => {
                    "Local forwarding lets you access a remote server's listening port as though it were local."
                }
                Kind::Remote => {
                    "Open a port on the remote host and forward connections to a destination through this device."
                }
                Kind::Dynamic => {
                    "Use a local port as a SOCKS proxy to reach destinations through an SSH server."
                }
            };
            return card
                .child(heading("Select the port forwarding type:"))
                .child(self.types(d, cx))
                .child(diagram(d.kind))
                .child(div().text_color(rgb(palette().muted)).child(description));
        }
        if d.step == Step::Form {
            card = card
                .when(d.creating, |s| s.child(self.types(d, cx)))
                .child(diagram(d.kind))
                .child(label());
            if remote {
                card = card.child(self.host_field(d, cx))
            }
        }
        if matches!(d.step, Step::Port | Step::Form) {
            let bind = d.bind.read(cx).value();
            let invalid = !matches!(bind.trim(), "" | "localhost")
                && bind.trim().parse::<std::net::IpAddr>().is_err();
            card = card
                .when(d.step == Step::Port, |s| {
                    s.child(heading(if remote {
                        "Set the port and binding address:"
                    } else {
                        "Set the local port and binding address:"
                    }))
                })
                .child(field(
                    "forward-port",
                    if remote {
                        "Remote port number"
                    } else {
                        "Local port number"
                    },
                    true,
                    &d.port,
                    d.port.read(cx).value() == "0",
                ))
                .child(if d.step == Step::Port {
                    col()
                        .debug_selector(|| "forward-bind".into())
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(palette().muted))
                                .child("Bind address"),
                        )
                        .child(Input::new(&d.bind))
                        .into_any_element()
                } else {
                    field("forward-bind", "Bind address", false, &d.bind, invalid)
                        .into_any_element()
                })
                .when(invalid, |s| {
                    s.child(
                        div()
                            .text_xs()
                            .text_color(rgb(palette().error))
                            .child("Enter a bind IP address."),
                    )
                });
        }
        if d.step == Step::Host || (!remote && d.step == Step::Form) {
            card = card
                .when(d.step == Step::Host, |s| {
                    s.child(heading(if remote {
                        "Select the remote host:"
                    } else {
                        "Select the intermediate host:"
                    }))
                })
                .child(self.host_field(d, cx));
        }
        if d.kind != Kind::Dynamic && matches!(d.step, Step::Destination | Step::Form) {
            card = card
                .when(d.step == Step::Destination, |s| {
                    s.child(heading("Select the destination host:"))
                })
                .child(field(
                    "forward-destination",
                    "Destination address",
                    true,
                    &d.destination,
                    false,
                ))
                .child(field(
                    "forward-destination-port",
                    "Destination port number",
                    true,
                    &d.destination_port,
                    d.destination_port.read(cx).value() == "0",
                ));
        }
        if d.step == Step::Label {
            card = card.child(heading("Select the label:")).child(label())
        }
        card
    }

    pub(super) fn form(&self, d: &Draft, w: &Window, cx: &Context<Self>) -> Div {
        let page = cx.weak_entity();
        let wizard = d.step != Step::Form;
        let back = wizard && d.step != Step::Type;
        let title = if back {
            format!("{} Port Forwarding", d.kind.name())
        } else if !d.creating {
            "Edit Port Forwarding".into()
        } else {
            "New Port Forwarding".into()
        };
        let enabled = d.can_advance(cx);
        col()
            .w(px(DRAWER_WIDTH))
            .max_w(relative(0.48))
            .h_full()
            .flex_none()
            .bg(rgb(palette().canvas))
            .border_l_1()
            .border_color(rgb(palette().line))
            .child(
                row()
                    .h(px(56.))
                    .flex_none()
                    .pl(px(15.))
                    .pr_1()
                    .gap_1()
                    .bg(rgb(palette().surface))
                    .border_b_1()
                    .border_color(rgb(palette().line))
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .when(!wizard && d.dirty, |s| {
                        s.child(div().text_color(rgb(palette().muted)).child("..."))
                    })
                    .when(!wizard && d.creating && !d.dirty && d.id.is_some(), |s| {
                        s.child(
                            div()
                                .debug_selector(|| "forward-saved".into())
                                .text_size(px(17.))
                                .child("✓"),
                        )
                    })
                    .when(!wizard, |s| {
                        s.child(
                            div().debug_selector(|| "forward-more".into()).child(
                                Button::new("forward-more")
                                    .ghost()
                                    .icon(Icon::empty().path("more-horizontal"))
                                    .dropdown_menu_with_anchor(Corner::TopRight, {
                                        let id = d.id;
                                        move |menu, _, _| {
                                            if let Some(id) = id {
                                                return Self::menu(&page, id, false, true, menu);
                                            }
                                            menu.item(PopupMenuItem::new("Connect").disabled(true))
                                                .item(
                                                    PopupMenuItem::new("Duplicate").disabled(true),
                                                )
                                                .item(PopupMenuItem::new("Remove").disabled(true))
                                        }
                                    }),
                            ),
                        )
                    })
                    .child(
                        action("close-forward", "")
                            .child(icon("close-drawer", 22., palette().ink))
                            .on_click(cx.listener(|p, _, w, cx| {
                                p.finish(w, cx);
                            })),
                    ),
            )
            .child(
                col()
                    .id("forward-form")
                    .min_h_0()
                    .overflow_y_scroll()
                    .gap(px(15.))
                    .p(px(15.))
                    .pt(px(if d.dirty || d.id.is_some() { 15. } else { 9. }))
                    .when(back, |s| {
                        s.child(
                            action("forward-back", "‹ Back")
                                .text_color(rgb(BLUE))
                                .on_click(cx.listener(|p, _, w, cx| p.advance(true, w, cx))),
                        )
                    })
                    .child(
                        row()
                            .h(px(51.))
                            .flex_none()
                            .px(px(20.))
                            .rounded(px(10.))
                            .bg(rgb(palette().surface))
                            .gap(px(10.))
                            .child(icon("vault-solid", 16., palette().ink))
                            .child(div().flex_1().child("Personal"))
                            .child(
                                Button::new("forward-vault")
                                    .ghost()
                                    .icon(Icon::empty().path("chevron-down"))
                                    .dropdown_menu_with_anchor(Corner::TopRight, |menu, _, _| {
                                        menu.item(PopupMenuItem::new("Personal").checked(true))
                                    }),
                            ),
                    )
                    .child(self.fields(d, w, cx))
                    .when(!wizard && d.creating, |s| {
                        s.child(
                            col()
                                .mt(px(20.))
                                .flex_none()
                                .items_center()
                                .text_size(px(14.))
                                .line_height(px(18.))
                                .text_color(rgb(palette().muted))
                                .child("Need help configuring the port forwarding rule?")
                                .child(
                                    action("forward-wizard", "Open Port Forwarding Wizard")
                                        .font_weight(FontWeight::NORMAL)
                                        .h(px(18.))
                                        .text_color(rgb(BLUE))
                                        .on_click(
                                            cx.listener(|p, _, w, cx| p.step(Step::Type, w, cx)),
                                        ),
                                ),
                        )
                    })
                    .when(wizard && (d.step != Step::Host || d.host.is_some()), |s| {
                        s.child(
                            crate::ui::colored_button(
                                "forward-next",
                                if d.step == Step::Label {
                                    "Done"
                                } else {
                                    "Continue"
                                },
                                BLUE,
                                0xffffff,
                                0x207dce,
                            )
                            .track_focus(&self.next)
                            .h(px(38.))
                            .flex_none()
                            .rounded_lg()
                            .focus(|s| s.border_2().border_color(rgb(0x86c5ff)))
                            .when(!enabled, |s| s.opacity(0.45).cursor_default())
                            .when(enabled, |s| {
                                s.on_click(cx.listener(|p, _, w, cx| p.advance(false, w, cx)))
                            }),
                        )
                    })
                    .when(d.step == Step::Type, |s| {
                        s.child(
                            action("forward-skip", "Skip wizard")
                                .text_color(rgb(BLUE))
                                .justify_center()
                                .on_click(cx.listener(|p, _, w, cx| p.step(Step::Form, w, cx))),
                        )
                    }),
            )
    }
}
