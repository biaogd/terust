use super::{Dimensions, Line, Screen, TermMode};
use alacritty_terminal::{grid::Row, term::cell::Cell};

impl Screen {
    /// The primary buffer is inaccessible until the alternate screen closes.
    pub fn needs_compaction(&self) -> bool {
        self.compacted.is_some() && !self.grid.mode().contains(TermMode::ALT_SCREEN)
    }

    /// Release spare row capacity in bounded batches after resizing stops.
    /// Returns true if the caller should schedule another batch.
    pub fn compact_scrollback(&mut self) -> bool {
        if !self.needs_compaction() {
            return false;
        }
        let start = self.compacted.unwrap();
        let grid = self.grid.grid_mut();
        let batch = (1024 * 1024 / (grid.columns() * size_of::<Cell>())).clamp(1, 512);
        let end = (start + batch).min(grid.total_lines());
        // Output can scroll or clear the grid between batches. Resolve each
        // index against the current grid and never hold references across ticks.
        let bottom = grid.bottommost_line().0;
        for offset in start..end {
            compact_row(&mut grid[Line(bottom - offset as i32)]);
        }
        self.compacted = (end < grid.total_lines()).then_some(end);
        self.compacted.is_some()
    }
}

fn compact_row(row: &mut Row<Cell>) {
    let len = row.len();
    // Splitting at the end moves out the backing Vec without cloning cells.
    let mut cells = row.front_split_off(len);
    // Allow a small adjustment without immediately doubling the buffer again.
    cells.shrink_to(len + (len / 16).min(8));
    // Row's occupancy is an upper bound used when clearing a recycled row.
    *row = Row::from_vec(cells, len);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Find;
    use std::fmt::Write;

    fn filled(rows: usize) -> Screen {
        let mut screen = Screen::new(160, 45);
        let mut output = String::new();
        for i in 0..rows {
            write!(output, "row-{i:05} \x1b[1m终端🦀e\u{301}\x1b[0m\r\n").unwrap();
        }
        screen.feed(output.as_bytes());
        screen
    }

    fn compact(screen: &mut Screen) {
        let mut batches = 1;
        while screen.compact_scrollback() {
            batches += 1;
            assert!(batches < 200);
        }
        assert!(!screen.needs_compaction());
        assert!(!screen.compact_scrollback());
    }

    // Consume the test grid to measure actual retained Vec capacities, not RSS.
    fn row_bytes(mut screen: Screen) -> usize {
        let grid = screen.grid.grid_mut();
        (grid.topmost_line().0..=grid.bottommost_line().0)
            .map(|line| {
                let row = &mut grid[Line(line)];
                row.front_split_off(row.len()).capacity() * size_of::<Cell>()
            })
            .sum()
    }

    #[test]
    fn ten_thousand_lines_survive_reflow_without_retaining_double_capacity() {
        let mut screen = filled(10_045);
        assert_eq!(screen.grid.history_size(), 10_000);
        screen.select_all();
        let original = screen.selection().unwrap();
        screen.resize(161, 45);
        screen.resize(160, 45);
        assert!(screen.needs_compaction());
        screen.find("row-00009", Find::Newest);
        let offset = screen.grid.grid().display_offset();
        let cursor = screen.cursor();
        assert!(offset > 0);
        assert!(screen.compact_scrollback());
        compact(&mut screen);
        assert_eq!(screen.grid.history_size(), 10_000);
        assert_eq!(screen.grid.grid().display_offset(), offset);
        assert_eq!(screen.cursor(), cursor);
        assert_eq!(screen.selection().as_deref(), Some("row-00009"));
        assert!(screen.cells().any(|c| c.glyph == '终' && c.style.bold));
        assert!(screen.cells().any(|c| c.glyph == '🦀' && c.style.bold));
        assert!(screen.cells().any(|c| c.combining == ['\u{301}']));
        screen.find("row-10044", Find::Newest);
        assert_eq!(screen.selection().as_deref(), Some("row-10044"));
        screen.select_all();
        assert_eq!(screen.selection().unwrap(), original);
        // The small reserve should absorb the next one-column adjustment
        // without waiting for a second pass to release another doubling.
        screen.resize(161, 45);
        screen.resize(160, 45);
        let bytes = row_bytes(screen);
        eprintln!("retained cell storage: {:.2} MiB", bytes as f64 / 1048576.);
        assert!(bytes < 50 * 1024 * 1024, "retained {bytes} bytes");
    }

    #[test]
    fn wrapped_text_and_recycled_rows_keep_their_content() {
        let mut screen = Screen::new(12, 4);
        let line = "ABCDEFGHIJK中e\u{301}1234567890🦀";
        screen.feed(format!("{line}\r\n").repeat(40).as_bytes());
        screen.resize(15, 4);
        screen.resize(12, 4);
        screen.select_all();
        let reflowed = screen.selection().unwrap();
        compact(&mut screen);
        assert_eq!(screen.selection().unwrap(), reflowed);
        screen.feed(b"\x1b[2J\x1b[Hnew");
        let text: String = screen.cells().map(|c| c.glyph).collect();
        assert_eq!(text.trim(), "new");
    }

    #[test]
    fn moving_grid_restarts_or_defers_compaction_without_changing_modes() {
        let mut screen = filled(1200);
        screen.resize(160, 40);
        assert!(!screen.needs_compaction());
        screen.resize(161, 40);
        assert!(screen.compact_scrollback());
        screen.feed(b"live output\r\n\x1b[?1049h\x1b[?2004hvim");
        screen.resize(180, 50);
        assert!(!screen.needs_compaction());
        assert!(!screen.compact_scrollback());
        assert!(screen.bracketed_paste());
        screen.feed(b"\x1b[?1049l");
        assert!(screen.needs_compaction());
        assert!(screen.compact_scrollback());
        screen.resize(160, 45);
        assert_eq!(screen.compacted, Some(0));
        compact(&mut screen);
        screen.find("live output", Find::Newest);
        assert_eq!(screen.selection().as_deref(), Some("live output"));
        screen.resize(162, 45);
        assert!(screen.compact_scrollback());
        screen.feed(b"\x1b[3J");
        assert!(!screen.compact_scrollback());
        assert_eq!(screen.grid.history_size(), 0);
    }
}
