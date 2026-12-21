use super::{
    HostsPage,
    editor::{field, host_field, host_input},
    style::*,
};
use crate::theme::palette;
use crate::ui::{col, row};
use gpui::{prelude::*, *};
use gpui_component::input::{Input, InputEvent, InputState};
use std::collections::{BTreeSet, HashMap};
use terust_model::HostId;
use terust_vault::Vault;

pub(super) struct Tags {
    pub by_host: HashMap<HostId, Vec<String>>,
    names: Vec<String>,
    selected: BTreeSet<String>,
    query: Entity<InputState>,
    pub open: bool,
}

impl Tags {
    pub(super) fn new(vault: &Vault, w: &mut Window, cx: &mut Context<HostsPage>) -> Self {
        let query = field("", "Search tags", w, cx);
        cx.subscribe(&query, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        Self {
            by_host: vault.host_tags().unwrap_or_default(),
            names: vault.tags().unwrap_or_default(),
            selected: BTreeSet::new(),
            query,
            open: false,
        }
    }

    pub(super) fn reload(&mut self, vault: &Vault) -> anyhow::Result<()> {
        self.by_host = vault.host_tags()?;
        self.names = vault.tags()?;
        Ok(())
    }

    pub(super) fn matches(&self, id: HostId) -> bool {
        self.selected.iter().all(|name| {
            self.by_host
                .get(&id)
                .is_some_and(|tags| tags.contains(name))
        })
    }
}

pub(super) struct TagEditor {
    pub(super) input: Entity<InputState>,
    pub values: Vec<String>,
    pub changed: bool,
}

impl TagEditor {
    pub(super) fn new(values: Vec<String>, w: &mut Window, cx: &mut Context<HostsPage>) -> Self {
        let input = field("", if values.is_empty() { "Tags" } else { "" }, w, cx);
        cx.subscribe_in(&input, w, |page, field, event, w, cx| match event {
            InputEvent::Change | InputEvent::Focus | InputEvent::Blur => cx.notify(),
            InputEvent::PressEnter { .. } => {
                if page
                    .editor
                    .as_ref()
                    .is_some_and(|editor| &editor.tags.input == field)
                {
                    page.add_tag(w, cx);
                }
            }
        })
        .detach();
        Self {
            input,
            values,
            changed: false,
        }
    }

    pub(super) fn render(&self, w: &Window, cx: &mut Context<HostsPage>) -> Div {
        let entered = self.input.read(cx).value();
        let name = entered.trim();
        col()
            .gap_1()
            .child(
                host_field(&self.input, w, cx)
                    .id("host-tags")
                    .debug_selector(|| "host-tags".into())
                    .child(crate::icons::icon("tag", 14., palette().placeholder))
                    .child(
                        row()
                            .flex_1()
                            .min_w_0()
                            .flex_wrap()
                            .gap_1()
                            .children(self.values.iter().enumerate().map(|(index, tag)| {
                                row()
                                    .max_w_full()
                                    .gap_1()
                                    .px_1()
                                    .rounded_full()
                                    .bg(rgb(0x9eacb4))
                                    .text_color(rgb(0xffffff))
                                    .text_size(DETAILS_HINT)
                                    .line_height(px(22.))
                                    .child(div().truncate().child(tag.clone()))
                                    .child(
                                        div()
                                            .id(("remove-tag", index))
                                            .size(px(12.))
                                            .line_height(px(12.))
                                            .text_center()
                                            .rounded_full()
                                            .bg(rgb(palette().card))
                                            .text_color(rgb(palette().muted))
                                            .debug_selector(move || format!("remove-tag-{index}"))
                                            .cursor_pointer()
                                            .child("×")
                                            .on_click(cx.listener(move |page, _, w, cx| {
                                                if let Some(editor) = &mut page.editor {
                                                    editor.tags.values.remove(index);
                                                    page.tags_changed(w, cx);
                                                }
                                            })),
                                    )
                            }))
                            .child(host_input(&self.input).min_w(px(45.))),
                    ),
            )
            .when(!name.is_empty(), |body| {
                body.child(
                    action("create-tag", "Create Tag")
                        .on_click(cx.listener(|page, _, w, cx| page.add_tag(w, cx))),
                )
            })
    }
}

impl HostsPage {
    fn add_tag(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let entered = editor.tags.input.read(cx).value();
        let name = entered.trim();
        if name.is_empty() {
            return;
        }
        editor
            .tags
            .input
            .update(cx, |input, cx| input.set_value("", w, cx));
        if !editor
            .tags
            .values
            .iter()
            .any(|tag| tag.eq_ignore_ascii_case(name))
        {
            editor.tags.values.push(name.to_owned());
            self.tags_changed(w, cx);
        }
    }

    fn tags_changed(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        editor.tags.changed = true;
        let hint = if editor.tags.values.is_empty() {
            "Tags"
        } else {
            ""
        };
        editor
            .tags
            .input
            .update(cx, |input, cx| input.set_placeholder(hint, w, cx));
        if editor.id.is_some() && !editor.address_missing(cx) {
            self.error = self.persist(cx).err().map(|error| error.to_string());
        }
        cx.notify();
    }

    pub(super) fn close_tag_menu(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.tags.open = false;
        self.results_focus.focus(w);
        cx.notify();
    }

    pub(super) fn tag_filter(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.tags.query.read(cx).value().to_lowercase();
        let selected = !self.tags.selected.is_empty();
        let control = action("filter-tags", "")
            .child(crate::icons::icon(
                "tag",
                16.,
                if selected { BLUE } else { palette().ink },
            ))
            .on_click(cx.listener(|page, _, w, cx| {
                if page.tags.open {
                    page.close_tag_menu(w, cx);
                } else {
                    page.tags.open = true;
                    page.tags.query.focus_handle(cx).focus(w);
                    cx.notify();
                }
            }));
        div()
            .relative()
            .child(control)
            .when(self.tags.open, |control| {
                control.child(
                    deferred(
                        section()
                            .absolute()
                            .top(px(38.))
                            .right_0()
                            .w(px(184.))
                            .p(px(8.))
                            .gap_1()
                            .rounded(px(10.))
                            .shadow_md()
                            .occlude()
                            .child(
                                row()
                                    .debug_selector(|| "tag-search".into())
                                    .h(px(28.))
                                    .px_2()
                                    .gap_1()
                                    .rounded(px(10.))
                                    .bg(rgb(palette().canvas))
                                    .child(crate::icons::icon("search", 14., palette().ink))
                                    .child(
                                        Input::new(&self.tags.query)
                                            .appearance(false)
                                            .bordered(false)
                                            .px_0()
                                            .min_w_0()
                                            .flex_1()
                                            .text_size(px(12.)),
                                    ),
                            )
                            .child(
                                col()
                                    .id("tag-filter-list")
                                    .max_h(px(204.))
                                    .overflow_y_scroll()
                                    .children(
                                        self.tags
                                            .names
                                            .iter()
                                            .filter(|name| name.to_lowercase().contains(&query))
                                            .enumerate()
                                            .map(|(index, name)| {
                                                let tag = name.clone();
                                                let debug_name = name.clone();
                                                row()
                                                    .id(("tag-filter", index))
                                                    .h(px(40.))
                                                    .flex_none()
                                                    .px_2()
                                                    .rounded_md()
                                                    .hover(|s| s.bg(rgb(palette().hover)))
                                                    .gap_2()
                                                    .cursor_pointer()
                                                    .debug_selector(move || {
                                                        format!("filter-tag-{debug_name}")
                                                    })
                                                    .child(
                                                        row()
                                                            .size(px(15.))
                                                            .justify_center()
                                                            .rounded_full()
                                                            .when(
                                                                self.tags.selected.contains(name),
                                                                |s| {
                                                                    s.bg(rgb(BLUE)).child(
                                                                        crate::icons::icon(
                                                                            "icons/check.svg",
                                                                            12.,
                                                                            0xffffff,
                                                                        ),
                                                                    )
                                                                },
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .truncate()
                                                            .child(name.clone()),
                                                    )
                                                    .on_click(cx.listener(move |page, _, _, cx| {
                                                        if !page.tags.selected.remove(&tag) {
                                                            page.tags.selected.insert(tag.clone());
                                                        }
                                                        page.select(None);
                                                        cx.notify();
                                                    }))
                                            }),
                                    ),
                            )
                            .child(div().h(px(1.)).bg(rgb(palette().edge)))
                            .child(
                                action("clear-tags", "Clear selection")
                                    .pl(px(20.))
                                    .text_color(rgb(palette().muted))
                                    .on_click(cx.listener(|page, _, _, cx| {
                                        page.tags.selected.clear();
                                        page.select(None);
                                        cx.notify();
                                    })),
                            ),
                    )
                    .with_priority(1),
                )
            })
    }
}
