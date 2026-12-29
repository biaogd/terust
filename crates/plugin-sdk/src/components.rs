//! Reusable components. State belongs to the plugin unless a native control
//! handles it locally (scroll, text editing, split position, open popups).
use crate::{ui::*, widgets::*};

#[derive(Clone, Copy)]
pub struct Palette {
    pub canvas: u32,
    pub panel: u32,
    pub control: u32,
    pub border: u32,
    pub hover: u32,
    pub selected: u32,
    pub accent: u32,
    pub foreground: u32,
    pub muted: u32,
    pub danger: u32,
}

#[derive(Clone, Copy)]
pub enum Variant {
    Primary,
    Secondary,
    Danger,
    Ghost,
}

pub const DARK: Palette = Palette {
    canvas: BG,
    panel: PANEL,
    control: FILL,
    border: EDGE,
    hover: HOVER,
    selected: ACTIVE,
    accent: MINT,
    foreground: FG,
    muted: DIM,
    danger: RED,
};
pub const LIGHT: Palette = Palette {
    canvas: 0xf1f4f8,
    panel: 0xffffff,
    control: 0xe5ebf3,
    border: 0xd0dae5,
    hover: 0xdbe5ef,
    selected: 0xd5f2ec,
    accent: 0x007a67,
    foreground: 0x1b2c40,
    muted: 0x536980,
    danger: 0xb42744,
};

impl Palette {
    pub fn caption<A>(self, label: impl Into<String>) -> Node<A> {
        text(label).font(12.).color(self.muted)
    }
    pub fn card<A>(self, children: impl IntoIterator<Item = Node<A>>) -> Node<A> {
        col(children)
            .bg(self.panel)
            .color(self.foreground)
            .border(self.border)
            .radius(12.)
            .pad(20., 18.)
            .gap(14.)
    }
    pub fn divider<A>(self) -> Node<A> {
        col([]).height(1.).bg(self.border)
    }
    pub fn action<A>(
        self,
        glyph: &'static str,
        label: &str,
        variant: Variant,
        action: A,
    ) -> Node<A> {
        let (bg, fg, hover) = match variant {
            Variant::Primary => (self.accent, self.canvas, self.accent),
            Variant::Secondary => (self.control, self.foreground, self.hover),
            Variant::Danger => (self.danger, self.canvas, self.danger),
            Variant::Ghost => (self.panel, self.muted, self.hover),
        };
        button(glyph, label, action).bg(bg).color(fg).hover(hover)
    }
    pub fn sidebar_item<A>(
        self,
        glyph: &'static str,
        label: &str,
        selected: bool,
        action: A,
    ) -> Node<A> {
        let mut item = button(glyph, "", action)
            .height(40.)
            .bg(if selected { self.selected } else { self.panel })
            .color(if selected { self.accent } else { self.muted })
            .hover(self.hover);
        if !label.is_empty() {
            item = item.child(text(label).flex())
        }
        item
    }
    pub fn tabs<A, S: Into<String>>(
        self,
        items: impl IntoIterator<Item = (S, bool, A)>,
    ) -> Node<A> {
        row(items.into_iter().map(|(label, active, action)| {
            col([
                text(label)
                    .bold()
                    .font(13.)
                    .color(if active { self.accent } else { self.muted }),
                col([])
                    .height(2.)
                    .bg(if active { self.accent } else { self.panel }),
            ])
            .gap(8.)
            .click(action)
        }))
        .gap(19.)
    }
    pub fn breadcrumbs<A, S: Into<String>>(
        self,
        items: impl IntoIterator<Item = (S, A)>,
        current: &str,
    ) -> Node<A> {
        let mut trail = row([]).gap(8.).font(13.);
        for (s, a) in items {
            trail = trail
                .child(text(s).color(self.muted).click(a))
                .child(icon("next", 12.).color(self.muted));
        }
        trail.child(text(current).color(self.foreground).bold())
    }
    pub fn tree_item<A>(
        self,
        label: &str,
        depth: usize,
        expanded: Option<bool>,
        action: A,
    ) -> Node<A> {
        row([
            icon(
                match expanded {
                    Some(true) => "down",
                    Some(false) => "next",
                    None => "file",
                },
                14.,
            )
            .color(self.muted),
            text(label).flex(),
        ])
        .height(30.)
        .gap(8.)
        .pad(8. + depth as f32 * 16., 0.)
        .font(13.)
        .radius(6.)
        .hover(self.hover)
        .click(action)
    }
    pub fn checkbox<A>(self, label: &str, checked: bool, action: A) -> Node<A> {
        let mut mark = col([])
            .width(17.)
            .height(17.)
            .radius(4.)
            .center()
            .border(if checked { self.accent } else { self.muted });
        if checked {
            mark = mark
                .bg(self.accent)
                .child(icon("check", 13.).color(self.canvas))
        }
        row([mark, text(label)])
            .height(28.)
            .gap(9.)
            .font(13.)
            .click(action)
    }
    pub fn radio<A>(self, label: &str, checked: bool, action: A) -> Node<A> {
        let mut mark = col([])
            .width(17.)
            .height(17.)
            .radius(9.)
            .center()
            .border(if checked { self.accent } else { self.muted });
        if checked {
            mark = mark.child(col([]).width(9.).height(9.).radius(5.).bg(self.accent))
        }
        row([mark, text(label)])
            .height(28.)
            .gap(8.)
            .font(13.)
            .click(action)
    }
    pub fn switch<A>(self, label: &str, checked: bool, action: A) -> Node<A> {
        let dot = col([]).width(15.).height(15.).radius(8.).bg(if checked {
            self.canvas
        } else {
            self.foreground
        });
        let track = if checked {
            row([spacer(), dot])
        } else {
            row([dot, spacer()])
        };
        row([
            text(label).flex(),
            track
                .width(35.)
                .height(21.)
                .radius(11.)
                .pad(3., 0.)
                .bg(if checked { self.accent } else { self.border }),
        ])
        .height(30.)
        .gap(12.)
        .font(13.)
        .click(action)
    }
    pub fn field<A>(
        self,
        key: &str,
        value: &str,
        hint: &str,
        mode: FieldMode,
        action: A,
    ) -> Node<A> {
        let control = Node::new(Kind::Input {
            key: key.into(),
            value: value.into(),
            hint: hint.into(),
            mode,
            action,
        });
        col([control.flex()])
            .height(if mode == FieldMode::Multiline {
                92.
            } else {
                36.
            })
            .pad(9., 5.)
            .border(self.border)
            .radius(7.)
            .bg(self.canvas)
    }
    pub fn menu<A, S: Into<String>>(self, items: impl IntoIterator<Item = (S, A)>) -> Node<A> {
        let items = items.into_iter().map(|(label, a)| {
            row([text(label).flex()])
                .pad(10., 0.)
                .height(32.)
                .font(13.)
                .radius(5.)
                .hover(self.hover)
                .click(a)
        });
        col(items)
            .width(204.)
            .pad(5., 5.)
            .gap(2.)
            .radius(9.)
            .border(self.border)
            .bg(self.panel)
            .color(self.foreground)
    }
    pub fn select<A, S: Into<String>>(
        self,
        id: &str,
        label: &str,
        items: impl IntoIterator<Item = (S, A)>,
    ) -> Node<A> {
        let trigger = row([text(label).flex(), icon("down", 15.)])
            .pad(12., 0.)
            .height(35.)
            .font(13.)
            .border(self.border)
            .bg(self.canvas)
            .radius(7.)
            .hover(self.hover);
        popup(id, trigger, self.menu(items), false)
    }
    pub fn loading<A>(self, label: &str) -> Node<A> {
        row([
            Node::new(Kind::Native(Native::Spinner))
                .width(18.)
                .height(18.)
                .color(self.accent),
            self.caption(label),
        ])
        .gap(10.)
        .center()
    }
    pub fn progress<A>(self, fraction: f32) -> Node<A> {
        Node::new(Kind::Native(Native::Progress(fraction.clamp(0., 1.))))
            .height(7.)
            .bg(self.control)
            .color(self.accent)
            .radius(4.)
    }
    pub fn empty_state<A>(self, glyph: &'static str, title: &str, hint: &str) -> Node<A> {
        col([
            icon(glyph, 48.).color(BLUE),
            text(title).bold().font(17.),
            self.caption(hint),
        ])
        .gap(13.)
        .flex()
        .center()
    }
    pub fn toast<A>(self, message: &str, dismiss: A) -> Node<A> {
        row([
            icon("check", 16.).color(self.accent),
            text(message).flex(),
            icon("x", 15.).color(self.muted).click(dismiss),
        ])
        .pad(14., 0.)
        .height(44.)
        .gap(10.)
        .font(13.)
        .radius(9.)
        .border(self.accent)
        .bg(self.panel)
        .color(self.foreground)
    }
    pub fn dialog<A>(self, body: Node<A>) -> Node<A> {
        col([body]).center().bg_alpha(0x020911, 165).flex()
    }
    pub fn confirm<A>(
        self,
        title: &str,
        description: &str,
        confirm: &str,
        cancel: A,
        accept: A,
    ) -> Node<A> {
        self.dialog(
            self.card([
                text(title).font(18.).bold(),
                text(description).font(14.).wrap().color(self.muted),
                row([
                    spacer(),
                    self.action("", "Cancel", Variant::Secondary, cancel),
                    self.action("", confirm, Variant::Danger, accept),
                ])
                .gap(8.),
            ])
            .width(396.),
        )
    }
    pub fn pagination<A>(
        self,
        start: usize,
        total: usize,
        page_size: usize,
        action: impl Fn(usize) -> A,
    ) -> Node<A> {
        let step = page_size.max(1);
        let end = start.saturating_add(step).min(total);
        let mut bar = row([self
            .caption(format!(
                "{}–{end} of {total}",
                if total == 0 {
                    0
                } else {
                    start.min(total - 1) + 1
                }
            ))
            .flex()])
        .gap(9.);
        if start > 0 {
            bar = bar.child(self.action(
                "",
                "Previous",
                Variant::Secondary,
                action(start.saturating_sub(step)),
            ))
        }
        if end < total {
            bar = bar.child(self.action("", "Next", Variant::Secondary, action(end)))
        }
        bar
    }
}

pub fn stack<A>(layers: impl IntoIterator<Item = Node<A>>) -> Node<A> {
    Node::new(Kind::Native(Native::Stack))
        .children(layers)
        .flex()
}

pub fn grid<A>(columns: usize, gap: f32, items: impl IntoIterator<Item = Node<A>>) -> Node<A> {
    let count = columns.clamp(1, 64);
    let mut iter = items.into_iter().peekable();
    let mut grid = col([]).gap(gap);
    while iter.peek().is_some() {
        grid = grid.child(
            row((0..count).map(|_| iter.next().unwrap_or_else(spacer).flex()))
                .align_start()
                .gap(gap),
        );
    }
    grid
}

pub fn split_pane<A>(
    id: &str,
    initial: f32,
    limits: std::ops::Range<f32>,
    left: Node<A>,
    right: Node<A>,
) -> Node<A> {
    Node::new(Kind::Native(Native::Split {
        id: id.into(),
        initial,
        min: limits.start,
        max: limits.end,
    }))
    .children([left, right])
    .flex()
}

/// Resizable top and bottom regions. Heights are in logical pixels.
pub fn vertical_split<A>(
    id: &str,
    initial: f32,
    min_top: f32,
    min_bottom: f32,
    top: Node<A>,
    bottom: Node<A>,
) -> Node<A> {
    Node::new(Kind::Native(Native::VerticalSplit {
        id: id.into(),
        initial,
        min_top,
        min_bottom,
    }))
    .children([top, bottom])
    .flex()
}

pub fn scroll_row<A>(id: &str, items: impl IntoIterator<Item = Node<A>>) -> Node<A> {
    Node::new(Kind::Native(Native::ScrollRow { id: id.into() }))
        .children(items)
        .flex()
}

/// The trigger and content are siblings. Opening, positioning, Escape and
/// outside-click dismissal stay in the host. Only an item action enters Wasm.
pub fn popup<A>(id: &str, trigger: Node<A>, content: Node<A>, context: bool) -> Node<A> {
    Node::new(Kind::Native(Native::Popup {
        id: id.into(),
        context,
    }))
    .children([trigger, content])
}

pub fn virtual_list<A>(id: &str, row_height: f32) -> Node<A> {
    Node::new(Kind::Native(Native::VirtualList {
        id: id.into(),
        row_height,
    }))
    .flex()
}

/// Use the same column constraints for header and body, including compact layouts.
pub struct TableLayout<const N: usize> {
    pub widths: [Option<f32>; N],
    pub gap: f32,
    pub padding: f32,
}
impl<const N: usize> TableLayout<N> {
    pub fn line<A>(&self, items: [Node<A>; N]) -> Node<A> {
        cells(self.widths, items)
            .gap(self.gap)
            .pad(self.padding, 0.)
    }
    /// Make fixed columns to the right of the flexible first column draggable.
    /// The host keeps widths by table id and column number.
    pub fn resizable_table<A: Clone>(
        &self,
        id: &str,
        header: [Node<A>; N],
        rows: impl IntoIterator<Item = Node<A>>,
        height: f32,
        palette: Palette,
    ) -> Node<A> {
        let wrap = |mut line: Node<A>, header: bool| {
            for (i, cell) in line.children.iter_mut().enumerate().skip(1) {
                if let Some(Some(width)) = self.widths.get(i) {
                    let content = std::sync::Arc::make_mut(cell);
                    content.style.width = None;
                    *cell = std::sync::Arc::new(
                        Node::new(Kind::Native(Native::TableCell {
                            table: id.into(),
                            column: i as u16,
                            width: *width,
                            header,
                        }))
                        .shared_child(cell.clone()),
                    );
                }
            }
            line
        };
        col([
            wrap(self.line(header), true)
                .font(12.)
                .height(36.)
                .bg(palette.control)
                .color(palette.muted),
            virtual_list(id, height).children(rows.into_iter().map(|line| wrap(line, false))),
        ])
        .flex()
    }
    pub fn table<A>(
        &self,
        id: &str,
        header: [Node<A>; N],
        rows: impl IntoIterator<Item = Node<A>>,
        height: f32,
        palette: Palette,
    ) -> Node<A> {
        col([
            self.line(header)
                .font(12.)
                .height(36.)
                .bg(palette.control)
                .color(palette.muted),
            virtual_list(id, height).children(rows),
        ])
        .flex()
    }
}
