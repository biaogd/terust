use super::{FileBrowser, navigation::Side, pane};
use crate::theme::palette;
use crate::{
    hosts::{HostCatalog, HostSort},
    icons::icon,
    ui::{col, row},
};
use gpui::{prelude::*, *};
use gpui_component::{
    Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
    menu::{DropdownMenu, PopupMenuItem},
    popover::Popover,
};
use std::collections::BTreeSet;
use terust_model::{Host, HostId};

pub(super) struct HostPicker {
    catalog: Option<HostCatalog>,
    search: Entity<InputState>,
    focus: FocusHandle,
    group: Option<String>,
    selected: Option<HostId>,
    sort: HostSort,
    tags: BTreeSet<String>,
    tag_search: Entity<InputState>,
    tags_open: bool,
}

impl HostPicker {
    pub(super) fn new(side: Side, w: &mut Window, cx: &mut Context<FileBrowser>) -> Self {
        let search = cx.new(|cx| InputState::new(w, cx).placeholder("Search"));
        let tag_search = cx.new(|cx| InputState::new(w, cx).placeholder("Search tags"));
        cx.subscribe(&search, move |page, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                page.picker[side.index()].selected = None;
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(&tag_search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        Self {
            catalog: None,
            search,
            focus: cx.focus_handle(),
            group: None,
            selected: None,
            sort: HostSort::default(),
            tags: BTreeSet::new(),
            tag_search,
            tags_open: false,
        }
    }

    pub(super) fn is_open(&self) -> bool {
        self.catalog.is_some()
    }

    pub(super) fn focus(&self, w: &mut Window) {
        self.focus.focus(w);
    }

    pub(super) fn close(&mut self) {
        self.catalog = None;
        self.group = None;
        self.selected = None;
        self.tags_open = false;
    }

    fn filtered_hosts<'a>(&self, catalog: &'a HostCatalog, query: &str) -> Vec<&'a Host> {
        let mut hosts: Vec<_> = catalog
            .hosts
            .iter()
            .filter(|host| {
                let Some(group) = self
                    .group
                    .as_deref()
                    .or_else(|| query.is_empty().then_some(""))
                else {
                    return self.matches_host(catalog, host, query);
                };
                host.profile.group == group && self.matches_host(catalog, host, query)
            })
            .collect();
        self.sort.order(&mut hosts);
        hosts
    }

    fn matches_host(&self, catalog: &HostCatalog, host: &Host, query: &str) -> bool {
        self.tags.iter().all(|tag| {
            catalog
                .host_tags
                .get(&host.id)
                .is_some_and(|tags| tags.contains(tag))
        }) && [
            &host.profile.label,
            &host.profile.target.endpoint.address,
            &host.profile.target.username,
        ]
        .into_iter()
        .any(|value| pane::visible_name(value, query))
    }
}

impl FileBrowser {
    pub(super) fn open_picker(&mut self, side: Side, w: &mut Window, cx: &mut Context<Self>) {
        match self.hosts.read(cx).host_catalog() {
            Ok(catalog) => {
                self.error = None;
                let picker = &mut self.picker[side.index()];
                picker.close();
                picker.catalog = Some(catalog);
                picker
                    .search
                    .update(cx, |input, cx| input.set_value("", w, cx));
                self.focused_side = side;
                picker.focus(w);
            }
            Err(error) => self.error = Some(error.to_string()),
        }
        cx.notify();
    }

    fn back_from_picker(&mut self, side: Side, w: &mut Window, cx: &mut Context<Self>) {
        let picker = &mut self.picker[side.index()];
        if let Some(group) = picker.group.take() {
            picker.group = picker.catalog.as_ref().and_then(|catalog| {
                catalog
                    .groups
                    .iter()
                    .find(|entry| entry.name == group)?
                    .parent
                    .clone()
            });
            picker.selected = None;
        } else {
            picker.close();
        }
        self.focus_current(w, cx);
        cx.notify();
    }

    #[cfg(all(test, unix))]
    pub(in super::super) fn picker_is_open(&self, side: Side) -> bool {
        self.picker[side.index()].is_open()
    }

    #[cfg(all(test, unix))]
    pub(in super::super) fn picked_host(&self, side: Side) -> Option<HostId> {
        self.picker[side.index()].selected
    }

    pub(super) fn host_picker(&self, side: Side, cx: &Context<Self>) -> Div {
        let picker = &self.picker[side.index()];
        let Some(catalog) = &picker.catalog else {
            return pane::pane();
        };
        let query = picker.search.read(cx).value().trim().to_lowercase();
        let hosts = picker.filtered_hosts(catalog, &query);
        let groups: Vec<_> = catalog
            .groups
            .iter()
            .filter(|group| group.parent == picker.group && pane::visible_name(&group.name, &query))
            .collect();
        let empty = hosts.is_empty() && groups.is_empty();
        pane::pane()
            .track_focus(&picker.focus)
            .capture_key_down(cx.listener(move |page, event: &KeyDownEvent, w, cx| {
                let picker = &mut page.picker[side.index()];
                if picker.tags_open && event.keystroke.key == "escape" {
                    picker.tags_open = false;
                    picker.focus(w);
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .child(
                pane::toolbar(
                    row()
                        .gap_2p5()
                        .min_w_0()
                        .child(
                            div().debug_selector(move || side.id("picker-back")).child(
                                Button::new("picker-back")
                                    .ghost()
                                    .compact()
                                    .tooltip("Back")
                                    .child(icon("arrow-left", 16., palette().ink))
                                    .on_click(cx.listener(move |page, _, w, cx| {
                                        page.back_from_picker(side, w, cx)
                                    })),
                            ),
                        )
                        .child(
                            col()
                                .min_w_0()
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(14.))
                                        .line_height(px(18.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(palette().ink))
                                        .child(
                                            picker
                                                .group
                                                .clone()
                                                .unwrap_or_else(|| "Select Host".into()),
                                        ),
                                )
                                .child(
                                    row().ml(px(-6.)).child(
                                        Button::new("picker-vaults")
                                            .ghost()
                                            .xsmall()
                                            .compact()
                                            .child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .text_color(rgb(palette().muted))
                                                    .child("Vaults"),
                                            )
                                            .child(icon("chevron-down", 9., palette().muted))
                                            .dropdown_menu(|menu, _, _| {
                                                menu.item(
                                                    PopupMenuItem::new("Personal").checked(true),
                                                )
                                            }),
                                    ),
                                ),
                        ),
                )
                .child(
                    row()
                        .id("picker-local")
                        .debug_selector(move || side.id("picker-local"))
                        .px_3()
                        .h(px(30.))
                        .gap_1p5()
                        .rounded(px(7.))
                        .bg(rgb(pane::PRIMARY))
                        .hover(|btn| btn.bg(rgb(pane::PRIMARY_HOVER)))
                        .text_color(rgb(0xffffff))
                        .text_size(px(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .cursor_pointer()
                        .child(icon("local-host", 14., 0xffffff))
                        .child("Local")
                        .on_click(cx.listener(move |page, _, w, cx| page.disconnect(side, w, cx))),
                ),
            )
            .child(
                pane::navigation()
                    .child(icon("search", 15., palette().ink).flex_shrink_0())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(13.))
                            .debug_selector(move || side.id("picker-search"))
                            .child(Input::new(&picker.search).appearance(false).bordered(false)),
                    )
                    .child(self.picker_tags(side, catalog, cx))
                    .child(self.picker_sort(side, cx)),
            )
            .child(
                col()
                    .id("picker-results")
                    .overflow_y_scroll()
                    .flex_1()
                    .min_h_0()
                    .py_2()
                    .when(!groups.is_empty(), |list| {
                        list.child(heading("Groups"))
                            .children(groups.into_iter().map(|group| {
                                let name = group.name.clone();
                                let count = catalog
                                    .hosts
                                    .iter()
                                    .filter(|host| host.profile.group == name)
                                    .count();
                                card("groups", name.clone(), format!("{count} Hosts"), false)
                                    .id(SharedString::from(name.clone()))
                                    .on_click(cx.listener(
                                        move |page, event: &ClickEvent, w, cx| {
                                            if event.click_count() >= 2 {
                                                let picker = &mut page.picker[side.index()];
                                                picker.group = Some(name.clone());
                                                picker.selected = None;
                                                picker.focus(w);
                                                cx.notify();
                                            }
                                        },
                                    ))
                            }))
                    })
                    .when(!hosts.is_empty(), |list| list.child(heading("Hosts")))
                    .when(empty, |list| {
                        list.child(
                            div()
                                .debug_selector(move || side.id("picker-empty"))
                                .p_5()
                                .text_color(rgb(palette().muted))
                                .child("No results found"),
                        )
                    })
                    .children(hosts.into_iter().map(|host| {
                        let id = host.id;
                        let mut info = vec!["ssh".to_owned()];
                        if !host.profile.target.username.is_empty() {
                            info.push(host.profile.target.username.clone());
                        }
                        info.extend(catalog.host_tags.get(&id).into_iter().flatten().cloned());
                        card(
                            "server",
                            host.profile.label.clone(),
                            info.join(", "),
                            picker.selected == Some(id),
                        )
                        .id(("picker-host", id.0 as usize))
                        .debug_selector(move || side.id(&format!("host-{}", id.0)))
                        .on_click(cx.listener(
                            move |page, event: &ClickEvent, w, cx| {
                                if event.click_count() >= 2 {
                                    page.connect_on(side, id, w, cx);
                                } else {
                                    page.focused_side = side;
                                    let picker = &mut page.picker[side.index()];
                                    picker.selected = Some(id);
                                    picker.focus(w);
                                    cx.notify();
                                }
                            },
                        ))
                    })),
            )
    }

    fn picker_sort(&self, side: Side, cx: &Context<Self>) -> impl IntoElement + use<> {
        let selected = self.picker[side.index()].sort;
        let page = cx.weak_entity();
        Button::new("picker-sort")
            .ghost()
            .compact()
            .tooltip("Sort options")
            .child(icon("sort-card", 15., palette().ink))
            .dropdown_menu_with_anchor(Corner::TopRight, move |menu, _, _| {
                HostSort::OPTIONS
                    .into_iter()
                    .fold(menu, |menu, (label, order)| {
                        let page = page.clone();
                        menu.item(
                            PopupMenuItem::new(label)
                                .checked(selected == order)
                                .on_click(move |_, _, cx| {
                                    let _ = page.update(cx, |page, cx| {
                                        page.picker[side.index()].sort = order;
                                        cx.notify();
                                    });
                                }),
                        )
                    })
            })
    }

    fn picker_tags(
        &self,
        side: Side,
        catalog: &HostCatalog,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let picker = &self.picker[side.index()];
        let query = picker.tag_search.read(cx).value().trim().to_lowercase();
        Popover::new("picker-tag-popover")
            .anchor(Corner::TopRight)
            .open(picker.tags_open)
            .track_focus(&picker.tag_search.read(cx).focus_handle(cx))
            .on_open_change(cx.listener(move |page, open: &bool, w, cx| {
                let picker = &mut page.picker[side.index()];
                picker.tags_open = *open;
                if !*open {
                    picker.focus(w);
                }
                cx.notify();
            }))
            .trigger(
                Button::new("picker-tags")
                    .ghost()
                    .compact()
                    .tooltip("Filter by tags")
                    .child(icon(
                        "tag",
                        15.,
                        if picker.tags.is_empty() {
                            palette().ink
                        } else {
                            pane::PRIMARY
                        },
                    )),
            )
            .child(
                col()
                    .w(px(200.))
                    .gap_2()
                    .child(Input::new(&picker.tag_search))
                    .child(
                        col()
                            .id("picker-tag-list")
                            .max_h(px(180.))
                            .overflow_y_scroll()
                            .children(
                                catalog
                                    .tags
                                    .iter()
                                    .filter(|tag| pane::visible_name(tag, &query))
                                    .map(|tag| {
                                        let tag = tag.clone();
                                        row()
                                            .id(SharedString::from(tag.clone()))
                                            .px_2()
                                            .h(px(27.))
                                            .gap_2()
                                            .cursor_pointer()
                                            .hover(|row| row.bg(rgb(palette().hover)))
                                            .child(if picker.tags.contains(&tag) {
                                                "✓"
                                            } else {
                                                "□"
                                            })
                                            .child(tag.clone())
                                            .on_click(cx.listener(move |page, _, _, cx| {
                                                let picker = &mut page.picker[side.index()];
                                                if !picker.tags.remove(&tag) {
                                                    picker.tags.insert(tag.clone());
                                                }
                                                picker.selected = None;
                                                cx.notify();
                                            }))
                                    }),
                            ),
                    ),
            )
    }
}

fn heading(label: &'static str) -> Div {
    div()
        .px_5()
        .pt_3()
        .pb_2()
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(palette().ink))
        .child(label)
}

fn card(glyph: &'static str, title: String, detail: String, selected: bool) -> Div {
    row()
        .h(px(62.))
        .gap_3()
        .px_5()
        .cursor_pointer()
        .when(selected, |row| row.bg(rgb(palette().selected)))
        .hover(move |row| {
            row.bg(rgb(if selected {
                palette().selected
            } else {
                palette().hover
            }))
        })
        .child(
            row()
                .size(px(38.))
                .flex_none()
                .justify_center()
                .rounded(px(9.))
                .bg(rgb(pane::ENDPOINT_BADGE))
                .child(icon(glyph, 20., 0xffffff)),
        )
        .child(
            col()
                .min_w_0()
                .gap_0p5()
                .child(
                    div()
                        .truncate()
                        .text_size(px(13.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(palette().ink))
                        .child(title),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(px(12.))
                        .text_color(rgb(palette().muted))
                        .child(detail),
                ),
        )
}
