use super::HostsPage;
use crate::theme::palette;
use gpui::{prelude::*, *};
use gpui_component::{
    Icon, Side,
    button::{Button, ButtonVariants},
    menu::{DropdownMenu, PopupMenuItem},
};
use std::cmp::Reverse;
use terust_model::Host;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum HostSort {
    LabelAscending,
    LabelDescending,
    #[default]
    Newest,
    Oldest,
}

impl HostSort {
    pub(crate) const OPTIONS: [(&'static str, Self); 4] = [
        ("A-z", Self::LabelAscending),
        ("Z-a", Self::LabelDescending),
        ("Newest to oldest", Self::Newest),
        ("Oldest to newest", Self::Oldest),
    ];

    pub(crate) fn order(self, hosts: &mut [&Host]) {
        match self {
            Self::LabelAscending => {
                hosts.sort_by_cached_key(|h| (h.profile.label.to_lowercase(), h.id.0));
            }
            Self::LabelDescending => {
                hosts.sort_by_cached_key(|h| (Reverse(h.profile.label.to_lowercase()), h.id.0));
            }
            Self::Newest => hosts.sort_by_key(|h| Reverse(h.id.0)),
            Self::Oldest => hosts.sort_by_key(|h| h.id.0),
        }
    }
}

impl HostsPage {
    pub(super) fn sort_menu(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let page = cx.weak_entity();
        let known = self.known_hosts.is_some();
        let selected = if known { self.known.sort } else { self.sort };
        div()
            .id("host-sort-control")
            .debug_selector(|| "host-sort".into())
            .child(
                Button::new("host-sort")
                    .ghost()
                    .tooltip("Sort options")
                    .icon(Icon::empty().path(match selected {
                        HostSort::Newest | HostSort::Oldest => "sort-card",
                        HostSort::LabelAscending => "arrow-up",
                        HostSort::LabelDescending => "arrow-down",
                    }))
                    .text_color(rgb(palette().ink))
                    .dropdown_menu_with_anchor(Corner::TopRight, move |mut menu, w, cx| {
                        let page_on_dismiss = page.clone();
                        w.subscribe(&cx.entity(), cx, move |_, _: &DismissEvent, w, cx| {
                            let _ = page_on_dismiss.update(cx, |page, _| {
                                if let Some(editor) = &page.editor {
                                    editor.focus.focus(w);
                                } else if !known && page.selected.is_some() {
                                    page.card_focus.focus(w);
                                } else {
                                    page.results_focus.focus(w);
                                }
                            });
                        })
                        .detach();
                        for (label, order) in HostSort::OPTIONS {
                            if order == HostSort::Newest {
                                menu = menu.separator();
                            }
                            let page = page.clone();
                            menu = menu.item(
                                PopupMenuItem::element(move |_, _| {
                                    div()
                                        .id(label)
                                        .py(px(8.))
                                        .debug_selector(move || format!("host-sort-{label}"))
                                        .child(label)
                                })
                                .icon(Icon::empty().path(match order {
                                    HostSort::LabelAscending => "arrow-up",
                                    HostSort::LabelDescending => "arrow-down",
                                    _ => "sort-card",
                                }))
                                .checked(selected == order)
                                .on_click(move |_, _, cx| {
                                    let _ = page.update(cx, |page, cx| {
                                        if known {
                                            page.known.sort = order;
                                        } else {
                                            page.sort = order;
                                            page.duplicate_focus_index = None;
                                        }
                                        cx.notify();
                                    });
                                }),
                            );
                        }
                        menu.min_w(180.).check_side(Side::Right)
                    }),
            )
    }

    pub(super) fn layout_menu(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let page = cx.weak_entity();
        let known = self.known_hosts.is_some();
        let list = if known { self.known.list } else { self.list };
        div()
            .id("layout-control")
            .debug_selector(|| "layout".into())
            .child(
                Button::new("layout")
                    .ghost()
                    .tooltip("Change layout")
                    .icon(Icon::empty().path(if list { "list" } else { "grid" }))
                    .text_color(rgb(palette().ink))
                    .dropdown_menu_with_anchor(Corner::TopRight, move |mut menu, w, cx| {
                        if known {
                            let owner = page.clone();
                            w.subscribe(&cx.entity(), cx, move |_, _: &DismissEvent, w, cx| {
                                if let Some(page) = owner.upgrade() {
                                    page.read(cx).results_focus.focus(w);
                                }
                            })
                            .detach();
                        }
                        for (label, glyph, use_list) in
                            [("Grid", "grid", false), ("List", "list", true)]
                        {
                            let page = page.clone();
                            let item = if known {
                                PopupMenuItem::element(move |_, _| {
                                    div()
                                        .id(label)
                                        .py(px(8.))
                                        .debug_selector(move || format!("layout-{glyph}"))
                                        .child(label)
                                })
                            } else {
                                PopupMenuItem::new(label)
                            };
                            menu = menu.item(
                                item.icon(Icon::empty().path(glyph))
                                    .checked(list == use_list)
                                    .on_click(move |_, _, cx| {
                                        let _ = page.update(cx, |page, cx| {
                                            if known {
                                                page.known.list = use_list;
                                            } else {
                                                page.list = use_list;
                                            }
                                            cx.notify();
                                        });
                                    }),
                            );
                        }
                        menu.min_w(140.).max_w(140.).check_side(Side::Right)
                    }),
            )
    }
}
