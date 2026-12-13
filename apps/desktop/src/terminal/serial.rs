use super::{SessionAction, SessionKind, State, Terminal};
use crate::theme::palette;
use crate::{icons::icon, ui::*};
use gpui::{prelude::*, *};
use gpui_component::{
    Disableable,
    button::{Button, ButtonVariants},
    menu::{DropdownMenu, PopupMenuItem},
};
use terust_pty::serial::{self, CharSize, Config, Flow, Parity, StopBits};
use terust_session::Backend;

pub(super) struct Form {
    config: Config,
    advanced: bool,
    pub(super) connecting: bool,
    backend: Backend,
}

const BLUE: u32 = 0x2688f4;

impl Terminal {
    pub(crate) fn new_serial(w: &mut Window, cx: &mut Context<Self>) -> Self {
        let (session, backend) = terust_session::channel();
        let mut t = Self::new(session, "Serial".into(), SessionKind::Serial, w, cx);
        t.serial = Some(Form {
            config: Config::default(),
            advanced: false,
            connecting: false,
            backend,
        });
        t
    }

    fn connect_serial(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &mut self.serial else {
            return;
        };
        if form.connecting
            || form.config.port.as_os_str().is_empty()
            || matches!(self.state, State::Active)
        {
            return;
        }
        form.connecting = true;
        self.activity.host = form.config.port.to_string_lossy().into_owned();
        self.state = State::Connecting;
        // Never replay input queued for a disconnected device on a new connection.
        while form.backend.commands.try_recv().is_ok() {}
        serial::connect(
            form.config.clone(),
            Backend {
                commands: form.backend.commands.clone(),
                events: form.backend.events.clone(),
            },
        );
        self.focus.focus(w);
        cx.notify();
    }

    pub(super) fn serial_panel(&self, form: &Form, cx: &Context<Self>) -> Div {
        let cfg = &form.config;
        let ready = !cfg.port.as_os_str().is_empty() && !form.connecting;
        let port = select(
            "Serial Port",
            cfg.port.to_string_lossy().to_string(),
            form.connecting,
            || {
                Ok(serial::ports()?
                    .into_iter()
                    .map(|path| (path.to_string_lossy().to_string(), path))
                    .collect())
            },
            |c, path| c.port = path,
            cx,
        );
        let baud = select(
            "Baud rate",
            cfg.baud.to_string(),
            form.connecting,
            || {
                Ok([
                    300, 600, 1200, 2400, 4800, 9600, 14400, 19200, 28800, 38400, 57600, 76800,
                    115200, 230400, 460800, 921600,
                ]
                .into_iter()
                .map(|v| (v.to_string(), v))
                .collect())
            },
            |c, v| c.baud = v,
            cx,
        );
        let advanced = col()
            .bg(rgb(palette().surface))
            .rounded_lg()
            .child(
                row()
                    .id("serial-advanced")
                    .debug_selector(|| "serial-advanced".into())
                    .h(px(37.))
                    .px_3()
                    .justify_between()
                    .cursor_pointer()
                    .child(div().font_weight(FontWeight::BOLD).child("Advanced"))
                    .child(if form.advanced { "⌄" } else { "›" })
                    .on_click(cx.listener(|t, _, _, cx| {
                        if let Some(form) = &mut t.serial {
                            form.advanced = !form.advanced;
                            cx.notify();
                        }
                    })),
            )
            .when(form.advanced, |panel| {
                panel.child(
                    col()
                        .px_3()
                        .pb_3()
                        .gap_3()
                        .child(select(
                            "Charset",
                            cfg.charset.into(),
                            form.connecting,
                            || {
                                Ok([
                                    "UTF-8",
                                    "GBK",
                                    "GB18030",
                                    "Big5",
                                    "Shift_JIS",
                                    "EUC-JP",
                                    "EUC-KR",
                                    "windows-1251",
                                    "windows-1252",
                                    "KOI8-R",
                                ]
                                .into_iter()
                                .map(|s| (s.into(), s))
                                .collect())
                            },
                            |c, v| c.charset = v,
                            cx,
                        ))
                        .child(segments(
                            "Data bits",
                            cfg.bits,
                            &[
                                ("8", CharSize::Bits8),
                                ("7", CharSize::Bits7),
                                ("6", CharSize::Bits6),
                                ("5", CharSize::Bits5),
                            ],
                            |c, v| c.bits = v,
                            cx,
                        ))
                        .child(segments(
                            "Stop bits",
                            cfg.stop,
                            &[("1", StopBits::One), ("2", StopBits::Two)],
                            |c, v| c.stop = v,
                            cx,
                        ))
                        .child(segments(
                            "Flow Control",
                            cfg.flow,
                            &[
                                ("None", Flow::None),
                                ("RTS/CTS", Flow::RtsCts),
                                ("DSR/DTR", Flow::DsrDtr),
                                ("XON/XOFF", Flow::XonXoff),
                            ],
                            |c, v| c.flow = v,
                            cx,
                        ))
                        .child(segments(
                            "Parity",
                            cfg.parity,
                            &[
                                ("No", Parity::None),
                                ("Odd", Parity::Odd),
                                ("Even", Parity::Even),
                            ],
                            |c, v| c.parity = v,
                            cx,
                        )),
                )
            });
        col()
            .size_full()
            .items_center()
            .bg(rgb(palette().canvas))
            .text_color(rgb(palette().ink))
            .track_focus(&self.focus)
            .child(
                col()
                    .id("serial-form")
                    .debug_selector(|| "serial-form".into())
                    .overflow_y_scroll()
                    .size_full()
                    .items_center()
                    .child(
                        col()
                            .w(px(396.))
                            .max_w_full()
                            .flex_none()
                            .pt(px(92.))
                            .pb_6()
                            .gap_4()
                            .child(
                                row()
                                    .px_2()
                                    .gap_3()
                                    .child(
                                        row()
                                            .size(px(40.))
                                            .justify_center()
                                            .bg(rgb(0x3d4155))
                                            .rounded_lg()
                                            .child(icon("serial", 22., 0xffffff)),
                                    )
                                    .child("Serial"),
                            )
                            .child(
                                row()
                                    .px_2()
                                    .pt(px(11.))
                                    .pb(px(23.))
                                    .child(
                                        row()
                                            .size(px(24.))
                                            .bg(rgb(BLUE))
                                            .rounded_full()
                                            .justify_center()
                                            .child(icon("plug", 15., 0xffffff)),
                                    )
                                    .child(div().flex_1().h(px(4.)).bg(rgb(0x585c71)))
                                    .child(
                                        row()
                                            .size(px(24.))
                                            .bg(rgb(0x585c71))
                                            .rounded_full()
                                            .justify_center()
                                            .child(icon("terminal", 15., 0xffffff)),
                                    ),
                            )
                            .child(port)
                            .child(baud)
                            .child(advanced)
                            .when(matches!(self.state, State::Closed(_)), |p| {
                                p.child(div().text_color(rgb(palette().error)).child(self.status()))
                            })
                            .child(
                                row()
                                    .justify_between()
                                    .mt_3()
                                    .child(
                                        self.light_button("serial-close", "Close", false)
                                            .h(px(36.))
                                            .px_4()
                                            .rounded_lg()
                                            .on_click(cx.listener(|_, _, _, cx| {
                                                cx.emit(SessionAction::Close)
                                            })),
                                    )
                                    .child(
                                        self.light_button(
                                            "serial-connect",
                                            if form.connecting {
                                                "Connecting…"
                                            } else {
                                                "Connect"
                                            },
                                            ready,
                                        )
                                        .h(px(36.))
                                        .px_4()
                                        .rounded_lg()
                                        .when(!ready, |b| b.opacity(0.35).cursor_default())
                                        .when(ready, |b| {
                                            b.on_click(
                                                cx.listener(|t, _, w, cx| t.connect_serial(w, cx)),
                                            )
                                        }),
                                    ),
                            ),
                    ),
            )
    }
}

fn select<T: Clone + 'static>(
    label: &'static str,
    value: String,
    disabled: bool,
    options: impl Fn() -> std::io::Result<Vec<(String, T)>> + 'static,
    apply: fn(&mut Config, T),
    cx: &Context<Terminal>,
) -> Div {
    let view = cx.weak_entity();
    let empty = value.is_empty();
    let title = if empty {
        label.to_string()
    } else {
        value.clone()
    };
    let inset = label == "Charset";
    col()
        .relative()
        .when(!empty, |c| c.mt_1())
        .child(
            Button::new(label)
                .ghost()
                .disabled(disabled)
                .w_full()
                .h(px(36.))
                .border_1()
                .border_color(rgb(palette().edge))
                .rounded_lg()
                .child(
                    row()
                        .w(px(if inset { 344. } else { 370. }))
                        .text_size(px(14.))
                        .justify_between()
                        .text_color(rgb(if empty {
                            palette().placeholder
                        } else {
                            palette().ink
                        }))
                        .child(div().flex_1().truncate().child(title))
                        .child(icon("chevron-down", 14., palette().muted)),
                )
                .dropdown_menu(move |menu, _, _| {
                    let mut menu = menu.min_w(px(320.)).max_h(px(220.)).scrollable(true);
                    match options() {
                        Ok(items) if items.is_empty() => menu.label("No serial ports available"),
                        Err(err) => menu.label(err.to_string()),
                        Ok(items) => {
                            for (name, v) in items {
                                let target = view.clone();
                                let checked = value == name;
                                menu =
                                    menu.item(PopupMenuItem::new(name).checked(checked).on_click(
                                        move |_, w, cx| {
                                            let _ = target.update(cx, |t, cx| {
                                                if let Some(form) = &mut t.serial
                                                    && !form.connecting
                                                {
                                                    apply(&mut form.config, v.clone());
                                                    t.focus.focus(w);
                                                    cx.notify();
                                                }
                                            });
                                        },
                                    ));
                            }
                            menu
                        }
                    }
                }),
        )
        .when(!empty, |c| {
            c.child(
                div()
                    .absolute()
                    .top(px(-7.))
                    .left(px(8.))
                    .px(px(3.))
                    .bg(rgb(if inset {
                        palette().surface
                    } else {
                        palette().canvas
                    }))
                    .text_size(px(11.))
                    .text_color(rgb(palette().muted))
                    .child(label),
            )
        })
}

fn segments<T: Copy + PartialEq + 'static>(
    label: &'static str,
    value: T,
    items: &[(&'static str, T)],
    apply: fn(&mut Config, T),
    cx: &Context<Terminal>,
) -> Div {
    let mut track = row()
        .h(px(26.))
        .rounded_md()
        .bg(rgb(palette().canvas))
        .border_1()
        .border_color(rgb(palette().edge));
    for (i, &(name, v)) in items.iter().enumerate() {
        track = track.child(
            row()
                .id((label, i))
                .flex_1()
                .h_full()
                .justify_center()
                .rounded_md()
                .cursor_pointer()
                .text_color(rgb(palette().muted))
                .when(v == value, |s| s.bg(rgb(BLUE)).text_color(rgb(0xffffff)))
                .child(name)
                .on_click(cx.listener(move |t, _, _, cx| {
                    if let Some(form) = &mut t.serial
                        && !form.connecting
                    {
                        apply(&mut form.config, v);
                        cx.notify();
                    }
                })),
        );
    }
    col().gap_1().text_size(px(13.)).child(label).child(track)
}
