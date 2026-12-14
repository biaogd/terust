use gpui::App;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct TerminalTheme {
    pub name: &'static str,
    legacy: &'static str,
    pub background: u32,
    pub foreground: u32,
    pub cursor: u32,
    pub selection: u32,
    pub palette: [u32; 16],
}

impl TerminalTheme {
    /// Selection highlight blended onto the theme background so text remains legible on dark and light themes.
    pub(crate) fn selection_background(&self) -> u32 {
        blend(self.background, self.selection, 0.36)
    }

    pub(crate) fn preview_colors(&self) -> [u32; 4] {
        [
            self.background,
            self.foreground,
            self.palette[2],
            self.palette[4],
        ]
    }
}

fn blend(base: u32, overlay: u32, alpha: f32) -> u32 {
    let mix = |shift: u32| {
        let a = ((base >> shift) & 0xff) as f32;
        let b = ((overlay >> shift) & 0xff) as f32;
        ((a * (1.0 - alpha) + b * alpha).round().clamp(0.0, 255.0)) as u32
    };
    (mix(16) << 16) | (mix(8) << 8) | mix(0)
}

// ANSI slots keep the same meanings across backgrounds. Tint each ramp toward
// the cursor to give each theme its own hues without muting diagnostic colors.
const NIGHT: [u32; 16] = [
    0x374657, 0xfc787e, 0x62d594, 0xefc76d, 0x699ffe, 0xd491ff, 0x48c7d9, 0xd6deea, 0x8393ae,
    0xffa6ad, 0x94f9ba, 0xffde91, 0x9ccaff, 0xe5b5ff, 0x82eff6, 0xf9fcff,
];
const DAY: [u32; 16] = [
    0x162135, 0xa22640, 0x11633a, 0x775000, 0x184d9b, 0x79228e, 0x005965, 0x65717c, 0x4c596b,
    0xc32e52, 0x147c4e, 0x925b0d, 0x2165c2, 0x9636af, 0x087880, 0x808994,
];

const fn theme(
    name: &'static str,
    legacy: &'static str,
    background: u32,
    foreground: u32,
    cursor: u32,
) -> TerminalTheme {
    const fn mix(color: u32, accent: u32) -> u32 {
        (color * 7 + accent) / 8
    }
    let mut palette = if background < 0x800000 { NIGHT } else { DAY };
    let mut i = 0;
    while i < palette.len() {
        let c = palette[i];
        palette[i] = (mix(c >> 16, cursor >> 16) << 16)
            | (mix((c >> 8) & 255, (cursor >> 8) & 255) << 8)
            | mix(c & 255, cursor & 255);
        i += 1;
    }
    TerminalTheme {
        name,
        legacy,
        background,
        foreground,
        cursor,
        selection: cursor,
        palette,
    }
}

// The second string is a read-only identifier from older Vaults. Never
// rewrite a stored preference when opening a session or editing another field.
#[rustfmt::skip]
const THEMES: &[TerminalTheme] = &[
    theme("Terust Dark", "Termius Dark", 0x101c28, 0xacebd2, 0x41dfab),
    theme("Terust Light", "Termius Light", 0xf2f8fa, 0x163044, 0x007963),
    theme("Blue Laser", "Hacker Blue", 0x06142a, 0x8bdaff, 0x36abfe),
    theme("Green Laser", "Hacker Green", 0x071a15, 0x7ef4ad, 0x47c87e),
    theme("Red Laser", "Hacker Red", 0x260e19, 0xff9f9b, 0xff6070),
    theme("Harbor Fog", "Light Owl", 0xe4f1f8, 0x192f48, 0x3762a0),
    theme("Harbor Lights", "Night Owl", 0x0b2231, 0xcde9fa, 0x69d8ee),
    theme("Graphite", "Flexoki Dark", 0x201f21, 0xe4ddd5, 0xeabe86),
    theme("Vellum", "Flexoki Light", 0xeee7d6, 0x483524, 0x795824),
    theme("Deep Current", "Kanagawa Wave", 0x162639, 0xcfe5e7, 0x7de2c1),
    theme("Flint", "Kanagawa Dragon", 0x1b1e1b, 0xdedfcf, 0xc3e383),
    theme("River Stone", "Kanagawa Lotus", 0xe9eedc, 0x2b3926, 0x38675a),
    theme("Cedar", "Everforest Dark", 0x162724, 0xc2dfc8, 0xaad373),
    theme("Birch", "Everforest Light", 0xf6f6e7, 0x253826, 0x587029),
    theme("Night Bloom", "Dracula", 0x221933, 0xf3ddff, 0xe490fe),
    theme("Iris", "Aura", 0x241f38, 0xe6e1ff, 0xad97ff),
    theme("Mulberry", "Rosé Pine", 0x281929, 0xf5d5e9, 0xf49cae),
    theme("Damson", "Rosé Pine Moon", 0x322337, 0xf2d6ea, 0xf69bc9),
    theme("Petals", "Rosé Pine Dawn", 0xfaedf2, 0x512743, 0x92375a),
    theme("Blueprint", "Cobalt2", 0x092549, 0xddebff, 0xfdd878),
    theme("Reed", "Ayu Dark", 0x101f22, 0xd2e7e3, 0xe8c260),
    theme("Linen", "Ayu Light", 0xfff7eb, 0x382b25, 0x9d5b17),
    theme("Pulse", "Cyberpunk", 0x280e42, 0xede8ff, 0x60efec),
    theme("Signal", "Cyberpunk Scarlet", 0x210f23, 0xf9dfed, 0xfa5069),
    theme("Copper", "Romania Night", 0x221c1a, 0xf2ddcb, 0xf9a371),
    theme("Clay", "Romania Day", 0xf7e6d9, 0x4e3027, 0x984129),
    theme("Merlot", "Aubergine", 0x331327, 0xf6dced, 0xfa91b0),
    theme("Apricot", "Peach Fresh", 0xffe1c5, 0x482e27, 0x9a3e23),
    theme("Arcade", "1984 Dark", 0x171038, 0xf2dbff, 0xfc8ee4),
    theme("Bubblegum", "1984 Light", 0xfce7ff, 0x39215e, 0x9b2971),
    theme("Powder", "Winter Day", 0xeef3ff, 0x1a3247, 0x14597d),
    theme("Frost", "Winter Night", 0x172738, 0xd7edff, 0x90c9ff),
    theme("Overpass", "Tokyo Night", 0x181e36, 0xd6daff, 0xff9ca5),
    theme("Crosswalk", "Tokyo Day", 0xeaeafe, 0x202e52, 0x5551b9),
    theme("Chai", "Catppuccin Latte", 0xfff2e1, 0x523627, 0x9f4748),
    theme("Espresso", "Catppuccin Mocha", 0x291d1e, 0xf2e0d7, 0xe4a58c),
    theme("Fireflies", "Diwali", 0x281825, 0xffeec7, 0xf6ae34),
    theme("Cask", "Movember", 0x271d14, 0xf0e1b4, 0xeabe66),
    theme("Workbench", "Atom One Dark", 0x202831, 0xe2e9f4, 0x97d8ff),
    theme("Drafting Paper", "Atom One Light", 0xf5f7fb, 0x28364b, 0x296db1),
    theme("Embers", "Halloween", 0x25170e, 0xffdcba, 0xff9339),
    theme("Marigold", "Dia De Muertos", 0xfff4d0, 0x4f3224, 0x9c491a),
    theme("Sable", "Gruvbox Dark", 0x24211d, 0xe6d8b8, 0xd4ca69),
    theme("Sand", "Gruvbox Light", 0xf9e9be, 0x383325, 0x655419),
    theme("Alloy", "Material Dark", 0x1e272a, 0xc7e3ed, 0x61d1c4),
    theme("Zinc", "Material Light", 0xeaf2f4, 0x1f3541, 0x276e73),
    theme("Asphalt", "Manhattan", 0x1c1c20, 0xeaeae7, 0xf6ce48),
    theme("Coral", "Plastic World", 0xffdadb, 0x542431, 0x953157),
    theme("Ink", "Basic", 0xffffff, 0x111318, 0x294e88),
    theme("Phosphor", "Homebrew", 0x031105, 0x93f096, 0xc4ffa3),
    theme("Meadow", "Grass", 0x15371c, 0xe1ffc7, 0xc7f457),
    theme("Typeset", "Man Page", 0xfffce4, 0x292513, 0x756328),
    theme("Parchment", "Novel", 0xf5e1c6, 0x3b2619, 0x8d4e16),
    theme("Tide", "Ocean", 0x0b3356, 0xcfedff, 0x65edda),
    theme("Carbon", "Pro", 0x000000, 0xf2f2f2, 0xc6c9d1),
    theme("Canyon", "Red Sands", 0x371d18, 0xffe0c7, 0xfa9371),
    theme("Estuary", "Solarized Dark", 0x072a32, 0xc2e3dd, 0xf5ce6c),
    theme("Lagoon", "Solarized Light", 0xe5f6ec, 0x174642, 0x00776f),
    theme("Chrome", "Silver Aerogel", 0xdce1e6, 0x1e2e38, 0x2b5e77),
    theme("Lime", "Monokai", 0x1e251d, 0xeef5dd, 0xc8f760),
    theme("Iceberg", "Nord Light", 0xe2eef6, 0x203752, 0x385597),
    theme("Fjord", "Nord Dark", 0x1f2c40, 0xdae4f9, 0x89dfdf),
    theme("Basalt", "Octocat Dark", 0x12171f, 0xe1e6ef, 0x5eabff),
    theme("Quartz", "Octocat Light", 0xfafafd, 0x252635, 0x314eaf),
];

// Use locally installed typefaces only.
const PREFERRED_FONTS: &[&str] = &[
    "Source Code Pro",
    "JetBrains Mono",
    "Fira Code",
    "Fira Mono",
    "Cascadia Code",
    #[cfg(windows)]
    "Cascadia Mono",
    #[cfg(windows)]
    "Consolas",
    "MesloLGS NF",
    "Meslo",
    "SF Mono",
    "Menlo",
    "Monaco",
    "PT Mono",
    "Courier New",
    "Courier",
    "Ubuntu Mono",
    #[cfg(target_os = "linux")]
    "Liberation Mono",
    #[cfg(target_os = "linux")]
    "Noto Sans Mono",
    "Inconsolata",
    "DejaVu Sans Mono",
    "Anonymous Pro",
    "Andale Mono",
];

pub(crate) fn all() -> &'static [TerminalTheme] {
    THEMES
}

pub(crate) fn lookup(name: &str) -> &'static TerminalTheme {
    THEMES
        .iter()
        .find(|theme| {
            theme.name.eq_ignore_ascii_case(name) || theme.legacy.eq_ignore_ascii_case(name)
        })
        .unwrap_or(&THEMES[0])
}

pub(crate) fn available_fonts(cx: &App) -> Vec<String> {
    let installed = cx.text_system().all_font_names();
    let mut fonts: Vec<String> = PREFERRED_FONTS
        .iter()
        .filter(|candidate| {
            installed
                .iter()
                .any(|name| name.eq_ignore_ascii_case(candidate))
        })
        .map(|name| (*name).to_owned())
        .collect();
    if fonts.is_empty() {
        fonts.push(MONO_FALLBACKS[0].to_owned());
    }
    fonts
}

#[cfg(target_os = "linux")]
const MONO_FALLBACKS: &[&str] = &[
    "DejaVu Sans Mono",
    "Liberation Mono",
    "Ubuntu Mono",
    "Noto Sans Mono",
];
#[cfg(windows)]
const MONO_FALLBACKS: &[&str] = &["Consolas", "Cascadia Mono", "Cascadia Code", "Courier New"];
#[cfg(not(any(target_os = "linux", windows)))]
const MONO_FALLBACKS: &[&str] = &["Menlo", "Monaco", "PT Mono", "Courier New", "Courier"];

pub(crate) const UI_MONO: &str = MONO_FALLBACKS[0];

pub(crate) const META_LABEL: &str = if cfg!(target_os = "macos") {
    "Use Option as Meta key"
} else {
    "Use Alt as Meta key"
};

pub(crate) fn resolve_font_family(requested: &str, cx: &App) -> String {
    resolve_installed(requested, &cx.text_system().all_font_names())
}

fn resolve_installed(requested: &str, installed: &[String]) -> String {
    if let Some(exact) = installed
        .iter()
        .find(|name| name.eq_ignore_ascii_case(requested))
    {
        return exact.clone();
    }
    for fallback in MONO_FALLBACKS {
        if let Some(found) = installed
            .iter()
            .find(|name| name.eq_ignore_ascii_case(fallback))
        {
            return found.clone();
        }
    }
    MONO_FALLBACKS[0].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use terust_model::TerminalSettings;

    #[test]
    fn unavailable_fonts_use_an_installed_platform_monospace() {
        let installed = [MONO_FALLBACKS[1].to_owned(), "Fira Code".to_owned()];
        assert_eq!(
            resolve_installed("unavailable", &installed),
            MONO_FALLBACKS[1]
        );
        assert_eq!(resolve_installed("fira code", &installed), "Fira Code");
    }

    #[test]
    fn legacy_names_resolve_without_shadowing_new_themes() {
        assert_eq!(all().len(), 64);
        assert_eq!(lookup("").name, TerminalSettings::DEFAULT_THEME);
        assert_eq!(lookup("Termius Light").name, "Terust Light");
        assert_eq!(lookup("TERMIUS DARK").name, "Terust Dark");
        assert_eq!(lookup("Hacker Green").name, "Green Laser");
        let mut names = std::collections::HashSet::new();
        for theme in all() {
            for name in [theme.name, theme.legacy] {
                assert!(names.insert(name.to_ascii_lowercase()));
                assert_eq!(lookup(name), theme);
            }
        }
    }

    #[test]
    fn terminal_text_stays_legible_in_every_theme() {
        fn luminance(rgb: u32) -> f64 {
            let channel = |shift: u32| {
                let x = ((rgb >> shift) & 255) as f64 / 255.;
                if x <= 0.04045 {
                    x / 12.92
                } else {
                    ((x + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
        }
        for theme in all() {
            let fg = luminance(theme.foreground);
            let bg = luminance(theme.background);
            let contrast = (fg.max(bg) + 0.05) / (fg.min(bg) + 0.05);
            assert!(contrast >= 4.5, "{}", theme.name);
        }
    }
}
