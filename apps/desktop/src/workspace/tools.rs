use super::{SidePanel, Workspace};
use crate::theme::Palette;
use crate::{
    icons::icon,
    ui::{col, row},
};
use gpui::{prelude::*, *};
use gpui_component::input::Input;
use terust_terminal::Find;

impl Workspace {
    pub(super) fn terminal_tools(&self, panel: SidePanel, cx: &mut Context<Self>) -> Div {
        let (p, frame) = self.session_colors(cx);
        if panel == SidePanel::Snippets {
            self.snippets
                .update(cx, |s, cx| s.set_terminal_colors(p, cx));
        }
        let mut nav = row().h(px(50.)).flex_none().px(px(10.)).gap(px(10.));
        for (kind, id, glyph, label) in [
            (
                SidePanel::Search,
                "terminal-productivity",
                "rocket",
                "Productivity",
            ),
            (
                SidePanel::Snippets,
                "terminal-snippets",
                "braces",
                "Snippets",
            ),
            (
                SidePanel::Appearance,
                "terminal-appearance",
                "palette",
                "Themes",
            ),
        ] {
            let selected = kind == panel;
            nav = nav.child(
                row()
                    .id(id)
                    .debug_selector(move || id.into())
                    .cursor_pointer()
                    .justify_center()
                    .size(px(30.))
                    .rounded(px(10.))
                    .when(selected, |s| s.bg(rgb(p.connected_tab)))
                    .hover(move |s| s.bg(rgb(p.line)))
                    .child(icon(
                        glyph,
                        17.,
                        if selected { p.connected } else { p.muted },
                    ))
                    .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(label).build(w, cx))
                    .on_click(cx.listener(move |workspace, _, w, cx| {
                        workspace.set_side_panel(Some(kind), w, cx)
                    })),
            );
        }
        col()
            .w(px(310.))
            .bg(rgb(frame))
            .flex_none()
            .h_full()
            .pr(px(10.))
            .pt(px(1.))
            .pb(px(10.))
            .child(
                col()
                    .debug_selector(|| "terminal-tools".into())
                    .size_full()
                    .bg(rgb(p.tools))
                    .text_color(rgb(p.ink))
                    .rounded(px(10.))
                    .overflow_hidden()
                    .when(
                        panel != SidePanel::Snippets || !self.snippets.read(cx).drawer_open(),
                        |s| s.child(nav),
                    )
                    .child(div().flex_1().min_h_0().child(match panel {
                        SidePanel::Search => self.search_panel(p, cx).into_any_element(),
                        SidePanel::Snippets => self.snippets.clone().into_any_element(),
                        SidePanel::Appearance => self.appearance_panel(p, cx).into_any_element(),
                    })),
            )
    }

    fn search_panel(&self, p: &'static Palette, cx: &mut Context<Self>) -> Div {
        let Some(active) = &self.active else {
            return div();
        };
        let input = &active.read(cx).search;
        let mut search = row()
            .id("terminal-search")
            .debug_selector(|| "terminal-search".into())
            .on_action(|_: &gpui_component::input::Enter, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
            })
            .w_full()
            .h(px(30.))
            .rounded(px(10.))
            .pl(px(10.))
            .pr(px(8.))
            .gap(px(6.))
            .bg(rgb(p.tool_card))
            .text_color(rgb(p.connected))
            .child(icon("search", 18., p.connected))
            .child(
                Input::new(input)
                    .appearance(false)
                    .bordered(false)
                    .text_size(px(12.))
                    .px_0()
                    .min_w_0()
                    .flex_1(),
            );
        for (step, id, glyph) in [
            (Find::Previous, "terminal-previous", "chevron-up"),
            (Find::Next, "terminal-next", "chevron-down"),
        ] {
            search = search.child(
                row()
                    .id(id)
                    .debug_selector(move || id.into())
                    .justify_center()
                    .cursor_pointer()
                    .size(px(18.))
                    .child(icon(glyph, 13., p.muted))
                    .on_click(cx.listener(move |workspace, _, w, cx| {
                        if let Some(active) = &workspace.active {
                            active.update(cx, |t, cx| {
                                t.find(step, cx);
                                t.search.focus_handle(cx).focus(w);
                            });
                        }
                    })),
            );
        }
        col()
            .p(px(10.))
            .gap(px(10.))
            .text_color(rgb(p.muted))
            .child(TerminalInput(search.into_any_element(), p, p.connected))
            .child(div().h(px(1.)).bg(rgb(p.line)))
            .child(
                row()
                    .gap_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Autocomplete")
                    .child(
                        div()
                            .border_1()
                            .border_color(rgb(p.edge))
                            .px_1()
                            .text_size(px(10.))
                            .rounded_sm()
                            .child("BETA"),
                    )
                    .child(div().flex_1())
                    .child("Disabled"),
            )
    }
}

// gpui-component 0.5 reads its foreground directly from Theme while shaping
// input text, ignoring the parent's text_color. Limit the palette change to
// this row's synchronous text shaping and caret paint.
pub(crate) struct TerminalInput(pub AnyElement, pub &'static Palette, pub u32);

impl IntoElement for TerminalInput {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for TerminalInput {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        w: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.0.request_layout(w, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        w: &mut Window,
        cx: &mut App,
    ) {
        use gpui_component::Theme;
        let colors = &mut Theme::global_mut(cx).colors;
        let original = (colors.foreground, colors.muted_foreground);
        colors.foreground = rgb(self.2).into();
        colors.muted_foreground = rgb(self.1.muted).into();
        self.0.prepaint(w, cx);
        let colors = &mut Theme::global_mut(cx).colors;
        (colors.foreground, colors.muted_foreground) = original;
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        w: &mut Window,
        cx: &mut App,
    ) {
        use gpui_component::Theme;
        let original = Theme::global(cx).colors.caret;
        Theme::global_mut(cx).colors.caret = rgb(self.2).into();
        self.0.paint(w, cx);
        Theme::global_mut(cx).colors.caret = original;
    }
}
