use super::*;

pub(super) struct Editor {
    key: Entity<InputState>,
    cache: bool,
    error: Option<&'static str>,
}

impl Editor {
    pub(super) fn new(w: &mut Window, cx: &mut Context<Panel>) -> Self {
        Self {
            key: cx.new(|cx| {
                InputState::new(w, cx)
                    .masked(true)
                    .placeholder("TypeSafe API key")
            }),
            cache: preferences::get(cx)
                .mcp_jev
                .as_ref()
                .is_some_and(|s| s.cache),
            error: None,
        }
    }
}

impl Panel {
    fn set_jev(&mut self, enable: bool, w: &mut Window, cx: &mut Context<Self>) {
        let settings = if enable {
            let value = self.jev.key.read(cx).value();
            let Ok(settings) = self.vault.seal_jev_key(value.trim(), self.jev.cache) else {
                self.jev.error = Some("Check the API key and unlock your system key store.");
                cx.notify();
                return;
            };
            Some(settings)
        } else {
            None
        };
        if preferences::change(cx, |p| p.mcp_jev = settings).is_ok() {
            // Drop the input's undo history along with its contents.
            self.jev = Editor::new(w, cx);
        } else {
            self.jev.error = Some("Could not save AI Command Review settings.");
        }
        cx.notify();
    }

    pub(super) fn jev_card(&self, p: Colors, cx: &Context<Self>) -> Div {
        let enabled = preferences::get(cx).mcp_jev.is_some();
        let note = |text: &'static str| {
            p.note(text)
                .w_full()
                .flex_none()
                .line_height(px(19.))
                .whitespace_normal()
        };
        let cache = checkbox("mcp-jev-cache")
            .debug_selector(|| "mcp-jev-cache".into())
            .checked(self.jev.cache)
            .label("Cache read-only decisions for 5 minutes")
            .on_click(cx.listener(|s, checked: &bool, _, cx| {
                if preferences::get(cx).mcp_jev.is_some()
                    && preferences::change(cx, |p| {
                        if let Some(settings) = &mut p.mcp_jev {
                            settings.cache = *checked;
                        }
                    })
                    .is_err()
                {
                    s.jev.error = Some("Could not save cache settings.");
                } else {
                    s.jev.cache = *checked;
                    s.jev.error = None;
                }
                cx.notify();
            }));
        let card = p.card().gap(px(10.))
            .child(
                row().gap_2()
                    .child(p.heading("AI Command Review"))
                    .child(p.note("jev-latest").flex_1())
                    .child(p.note(if enabled { "On" } else { "Off" })
                        .when(enabled, |d| d.text_color(rgb(p.success)))),
            )
            .child(note("For all agents using Ask Before Changes on this device, send unverified diagnostic templates to TypeSafe. Paths, search terms and output stay private."))
            .child(note("Jev can approve read-only checks above 90% confidence. Other results and 2-second timeouts require your approval."));
        let card = if enabled {
            card.child(
                row()
                    .justify_between()
                    .gap_2()
                    .flex_wrap()
                    .child(cache)
                    .child(
                        button("mcp-jev-save", "Disable and forget key")
                            .text_color(rgb(p.error))
                            .on_click(cx.listener(|s, _, w, cx| s.set_jev(false, w, cx))),
                    ),
            )
        } else {
            card.child(
                row()
                    .gap_2()
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .debug_selector(|| "mcp-jev-key".into())
                            .child(field(&self.jev.key)),
                    )
                    .child(
                        primary("mcp-jev-save", "Enable Jev")
                            .on_click(cx.listener(|s, _, w, cx| s.set_jev(true, w, cx))),
                    ),
            )
            .child(cache)
        };
        card.when_some(self.jev.error, |card, error| {
            card.child(note(error).text_color(rgb(p.error)))
        })
    }
}
