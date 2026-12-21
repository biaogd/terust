use super::*;
use crate::preferences::CommandNames;
use crate::theme::palette;

impl Terminal {
    pub(super) fn completion(&self, w: &Window, cx: &Context<Self>) -> Option<Stateful<Div>> {
        if !self.is_active()
            || !self.focus.is_focused(w)
            || !self.marked.is_empty()
            || !preferences::get(cx).autocomplete
            || matches!(self.kind, SessionKind::Serial | SessionKind::Telnet)
        {
            return None;
        }
        let prefix = self.screen.command_prefix()?;
        let local = matches!(self.kind, SessionKind::Local) && preferences::get(cx).history;
        let history = cx
            .try_global::<CommandNames>()
            .filter(|_| local)
            .into_iter()
            .flat_map(|h| h.0.iter().map(String::as_str));
        let command = history
            .chain([
                "alias", "awk", "bash", "cargo", "cat", "chmod", "clear", "curl", "date", "echo",
                "exit", "export", "find", "git", "grep", "head", "history", "less", "make",
                "mkdir", "node", "open", "printf", "pwd", "python3", "sort", "tail", "touch",
                "uname", "vim", "which", "zsh",
            ])
            .find(|name| name.len() > prefix.len() && name.starts_with(&prefix))?
            .to_owned();
        let suffix = command[prefix.len()..].to_owned();
        let (column, line) = self.screen.cursor();
        let x = (column - prefix.len()) as f32 * self.cell_width + 12.;
        let y = if line > 1 {
            line as f32 * self.cell_height - 28.
        } else {
            (line + 1) as f32 * self.cell_height + 1.
        };
        Some(
            row()
                .id("command-completion")
                .absolute()
                .left(px(x))
                .top(px(y))
                .h(px(26.))
                .px_2()
                .text_size(px(13.))
                .cursor_pointer()
                .rounded_md()
                .bg(rgb(palette().card))
                .text_color(rgb(palette().ink))
                .child(command)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |t, _, w, cx| {
                        if t.screen.command_prefix().as_deref() == Some(&prefix)
                            && preferences::get(cx).autocomplete
                        {
                            t.write(suffix.as_bytes().to_vec());
                            t.take_focus(w, cx);
                            cx.notify();
                        }
                        cx.stop_propagation();
                    }),
                ),
        )
    }
}
