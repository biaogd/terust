use super::{HostsPage, editor::field, style::*};
use crate::theme::palette;
use crate::{
    icons::icon,
    ui::{col, row},
};
use gpui::{prelude::*, *};
use gpui_component::input::{InputEvent, InputState};
use terust_model::TelnetConfig;

const DEFAULT: &str = TelnetConfig::DEFAULT_ENCODING;
const ENCODINGS: &[&str] = &[
    DEFAULT,
    "Big5",
    "Big5-HKSCS",
    "CP437",
    "CP737",
    "CP775",
    "CP808",
    "CP850",
    "CP852",
    "CP855",
    "CP856",
    "CP857",
    "CP858",
    "CP860",
    "CP861",
    "CP862",
    "CP863",
    "CP864",
    "CP865",
    "CP866",
    "CP869",
    "CP922",
    "CP936",
    "CP949",
    "CP950",
    "CP1046",
    "CP1124",
    "CP1125",
    "CP1129",
    "CP1133",
    "CP1161",
    "CP1162",
    "CP1163",
    "EUC-CN",
    "EUC-JP",
    "EUC-KR",
    "GB18030",
    "GBK",
    "ISO-646CN",
    "ISO-646JP",
    "ISO-8859-1",
    "ISO-8859-2",
    "ISO-8859-3",
    "ISO-8859-4",
    "ISO-8859-5",
    "ISO-8859-6",
    "ISO-8859-7",
    "ISO-8859-8",
    "ISO-8859-9",
    "ISO-8859-10",
    "ISO-8859-11",
    "ISO-8859-13",
    "ISO-8859-14",
    "ISO-8859-15",
    "ISO-8859-16",
    "KOI8-R",
    "KOI8-RU",
    "KOI8-T",
    "KOI8-U",
    "PT154",
    "RK1048",
    "Shift_JIS",
    "TIS-620",
    "windows-1250",
    "windows-1251",
    "windows-1252",
    "windows-1253",
    "windows-1254",
    "windows-1255",
    "windows-1256",
    "windows-1257",
    "windows-1258",
    "windows-874",
];

#[cfg(all(test, target_os = "macos"))]
mod tests {
    #[test]
    fn p1_macos_terminal_encodings() {
        for name in super::ENCODINGS {
            let codec = terust_session::codec::Charset::new(name).unwrap();
            let bytes = b"\x1b[0mHello\r\n";
            assert_eq!(codec.encode(bytes.to_vec()).unwrap(), bytes, "{name}");
            assert_eq!(
                codec.decoder().decode(bytes, true).unwrap(),
                bytes,
                "{name}"
            );
        }
    }
}

pub(super) struct EncodingPicker {
    ssh: bool,
    pub value: String,
    query: Entity<InputState>,
    open: bool,
    highlighted: usize,
    scroll: ScrollHandle,
}

impl EncodingPicker {
    pub fn new(
        value: Option<&str>,
        ssh: bool,
        w: &mut Window,
        cx: &mut Context<HostsPage>,
    ) -> Self {
        let query = field("", DEFAULT, w, cx);
        cx.subscribe_in(&query, w, move |page, input, event, _, cx| {
            let Some(editor) = &mut page.editor else {
                return;
            };
            let picker = editor.encoding(ssh);
            if picker.query != *input {
                return;
            }
            match event {
                InputEvent::Change => {
                    picker.highlighted = 0;
                    picker.scroll.scroll_to_item(0);
                }
                InputEvent::Blur => picker.open = false,
                _ => return,
            }
            cx.notify();
        })
        .detach();
        Self {
            ssh,
            value: value.unwrap_or(DEFAULT).to_owned(),
            query,
            open: false,
            highlighted: 0,
            scroll: ScrollHandle::new(),
        }
    }

    pub fn reset(&mut self) {
        self.value = DEFAULT.into();
        self.open = false;
    }

    fn choices(&self, cx: &App) -> Vec<&'static str> {
        let query = self.query.read(cx).value().to_ascii_lowercase();
        ENCODINGS
            .iter()
            .copied()
            .filter(|item| item.to_ascii_lowercase().contains(&query))
            .collect()
    }

    pub fn render(&self, cx: &mut Context<HostsPage>) -> Stateful<Div> {
        let ssh = self.ssh;
        let field = row()
            .id(if ssh {
                "ssh-encoding"
            } else {
                "telnet-encoding"
            })
            .debug_selector(move || {
                if ssh {
                    "UTF-8".into()
                } else {
                    "telnet-encoding".into()
                }
            })
            .relative()
            .w_full()
            .h(px(36.))
            .px_2()
            .gap_1()
            .rounded_lg()
            .border_1()
            .border_color(rgb(if self.open { BLUE } else { palette().edge }))
            .child(icon("encoding", 14., palette().muted));
        if !self.open {
            return field
                .cursor_pointer()
                .text_color(rgb(if self.value == DEFAULT {
                    palette().muted
                } else {
                    palette().ink
                }))
                .child(self.value.clone())
                .focusable()
                .tab_stop(true)
                .on_click(cx.listener(move |page, _, w, cx| page.open_encoding(ssh, w, cx)))
                .on_key_down(cx.listener(move |page, event: &KeyDownEvent, w, cx| {
                    if matches!(event.keystroke.key.as_str(), "enter" | "space" | "down") {
                        cx.stop_propagation();
                        page.open_encoding(ssh, w, cx);
                    }
                }));
        }
        let options = self.choices(cx);
        let menu = col()
            .id("encoding-options")
            .track_scroll(&self.scroll)
            .w_full()
            .max_h(px(200.))
            .overflow_y_scroll()
            .occlude()
            .p_1()
            .bg(rgb(palette().surface))
            .rounded_lg()
            .border_1()
            .border_color(rgb(palette().edge))
            .children(options.iter().enumerate().map(|(i, &name)| {
                row()
                    .id(name)
                    .debug_selector(move || format!("encoding-{name}"))
                    .w_full()
                    .h(px(40.))
                    .flex_shrink_0()
                    .px_2()
                    .rounded_md()
                    .cursor_pointer()
                    .when(i == self.highlighted, |s| s.bg(rgb(palette().hover)))
                    .hover(|s| s.bg(rgb(palette().hover)))
                    .child(name)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |page, _, w, cx| {
                            w.prevent_default();
                            cx.stop_propagation();
                            page.select_encoding(ssh, name, w, cx);
                        }),
                    )
            }));
        field
            .child(
                details_input(&self.query)
                    .appearance(false)
                    .flex_1()
                    .min_w_0(),
            )
            .when(self.value != DEFAULT, |s| {
                s.child(action("clear-encoding", "×").on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |page, _, w, cx| {
                        w.prevent_default();
                        cx.stop_propagation();
                        page.select_encoding(ssh, DEFAULT, w, cx);
                    }),
                ))
            })
            .when(!options.is_empty(), |s| {
                s.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom(px(35.))
                        .child(deferred(menu).with_priority(1)),
                )
            })
            .capture_key_down(cx.listener(move |page, event: &KeyDownEvent, w, cx| {
                let Some(editor) = &mut page.editor else {
                    return;
                };
                let focus = editor.focus.clone();
                let picker = editor.encoding(ssh);
                let options = picker.choices(cx);
                match event.keystroke.key.as_str() {
                    "up" => picker.highlighted = picker.highlighted.saturating_sub(1),
                    "down" => {
                        picker.highlighted =
                            (picker.highlighted + 1).min(options.len().saturating_sub(1))
                    }
                    "escape" => {
                        picker.open = false;
                        focus.focus(w);
                    }
                    "enter" => {
                        if let Some(&name) = options.get(picker.highlighted) {
                            page.select_encoding(ssh, name, w, cx);
                            cx.stop_propagation();
                            return;
                        }
                    }
                    _ => return,
                }
                picker.scroll.scroll_to_item(picker.highlighted);
                cx.notify();
                cx.stop_propagation();
            }))
    }
}

impl super::Editor {
    fn encoding(&mut self, ssh: bool) -> &mut EncodingPicker {
        if ssh {
            &mut self.ssh_encoding
        } else {
            &mut self.telnet.encoding
        }
    }
}

impl HostsPage {
    fn open_encoding(&mut self, ssh: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let picker = editor.encoding(ssh);
        picker.open = true;
        let custom = picker.value != DEFAULT;
        picker.query.update(cx, |input, cx| {
            input.set_placeholder(picker.value.clone(), w, cx);
            input.set_value(
                if custom {
                    picker.value.clone()
                } else {
                    String::new()
                },
                w,
                cx,
            );
            input.focus_handle(cx).focus(w);
            if custom {
                let focus = input.focus_handle(cx);
                w.on_next_frame(move |w, cx| {
                    if focus.is_focused(w) {
                        w.dispatch_action(Box::new(gpui_component::input::SelectAll), cx);
                    }
                });
            }
        });
        picker.highlighted = 0;
        picker.scroll.scroll_to_item(0);
        cx.notify();
    }

    fn select_encoding(&mut self, ssh: bool, name: &str, w: &mut Window, cx: &mut Context<Self>) {
        if let Err(e) = terust_session::codec::Charset::new(name) {
            return self.report_error(e.to_string(), cx);
        }
        let Some(editor) = &mut self.editor else {
            return;
        };
        let picker = editor.encoding(ssh);
        picker.value = name.into();
        picker.open = false;
        if ssh {
            editor.options.encoding = (name != DEFAULT).then(|| name.to_string());
            editor.options_changed = true;
        }
        editor.focus.focus(w);
        if editor.id.is_some() && !editor.address_missing(cx) {
            self.error = self.persist(cx).err().map(|e| e.to_string());
        }
        cx.notify();
    }
}
