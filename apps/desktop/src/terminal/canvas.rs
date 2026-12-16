use super::{Terminal, themes::TerminalTheme};
use gpui::*;
use terust_session::Command;
use terust_terminal::{Color, NamedColor, TextStyle};

pub(super) const DEFAULT_CELL_WIDTH: f32 = 8.;
pub(super) const DEFAULT_CELL_HEIGHT: f32 = 18.;

// One ASCII byte per cell keeps offsets aligned across wide characters.
fn highlights(
    screen: &terust_terminal::Screen,
    cols: usize,
    rows: usize,
) -> Vec<(std::ops::Range<usize>, usize)> {
    static WORDS: std::sync::LazyLock<regex::bytes::Regex> = std::sync::LazyLock::new(|| {
        regex::bytes::Regex::new(r"(?i-u)\b(?:error|warning|ok|info|debug|(?:[0-9]{1,3}\.){3}[0-9]{1,3}|(?:[a-f0-9]{2}[:-]){5}[a-f0-9]{2})\b").unwrap()
    });
    let mut text = vec![b' '; (cols + 1) * rows];
    for c in screen.cells() {
        if !c.hidden && c.glyph.is_ascii() && c.column < cols && c.row < rows {
            text[c.row * (cols + 1) + c.column] = c.glyph as u8;
        }
    }
    WORDS
        .find_iter(&text)
        .map(|m| {
            let color = match m.as_bytes().to_ascii_lowercase().as_slice() {
                b"error" => 1,
                b"warning" => 3,
                b"ok" => 2,
                b"info" => 4,
                b"debug" => 5,
                _ => 6,
            };
            let row = m.start() / (cols + 1);
            (m.start() - row..m.end() - row, color)
        })
        .collect()
}

fn indexed(i: u8, palette: &[u32; 16]) -> u32 {
    match i {
        0..=15 => palette[i as usize],
        16..=231 => {
            let n = i - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + 40 * u32::from(v) };
            level(n / 36) << 16 | level(n / 6 % 6) << 8 | level(n % 6)
        }
        _ => u32::from(8 + 10 * (i - 232)) * 0x010101,
    }
}

fn resolve_color(c: Color, theme: &TerminalTheme, brighten_bold: bool, is_fg: bool) -> u32 {
    match c {
        Color::Spec(c) => u32::from(c.r) << 16 | u32::from(c.g) << 8 | u32::from(c.b),
        Color::Indexed(i) => {
            let idx = if brighten_bold && is_fg && i < 8 {
                i + 8
            } else {
                i
            };
            indexed(idx, &theme.palette)
        }
        Color::Named(NamedColor::Background) => theme.background,
        Color::Named(NamedColor::Foreground) => theme.foreground,
        Color::Named(n) if (n as usize) < 16 => {
            let idx = n as usize;
            let idx = if brighten_bold && is_fg && idx < 8 {
                idx + 8
            } else {
                idx
            };
            theme.palette[idx]
        }
        Color::Named(_) => theme.foreground,
    }
}

impl Terminal {
    pub(super) fn measure_metrics(&mut self, window: &Window) {
        let font_size = f32::from(self.effective_font_size());
        let run = TextRun {
            len: 1,
            font: font(self.resolved_font.clone()),
            color: rgb(0xffffff).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let shaped = window
            .text_system()
            .shape_line("M".into(), px(font_size), &[run], None);
        let width = f32::from(shaped.width);
        self.cell_width = if width.is_finite() && width >= 2.0 {
            width.round()
        } else {
            (font_size * 0.6).max(4.0)
        };
        // Use an 8 × 18 pt grid with the default 14 pt font.
        self.cell_height = (font_size * 1.3).round().max(8.);
    }

    pub(super) fn cell_at(&self, p: Point<Pixels>) -> (usize, usize, bool) {
        let cw = self.cell_width.max(1.0);
        let ch = self.cell_height.max(1.0);
        let x = (f32::from(p.x - self.bounds.left()) / cw).max(0.);
        let y = (f32::from(p.y - self.bounds.top()) / ch).max(0.);
        (x as usize, y as usize, x.fract() >= 0.5)
    }

    pub(super) fn cursor_bounds(&self) -> Bounds<Pixels> {
        let (col, row) = self.screen.cursor();
        Bounds::new(
            self.bounds.origin
                + point(
                    px(col as f32 * self.cell_width),
                    px(row as f32 * self.cell_height),
                ),
            size(px(self.cell_width), px(self.cell_height)),
        )
    }

    pub(super) fn paint(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.bounds = bounds;
        self.measure_metrics(window);
        let cw = self.cell_width;
        let ch = self.cell_height;
        let font_size = f32::from(self.effective_font_size());
        let theme = self.active_theme();
        let brighten_bold = self.settings.brighten_bold_text;
        let selection_bg = theme.selection_background();
        let focused = self.focus.is_focused(window);
        let active = self.is_active();

        let cols = (f32::from(bounds.size.width) / cw).floor().max(2.) as u16;
        let rows = (f32::from(bounds.size.height) / ch).floor().max(1.) as u16;
        if self.screen.resize(cols, rows) {
            // Dropping the previous task restarts the idle delay during a drag.
            self.compact_task = None;
        }
        self.schedule_compaction(cx);
        if self.session_size != Some((cols, rows))
            && self
                .session
                .send(Command::Resize {
                    columns: cols,
                    rows,
                })
                .is_ok()
        {
            self.session_size = Some((cols, rows));
        }
        window.handle_input(
            &self.focus,
            ElementInputHandler::new(bounds, cx.entity()),
            cx,
        );
        let font_name = self.resolved_font.clone();
        let mut highlights = if crate::preferences::get(cx).highlight {
            highlights(&self.screen, cols as usize, rows as usize)
        } else {
            vec![]
        }
        .into_iter()
        .peekable();
        for cell in self.screen.cells() {
            let origin =
                bounds.origin + point(px(cell.column as f32 * cw), px(cell.row as f32 * ch));
            let cell_bounds = Bounds::new(origin, size(px(cw), px(ch)));
            let bold_bright = brighten_bold && cell.style.bold;
            let mut fg = resolve_color(cell.foreground, theme, bold_bright, true);
            let offset = cell.row * usize::from(cols) + cell.column;
            while highlights
                .peek()
                .is_some_and(|(span, _)| span.end <= offset)
            {
                highlights.next();
            }
            if let Some((span, index)) = highlights.peek()
                && span.contains(&offset)
                && cell.foreground == Color::Named(NamedColor::Foreground)
            {
                fg = theme.palette[*index];
            }
            let mut bg = resolve_color(cell.background, theme, false, false);
            if cell.selected {
                bg = selection_bg;
            }
            let solid_cursor = cell.cursor && active && focused;
            let hollow_cursor = cell.cursor && active && !focused;
            if solid_cursor {
                bg = theme.cursor;
                fg = theme.background;
            }
            if bg != theme.background {
                window.paint_quad(fill(cell_bounds, rgb(bg)));
            }
            if !cell.hidden && (cell.glyph != ' ' || cell.style.underline) {
                let mut glyph = cell.glyph.to_string();
                glyph.extend(cell.combining);
                paint_text(
                    glyph, origin, fg, cell.style, &font_name, font_size, ch, window, cx,
                );
            }
            if hollow_cursor {
                window.paint_quad(PaintQuad {
                    bounds: cell_bounds,
                    corner_radii: Corners::default(),
                    background: Hsla::transparent_black().into(),
                    border_widths: Edges::all(px(1.)),
                    border_color: rgb(theme.cursor).into(),
                    border_style: BorderStyle::Solid,
                });
            }
        }
        if !self.marked.is_empty() {
            let area = self.cursor_bounds();
            let width =
                (unicode_width::UnicodeWidthStr::width(self.marked.as_str()).max(1) as f32) * cw;
            window.paint_quad(fill(
                Bounds::new(area.origin, size(px(width), px(ch))),
                rgb(selection_bg),
            ));
            paint_text(
                self.marked.clone(),
                area.origin,
                theme.cursor,
                TextStyle {
                    underline: true,
                    ..Default::default()
                },
                &font_name,
                font_size,
                ch,
                window,
                cx,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_text(
    text: String,
    at: Point<Pixels>,
    color: u32,
    style: TextStyle,
    font_family: &str,
    font_size: f32,
    line_height: f32,
    w: &mut Window,
    cx: &mut App,
) {
    let mut face = font(font_family.to_owned());
    if style.bold {
        face = face.bold();
    }
    if style.italic {
        face.style = FontStyle::Italic;
    }
    let run = TextRun {
        len: text.len(),
        font: face,
        color: rgb(color).into(),
        background_color: None,
        underline: style.underline.then(|| UnderlineStyle {
            thickness: px(1.),
            ..Default::default()
        }),
        strikethrough: None,
    };
    let line = w
        .text_system()
        .shape_line(text.into(), px(font_size), &[run], None);
    let _ = line.paint(at, px(line_height), w, cx);
}
