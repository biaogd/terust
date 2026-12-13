//! Desktop chrome. ANSI colours and terminal previews belong to terminal::themes.
use gpui::{App, rgb};
use gpui_component::{Theme, ThemeMode};
use std::cell::Cell;

pub(crate) struct Palette {
    pub canvas: u32,
    pub surface: u32,
    pub card: u32,
    pub ink: u32,
    pub muted: u32,
    pub placeholder: u32,
    pub disabled: u32,
    pub edge: u32,
    pub line: u32,
    pub selected: u32,
    pub hover: u32,
    pub key: u32,
    pub control: u32,
    pub segment: u32,
    pub segment_text: u32,
    pub separator: u32,
    pub badge: u32,
    pub highlight: u32,
    pub highlight_hover: u32,
    pub error: u32,
    pub error_bg: u32,
    pub error_edge: u32,
    pub warning: u32,
    pub warning_bg: u32,
    pub success: u32,
    pub success_bg: u32,
    pub info: u32,
    pub info_bg: u32,
    pub tag: u32,
    pub tag_text: u32,
    pub titlebar: u32,
    pub tab: u32,
    pub active_tab: u32,
    pub terminal_frame: u32,
    pub terminal_tab: u32,
    pub connected_tab: u32,
    pub connected: u32,
    pub tools: u32,
    pub tool_card: u32,
    pub tool_hover: u32,
    pub files: u32,
    pub table_header: u32,
}

const LIGHT: Palette = Palette {
    canvas: 0xecf1f2,
    surface: 0xf7f9fa,
    card: 0xffffff,
    ink: 0x171b2c,
    muted: 0x72838c,
    placeholder: 0x7d8e96,
    disabled: 0x97a8af,
    edge: 0xd7dfe3,
    line: 0xe1e6ec,
    selected: 0xe5ebed,
    hover: 0xeef2f3,
    key: 0xffffff,
    control: 0xe5ebed,
    segment: 0xecf1f2,
    segment_text: 0x7d8e96,
    separator: 0xcbd4d9,
    badge: 0x104773,
    highlight: 0xe8f3fe,
    highlight_hover: 0xdbeeff,
    error: 0xb53c38,
    error_bg: 0xffeee9,
    error_edge: 0xf2b8b8,
    warning: 0x946014,
    warning_bg: 0xfff1d9,
    success: 0x107655,
    success_bg: 0xd7f3e9,
    info: 0x186bb2,
    info_bg: 0xdceefa,
    tag: 0xebe9fe,
    tag_text: 0x6151cc,
    titlebar: 0x2e344a,
    tab: 0x383e53,
    active_tab: 0x45495e,
    terminal_frame: 0xecf1f2,
    terminal_tab: 0xe0e5e6,
    connected_tab: 0xd7f3e9,
    connected: 0x137749,
    tools: 0xf5fafa,
    tool_card: 0xe5ebed,
    tool_hover: 0xd7dde0,
    files: 0xf3f6f9,
    table_header: 0xedf1f4,
};

const DARK: Palette = Palette {
    canvas: 0x1e2032,
    surface: 0x282a3d,
    card: 0x282a3d,
    ink: 0xf9faff,
    muted: 0x9ca2b6,
    placeholder: 0x8d91a5,
    disabled: 0x777d94,
    edge: 0x41465b,
    line: 0x323549,
    selected: 0x3e4158,
    hover: 0x33374b,
    key: 0x454a60,
    control: 0x3d4054,
    segment: 0x5a6076,
    segment_text: 0xf9faff,
    separator: 0x898fa4,
    badge: 0x164775,
    highlight: 0x263e59,
    highlight_hover: 0x304b69,
    error: 0xffa19d,
    error_bg: 0x50333f,
    error_edge: 0x824855,
    warning: 0xffce83,
    warning_bg: 0x483b32,
    success: 0x65e0ac,
    success_bg: 0x1d3e40,
    info: 0x85c6ff,
    info_bg: 0x233755,
    tag: 0x403963,
    tag_text: 0xc5baff,
    titlebar: 0x393c4b,
    tab: 0x434553,
    active_tab: 0x4e505d,
    terminal_frame: 0x141729,
    terminal_tab: 0x202438,
    connected_tab: 0x1b3737,
    connected: 0x35c97a,
    tools: 0x1b1e2d,
    tool_card: 0x24283b,
    tool_hover: 0x2c3249,
    files: 0x1e2032,
    table_header: 0x1e2032,
};

// GPUI builds and paints all windows on the UI thread. Stateless element
// builders (including hover callbacks) have no App argument. Keep only the
// resolved palette here, never a second copy of the user's preference.
thread_local! {
    static CURRENT: Cell<&'static Palette> = const { Cell::new(&LIGHT) };
}

pub(crate) fn palette() -> &'static Palette {
    CURRENT.get()
}

pub(crate) fn for_terminal(background: u32) -> &'static Palette {
    let c = rgb(background);
    if 0.299 * c.r + 0.587 * c.g + 0.114 * c.b < 0.5 {
        &DARK
    } else {
        &LIGHT
    }
}

// Clear the app override before querying the system when switching back to Auto.
#[cfg(target_os = "macos")]
pub(crate) fn set_native_appearance(mode: crate::preferences::Appearance) {
    use crate::preferences::Appearance;
    use objc2::MainThreadMarker;
    use objc2_app_kit::{
        NSAppearance, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication,
    };

    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    let appearance = match mode {
        Appearance::Auto => None,
        // AppKit exports both names as immutable NSString constants.
        Appearance::Light => NSAppearance::appearanceNamed(unsafe { NSAppearanceNameAqua }),
        Appearance::Dark => NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua }),
    };
    NSApplication::sharedApplication(main).setAppearance(appearance.as_deref());
}

pub(crate) fn apply(dark: bool, cx: &mut App) {
    let (mode, p) = if dark {
        (ThemeMode::Dark, &DARK)
    } else {
        (ThemeMode::Light, &LIGHT)
    };
    CURRENT.set(p);
    Theme::change(mode, None, cx);
    let c = &mut Theme::global_mut(cx).colors;
    c.background = rgb(p.surface).into();
    c.foreground = rgb(p.ink).into();
    c.muted = rgb(p.hover).into();
    c.muted_foreground = rgb(p.placeholder).into();
    c.border = rgb(p.edge).into();
    c.input = c.border;
    c.popover = c.background;
    c.popover_foreground = c.foreground;
    c.accent = c.muted;
    c.accent_foreground = c.foreground;
    c.list = c.background;
    c.list_hover = c.muted;
    c.list_active = rgb(p.selected).into();
    c.ring = rgb(0x2191f5).into();
    c.caret = c.foreground;
    cx.refresh_windows();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::Appearance;
    use gpui::WindowAppearance::{Dark, Light, VibrantDark, VibrantLight};

    #[test]
    fn only_auto_uses_system_appearance() {
        for system in [Dark, Light, VibrantDark, VibrantLight] {
            assert!(Appearance::Dark.dark(system));
            assert!(!Appearance::Light.dark(system));
            assert_eq!(
                Appearance::Auto.dark(system),
                matches!(system, Dark | VibrantDark)
            );
        }
    }

    #[test]
    fn terminal_controls_follow_the_selected_terminal_palette() {
        use crate::terminal::themes::lookup;
        assert_eq!(
            for_terminal(lookup("Terust Dark").background).tools,
            DARK.tools
        );
        assert_eq!(
            for_terminal(lookup("Terust Light").background).tools,
            LIGHT.tools
        );
    }
}
