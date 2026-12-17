use super::Terminal;
use gpui::*;
use std::ops::Range;
use terust_model::BackspaceMode;

impl Terminal {
    pub(super) fn wheel(&mut self, ev: &ScrollWheelEvent, _: &mut Window, cx: &mut Context<Self>) {
        let delta = match ev.delta {
            ScrollDelta::Pixels(p) => f32::from(p.y) / self.cell_height.max(8.),
            ScrollDelta::Lines(p) => p.y,
        };
        if delta == 0. {
            return;
        }
        if delta.signum() != self.scroll_remainder.signum() {
            self.scroll_remainder = 0.;
        }
        self.scroll_remainder += delta;
        let lines = self.scroll_remainder.trunc() as i32;
        if lines == 0 {
            return;
        }
        self.scroll_remainder -= lines as f32;
        let (column, row, _) = self.cell_at(ev.position);
        let modifiers = terust_terminal::Modifiers {
            shift: ev.modifiers.shift,
            alt: ev.modifiers.alt,
            control: ev.modifiers.control,
        };
        if self.is_active()
            && let Some(bytes) = self.screen.wheel_input(lines, column, row, modifiers)
        {
            self.write(bytes);
        } else {
            self.screen.scroll(lines);
        }
        cx.notify();
    }

    pub(crate) fn use_snippet(
        &mut self,
        script: &str,
        run: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        self.send_snippet(script, run, cx)?;
        self.take_focus(w, cx);
        Ok(())
    }

    pub(crate) fn send_snippet(
        &mut self,
        script: &str,
        run: bool,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        anyhow::ensure!(
            self.is_active(),
            "Connect the terminal before using a snippet."
        );
        anyhow::ensure!(
            run || self.screen.bracketed_paste() || !script.contains('\n'),
            "This terminal needs bracketed paste to insert multiple lines without executing them."
        );
        let script = if run {
            script.trim_end_matches('\n')
        } else {
            script
        };
        let mut input = self.screen.paste(script);
        if run {
            input.push(b'\r');
        }
        anyhow::ensure!(
            self.session
                .send(terust_session::Command::Write(input))
                .is_ok(),
            "Input was not sent. The terminal is busy or closed."
        );
        self.screen.follow_input();
        cx.notify();
        Ok(())
    }

    pub(super) fn paste_clipboard(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
            let data = self.screen.paste(&text);
            if !data.is_empty() {
                self.write(data);
                cx.notify();
            }
        }
    }

    pub(super) fn key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.focus.is_focused(window) || self.prompt.is_some() || !self.marked.is_empty() {
            return;
        }
        let key = &event.keystroke;
        let zoom = key.modifiers.secondary()
            && !key.modifiers.alt
            && matches!(key.key.as_str(), "=" | "+" | "-" | "0");
        let data = if zoom || (cfg!(target_os = "macos") && key.modifiers.platform) {
            match key.key.as_str() {
                "a" => {
                    self.screen.select_all();
                    Vec::new()
                }
                "c" => {
                    if let Some(s) = self.screen.selection() {
                        cx.write_to_clipboard(ClipboardItem::new_string(s));
                    }
                    Vec::new()
                }
                "v" => {
                    let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) else {
                        return;
                    };
                    self.screen.paste(&text)
                }
                "=" | "+" => {
                    self.adjust_font_size(1, cx);
                    Vec::new()
                }
                "-" => {
                    self.adjust_font_size(-1, cx);
                    Vec::new()
                }
                "0" => {
                    self.reset_font_size(cx);
                    Vec::new()
                }
                _ => return,
            }
        } else if key.modifiers.platform {
            return;
        } else if self.settings.option_is_meta
            && key.modifiers.alt
            && !key.modifiers.control
            && key.key.len() == 1
        {
            let ch = key.key.as_bytes()[0];
            if ch.is_ascii() {
                let ch = if key.modifiers.shift {
                    ch.to_ascii_uppercase()
                } else {
                    ch
                };
                vec![0x1b, ch]
            } else {
                return;
            }
        } else if key.key == "backspace" && self.backspace == BackspaceMode::CtrlH {
            vec![0x08]
        } else if let Some(bytes) = self.screen.key(
            &key.key,
            terust_terminal::Modifiers {
                control: key.modifiers.control,
                alt: key.modifiers.alt,
                shift: key.modifiers.shift,
            },
        ) {
            bytes
        } else {
            return;
        };
        if !data.is_empty() {
            self.write(data);
        }
        window.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
}

impl EntityInputHandler for Terminal {
    fn text_for_range(
        &mut self,
        r: Range<usize>,
        adj: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let chars: Vec<_> = self.marked.encode_utf16().collect();
        let range = r.start.min(chars.len())..r.end.min(chars.len());
        *adj = Some(range.clone());
        Some(String::from_utf16_lossy(&chars[range]))
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.marked_selection.clone(),
            reversed: false,
        })
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        (!self.marked.is_empty()).then(|| 0..self.marked.encode_utf16().count())
    }
    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked.clear();
        self.marked_selection = 0..0;
        cx.notify();
    }
    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.unmark_text(w, cx);
        self.write(text.as_bytes().to_vec());
        cx.notify();
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked = text.into();
        let end = text.encode_utf16().count();
        self.marked_selection = selected.unwrap_or(end..end);
        cx.notify();
    }
    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(self.cursor_bounds())
    }
    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}
