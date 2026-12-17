//! VT state, scrollback, selection and input encoding, independent of windows and transports.
mod keyboard;
mod scrollback;
mod transcript;
mod wheel;
pub use transcript::Transcript;

pub use alacritty_terminal::vte::ansi::{Color, NamedColor};
use alacritty_terminal::{
    Term,
    event::{Event, EventListener},
    grid::{Dimensions, Scroll},
    index::{Boundary, Column, Direction, Line, Point, Side},
    selection::{Selection, SelectionType},
    term::{Config, TermMode, cell::Flags, search::RegexSearch},
    vte::ansi::{CursorShape, Processor},
};
pub use keyboard::Modifiers;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

struct Size {
    cols: u16,
    rows: u16,
}
impl Dimensions for Size {
    fn columns(&self) -> usize {
        usize::from(self.cols.max(2))
    }
    fn screen_lines(&self) -> usize {
        usize::from(self.rows.max(1))
    }
    fn total_lines(&self) -> usize {
        self.screen_lines()
    }
}

#[derive(Clone, Default)]
struct Replies(Rc<RefCell<Vec<u8>>>, Rc<Cell<bool>>);
impl EventListener for Replies {
    fn send_event(&self, event: Event) {
        match event {
            Event::PtyWrite(text) => self.0.borrow_mut().extend_from_slice(text.as_bytes()),
            Event::Bell => self.1.set(true),
            _ => {}
        }
    }
}

#[derive(Default, Copy, Clone)]
pub struct TextStyle {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

/// Coordinates are relative to the visible viewport. Glyph data borrows the grid during paint.
pub struct VisibleCell<'a> {
    pub column: usize,
    pub row: usize,
    pub glyph: char,
    pub combining: &'a [char],
    pub foreground: Color,
    pub background: Color,
    pub style: TextStyle,
    pub hidden: bool,
    pub selected: bool,
    pub cursor: bool,
}

#[derive(Clone, Copy)]
pub enum Find {
    Newest,
    Previous,
    Next,
}

pub struct Screen {
    grid: Term<Replies>,
    parser: Processor,
    replies: Replies,
    // Number of rows visited from the bottom since the last width change.
    compacted: Option<usize>,
}

impl Screen {
    pub fn new(columns: u16, rows: u16) -> Self {
        let replies = Replies::default();
        let grid = Term::new(
            Config::default(),
            &Size {
                cols: columns,
                rows,
            },
            replies.clone(),
        );
        Self {
            grid,
            parser: Processor::new(),
            replies,
            compacted: None,
        }
    }
    /// Apply a possibly partial chunk and return any VT replies for the same session.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<u8> {
        self.parser.advance(&mut self.grid, bytes);
        self.replies.0.take()
    }
    pub fn take_bell(&self) -> bool {
        self.replies.1.replace(false)
    }
    pub fn resize(&mut self, columns: u16, rows: u16) -> bool {
        let size = Size {
            cols: columns,
            rows,
        };
        if size.columns() == self.grid.columns() && size.screen_lines() == self.grid.screen_lines()
        {
            return false;
        }
        let reflow = size.columns() != self.grid.columns();
        self.grid.resize(size);
        if reflow || self.compacted.is_some() {
            // The primary grid also reflows while a full-screen app is active.
            self.compacted = (self.grid.history_size() > 0
                || self.grid.mode().contains(TermMode::ALT_SCREEN))
            .then_some(0);
        }
        true
    }
    pub fn cells(&self) -> impl Iterator<Item = VisibleCell<'_>> {
        let content = self.grid.renderable_content();
        content.display_iter.map(move |item| {
            let pos = item.point;
            let flags = item.flags;
            let (fg, bg) = if flags.contains(Flags::INVERSE) {
                (item.bg, item.fg)
            } else {
                (item.fg, item.bg)
            };
            VisibleCell {
                column: pos.column.0,
                row: (pos.line.0 + content.display_offset as i32) as usize,
                glyph: item.c,
                combining: item.cell.zerowidth().unwrap_or_default(),
                foreground: fg,
                background: bg,
                style: TextStyle {
                    bold: flags.contains(Flags::BOLD),
                    italic: flags.contains(Flags::ITALIC),
                    underline: flags.intersects(Flags::ALL_UNDERLINES),
                },
                hidden: flags.intersects(Flags::HIDDEN | Flags::WIDE_CHAR_SPACER),
                selected: content.selection.is_some_and(|s| s.contains(pos)),
                cursor: content.cursor.point == pos && content.cursor.shape != CursorShape::Hidden,
            }
        })
    }
    pub fn cursor(&self) -> (usize, i32) {
        let p = self.grid.grid().cursor.point;
        (
            p.column.0,
            p.line.0 + self.grid.grid().display_offset() as i32,
        )
    }
    /// Only offer completions on the visible command word of a shell prompt.
    /// Read echoed output, never track keystrokes or password input.
    pub fn command_prefix(&self) -> Option<String> {
        if self.grid.mode().contains(TermMode::ALT_SCREEN) || self.grid.grid().display_offset() != 0
        {
            return None;
        }
        let pos = self.grid.grid().cursor.point;
        let line = &self.grid.grid()[pos.line];
        let mut prefix = String::new();
        for i in (0..pos.column.0).rev() {
            let cell = &line[Column(i)];
            if cell.flags.contains(Flags::HIDDEN) {
                return None;
            }
            if cell.c == ' '
                && i > 0
                && matches!(line[Column(i - 1)].c, '$' | '%' | '#' | '❯' | '>' | '➜')
            {
                return (prefix.len() >= 2).then(|| prefix.chars().rev().collect());
            }
            if !(cell.c.is_ascii_alphanumeric() || matches!(cell.c, '-' | '_'))
                || prefix.len() >= 40
            {
                return None;
            }
            prefix.push(cell.c);
        }
        None
    }
    fn point(&self, column: usize, row: usize) -> Point {
        let line =
            row.min(self.grid.screen_lines() - 1) as i32 - self.grid.grid().display_offset() as i32;
        Point::new(Line(line), Column(column.min(self.grid.columns() - 1)))
    }
    pub fn start_selection(&mut self, column: usize, row: usize, right_half: bool, word: bool) {
        let ty = if word {
            SelectionType::Semantic
        } else {
            SelectionType::Simple
        };
        self.grid.selection = Some(Selection::new(
            ty,
            self.point(column, row),
            if right_half { Side::Right } else { Side::Left },
        ));
    }
    pub fn extend_selection(&mut self, column: usize, row: usize, right_half: bool) {
        let p = self.point(column, row);
        if let Some(sel) = &mut self.grid.selection {
            sel.update(p, if right_half { Side::Right } else { Side::Left });
        }
    }
    pub fn selection(&self) -> Option<String> {
        use alacritty_terminal::term::cell::LineLength;

        // The VT grid's plain-text export includes SGR 8 (concealed) text.
        // Only export visible runs, preserving the grid's tab stops and soft wraps.
        let range = self.grid.selection.as_ref()?.to_range(&self.grid)?;
        let mut text = String::new();
        for line in (range.start.line.0..=range.end.line.0).map(Line) {
            let row = &self.grid.grid()[line];
            let mut start = if line == range.start.line {
                range.start.column.0
            } else {
                0
            };
            let end = if line == range.end.line {
                range.end.column.0 + 1
            } else {
                row.len()
            };
            if start > 0 && row[Column(start)].flags.contains(Flags::WIDE_CHAR_SPACER) {
                start -= 1;
            }
            let end = end.min(row.line_length().0);
            let masked = Flags::HIDDEN | Flags::LEADING_WIDE_CHAR_SPACER;
            while start < end {
                let flags = row[Column(start)].flags;
                if flags.contains(Flags::LEADING_WIDE_CHAR_SPACER) {
                    start += 1;
                } else if flags.contains(Flags::HIDDEN) {
                    text.push(' ');
                    start += 1;
                    if flags.contains(Flags::WIDE_CHAR) {
                        text.push(' ');
                        start += 1;
                    }
                } else {
                    let first = start;
                    while start < end && !row[Column(start)].flags.intersects(masked) {
                        start += 1;
                    }
                    text.push_str(&self.grid.bounds_to_string(
                        Point::new(line, Column(first)),
                        Point::new(line, Column(start - 1)),
                    ));
                }
            }
            if line != range.end.line
                && !row[self.grid.last_column()].flags.contains(Flags::WRAPLINE)
            {
                text.push('\n');
            }
        }
        Some(text)
    }
    pub fn select_all(&mut self) {
        let first = Point::new(self.grid.topmost_line(), Column(0));
        let last = Point::new(self.grid.bottommost_line(), self.grid.last_column());
        let mut selection = Selection::new(SelectionType::Simple, first, Side::Left);
        selection.update(last, Side::Right);
        self.grid.selection = Some(selection);
    }
    /// Search logical lines in the active buffer, including scrollback. Use the
    /// grid's own selection so wide cells, scrolling and copying stay in sync.
    pub fn find(&mut self, query: &str, step: Find) {
        let selected = self
            .grid
            .selection
            .take()
            .and_then(|s| s.to_range(&self.grid));
        if query.is_empty() {
            return;
        }
        let pattern = format!("(?i){}", regex_syntax::escape(query));
        let Ok(mut regex) = RegexSearch::new(&pattern) else {
            return;
        };
        let (origin, direction) = match (step, selected) {
            (Find::Previous, Some(s)) => {
                (s.start.sub(&self.grid, Boundary::None, 1), Direction::Left)
            }
            (Find::Next, Some(s)) => (s.end.add(&self.grid, Boundary::None, 1), Direction::Right),
            (Find::Next, None) => (
                Point::new(self.grid.topmost_line(), Column(0)),
                Direction::Right,
            ),
            _ => (
                Point::new(self.grid.bottommost_line(), self.grid.last_column()),
                Direction::Left,
            ),
        };
        if let Some(found) = self
            .grid
            .search_next(&mut regex, origin, direction, direction, None)
        {
            let mut selection = Selection::new(SelectionType::Simple, *found.start(), Side::Left);
            selection.update(*found.end(), Side::Right);
            self.grid.scroll_to_point(*found.end());
            self.grid.scroll_to_point(*found.start());
            self.grid.selection = Some(selection);
        }
    }
    pub fn scroll(&mut self, lines: i32) {
        self.grid.scroll_display(Scroll::Delta(lines));
    }
    pub fn follow_input(&mut self) {
        self.grid.scroll_display(Scroll::Bottom);
        self.grid.selection = None;
    }
    /// Keep the primary buffer and its insertion point, not the old transport's VT state.
    pub fn resume_session(&mut self) {
        if self.grid.mode().contains(TermMode::ALT_SCREEN) {
            self.grid.swap_alt();
        }
        // A full terminal reset would discard scrollback. Move the grid into
        // a fresh terminal instead, restoring only the primary cursor position.
        let replies = Replies::default();
        let mut fresh = Term::new(Config::default(), &self.grid, replies.clone());
        let point = self.grid.grid().cursor.point;
        std::mem::swap(fresh.grid_mut(), self.grid.grid_mut());
        let buffer = fresh.grid_mut();
        buffer.cursor = Default::default();
        buffer.cursor.point = point;
        buffer.saved_cursor = Default::default();
        self.grid = fresh;
        self.replies = replies;
        self.parser = Processor::new();
        self.follow_input();
    }
    /// Never submit a line as a side effect of pasting. Check the entire
    /// payload before encoding it or enqueueing the first byte.
    pub fn paste(&self, text: &str) -> Option<Vec<u8>> {
        if !self.bracketed_paste() && text.contains(['\r', '\n']) {
            return None;
        }
        Some(self.encode_paste(text))
    }

    /// Only the explicit Snippets Run action may submit pasted lines.
    pub fn run_snippet(&self, script: &str) -> Vec<u8> {
        let mut bytes = self.encode_paste(script.trim_end_matches(['\r', '\n']));
        bytes.push(b'\r');
        bytes
    }

    fn encode_paste(&self, text: &str) -> Vec<u8> {
        if self.bracketed_paste() {
            format!("\x1b[200~{}\x1b[201~", text.replace('\x1b', "")).into_bytes()
        } else {
            text.replace("\r\n", "\n").replace('\n', "\r").into_bytes()
        }
    }
    pub fn bracketed_paste(&self) -> bool {
        self.grid.mode().contains(TermMode::BRACKETED_PASTE)
    }
    pub fn key(&self, key: &str, modifiers: Modifiers) -> Option<Vec<u8>> {
        keyboard::encode(
            key,
            modifiers,
            self.grid.mode().contains(TermMode::APP_CURSOR),
        )
    }
}
