use super::view::{control, plural};
use super::*;

impl SnippetLibrary {
    pub(crate) fn drawer_open(&self) -> bool {
        self.draft.is_some() || self.picker.is_some() || self.history.is_some()
    }

    fn package_options(&self, cx: &App) -> Vec<(Option<i64>, String)> {
        let Some(d) = &self.draft else { return vec![] };
        let name = d.package_query.read(cx).value();
        let q = name.trim().to_lowercase();
        let mut options = self
            .packages
            .iter()
            .filter(|p| p.label.to_lowercase().contains(&q))
            .map(|p| (Some(p.id), p.label.clone()))
            .collect::<Vec<_>>();
        if !q.is_empty() && !options.iter().any(|(_, n)| n.to_lowercase() == q) {
            options.push((None, format!("Create \"{}\"", name.trim())));
        }
        options
    }

    fn choose_package(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(&(id, _)) = self.package_options(cx).get(index) else {
            return;
        };
        let Some(d) = &mut self.draft else { return };
        let id = if let Some(id) = id {
            id
        } else {
            match self
                .vault
                .save_snippet_package(None, &d.package_query.read(cx).value())
            {
                Ok(id) => id,
                Err(err) => {
                    self.report_error(err.to_string(), cx);
                    return;
                }
            }
        };
        d.package = Some(id);
        d.choosing = false;
        d.package_query
            .update(cx, |input, cx| input.set_value("", w, cx));
        d.script.focus_handle(cx).focus(w);
        self.changed(cx);
        self.updated(cx);
    }

    pub(super) fn package_key(
        &mut self,
        key: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let len = self.package_options(cx).len();
        let Some(d) = &mut self.draft else {
            return false;
        };
        let index = d.choice;
        match key {
            "up" => d.choice = index.saturating_sub(1),
            "down" => d.choice = (index + 1).min(len.saturating_sub(1)),
            "enter" | "tab" if len > 0 => self.choose_package(index, w, cx),
            "tab" => {
                d.choosing = false;
                d.script.focus_handle(cx).focus(w);
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    fn package_field(&self, d: &Draft, cx: &Context<Self>) -> Div {
        let p = self.terminal_colors.unwrap_or_else(|| palette());
        if let Some(id) = d.package {
            let label = self
                .packages
                .iter()
                .find(|p| p.id == id)
                .map(|p| p.label.clone())
                .unwrap_or_else(|| "Missing package".into());
            return row()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h(px(36.))
                        .px_2()
                        .flex()
                        .items_center()
                        .border_1()
                        .border_color(rgb(p.edge))
                        .rounded(px(10.))
                        .child(div().truncate().child(label)),
                )
                .child(
                    control("unassign-package")
                        .px_0()
                        .text_color(rgb(p.muted))
                        .child("Remove")
                        .on_click(cx.listener(|s, _, _, cx| {
                            if let Some(d) = &mut s.draft {
                                d.package = None;
                            }
                            s.changed(cx)
                        })),
                );
        }
        col()
            .w_full()
            .child(
                row()
                    .debug_selector(|| "snippet-package".into())
                    .h(px(36.))
                    .border_1()
                    .border_color(rgb(if d.choosing { BLUE } else { p.edge }))
                    .rounded(px(10.))
                    .child(
                        Input::new(&d.package_query)
                            .appearance(false)
                            .bordered(false)
                            .text_size(px(14.)),
                    ),
            )
            .when(d.choosing, |box_el| {
                box_el.child(
                    col()
                        .id("package-options")
                        .max_h(px(144.))
                        .overflow_y_scroll()
                        .children(self.package_options(cx).into_iter().enumerate().map(
                            |(i, (_, name))| {
                                row()
                                    .id(("package-choice", i))
                                    .debug_selector(move || format!("package-choice-{i}"))
                                    .h(px(32.))
                                    .px_2()
                                    .flex_none()
                                    .cursor_pointer()
                                    .rounded_md()
                                    .when(d.choice == i, |r| r.bg(rgb(p.selected)))
                                    .hover(move |r| r.bg(rgb(p.hover)))
                                    .child(div().truncate().child(name))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |s, _, w, cx| {
                                            w.prevent_default();
                                            s.choose_package(i, w, cx)
                                        }),
                                    )
                            },
                        )),
                )
            })
    }

    fn form(&self, d: &Draft, w: &Window, cx: &Context<Self>) -> Div {
        let p = self.terminal_colors.unwrap_or_else(|| palette());
        let mut fields = col()
            .w_full()
            .flex_none()
            .gap(px(10.))
            .when(!self.terminal, |c| {
                c.rounded(px(12.)).p(px(15.)).bg(rgb(p.surface))
            })
            .child(outlined_field_in(
                self.terminal_colors,
                "snippet-label",
                if d.package_form {
                    "Label"
                } else {
                    "Action description"
                },
                false,
                &d.label,
                false,
                false,
                false,
                36.,
                w,
                cx,
            ));
        if !d.package_form {
            fields = fields.child(self.package_field(d, cx)).child(
                outlined_field_in(
                    self.terminal_colors,
                    "snippet-script",
                    "Script",
                    true,
                    &d.script,
                    true,
                    false,
                    false,
                    126.,
                    w,
                    cx,
                )
                .font_family(crate::terminal::themes::UI_MONO),
            );
        }
        col()
            .flex_1()
            .min_h_0()
            .child(
                col()
                    .id("snippet-editor-scroll")
                    .debug_selector(|| "snippet-editor".into())
                    .flex_1()
                    .min_h_0()
                    .p(px(if self.terminal { 10. } else { 15. }))
                    .gap(px(15.))
                    .overflow_y_scroll()
                    .when(!self.terminal, |s| {
                        s.child(
                            row()
                                .w_full()
                                .h(px(51.))
                                .flex_none()
                                .px(px(16.))
                                .gap(px(10.))
                                .rounded(px(12.))
                                .bg(rgb(p.surface))
                                .child(icon("vault-solid", 16., p.ink))
                                .child("Personal")
                                .child(div().flex_1())
                                .child(icon("chevron-down", 14., p.ink)),
                        )
                    })
                    .child(if self.terminal {
                        crate::workspace::TerminalInput(fields.into_any_element(), p, p.ink)
                            .into_any_element()
                    } else {
                        fields.into_any_element()
                    })
                    .when(!self.terminal && !d.package_form, |s| {
                        s.child(
                            row()
                                .w_full()
                                .h(px(56.))
                                .flex_none()
                                .justify_center()
                                .bg(rgb(p.surface))
                                .text_color(rgb(p.disabled))
                                .rounded(px(12.))
                                .gap_2()
                                .child("Share this snippet")
                                .child(icon("users", 18., p.disabled)),
                        )
                        .child(self.target_summary(d, cx))
                    }),
            )
            .when(!d.package_form && !self.terminal, |s| {
                s.child(
                    row()
                        .p(px(10.))
                        .h(px(72.))
                        .flex_none()
                        .bg(rgb(p.surface))
                        .child(
                            control("snippet-run-targets")
                                .w_full()
                                .h(px(36.))
                                .rounded(px(10.))
                                .bg(rgb(p.control))
                                .text_color(rgb(p.disabled))
                                .child("Run")
                                .when(d.valid(cx), |r| {
                                    r.bg(rgb(BLUE))
                                        .text_color(rgb(0xffffff))
                                        .on_click(cx.listener(|s, _, w, cx| {
                                            if s.save(cx)
                                                && let Some(Key::Snippet(id)) =
                                                    s.draft.as_ref().and_then(|d| d.key)
                                            {
                                                s.run(id, w, cx)
                                            }
                                        }))
                                }),
                        ),
                )
            })
    }

    pub(super) fn drawer(&self, w: &Window, cx: &Context<Self>) -> Div {
        let p = self.terminal_colors.unwrap_or_else(|| palette());
        let panel = col()
            .h_full()
            .flex_none()
            .bg(rgb(p.canvas))
            .text_color(rgb(p.ink))
            .when(self.terminal, |s| {
                s.w_full().bg(rgb(p.tools)).text_color(rgb(p.muted))
            })
            .when(!self.terminal, |s| {
                s.w(px(DRAWER)).border_l_1().border_color(rgb(p.line))
            });
        if let Some(t) = &self.picker {
            return panel.child(self.target_picker(t, cx));
        }
        let key = self.draft.as_ref().and_then(|d| d.key);
        let title = match &self.draft {
            None => "Shell History",
            Some(d) => match (d.package_form, d.key.is_some()) {
                (true, false) => "New Package",
                (true, true) => "Edit Package",
                (false, false) => "New Snippet",
                (false, true) => "Edit Snippet",
            },
        };
        let page = cx.weak_entity();
        let mut head = row()
            .flex_none()
            .px(px(if self.terminal { 8. } else { 15. }))
            .gap(px(6.))
            .h(px(56.))
            .bg(rgb(p.surface))
            .border_b_1()
            .border_color(rgb(p.line));
        if self.terminal {
            head = head
                .bg(rgb(p.tools))
                .border_color(rgb(p.tools))
                .child(
                    control("close-snippet")
                        .px_1()
                        .child(icon("arrow-left", 16., p.muted))
                        .on_click(cx.listener(|s, _, w, cx| s.close(w, cx))),
                )
                .child(
                    col()
                        .flex_1()
                        .child(div().font_weight(FontWeight::BOLD).child(title))
                        .child(
                            row()
                                .gap_1()
                                .text_size(px(12.))
                                .text_color(rgb(p.muted))
                                .child("Personal vault")
                                .child(icon("chevron-down", 11., p.muted)),
                        ),
                )
                .child(
                    control("save-snippet")
                        .h(px(24.))
                        .rounded(px(6.))
                        .bg(rgb(p.tool_card))
                        .text_color(rgb(p.disabled))
                        .child("Save")
                        .when(self.draft.as_ref().is_some_and(|d| d.valid(cx)), |r| {
                            r.text_color(rgb(BLUE)).on_click(cx.listener(|s, _, w, cx| {
                                if s.save(cx) {
                                    s.close(w, cx);
                                }
                            }))
                        }),
                );
        } else {
            head = head
                .child(div().flex_1().font_weight(FontWeight::BOLD).child(title))
                .when(self.draft.as_ref().is_some_and(|d| d.dirty), |r| {
                    r.child(div().text_color(rgb(p.muted)).child("..."))
                })
                .when(
                    self.draft
                        .as_ref()
                        .is_some_and(|d| d.key.is_some() && !d.dirty),
                    |r| {
                        r.child(
                            row()
                                .id("snippet-saved")
                                .child(icon("icons/check.svg", 15., p.muted))
                                .tooltip(|w, cx| {
                                    gpui_component::tooltip::Tooltip::new("All changes saved")
                                        .build(w, cx)
                                }),
                        )
                    },
                )
                .when(key.is_some(), |r| {
                    r.child(
                        Button::new("snippet-more")
                            .ghost()
                            .icon(Icon::empty().path("more-horizontal"))
                            .dropdown_menu_with_anchor(Corner::TopRight, move |menu, _, _| {
                                Self::menu(menu, page.clone(), key.unwrap(), false, false, true)
                            }),
                    )
                })
                .child(
                    control("close-snippet")
                        .px_0()
                        .child(icon("close-drawer", 21., p.ink))
                        .on_click(cx.listener(|s, _, w, cx| {
                            s.finish(w, cx);
                        })),
                );
        }
        panel
            .child(head)
            .when_some(self.error.as_ref(), |s, e| {
                s.child(div().p_2().text_color(rgb(p.error)).child(e.clone()))
            })
            .when_some(self.draft.as_ref(), |s, d| s.child(self.form(d, w, cx)))
            .when_some(self.history.as_ref(), |s, entries| {
                s.child(
                    col()
                        .id("shell-history-list")
                        .flex_1()
                        .min_h_0()
                        .p_3()
                        .gap_1()
                        .overflow_y_scroll()
                        .when(entries.is_empty(), |s| {
                            s.child(
                                div()
                                    .text_color(rgb(p.muted))
                                    .child("No shell history found"),
                            )
                        })
                        .children(entries.iter().enumerate().map(|(i, cmd)| {
                            let script = cmd.clone();
                            row()
                                .id(("history", i))
                                .debug_selector(move || format!("snippet-history-{i}"))
                                .flex_none()
                                .w_full()
                                .p_2()
                                .cursor_pointer()
                                .bg(rgb(p.surface))
                                .rounded_md()
                                .hover(|s| s.bg(rgb(palette().hover)))
                                .child(
                                    div()
                                        .font_family(crate::terminal::themes::UI_MONO)
                                        .text_size(px(12.))
                                        .truncate()
                                        .child(script.clone()),
                                )
                                .on_click(cx.listener(move |s, _, w, cx| {
                                    s.edit(None, false, w, cx);
                                    if let Some(d) = &s.draft {
                                        d.script
                                            .update(cx, |i, cx| i.set_value(script.clone(), w, cx));
                                    }
                                }))
                        })),
                )
            })
    }

    pub(super) fn dialog(
        &self,
        confirm: &Confirm,
        w: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let p = palette();
        let (title, body, action) = match confirm {
            Confirm::Discard => (
                "Do you want to discard changes?".to_owned(),
                "Not all required fields are filled. Do you want to finish editing and discard all changes?".to_owned(),
                "Discard changes",
            ),
            Confirm::Remove { items, packages } => {
                let mut words = vec![];
                let mut counts = vec![];
                for (n, name) in [(packages.len(), "package"), (items.len(), "snippet")] {
                    if n > 0 {
                        words.push(if n == 1 { name.to_owned() } else { format!("{name}s") });
                        counts.push(plural(n, name));
                    }
                }
                (
                    format!("Remove {}", words.join(" and ")),
                    format!("Are you sure you want to remove {}?", counts.join(" and ")),
                    "Remove",
                )
            }
        };
        let panel = col()
            .w(px(500.))
            .rounded(px(20.))
            .bg(rgb(p.card))
            .text_color(rgb(p.ink))
            .overflow_hidden()
            .child(
                row()
                    .h(px(76.))
                    .px(px(28.))
                    .bg(rgb(0x292a3e))
                    .text_color(rgb(0xffffff))
                    .child(div().flex_1().text_size(px(16.)).child(title))
                    .child(
                        control("cancel-snippet-confirm")
                            .child("×")
                            .on_click(cx.listener(|s, _, w, cx| s.escape(w, cx))),
                    ),
            )
            .child(
                col().p(px(30.)).gap_5().child(body).child(
                    row().justify_end().child(
                        control("confirm-snippet")
                            .h(px(36.))
                            .px_4()
                            .bg(rgb(0xf36067))
                            .text_color(rgb(0xffffff))
                            .child(action)
                            .on_click(cx.listener(|s, _, w, cx| s.accept(w, cx))),
                    ),
                ),
            );
        deferred(
            anchored().position(point(px(0.), px(0.))).child(
                row()
                    .id("snippet-confirmation")
                    .w(w.viewport_size().width)
                    .h(w.viewport_size().height)
                    .occlude()
                    .justify_center()
                    .bg(rgba(0x14152d80))
                    .child(panel),
            ),
        )
        .with_priority(2)
    }

    pub(super) fn open_history(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.finish(w, cx) {
            return;
        }
        self.history = Some(vec![]);
        cx.notify();
        cx.spawn(async move |page, cx| {
            let commands = cx
                .background_executor()
                .spawn(async {
                    std::env::home_dir().map_or_else(Vec::new, |home| shell_history(&home))
                })
                .await;
            let _ = page.update(cx, |s, cx| {
                if s.history.is_some() {
                    s.history = Some(commands);
                    cx.notify()
                }
            });
        })
        .detach();
    }
}

// Only read the local history on a deliberate Shell History click. It is never
// added to command completion or synced as a history list.
pub(super) fn shell_history(home: &std::path::Path) -> Vec<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut commands = vec![];
    for name in [".zsh_history", ".bash_history"] {
        let path = home.join(name);
        if !path.is_file() {
            continue;
        }
        let Ok(mut file) = std::fs::File::open(path) else {
            continue;
        };
        let Ok(meta) = file.metadata() else { continue };
        let offset = meta.len().saturating_sub(256 * 1024);
        if file.seek(SeekFrom::Start(offset)).is_err() {
            continue;
        }
        let mut data = zeroize::Zeroizing::new(vec![]);
        if file.take(256 * 1024).read_to_end(&mut data).is_err() {
            continue;
        }
        let data = if offset == 0 {
            &data[..]
        } else {
            data.iter()
                .position(|b| *b == b'\n')
                .map_or(&[][..], |i| &data[i + 1..])
        };
        for line in data.split(|c| *c == b'\n').rev() {
            let Ok(line) = std::str::from_utf8(line) else {
                continue;
            };
            if line
                .strip_prefix('#')
                .is_some_and(|time| time.len() >= 9 && time.bytes().all(|b| b.is_ascii_digit()))
            {
                continue;
            }
            let cmd = if line.starts_with(": ") {
                line.split_once(';').map_or(line, |(_, cmd)| cmd)
            } else {
                line
            };
            if !cmd.trim().is_empty()
                && !cmd.chars().any(char::is_control)
                && !commands.iter().any(|c| c == cmd)
            {
                commands.push(cmd.to_owned());
                if commands.len() == 256 {
                    return commands;
                }
            }
        }
    }
    commands
}
