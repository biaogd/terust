//! A bounded, inert text transcript, independent of the interactive screen.
//! Feed terminal output only. Do not replay escape sequences in the viewer.
use alacritty_terminal::vte::{Params, Parser, Perform};

const HISTORY: usize = 1024 * 1024;
const MAX_COLUMNS: usize = 16384;

#[derive(Default)]
pub struct Transcript {
    parser: Parser,
    text: Text,
}

#[derive(Default)]
struct Text {
    history: String,
    line: Vec<char>,
    column: usize,
    hidden: bool,
    truncated: bool,
}

impl Transcript {
    pub fn feed(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.text, bytes);
    }

    pub fn snapshot(&self) -> String {
        let mut output = if self.text.truncated {
            String::from("…\n")
        } else {
            String::new()
        };
        output.push_str(&self.text.history);
        output.extend(self.text.line.iter());
        output
    }
}

impl Text {
    fn newline(&mut self) {
        self.history.extend(self.line.drain(..));
        self.history.push('\n');
        self.column = 0;
        if self.history.len() > HISTORY {
            let start = self.history.ceil_char_boundary(HISTORY / 8);
            let cut = self.history[start..]
                .find('\n')
                .map_or(start, |n| start + n + 1);
            self.history.drain(..cut);
            self.truncated = true;
        }
    }
}

impl Perform for Text {
    fn print(&mut self, c: char) {
        if c.is_control() {
            return;
        }
        if self.column >= MAX_COLUMNS {
            self.newline();
        }
        if self.column >= self.line.len() {
            self.line.resize(self.column + 1, ' ');
        }
        self.line[self.column] = if self.hidden { ' ' } else { c };
        self.column += 1;
    }

    fn execute(&mut self, b: u8) {
        match b {
            b'\n' => self.newline(),
            b'\r' => self.column = 0,
            8 => self.column = self.column.saturating_sub(1),
            b'\t' => self.column = ((self.column / 8 + 1) * 8).min(MAX_COLUMNS),
            _ => {}
        }
    }

    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], ignore: bool, c: char) {
        if ignore || !intermediates.is_empty() {
            return;
        }
        if c == 'm' {
            let mut args = params.iter();
            while let Some(code) = args.next() {
                match code[0] {
                    0 | 28 => self.hidden = false,
                    8 => self.hidden = true,
                    38 | 48 | 58 if code.len() == 1 => match args.next().map(|p| p[0]) {
                        Some(5) => {
                            args.next();
                        }
                        Some(2) => {
                            args.nth(2);
                        }
                        _ => {}
                    },
                    _ => {}
                }
            }
            return;
        }
        let n = params.iter().next().map_or(0, |p| usize::from(p[0]));
        match c {
            'K' if n == 0 => self.line.truncate(self.column),
            'K' if n == 1 => {
                let end = self.line.len().min(self.column + 1);
                self.line[..end].fill(' ');
            }
            'K' if n == 2 => self.line.clear(),
            'G' => self.column = n.saturating_sub(1).min(MAX_COLUMNS - 1),
            'D' => self.column = self.column.saturating_sub(n.max(1)),
            'C' => self.column = (self.column + n.max(1)).min(MAX_COLUMNS - 1),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn split_packets_and_terminal_controls() {
        let mut log = Transcript::default();
        for b in
            "\x1b]52;c;ignore\x07\x1b[32m测试\x1b[m\r\n10%\r100%\x08!\x1b[K\n\x1b[8mhidden\x1b[28my"
                .bytes()
        {
            log.feed(&[b]);
        }
        assert_eq!(log.snapshot(), "测试\n100!\n      y");
    }

    #[test]
    fn keeps_a_bounded_tail_even_without_newlines() {
        let mut log = Transcript::default();
        log.feed("例".repeat(HISTORY).as_bytes());
        log.feed(b"\nend");
        let output = log.snapshot();
        assert!(output.starts_with("…\n") && output.ends_with("\nend"));
        assert!(output.len() <= HISTORY + 4);
    }
}
