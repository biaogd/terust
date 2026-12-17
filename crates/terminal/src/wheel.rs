use super::{Dimensions, Modifiers, Screen, TermMode};

impl Screen {
    /// Positive lines scroll up. None leaves the wheel with local scrollback.
    pub fn wheel_input(
        &self,
        lines: i32,
        column: usize,
        row: usize,
        modifiers: Modifiers,
    ) -> Option<Vec<u8>> {
        let mode = self.grid.mode();
        if lines == 0 {
            return None;
        }
        if mode.intersects(TermMode::MOUSE_MODE) {
            // Send a wheel press at the pointer. Vim applies its own scroll
            // distance, so don't multiply a single press by the pixel delta.
            let button = 64
                + u8::from(lines < 0)
                + 4 * u8::from(modifiers.shift)
                + 8 * u8::from(modifiers.alt)
                + 16 * u8::from(modifiers.control);
            let x = column.min(self.grid.columns() - 1) + 1;
            let y = row.min(self.grid.screen_lines() - 1) + 1;
            if mode.contains(TermMode::SGR_MOUSE) {
                return Some(format!("\x1b[<{button};{x};{y}M").into_bytes());
            }

            // Legacy X10 coordinates have a 32-byte offset. Never wrap a
            // coordinate onto a different split in a wide terminal.
            let mut bytes = vec![0x1b, b'[', b'M', 32 + button];
            for coord in [x, y] {
                if mode.contains(TermMode::UTF8_MOUSE) {
                    if coord > 2015 {
                        return None;
                    }
                    let ch = char::from_u32(32 + coord as u32)?;
                    bytes.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes());
                } else {
                    bytes.push(u8::try_from(32 + coord).ok()?);
                }
            }
            return Some(bytes);
        }
        if mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) {
            let arrow = if lines > 0 { "up" } else { "down" };
            let key = self.key(arrow, Modifiers::default())?;
            // Bound synthetic input even for unusually large trackpad deltas.
            return Some(key.repeat(lines.unsigned_abs().min(64) as usize));
        }
        None
    }
}
