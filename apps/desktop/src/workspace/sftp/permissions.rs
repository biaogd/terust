use super::{FileBrowser, Operation, navigation::Side, pane};
use crate::theme::palette;
use crate::{
    icons::icon,
    ui::{col, row},
};
use gpui::{prelude::*, *};
use gpui_component::Sizable as _;
use gpui_component::input::{Input, InputEvent, InputState};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use terust_ssh::sftp::RemotePath;

fn set_local_permissions(path: PathBuf, mode: u32) -> std::io::Result<()> {
    #[cfg(unix)]
    return std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
    #[cfg(windows)]
    {
        let _ = (path, mode);
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

#[derive(Clone)]
pub(super) enum PermissionTarget {
    Local(PathBuf),
    Remote(RemotePath),
}

pub(super) struct PermissionsEditor {
    side: Side,
    targets: Vec<PermissionTarget>,
    title: String,
    mode: u32,
    octal: Entity<InputState>,
    focus: FocusHandle,
}

impl PermissionsEditor {
    pub(super) fn new(
        side: Side,
        targets: Vec<PermissionTarget>,
        title: String,
        initial_mode: u32,
        w: &mut Window,
        cx: &mut Context<FileBrowser>,
    ) -> Self {
        let mode = initial_mode & 0o777;
        let octal = cx.new(|cx| {
            let mut input = InputState::new(w, cx).placeholder("644");
            input.set_value(format!("{mode:03o}"), w, cx);
            input
        });
        cx.subscribe(&octal, |page, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change)
                && let Some(editor) = &mut page.permissions
            {
                let raw = input.read(cx).value();
                let trimmed = raw.trim();
                if (1..=4).contains(&trimmed.len())
                    && let Ok(parsed) = u32::from_str_radix(trimmed, 8)
                    && parsed <= 0o777
                {
                    editor.mode = parsed;
                    cx.notify();
                }
            }
        })
        .detach();
        let focus = cx.focus_handle();
        focus.focus(w);
        Self {
            side,
            targets,
            title,
            mode,
            octal,
            focus,
        }
    }

    pub(super) fn focus(&self, w: &mut Window) {
        self.focus.focus(w);
    }

    fn toggle_bit(&mut self, bit: u32, w: &mut Window, cx: &mut App) {
        self.mode ^= bit;
        let text = format!("{:03o}", self.mode);
        self.octal
            .update(cx, |input, cx| input.set_value(text, w, cx));
    }
}

impl FileBrowser {
    pub(super) fn open_permissions(
        &mut self,
        side: Side,
        targets: Vec<PermissionTarget>,
        title: String,
        initial_mode: u32,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if targets.is_empty() {
            return;
        }
        self.permissions = Some(PermissionsEditor::new(
            side,
            targets,
            title,
            initial_mode,
            w,
            cx,
        ));
        cx.notify();
    }

    fn dismiss_permissions(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.permissions = None;
        self.focus.focus(w);
        cx.notify();
    }

    fn apply_permissions(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.permissions.take() else {
            return;
        };
        let side = editor.side;
        let mode = editor.mode & 0o777;
        let mut local_paths = Vec::new();
        let mut remote_paths = Vec::new();
        for target in editor.targets {
            match target {
                PermissionTarget::Local(path) => local_paths.push(path),
                PermissionTarget::Remote(path) => remote_paths.push(path),
            }
        }
        self.focus.focus(w);
        if !remote_paths.is_empty() {
            self.run(side, Operation::Chmod(remote_paths, mode), w, cx);
        } else if !local_paths.is_empty() {
            let mut failed = None;
            for path in local_paths {
                if let Err(error) = set_local_permissions(path, mode) {
                    failed = Some(format!("Edit permissions: {error}"));
                    break;
                }
            }
            if let Some(error) = failed {
                self.local[side.index()].error = Some(error);
            } else if let Some(directory) = &self.local[side.index()].directory {
                self.open_local(side, directory.path.clone(), w, cx);
            }
        }
        cx.notify();
    }

    pub(super) fn permissions_modal(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let editor = self.permissions.as_ref()?;
        let mode = editor.mode;
        let symbolic = format_symbolic(mode);
        let rows = [
            ("Owner", 0o400, 0o200, 0o100),
            ("Group", 0o040, 0o020, 0o010),
            ("Others", 0o004, 0o002, 0o001),
        ];
        Some(
            div()
                .id("sftp-permissions-dialog")
                .debug_selector(|| "sftp-permissions-dialog".into())
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x202d494f))
                .track_focus(&editor.focus)
                .on_key_down(cx.listener(|page, event: &KeyDownEvent, w, cx| {
                    if event.keystroke.key == "escape" {
                        page.dismiss_permissions(w, cx);
                        cx.stop_propagation();
                    } else if event.keystroke.key == "enter" {
                        page.apply_permissions(w, cx);
                        cx.stop_propagation();
                    }
                }))
                .child(
                    col()
                        .w(px(420.))
                        .max_w_full()
                        .rounded(px(12.))
                        .overflow_hidden()
                        .shadow_lg()
                        .bg(rgb(palette().card))
                        .child(
                            row()
                                .h(px(52.))
                                .px_5()
                                .bg(rgb(0x22263a))
                                .child(
                                    div()
                                        .flex_1()
                                        .text_size(px(16.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(0xffffff))
                                        .child("Edit Permissions"),
                                )
                                .child(
                                    row()
                                        .id("sftp-permissions-close")
                                        .size(px(26.))
                                        .justify_center()
                                        .rounded_md()
                                        .cursor_pointer()
                                        .hover(|s| s.bg(rgba(0xffffff1a)))
                                        .child(icon("close", 13., 0xffffff))
                                        .on_click(cx.listener(|page, _, w, cx| {
                                            page.dismiss_permissions(w, cx)
                                        })),
                                ),
                        )
                        .child(
                            col()
                                .p_5()
                                .gap_4()
                                .child(
                                    row()
                                        .justify_between()
                                        .child(
                                            div()
                                                .min_w_0()
                                                .truncate()
                                                .text_size(px(13.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(rgb(palette().ink))
                                                .child(editor.title.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(12.))
                                                .text_color(rgb(palette().muted))
                                                .child(symbolic),
                                        ),
                                )
                                .child(
                                    col()
                                        .gap_2()
                                        .child(
                                            row()
                                                .text_size(px(11.5))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(rgb(palette().muted))
                                                .child(div().w(px(90.)).child("Scope"))
                                                .child(div().flex_1().text_center().child("Read"))
                                                .child(div().flex_1().text_center().child("Write"))
                                                .child(
                                                    div().flex_1().text_center().child("Execute"),
                                                ),
                                        )
                                        .children(rows.into_iter().map(|(label, r, w_bit, x)| {
                                            row()
                                                .h(px(34.))
                                                .px_2()
                                                .rounded_md()
                                                .bg(rgb(palette().hover))
                                                .child(
                                                    div()
                                                        .w(px(82.))
                                                        .text_size(px(13.))
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_color(rgb(palette().ink))
                                                        .child(label),
                                                )
                                                .child(perm_checkbox(
                                                    ("perm-r", r),
                                                    mode & r != 0,
                                                    r,
                                                    cx,
                                                ))
                                                .child(perm_checkbox(
                                                    ("perm-w", w_bit),
                                                    mode & w_bit != 0,
                                                    w_bit,
                                                    cx,
                                                ))
                                                .child(perm_checkbox(
                                                    ("perm-x", x),
                                                    mode & x != 0,
                                                    x,
                                                    cx,
                                                ))
                                        })),
                                )
                                .child(
                                    row()
                                        .gap_3()
                                        .child(
                                            div()
                                                .text_size(px(13.))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(palette().ink))
                                                .child("Octal"),
                                        )
                                        .child(
                                            div()
                                                .w(px(90.))
                                                .debug_selector(|| "sftp-permissions-octal".into())
                                                .child(Input::new(&editor.octal).small()),
                                        )
                                        .child(div().flex_1()),
                                )
                                .child(
                                    row()
                                        .gap_2()
                                        .justify_end()
                                        .child(
                                            pane::action_button(
                                                "sftp-permissions-cancel",
                                                "Cancel",
                                                palette().control,
                                                palette().ink,
                                                palette().selected,
                                            )
                                            .on_click(
                                                cx.listener(|page, _, w, cx| {
                                                    page.dismiss_permissions(w, cx)
                                                }),
                                            ),
                                        )
                                        .child(
                                            pane::action_button(
                                                "sftp-permissions-save",
                                                "Save",
                                                pane::PRIMARY,
                                                0xffffff,
                                                pane::PRIMARY_HOVER,
                                            )
                                            .on_click(
                                                cx.listener(|page, _, w, cx| {
                                                    page.apply_permissions(w, cx)
                                                }),
                                            ),
                                        ),
                                ),
                        ),
                ),
        )
    }
}

fn perm_checkbox(
    id: (&'static str, u32),
    checked: bool,
    bit: u32,
    cx: &mut Context<FileBrowser>,
) -> Div {
    div().flex_1().flex().justify_center().child(
        row()
            .id((id.0, id.1 as usize))
            .size(px(20.))
            .justify_center()
            .rounded(px(5.))
            .border_1()
            .border_color(rgb(if checked {
                pane::PRIMARY
            } else {
                palette().edge
            }))
            .bg(rgb(if checked {
                pane::PRIMARY
            } else {
                palette().card
            }))
            .cursor_pointer()
            .when(checked, |box_el| {
                box_el.child(icon("icons/check.svg", 12., 0xffffff))
            })
            .on_click(cx.listener(move |page, _, w, cx| {
                if let Some(editor) = &mut page.permissions {
                    editor.toggle_bit(bit, w, cx);
                    cx.notify();
                }
            })),
    )
}

fn format_symbolic(mode: u32) -> String {
    let mut out = String::with_capacity(9);
    for shift in [6, 3, 0] {
        out.push(if mode & (4 << shift) != 0 { 'r' } else { '-' });
        out.push(if mode & (2 << shift) != 0 { 'w' } else { '-' });
        out.push(if mode & (1 << shift) != 0 { 'x' } else { '-' });
    }
    out
}
