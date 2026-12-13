#[derive(Clone, Copy, Default)]
pub struct Modifiers {
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
}

pub(super) fn encode(name: &str, modifiers: Modifiers, application: bool) -> Option<Vec<u8>> {
    if modifiers.control {
        if name == "space" {
            return Some(vec![0]);
        }
        if name.len() == 1 {
            let byte = name.as_bytes()[0].to_ascii_uppercase();
            if (b'@'..=b'_').contains(&byte) {
                return Some(vec![byte & 31]);
            }
        }
    }
    let bytes = match name {
        "enter" => "\r",
        "backspace" => "\x7f",
        "escape" => "\x1b",
        "tab" if modifiers.shift => "\x1b[Z",
        "tab" => "\t",
        "up" | "down" | "right" | "left" | "home" | "end" => {
            let suffix = match name {
                "up" => "A",
                "down" => "B",
                "right" => "C",
                "left" => "D",
                "home" => "H",
                _ => "F",
            };
            let modifier = 1
                + u8::from(modifiers.shift)
                + 2 * u8::from(modifiers.alt)
                + 4 * u8::from(modifiers.control);
            let prefix = if application { "\x1bO" } else { "\x1b[" };
            return Some(
                if modifier > 1 {
                    format!("\x1b[1;{modifier}{suffix}")
                } else {
                    format!("{prefix}{suffix}")
                }
                .into_bytes(),
            );
        }
        "delete" => "\x1b[3~",
        "pageup" => "\x1b[5~",
        "pagedown" => "\x1b[6~",
        "insert" => "\x1b[2~",
        "f1" => "\x1bOP",
        "f2" => "\x1bOQ",
        "f3" => "\x1bOR",
        "f4" => "\x1bOS",
        "f5" => "\x1b[15~",
        "f6" => "\x1b[17~",
        "f7" => "\x1b[18~",
        "f8" => "\x1b[19~",
        "f9" => "\x1b[20~",
        "f10" => "\x1b[21~",
        "f11" => "\x1b[23~",
        "f12" => "\x1b[24~",
        _ => return None,
    };
    Some(bytes.as_bytes().to_vec())
}
