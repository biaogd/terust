use super::{SidePanel, Workspace};
use crate::theme::Palette;
use crate::{
    icons::icon,
    terminal::themes::{self, TerminalTheme},
    ui::*,
};
use gpui::{prelude::*, *};
use terust_model::TerminalSettings;

const PANEL_ACTIVE: u32 = 0x2688f4;
const PANEL_GREEN: u32 = 0x21b568;

pub(super) struct Defaults(pub TerminalSettings);
impl Global for Defaults {}

impl Workspace {
    pub(super) fn appearance_panel(
        &self,
        p: &'static Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let settings = &self.terminal_settings;
        let active_theme_name = self
            .active
            .as_ref()
            .map(|t| t.read(cx).active_theme().name)
            .unwrap_or_else(|| themes::lookup(&settings.theme).name);
        let fonts = themes::available_fonts(cx);
        let active_font = themes::resolve_font_family(&settings.font_family, cx);
        let font_size = self
            .active
            .as_ref()
            .map(|t| t.read(cx).effective_font_size())
            .unwrap_or(settings.font_size);

        col()
            .id("terminal-appearance-panel")
            .debug_selector(|| "terminal-appearance-panel".into())
            .size_full()
            .bg(rgb(p.tools))
            .text_color(rgb(p.ink))
            .child(
                col()
                    .id("terminal-appearance-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_3()
                    .gap_4()
                    .child(
                        row()
                            .id("terminal-font")
                            .debug_selector(|| "terminal-font".into())
                            .h(px(30.))
                            .justify_between()
                            .cursor_pointer()
                            .child("Font")
                            .child(icon(
                                if self.font_expanded {
                                    "chevron-up"
                                } else {
                                    "chevron-down"
                                },
                                14.,
                                p.muted,
                            ))
                            .on_click(cx.listener(|ws, _, _, cx| {
                                ws.font_expanded = !ws.font_expanded;
                                ws.font_menu_open = false;
                                cx.notify();
                            })),
                    )
                    .when(self.font_expanded, |body| {
                        body.child(
                            col()
                                .gap_1()
                                .child(
                                    row()
                                        .id("terminal-font-picker")
                                        .debug_selector(|| "terminal-font-picker".into())
                                        .h(px(34.))
                                        .px_3()
                                        .rounded_md()
                                        .border_1()
                                        .border_color(rgb(if self.font_menu_open {
                                            PANEL_ACTIVE
                                        } else {
                                            p.line
                                        }))
                                        .bg(rgb(p.tool_card))
                                        .cursor_pointer()
                                        .justify_between()
                                        .child(
                                            div()
                                                .truncate()
                                                .text_size(px(13.))
                                                .child(active_font.clone()),
                                        )
                                        .child(icon(
                                            if self.font_menu_open {
                                                "chevron-up"
                                            } else {
                                                "chevron-down"
                                            },
                                            12.,
                                            p.muted,
                                        ))
                                        .on_click(cx.listener(|workspace, _, _, cx| {
                                            workspace.font_menu_open = !workspace.font_menu_open;
                                            cx.notify();
                                        })),
                                )
                                .when(self.font_menu_open, |section| {
                                    section.child(
                                        col()
                                            .id("terminal-font-list")
                                            .max_h(px(180.))
                                            .overflow_y_scroll()
                                            .p_1()
                                            .gap_1()
                                            .rounded_md()
                                            .border_1()
                                            .border_color(rgb(p.line))
                                            .bg(rgb(p.tool_card))
                                            .children(fonts.into_iter().map(|family| {
                                                let selected =
                                                    family.eq_ignore_ascii_case(&active_font);
                                                let pick = family.clone();
                                                row()
                                                    .id(SharedString::from(format!(
                                                        "font-{family}"
                                                    )))
                                                    .debug_selector({
                                                        let family = family.clone();
                                                        move || format!("font-{family}")
                                                    })
                                                    .h(px(28.))
                                                    .px_2()
                                                    .rounded_sm()
                                                    .cursor_pointer()
                                                    .when(selected, |r| {
                                                        r.bg(rgb(PANEL_ACTIVE))
                                                            .text_color(rgb(0xffffff))
                                                    })
                                                    .hover(move |s| {
                                                        if selected {
                                                            s
                                                        } else {
                                                            s.bg(rgb(p.tool_hover))
                                                        }
                                                    })
                                                    .child(
                                                        div()
                                                            .font_family(family.clone())
                                                            .text_size(px(12.))
                                                            .child(family),
                                                    )
                                                    .on_click(cx.listener(
                                                        move |workspace, _, _, cx| {
                                                            workspace.font_menu_open = false;
                                                            let mut next =
                                                                workspace.terminal_settings.clone();
                                                            next.font_family = pick.clone();
                                                            workspace
                                                                .update_terminal_settings(next, cx);
                                                        },
                                                    ))
                                            })),
                                    )
                                }),
                        )
                        // Font Size section
                        .child(
                            col().gap_1().child(section_label(p, "Text Size")).child(
                                row()
                                    .h(px(34.))
                                    .px_2()
                                    .gap_2()
                                    .rounded_md()
                                    .border_1()
                                    .border_color(rgb(p.line))
                                    .bg(rgb(p.tool_card))
                                    .child(stepper_button(p, "font-size-dec", "−").on_click(
                                        cx.listener(|workspace, _, _, cx| {
                                            let mut next = workspace.terminal_settings.clone();
                                            next.font_size = next
                                                .font_size
                                                .saturating_sub(1)
                                                .max(TerminalSettings::MIN_FONT_SIZE);
                                            workspace.update_terminal_settings(next, cx);
                                        }),
                                    ))
                                    .child(
                                        div()
                                            .flex_1()
                                            .text_center()
                                            .text_size(px(13.))
                                            .debug_selector(|| "terminal-font-size-value".into())
                                            .child(format!("{font_size} pt")),
                                    )
                                    .child(stepper_button(p, "font-size-inc", "+").on_click(
                                        cx.listener(|workspace, _, _, cx| {
                                            let mut next = workspace.terminal_settings.clone();
                                            next.font_size = next
                                                .font_size
                                                .saturating_add(1)
                                                .min(TerminalSettings::MAX_FONT_SIZE);
                                            workspace.update_terminal_settings(next, cx);
                                        }),
                                    ))
                                    .when(font_size != TerminalSettings::DEFAULT_FONT_SIZE, |r| {
                                        r.child(
                                            div()
                                                .id("font-size-reset")
                                                .debug_selector(|| "font-size-reset".into())
                                                .px_2()
                                                .py_1()
                                                .rounded_sm()
                                                .cursor_pointer()
                                                .text_size(px(11.))
                                                .text_color(rgb(p.muted))
                                                .hover(move |s| {
                                                    s.bg(rgb(p.tool_hover)).text_color(rgb(p.ink))
                                                })
                                                .child("Reset")
                                                .on_click(cx.listener(|workspace, _, _, cx| {
                                                    let mut next =
                                                        workspace.terminal_settings.clone();
                                                    next.font_size =
                                                        TerminalSettings::DEFAULT_FONT_SIZE;
                                                    workspace.update_terminal_settings(next, cx);
                                                })),
                                        )
                                    }),
                            ),
                        )
                    })
                    // Keep the existing local behavior controls available.
                    .child(
                        col()
                            .gap_2()
                            .child(section_label(p, "BEHAVIOR"))
                            .child(
                                toggle_row(
                                    p,
                                    "toggle-bright-bold",
                                    "Use bright colours for bold text",
                                    settings.brighten_bold_text,
                                )
                                .on_click(cx.listener(
                                    |workspace, _, _, cx| {
                                        let mut next = workspace.terminal_settings.clone();
                                        next.brighten_bold_text = !next.brighten_bold_text;
                                        workspace.update_terminal_settings(next, cx);
                                    },
                                )),
                            )
                            .child(
                                toggle_row(
                                    p,
                                    "toggle-option-meta",
                                    crate::terminal::themes::META_LABEL,
                                    settings.option_is_meta,
                                )
                                .on_click(cx.listener(
                                    |workspace, _, _, cx| {
                                        let mut next = workspace.terminal_settings.clone();
                                        next.option_is_meta = !next.option_is_meta;
                                        workspace.update_terminal_settings(next, cx);
                                    },
                                )),
                            )
                            .child(
                                toggle_row(
                                    p,
                                    "toggle-right-click-paste",
                                    "Right click to paste",
                                    settings.right_click_to_paste,
                                )
                                .on_click(cx.listener(
                                    |workspace, _, _, cx| {
                                        let mut next = workspace.terminal_settings.clone();
                                        next.right_click_to_paste = !next.right_click_to_paste;
                                        workspace.update_terminal_settings(next, cx);
                                    },
                                )),
                            ),
                    )
                    .child(col().gap_2().child(section_label(p, "Themes")).children(
                        themes::all().iter().map(|theme| {
                            let selected = theme.name.eq_ignore_ascii_case(active_theme_name);
                            let name = theme.name;
                            theme_item(p, theme, selected).on_click(cx.listener(
                                move |workspace, _, _, cx| {
                                    let mut next = workspace.terminal_settings.clone();
                                    next.theme = name.to_owned();
                                    if let Some(active) = &workspace.active {
                                        active.update(cx, |t, cx| t.set_theme_override(None, cx));
                                    }
                                    workspace.update_terminal_settings(next, cx);
                                },
                            ))
                        }),
                    )),
            )
    }

    pub(super) fn set_side_panel(
        &mut self,
        panel: Option<SidePanel>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.side_panel = panel;
        if let Some(panel) = panel {
            self.last_panel = panel;
        }
        self.font_menu_open = false;
        match panel {
            Some(SidePanel::Search) => {
                if let Some(active) = &self.active {
                    let search = active.read(cx).search.clone();
                    let hint = super::settings::shortcut_hint("find", cx);
                    let label = if hint.is_empty() {
                        "Search terminal".to_owned()
                    } else {
                        format!("Search terminal - {}", hint.replace('+', " + "))
                    };
                    search.update(cx, |input, cx| input.set_placeholder(label, w, cx));
                    search.focus_handle(cx).focus(w);
                    self.select_search = true;
                }
            }
            Some(SidePanel::Snippets) => {
                // Keep typing in the shell unless the library opens an editor or a search.
                if let Some(active) = &self.active {
                    active.read(cx).take_focus(w, cx);
                }
                self.snippets.update(cx, |library, cx| library.open(w, cx));
            }
            Some(SidePanel::Appearance) | None => {
                if let Some(active) = &self.active {
                    active.read(cx).take_focus(w, cx);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn update_terminal_settings(
        &mut self,
        settings: TerminalSettings,
        cx: &mut Context<Self>,
    ) {
        let settings = settings.normalized();
        if let Err(error) = self.hosts.read(cx).save_terminal_settings(&settings) {
            self.hosts
                .update(cx, |page, cx| page.report_error(error.to_string(), cx));
            return;
        }
        self.apply_defaults(&settings, cx);
        cx.set_global(Defaults(settings));
    }

    pub(super) fn apply_defaults(&mut self, settings: &TerminalSettings, cx: &mut Context<Self>) {
        if self.terminal_settings == *settings {
            return;
        }
        self.terminal_settings = settings.clone();
        for (_, terminal) in &self.tabs {
            terminal.update(cx, |t, cx| t.apply_settings(settings, cx));
        }
        cx.notify();
    }
}

fn section_label(p: &'static Palette, label: &'static str) -> Div {
    div()
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(p.muted))
        .child(label)
}

fn stepper_button(p: &'static Palette, id: &'static str, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .size(px(24.))
        .rounded_sm()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .bg(rgb(p.tools))
        .hover(move |s| s.bg(rgb(p.tool_hover)))
        .child(label)
}

fn toggle_row(
    p: &'static Palette,
    id: &'static str,
    label: &'static str,
    checked: bool,
) -> Stateful<Div> {
    row()
        .id(id)
        .debug_selector(move || id.into())
        .w_full()
        .px_2()
        .py_2()
        .gap_2()
        .rounded_md()
        .bg(rgb(p.tool_card))
        .hover(move |s| s.bg(rgb(p.tool_hover)))
        .cursor_pointer()
        .justify_between()
        .child(div().flex_1().text_size(px(12.5)).child(label))
        .child(
            row()
                .w(px(34.))
                .h(px(18.))
                .px(px(2.))
                .rounded_full()
                .flex_none()
                .bg(rgb(if checked { PANEL_GREEN } else { p.control }))
                .when(checked, |track| track.justify_end())
                .child(div().size(px(14.)).rounded_full().bg(rgb(0xffffff))),
        )
}

fn theme_item(p: &'static Palette, theme: &TerminalTheme, selected: bool) -> Stateful<Div> {
    let [bg, fg, accent, blue] = theme.preview_colors();
    let name = theme.name;
    let bar = |w: f32, color: u32| div().w(px(w)).h(px(3.)).rounded_sm().bg(rgb(color));
    row()
        .id(SharedString::from(format!("terminal-theme-{name}")))
        .debug_selector(move || format!("terminal-theme-{name}"))
        .w_full()
        .h(px(46.))
        .px_2()
        .gap_2()
        .rounded_md()
        .cursor_pointer()
        .border_1()
        .border_color(rgb(if selected { PANEL_ACTIVE } else { p.line }))
        .bg(rgb(if selected { p.tool_hover } else { p.tool_card }))
        .hover(move |s| s.bg(rgb(p.tool_hover)))
        .child(
            col()
                .w(px(52.))
                .h(px(32.))
                .flex_none()
                .rounded_sm()
                .border_1()
                .border_color(rgb(fg))
                .bg(rgb(bg))
                .p(px(4.))
                .gap(px(3.))
                .child(bar(38., fg))
                .child(
                    row()
                        .gap(px(2.))
                        .child(bar(18., accent))
                        .child(bar(14., blue)),
                )
                .child(bar(24., fg)),
        )
        .child(
            div()
                .flex_1()
                .truncate()
                .text_size(px(13.))
                .text_color(rgb(if selected { 0xffffff } else { p.ink }))
                .child(name),
        )
}
