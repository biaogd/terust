use super::{FileBrowser, pane};
use crate::icons::icon;
use crate::theme::palette;
use gpui::{prelude::*, *};
use gpui_component::{
    Disableable, Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputState},
    menu::{DropdownMenu, PopupMenuItem},
};

#[derive(Clone, Copy)]
pub(super) enum Direction {
    Back,
    Forward,
}

pub(super) struct History<P> {
    paths: Vec<P>,
    cursor: usize,
}

impl<P: PartialEq> History<P> {
    pub(super) fn new() -> Self {
        Self {
            paths: Vec::new(),
            cursor: 0,
        }
    }

    fn index(&self, direction: Direction) -> Option<usize> {
        match direction {
            Direction::Back => self.cursor.checked_sub(1),
            Direction::Forward => Some(self.cursor + 1).filter(|&index| index < self.paths.len()),
        }
    }

    pub(super) fn target(&self, direction: Direction) -> Option<&P> {
        self.index(direction)
            .and_then(|index| self.paths.get(index))
    }

    pub(super) fn commit(&mut self, path: P, direction: Option<Direction>) {
        if let Some(index) = direction.and_then(|direction| self.index(direction)) {
            self.paths[index] = path;
            self.cursor = index;
        } else if self.paths.get(self.cursor) != Some(&path) {
            self.paths.truncate(self.cursor + 1);
            self.paths.push(path);
            self.cursor = self.paths.len() - 1;
        }
    }
}

pub(super) enum Navigate {
    History(Direction),
    Directory(Vec<u8>),
    EditPath,
    SubmitPath,
    DismissPath,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::workspace) enum Side {
    Left,
    Right,
}

impl Side {
    pub(in crate::workspace) const ALL: [Self; 2] = [Self::Left, Self::Right];

    pub(super) fn index(self) -> usize {
        self as usize
    }

    pub(super) fn other(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }

    pub(super) fn id(self, action: &str) -> String {
        let side = match self {
            Self::Left => "left",
            Self::Right => "right",
        };
        format!("sftp-{side}-{action}")
    }
}

type NavigateTo = fn(&mut FileBrowser, Side, Navigate, &mut Window, &mut Context<FileBrowser>);

pub(super) fn editable_path(path: &[u8]) -> String {
    let mut path = String::from_utf8_lossy(path).into_owned();
    if !path.ends_with('/') {
        path.push('/');
    }
    path
}

pub(super) fn location<P: PartialEq>(
    side: Side,
    path: &[u8],
    history: &History<P>,
    input: Option<&Entity<InputState>>,
    busy: bool,
    navigate: NavigateTo,
    cx: &mut Context<FileBrowser>,
) -> Div {
    let history_button = |direction, label, glyph, id: String| {
        let selector = id.clone();
        div().debug_selector(move || selector.clone()).child(
            Button::new(SharedString::from(id))
                .ghost()
                .compact()
                .tooltip(label)
                .disabled(busy || history.target(direction).is_none())
                .child(icon(glyph, 13., palette().ink))
                .on_click(cx.listener(move |page, _, w, cx| {
                    navigate(page, side, Navigate::History(direction), w, cx);
                })),
        )
    };
    let bar = pane::navigation()
        .child(history_button(
            Direction::Back,
            "Back",
            "chevron-left",
            side.id("back"),
        ))
        .child(history_button(
            Direction::Forward,
            "Forward",
            "chevron-right",
            side.id("forward"),
        ));
    if let Some(input) = input {
        return bar.child(
            crate::ui::row()
                .flex_1()
                .min_w_0()
                .h(px(28.))
                .px_2()
                .rounded_md()
                .bg(rgb(palette().control))
                .border_1()
                .border_color(rgb(palette().edge))
                .on_mouse_down_out(cx.listener(move |page, _, w, cx| {
                    navigate(page, side, Navigate::DismissPath, w, cx);
                }))
                .capture_key_down(cx.listener(move |page, event: &KeyDownEvent, w, cx| {
                    if event.keystroke.key == "enter" {
                        cx.stop_propagation();
                        navigate(page, side, Navigate::SubmitPath, w, cx);
                    } else if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        navigate(page, side, Navigate::DismissPath, w, cx);
                    }
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(Input::new(input).appearance(false).bordered(false).small()),
                ),
        );
    }

    let components = path_components(path);
    let collapsed = if components.len() > 4 {
        components.len() - 3
    } else {
        1
    };
    let ancestors: Vec<_> = components[..collapsed]
        .iter()
        .map(|(label, path)| (String::from_utf8_lossy(label).into_owned(), path.to_vec()))
        .collect();
    let page = cx.weak_entity();
    let mut crumbs = crate::ui::row().gap_1().min_w_0().overflow_hidden().child(
        Button::new(SharedString::from(side.id("ancestors")))
            .ghost()
            .compact()
            .disabled(busy || path == b"/")
            .child(crumb_label(if path == b"/" { "/" } else { "…" }))
            .dropdown_menu(move |menu, _, _| {
                ancestors.iter().fold(menu, |menu, (label, path)| {
                    let page = page.clone();
                    let path = path.clone();
                    menu.item(PopupMenuItem::new(label.clone()).on_click(move |_, w, cx| {
                        let _ = page.update(cx, |page, cx| {
                            navigate(page, side, Navigate::Directory(path.clone()), w, cx);
                        });
                    }))
                })
            }),
    );
    let depth = components.len();
    for (index, (label, path)) in components.into_iter().enumerate().skip(collapsed) {
        let id = side.id(&format!("crumb-{}", depth - index - 1));
        let selector = id.clone();
        let destination = path.to_vec();
        crumbs = crumbs
            .child(icon("chevron-right", 10., palette().ink).flex_shrink_0())
            .child(
                div()
                    .id(SharedString::from(id))
                    .debug_selector(move || selector.clone())
                    .min_w_0()
                    .rounded_md()
                    .px_1p5()
                    .py_0p5()
                    .cursor_pointer()
                    .hover(|crumb| crumb.bg(rgb(palette().selected)))
                    .child(crumb_label(String::from_utf8_lossy(label).into_owned()))
                    .when(!busy, |crumb| {
                        crumb.on_click(cx.listener(move |page, _, w, cx| {
                            navigate(page, side, Navigate::Directory(destination.clone()), w, cx);
                        }))
                    }),
            );
    }
    let id = side.id("path");
    let selector = id.clone();
    bar.child(crumbs).child(
        crate::ui::row()
            .id(SharedString::from(id))
            .debug_selector(move || selector.clone())
            .flex_1()
            .min_w(px(28.))
            .h_full()
            .cursor_text()
            .when(!busy, |path| {
                path.on_click(cx.listener(move |page, _, w, cx| {
                    navigate(page, side, Navigate::EditPath, w, cx);
                }))
            }),
    )
}

fn crumb_label(label: impl Into<SharedString>) -> Div {
    crate::ui::row()
        .min_w_0()
        .gap_1p5()
        .text_size(px(13.))
        .text_color(rgb(palette().ink))
        .child(icon("folder", 16., pane::FILE_FOLDER).flex_shrink_0())
        .child(div().truncate().child(label.into()))
}

fn path_components(path: &[u8]) -> Vec<(&[u8], &[u8])> {
    let root = if path.get(1..3) == Some(b":/") {
        &path[..3]
    } else if path.starts_with(b"//") && !path.starts_with(b"///") {
        // Windows UNC paths navigate up to the share, never to the server.
        let end = path
            .iter()
            .enumerate()
            .filter(|(_, c)| **c == b'/')
            .nth(3)
            .map_or(path.len(), |(pos, _)| pos);
        &path[..end]
    } else {
        &b"/"[..]
    };
    let mut crumbs = vec![(root, root)];
    let mut start = root.len();
    for (end, &byte) in path.iter().enumerate().skip(start) {
        if byte == b'/' {
            if start < end {
                crumbs.push((&path[start..end], &path[..end]));
            }
            start = end + 1;
        }
    }
    if start < path.len() {
        crumbs.push((&path[start..], path));
    }
    crumbs
}

#[cfg(test)]
mod tests {
    use super::path_components;
    #[test]
    fn breadcrumbs_keep_drive_and_share_roots_intact() {
        let drive = path_components(b"D:/data/hosts");
        assert_eq!(drive[0].1, b"D:/");
        assert_eq!(drive[1].1, b"D:/data");
        let unc = path_components(b"//server/share/files");
        assert_eq!(unc[0].1, b"//server/share");
        assert_eq!(unc[1].0, b"files");
        assert_eq!(path_components(b"/home/user")[0].1, b"/");
    }
}
