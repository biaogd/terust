use super::{FileBrowser, navigation::Side};
use crate::theme::palette;
use crate::{
    icons::icon,
    ui::{col, row},
};
#[cfg(target_os = "macos")]
use core_foundation::{
    base::{CFComparisonResult, TCFType},
    string::{CFString, CFStringCompare, kCFCompareCaseInsensitive, kCFCompareNumerically},
};
use gpui::{prelude::*, *};
use gpui_component::{
    input::{Input, InputState},
    menu::PopupMenuItem,
};
use std::{cmp::Ordering, collections::BTreeSet, ffi::OsStr, path::Path};

pub(super) const ENDPOINT_BADGE: u32 = 0x164775;
pub(super) const PRIMARY: u32 = 0x2688f4;
pub(super) const PRIMARY_HOVER: u32 = 0x1b7ae4;
pub(super) const SELECTED: u32 = 0x1d88f5;
const SELECTED_HOVER: u32 = 0x1a7ee8;
pub(super) const FILE_FOLDER: u32 = 0x6dc3f7;
const FILE_FOLDER_SELECTED: u32 = 0x9bd9ff;
pub(super) const DANGER: u32 = 0xeb5d62;
pub(super) const DANGER_HOVER: u32 = 0xdd4d53;

pub(super) fn pane() -> Div {
    col().flex_1().min_w_0().min_h_0().bg(rgb(palette().files))
}

pub(super) fn toolbar(endpoint: impl IntoElement) -> Div {
    row()
        .h(px(46.))
        .flex_none()
        .gap_2()
        .px_4()
        .bg(rgb(palette().card))
        .child(endpoint)
        .child(div().flex_1().min_w_0())
}

pub(super) fn endpoint_button(
    side: Side,
    label: impl Into<SharedString>,
    glyph: &'static str,
    cx: &Context<FileBrowser>,
) -> Stateful<Div> {
    row()
        .id("endpoint")
        .debug_selector(move || side.id("endpoint"))
        .min_w_0()
        .max_w(relative(0.62))
        .h(px(34.))
        .gap_2p5()
        .px_1p5()
        .ml(px(-6.))
        .rounded_md()
        .cursor_pointer()
        .hover(|row| row.bg(rgb(palette().hover)))
        .child(
            row()
                .size(px(26.))
                .flex_none()
                .justify_center()
                .rounded(px(7.))
                .bg(rgb(ENDPOINT_BADGE))
                .child(icon(glyph, 15., 0xffffff)),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(13.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(palette().ink))
                .child(label.into()),
        )
        .on_click(cx.listener(move |page, _, w, cx| page.open_picker(side, w, cx)))
}

pub(super) fn navigation() -> Div {
    row()
        .h(px(38.))
        .flex_none()
        .gap_1p5()
        .px_4()
        .bg(rgb(palette().card))
        .border_b_1()
        .border_color(rgb(palette().line))
}

pub(super) fn filter(input: &Entity<InputState>) -> Div {
    row()
        .w(px(110.))
        .gap_1p5()
        .child(icon("search", 14., palette().ink).flex_shrink_0())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(13.))
                .child(Input::new(input).appearance(false).bordered(false)),
        )
}

pub(super) fn action_button(
    id: &'static str,
    label: &'static str,
    bg: u32,
    fg: u32,
    hover: u32,
) -> Stateful<Div> {
    row()
        .id(id)
        .debug_selector(|| id.to_owned())
        .h(px(34.))
        .px_4()
        .justify_center()
        .rounded(px(8.))
        .cursor_pointer()
        .bg(rgb(bg))
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(fg))
        .hover(move |s| s.bg(rgb(hover)))
        .child(label)
}

#[derive(Default, Clone)]
pub(super) struct Selection {
    items: BTreeSet<usize>,
    anchor: Option<usize>,
}

impl Selection {
    pub(super) fn clear(&mut self) {
        self.items.clear();
        self.anchor = None;
    }

    pub(super) fn contains(&self, index: usize) -> bool {
        self.items.contains(&index)
    }

    pub(super) fn single(&self) -> Option<usize> {
        (self.items.len() == 1)
            .then(|| self.items.iter().next().copied())
            .flatten()
    }

    pub(super) fn indices(&self) -> Vec<usize> {
        self.items.iter().copied().collect()
    }

    pub(super) fn select_only(&mut self, index: usize) {
        self.items.clear();
        self.items.insert(index);
        self.anchor = Some(index);
    }

    pub(super) fn toggle(&mut self, index: usize) {
        if !self.items.remove(&index) {
            self.items.insert(index);
        }
        self.anchor = Some(index);
    }

    pub(super) fn select_range(&mut self, visible: &[usize], index: usize) {
        let Some(target_pos) = visible.iter().position(|&item| item == index) else {
            self.select_only(index);
            return;
        };
        let anchor_pos = self
            .anchor
            .and_then(|anchor| visible.iter().position(|&item| item == anchor))
            .unwrap_or(target_pos);
        let (start, end) = if anchor_pos <= target_pos {
            (anchor_pos, target_pos)
        } else {
            (target_pos, anchor_pos)
        };
        self.items.clear();
        for &item in &visible[start..=end] {
            self.items.insert(item);
        }
        if self.anchor.is_none() {
            self.anchor = Some(index);
        }
    }

    pub(super) fn select_all(&mut self, visible: &[usize]) {
        self.items.clear();
        self.items.extend(visible.iter().copied());
        self.anchor = visible.first().copied();
    }

    pub(super) fn select_for_context_menu(&mut self, index: usize) {
        if !self.items.contains(&index) {
            self.select_only(index);
        }
    }

    pub(super) fn drag_indices(&self, dragged_index: usize) -> Vec<usize> {
        if self.items.contains(&dragged_index) {
            self.indices()
        } else {
            vec![dragged_index]
        }
    }

    pub(super) fn retain(&mut self, mut keep: impl FnMut(usize) -> bool) {
        self.items.retain(|&index| keep(index));
        if let Some(anchor) = self.anchor {
            if !self.items.contains(&anchor) {
                self.anchor = self.items.iter().next().copied();
            }
        }
    }

    pub(super) fn step(&mut self, visible: &[usize], delta: isize) -> Option<usize> {
        if visible.is_empty() {
            return None;
        }
        let next_pos = match self
            .anchor
            .and_then(|anchor| visible.iter().position(|&item| item == anchor))
        {
            Some(pos) => (pos as isize + delta).clamp(0, visible.len() as isize - 1) as usize,
            None => {
                if delta >= 0 {
                    0
                } else {
                    visible.len() - 1
                }
            }
        };
        let index = visible[next_pos];
        self.select_only(index);
        Some(next_pos)
    }
}

#[derive(Clone)]
pub(super) struct DraggedFiles {
    pub source_side: Side,
    pub indices: Vec<usize>,
    pub label: String,
    pub kind: FileKind,
}

impl Render for DraggedFiles {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let count = self.indices.len();
        row()
            .gap_2()
            .px_3()
            .h(px(36.))
            .max_w(px(260.))
            .rounded(px(8.))
            .bg(rgb(palette().card))
            .border_1()
            .border_color(rgb(PRIMARY))
            .shadow_md()
            .child(file_icon(self.kind, OsStr::new(&self.label), false))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(palette().ink))
                    .child(self.label.clone()),
            )
            .when(count > 1, |pill| {
                pill.child(
                    row()
                        .h(px(20.))
                        .min_w(px(20.))
                        .px_1p5()
                        .justify_center()
                        .rounded_full()
                        .bg(rgb(PRIMARY))
                        .text_size(px(11.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(0xffffff))
                        .child(count.to_string()),
                )
            })
    }
}

const MENU_DANGER: u32 = 0xf25e61;
const MENU_DANGER_DISABLED: u32 = 0xf25e6180;
const MENU_BORDER: u32 = 0x798c941a;
pub(super) const MENU_WIDTH: f32 = 218.;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MenuKind {
    Actions,
    Context,
}

type MenuCallback = Box<dyn Fn(&mut Window, &mut App)>;

pub(super) struct MenuEntry {
    selector: SharedString,
    label: SharedString,
    danger: bool,
    disabled: bool,
    on_click: Option<MenuCallback>,
}

impl MenuEntry {
    pub(super) fn new(
        selector: impl Into<SharedString>,
        label: impl Into<SharedString>,
        disabled: bool,
    ) -> Self {
        Self {
            selector: selector.into(),
            label: label.into(),
            danger: false,
            disabled,
            on_click: None,
        }
    }

    pub(super) fn danger(
        selector: impl Into<SharedString>,
        label: impl Into<SharedString>,
        disabled: bool,
    ) -> Self {
        Self {
            selector: selector.into(),
            label: label.into(),
            danger: true,
            disabled,
            on_click: None,
        }
    }

    pub(super) fn hidden_files(side: Side, shown: bool) -> Self {
        Self::new(
            side.id("hidden-files"),
            if shown {
                "Hide Hidden Files"
            } else {
                "Show Hidden Files"
            },
            false,
        )
    }

    pub(super) fn on_click(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(f));
        self
    }

    fn text_color(&self) -> Rgba {
        match (self.danger, self.disabled) {
            (true, true) => rgba(MENU_DANGER_DISABLED),
            (true, false) => rgb(MENU_DANGER),
            (false, true) => rgb(palette().disabled),
            (false, false) => rgb(palette().ink),
        }
    }

    pub(super) fn into_popup_item(self) -> PopupMenuItem {
        let disabled = self.disabled;
        let color = self.text_color();
        let selector = self.selector;
        let label = self.label;
        let item = PopupMenuItem::element(move |_, _| {
            let debug = selector.to_string();
            row()
                .id(selector.clone())
                .debug_selector(move || debug.clone())
                .h(px(40.))
                .px(px(10.))
                .text_size(px(14.))
                .line_height(px(21.))
                .font_weight(FontWeight(450.))
                .text_color(color)
                .child(label.clone())
        })
        .disabled(disabled);
        if let Some(callback) = self.on_click {
            item.on_click(move |_, w, cx| callback(w, cx))
        } else {
            item
        }
    }
}

pub(super) struct ContextMenuView {
    items: Vec<MenuEntry>,
    selected: Option<usize>,
    focus_handle: FocusHandle,
}

impl ContextMenuView {
    pub(super) fn new(items: Vec<MenuEntry>, cx: &mut Context<Self>) -> Self {
        Self {
            items,
            selected: None,
            focus_handle: cx.focus_handle(),
        }
    }

    fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let enabled: Vec<usize> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| (!item.disabled).then_some(index))
            .collect();
        if enabled.is_empty() {
            return;
        }
        let next = match self
            .selected
            .and_then(|current| enabled.iter().position(|&idx| idx == current))
        {
            Some(pos) => {
                let len = enabled.len() as isize;
                enabled[((pos as isize + delta).rem_euclid(len)) as usize]
            }
            None if delta < 0 => *enabled.last().unwrap(),
            None => enabled[0],
        };
        self.selected = Some(next);
        cx.notify();
    }

    fn activate(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.items.get(index) else {
            return;
        };
        if item.disabled {
            return;
        }
        if let Some(callback) = item.on_click.as_ref() {
            callback(w, cx);
        }
        cx.emit(DismissEvent);
    }
}

impl EventEmitter<DismissEvent> for ContextMenuView {}

impl Focusable for ContextMenuView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for ContextMenuView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        col()
            .id("sftp-context-menu-card")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|menu, event: &KeyDownEvent, w, cx| {
                match event.keystroke.key.as_str() {
                    "escape" => cx.emit(DismissEvent),
                    "down" => menu.step(1, cx),
                    "up" => menu.step(-1, cx),
                    "enter" => {
                        if let Some(index) = menu.selected {
                            menu.activate(index, w, cx);
                        }
                    }
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(DismissEvent)))
            .bg(rgb(palette().card))
            .rounded(px(10.))
            .border_1()
            .border_color(rgba(MENU_BORDER))
            .shadow(vec![BoxShadow {
                color: rgba(0x00000026).into(),
                offset: point(px(0.), px(15.)),
                blur_radius: px(30.),
                spread_radius: px(0.),
            }])
            .p(px(6.))
            .min_w(px(MENU_WIDTH))
            .max_w(px(250.))
            .children(self.items.iter().enumerate().map(|(index, item)| {
                let color = item.text_color();
                let debug = item.selector.to_string();
                let disabled = item.disabled;
                let selected = self.selected == Some(index);
                row()
                    .id(("sftp-context-item", index))
                    .debug_selector(move || debug.clone())
                    .h(px(40.))
                    .px(px(14.))
                    .rounded(px(8.))
                    .cursor_default()
                    .text_size(px(14.))
                    .line_height(px(21.))
                    .font_weight(FontWeight(450.))
                    .text_color(color)
                    .when(!disabled && selected, |el| el.bg(rgb(palette().hover)))
                    .when(!disabled, |el| {
                        el.hover(|s| s.bg(rgb(palette().hover)))
                            .on_hover(cx.listener(move |menu, hovered, _, cx| {
                                if *hovered {
                                    menu.selected = Some(index);
                                } else if menu.selected == Some(index) {
                                    menu.selected = None;
                                }
                                cx.notify();
                            }))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |menu, _, w, cx| {
                                cx.stop_propagation();
                                menu.activate(index, w, cx);
                            }))
                    })
                    .child(item.label.clone())
            }))
    }
}

pub(super) fn visible_name(name: &str, query: &str) -> bool {
    query.is_empty() || name.to_lowercase().contains(query)
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Column {
    #[default]
    Name,
    Modified,
    Size,
    Kind,
}

impl Column {
    fn title(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Modified => "Date Modified",
            Self::Size => "Size",
            Self::Kind => "Kind",
        }
    }

    fn cell(self) -> Div {
        let cell = div().min_w_0().px_3();
        match self {
            Self::Name => cell.flex_1().pl_4().pr_2(),
            Self::Modified => cell.w(px(156.)).flex_none(),
            Self::Size => cell.w(px(96.)).flex_none(),
            Self::Kind => cell.w(px(70.)).flex_none(),
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct SortOrder {
    sort: Column,
    descending: bool,
}

impl SortOrder {
    fn sort_by(&mut self, column: Column) {
        self.descending = self.sort == column && !self.descending;
        self.sort = column;
    }

    pub(super) fn rows<'a>(
        &self,
        entries: impl Iterator<Item = (&'a OsStr, FileDetails)>,
        query: &str,
        show_hidden: bool,
    ) -> Vec<usize> {
        let mut rows: Vec<_> = entries
            .enumerate()
            .filter(|(_, (name, _))| {
                (show_hidden || !name.as_encoded_bytes().starts_with(b"."))
                    && (query.is_empty() || visible_name(&name.to_string_lossy(), query))
            })
            .map(|(index, (name, details))| {
                let key = (self.sort == Column::Name).then(|| SortName::new(name));
                (index, name, details, key)
            })
            .collect();
        rows.sort_by(|(index_a, name_a, a, key_a), (index_b, name_b, b, key_b)| {
            let order = match self.sort {
                Column::Name => key_a
                    .as_ref()
                    .zip(key_b.as_ref())
                    .map_or(Ordering::Equal, |(a, b)| a.compare(b))
                    .then_with(|| name_a.cmp(name_b)),
                Column::Modified => a.modified.cmp(&b.modified),
                Column::Size => a.size.cmp(&b.size),
                Column::Kind => a.kind(name_a).cmp(b.kind(name_b)),
            };
            b.kind
                .is_directory()
                .cmp(&a.kind.is_directory())
                .then_with(|| {
                    // Local entries arrive in filename order. Remote entries arrive in server order.
                    let order = order.then_with(|| index_a.cmp(index_b));
                    if self.descending {
                        order.reverse()
                    } else {
                        order
                    }
                })
        });
        rows.into_iter().map(|(index, _, _, _)| index).collect()
    }
}

struct SortName(#[cfg(target_os = "macos")] CFString);

impl SortName {
    fn new(_name: &OsStr) -> Self {
        Self(
            #[cfg(target_os = "macos")]
            CFString::new(&_name.to_string_lossy()),
        )
    }

    fn compare(&self, _other: &Self) -> Ordering {
        #[cfg(target_os = "macos")]
        {
            // Both references point to live CFStrings throughout the comparison.
            let result = unsafe {
                CFStringCompare(
                    self.0.as_concrete_TypeRef(),
                    _other.0.as_concrete_TypeRef(),
                    kCFCompareCaseInsensitive | kCFCompareNumerically,
                )
            };
            match result {
                CFComparisonResult::LessThan => Ordering::Less,
                CFComparisonResult::EqualTo => Ordering::Equal,
                CFComparisonResult::GreaterThan => Ordering::Greater,
            }
        }
        #[cfg(not(target_os = "macos"))]
        Ordering::Equal
    }
}

pub(super) fn table_heading(
    side: Side,
    wide: bool,
    sorting: SortOrder,
    cx: &mut Context<FileBrowser>,
) -> Div {
    let cell = |column: Column| {
        let id = side.id(&format!("sort-{}", column.title()));
        let selector = id.clone();
        column
            .cell()
            .id(SharedString::from(id))
            .debug_selector(move || selector.clone())
            .flex()
            .items_center()
            .h_full()
            .gap_1()
            .cursor_pointer()
            .when(column != Column::Name, |cell| {
                cell.border_l_1().border_color(rgb(palette().line))
            })
            .hover(|cell| cell.bg(rgb(palette().hover)))
            .child(div().flex_1().min_w_0().truncate().child(column.title()))
            .when(sorting.sort == column, |cell| {
                cell.child(icon(
                    if sorting.descending {
                        "chevron-down"
                    } else {
                        "chevron-up"
                    },
                    10.,
                    palette().ink,
                ))
            })
            .on_click(cx.listener(move |page, _, _, cx| {
                page.sorting[side.index()].sort_by(column);
                cx.notify();
            }))
    };
    row()
        .flex_none()
        .h(px(36.))
        .bg(rgb(palette().table_header))
        .border_b_1()
        .border_color(rgb(palette().line))
        .text_color(rgb(palette().ink))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(cell(Column::Name))
        .when(wide, |header| header.child(cell(Column::Modified)))
        .child(cell(Column::Size))
        .child(cell(Column::Kind))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FileKind {
    Directory,
    Regular,
    Link,
    Other,
}

impl FileKind {
    pub(super) fn is_directory(self) -> bool {
        matches!(self, Self::Directory)
    }

    pub(super) fn has_size(self) -> bool {
        matches!(self, Self::Regular | Self::Link)
    }
}

#[derive(Clone, Copy)]
pub(super) struct FileDetails {
    pub kind: FileKind,
    pub modified: Option<i64>,
    pub size: Option<u64>,
    pub permissions: Option<u32>,
}

impl FileDetails {
    fn kind(self, name: &OsStr) -> &str {
        match self.kind {
            FileKind::Directory => "folder",
            FileKind::Regular => Path::new(name)
                .extension()
                .and_then(OsStr::to_str)
                .unwrap_or("file"),
            FileKind::Link => "link",
            FileKind::Other => "other",
        }
    }
}

pub(super) fn file_row(
    id: (&'static str, usize),
    name: &OsStr,
    details: FileDetails,
    wide: bool,
    selected: bool,
) -> Stateful<Div> {
    let primary_fg = if selected {
        rgb(0xffffff)
    } else {
        rgb(palette().ink)
    };
    let subtitle_fg = if selected {
        rgba(0xffffffc8)
    } else {
        rgb(palette().muted)
    };
    let meta_fg = if selected {
        rgb(0xffffff)
    } else {
        rgb(palette().muted)
    };
    row()
        .id(id)
        .h(px(46.))
        .flex_none()
        .cursor_pointer()
        .text_size(px(13.))
        .when(selected, |row| row.bg(rgb(SELECTED)))
        .hover(move |row| {
            row.bg(rgb(if selected {
                SELECTED_HOVER
            } else {
                palette().hover
            }))
        })
        .child(
            Column::Name
                .cell()
                .flex()
                .items_center()
                .gap_3()
                .child(file_icon(details.kind, name, selected))
                .child(
                    col()
                        .min_w_0()
                        .gap_0p5()
                        .child(
                            div()
                                .truncate()
                                .line_height(px(16.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(primary_fg)
                                .child(name.to_string_lossy().into_owned()),
                        )
                        .when_some(details.permissions, |name, mode| {
                            name.child(
                                div()
                                    .truncate()
                                    .line_height(px(13.))
                                    .text_color(subtitle_fg)
                                    .text_size(px(10.5))
                                    .child(permissions(mode)),
                            )
                        }),
                ),
        )
        .when(wide, |row| {
            let date = details
                .modified
                .and_then(|seconds| chrono::DateTime::from_timestamp(seconds, 0))
                .map(|date| {
                    date.with_timezone(&chrono::Local)
                        .format("%-m/%-d/%Y, %-I:%M %p")
                        .to_string()
                })
                .unwrap_or_default();
            row.child(metadata_cell(Column::Modified, date, meta_fg))
        })
        .child(metadata_cell(
            Column::Size,
            details.size.map(file_size).unwrap_or_else(|| "- -".into()),
            meta_fg,
        ))
        .child(metadata_cell(
            Column::Kind,
            details.kind(name).to_owned(),
            meta_fg,
        ))
}

pub(super) fn parent_row(side: Side) -> Stateful<Div> {
    let id = side.id("parent");
    let selector = id.clone();
    row()
        .id(SharedString::from(id))
        .debug_selector(move || selector.clone())
        .h(px(40.))
        .flex_none()
        .px_4()
        .gap_3()
        .cursor_pointer()
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(palette().ink))
        .hover(|row| row.bg(rgb(palette().hover)))
        .child(file_icon(FileKind::Directory, OsStr::new(".."), false))
        .child("..")
}

pub(super) fn file_icon(kind: FileKind, name: &OsStr, selected: bool) -> Div {
    let badge = div()
        .w(px(22.))
        .h(px(22.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center();
    match kind {
        FileKind::Directory => badge.child(icon(
            "folder",
            22.,
            if selected {
                FILE_FOLDER_SELECTED
            } else {
                FILE_FOLDER
            },
        )),
        FileKind::Link => badge.child(icon(
            "forward",
            20.,
            if selected { 0xc8ebff } else { FILE_FOLDER },
        )),
        _ => {
            let ext = Path::new(name)
                .extension()
                .and_then(OsStr::to_str)
                .filter(|ext| {
                    !ext.is_empty()
                        && ext.len() <= 4
                        && ext.bytes().all(|b| b.is_ascii_alphanumeric())
                })
                .map(|ext| ext.to_ascii_uppercase());
            badge
                .relative()
                .child(icon("file-page-bg", 22., 0xffffff))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(
                            "file-page-border",
                            22.,
                            if selected { 0xd0e6fd } else { 0xc4ced9 },
                        )),
                )
                .when_some(ext, |badge, ext| {
                    let size = if ext.len() >= 4 { 4.8 } else { 5.8 };
                    badge.child(
                        div()
                            .absolute()
                            .bottom(px(3.))
                            .left_0()
                            .right_0()
                            .flex()
                            .justify_center()
                            .child(
                                div()
                                    .text_size(px(size))
                                    .line_height(px(6.5))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(palette().muted))
                                    .child(ext),
                            ),
                    )
                })
        }
    }
}

fn metadata_cell(column: Column, value: impl Into<SharedString>, color: Rgba) -> Div {
    column
        .cell()
        .truncate()
        .text_color(color)
        .text_size(px(12.))
        .child(value.into())
}

fn permissions(mode: u32) -> String {
    let mut text = String::with_capacity(10);
    text.push(match mode & 0o170000 {
        0o040000 => 'd',
        0o120000 => 'l',
        0o010000 => 'p',
        0o020000 => 'c',
        0o060000 => 'b',
        0o140000 => 's',
        _ => '-',
    });
    for (shift, special, lower, upper) in [
        (6, 0o4000, 's', 'S'),
        (3, 0o2000, 's', 'S'),
        (0, 0o1000, 't', 'T'),
    ] {
        text.push(if mode & (4 << shift) != 0 { 'r' } else { '-' });
        text.push(if mode & (2 << shift) != 0 { 'w' } else { '-' });
        text.push(match (mode & special != 0, mode & (1 << shift) != 0) {
            (true, true) => lower,
            (true, false) => upper,
            (false, true) => 'x',
            (false, false) => '-',
        });
    }
    text
}

pub(super) fn file_size(bytes: u64) -> String {
    const MIB: u64 = 1024 * 1024;
    const GIB: u64 = 1024 * 1024 * 1024;
    match bytes {
        0 => "0 Bytes".into(),
        1..1024 => format!("{:.2} Bytes", bytes as f64),
        1024..MIB => format!("{:.2} KB", bytes as f64 / 1024.),
        MIB..GIB => format!("{:.2} MB", bytes as f64 / MIB as f64),
        _ => format!("{:.2} GB", bytes as f64 / GIB as f64),
    }
}

#[cfg(test)]
mod tests {
    use super::{Column, FileDetails, FileKind, OsStr, SortOrder};

    #[cfg(target_os = "macos")]
    #[test]
    fn sorts_files_with_the_observed_column_and_direction_rules() {
        use FileKind::{Directory, Link, Regular};

        let files = [
            ("Folder2", Directory, 1, None),
            ("a-folder", Directory, 3, None),
            ("folder10", Directory, 2, None),
            ("Banana.txt", Regular, 3, Some(0)),
            ("apple.txt", Regular, 3, Some(0)),
            ("File1.log", Regular, 1, Some(10)),
            ("file10.txt", Regular, 2, Some(10)),
            ("file2.txt", Regular, 1, Some(2)),
            ("link-to-folder", Link, 4, Some(7)),
            ("项目10.txt", Regular, 3, Some(0)),
            ("项目2.txt", Regular, 3, Some(0)),
        ];
        let rows = |sorting: &SortOrder| {
            sorting.rows(
                files.iter().map(|&(name, kind, modified, size)| {
                    (
                        OsStr::new(name),
                        FileDetails {
                            kind,
                            modified: Some(modified),
                            size,
                            permissions: None,
                        },
                    )
                }),
                "",
                false,
            )
        };

        let mut sorting = SortOrder::default();
        assert_eq!(rows(&sorting), [1, 0, 2, 4, 3, 5, 7, 6, 8, 10, 9]);
        sorting.sort_by(Column::Name);
        assert_eq!(rows(&sorting), [2, 0, 1, 9, 10, 8, 6, 7, 5, 3, 4]);
        sorting.sort_by(Column::Modified);
        assert_eq!(rows(&sorting), [0, 2, 1, 5, 7, 6, 3, 4, 9, 10, 8]);
        sorting.sort_by(Column::Modified);
        assert_eq!(rows(&sorting), [1, 2, 0, 8, 10, 9, 4, 3, 6, 7, 5]);
        sorting.sort_by(Column::Size);
        assert_eq!(rows(&sorting), [0, 1, 2, 3, 4, 9, 10, 7, 8, 5, 6]);
        sorting.sort_by(Column::Kind);
        assert_eq!(rows(&sorting), [0, 1, 2, 8, 5, 3, 4, 6, 7, 9, 10]);
        sorting.sort_by(Column::Name);
        assert_eq!(rows(&sorting), rows(&SortOrder::default()));
    }

    #[test]
    fn metadata_ties_use_the_source_order_in_each_direction() {
        let details = FileDetails {
            kind: FileKind::Regular,
            modified: Some(1),
            size: Some(1),
            permissions: None,
        };
        let entries = || {
            ["z.txt", "a.txt", "m.txt"]
                .into_iter()
                .map(|name| (OsStr::new(name), details))
        };
        let mut sorting = SortOrder::default();
        for column in [Column::Modified, Column::Size, Column::Kind] {
            sorting.sort_by(column);
            assert_eq!(sorting.rows(entries(), "", false), [0, 1, 2]);
            sorting.sort_by(column);
            assert_eq!(sorting.rows(entries(), "", false), [2, 1, 0]);
        }
    }
}
