use super::*;
use crate::hosts::{groups::group_ancestors, library::host_subtitle};
use crate::theme::palette;
use gpui_component::{
    Icon,
    button::{Button, ButtonVariants},
    menu::{DropdownMenu, PopupMenuItem},
};
use std::collections::{BTreeSet, HashMap};
use terust_model::HostGroup;

pub(in crate::hosts) trait PickerOwner: Sized + 'static {
    fn picker_mut(&mut self) -> Option<&mut Picker>;
    fn new_host(&mut self, w: &mut Window, cx: &mut Context<Self>);
    fn pick(&mut self, id: HostId, w: &mut Window, cx: &mut Context<Self>);
    fn back(&mut self, w: &mut Window, cx: &mut Context<Self>);
}

impl PickerOwner for ForwardingPage {
    fn picker_mut(&mut self) -> Option<&mut Picker> {
        self.picker.as_mut()
    }

    fn new_host(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(ForwardAction::NewHost);
    }

    fn pick(&mut self, id: HostId, w: &mut Window, cx: &mut Context<Self>) {
        self.set_host(Some(id), w, cx);
    }

    fn back(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.escape(w, cx);
    }
}

pub(in crate::hosts) struct Picker {
    pub search: Entity<InputState>,
    pub group: Option<String>,
    pub creating: bool,
    groups: Vec<HostGroup>,
    tags: HashMap<HostId, Vec<String>>,
    names: Vec<String>,
    selected: BTreeSet<String>,
    sort: Sort,
}

impl Picker {
    pub(in crate::hosts) fn new(search: Entity<InputState>, vault: &Vault) -> Result<Self> {
        Ok(Self {
            search,
            group: None,
            creating: false,
            groups: vault.host_groups_by_creation()?,
            tags: vault.host_tags()?,
            names: vault.tags()?,
            selected: BTreeSet::new(),
            sort: Sort::Newest,
        })
    }

    fn results<'a>(
        &'a self,
        hosts: &'a [Host],
        query: &str,
    ) -> (Vec<&'a HostGroup>, Vec<&'a Host>) {
        let filtering = !query.is_empty() || !self.selected.is_empty();
        let mut groups = self
            .groups
            .iter()
            .filter(|g| {
                g.parent == self.group
                    && self.selected.is_empty()
                    && g.name.to_lowercase().contains(query)
            })
            .collect::<Vec<_>>();
        let mut hosts = hosts
            .iter()
            .filter(|h| {
                let profile = &h.profile;
                let in_scope = if filtering {
                    self.group.as_ref().is_none_or(|name| {
                        profile.group == *name
                            || group_ancestors(&self.groups, &profile.group).contains(name)
                    })
                } else {
                    profile.group == self.group.as_deref().unwrap_or_default()
                };
                in_scope
                    && self
                        .selected
                        .iter()
                        .all(|tag| self.tags.get(&h.id).is_some_and(|tags| tags.contains(tag)))
                    && [
                        &profile.label,
                        &profile.target.endpoint.address,
                        &profile.target.username,
                    ]
                    .iter()
                    .any(|text| text.to_lowercase().contains(query))
            })
            .collect::<Vec<_>>();
        match self.sort {
            Sort::Ascending | Sort::Descending => {
                groups.sort_by_cached_key(|g| g.name.to_lowercase());
                hosts.sort_by_cached_key(|h| h.profile.label.to_lowercase());
            }
            Sort::Newest | Sort::Oldest => hosts.sort_by_key(|h| h.id.0),
        }
        if matches!(self.sort, Sort::Descending | Sort::Newest) {
            groups.reverse();
            hosts.reverse();
        }
        (groups, hosts)
    }

    fn toolbar<T: PickerOwner>(&self, cx: &Context<T>) -> Div {
        let sort = self.sort;
        let page = cx.weak_entity();
        let filter = page.clone();
        let names = self.names.clone();
        let selected = self.selected.clone();
        row()
            .h(px(44.))
            .flex_none()
            .px(px(20.))
            .gap_2()
            .bg(rgb(palette().surface))
            .when(self.search.read(cx).value().is_empty(), |s| {
                s.child(
                    row()
                        .id("forward-new-host")
                        .debug_selector(|| "forward-new-host".into())
                        .h(px(30.))
                        .px_2()
                        .rounded_md()
                        .gap_2()
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(palette().hover)))
                        .text_color(rgb(palette().muted))
                        .child(icon("server", 14., palette().muted))
                        .child("New Host")
                        .on_click(cx.listener(|p, _, w, cx| p.new_host(w, cx))),
                )
            })
            .child(
                row()
                    .debug_selector(|| "forward-host-search".into())
                    .flex_1()
                    .min_w_0()
                    .px_1()
                    .child(icon("search", 17., palette().ink))
                    .child(
                        Input::new(&self.search)
                            .appearance(false)
                            .bordered(false)
                            .min_w_0()
                            .flex_1()
                            .px_1()
                            .text_size(px(12.)),
                    ),
            )
            .child(
                div().debug_selector(|| "forward-host-sort".into()).child(
                    Button::new("forward-host-sort")
                        .ghost()
                        .icon(Icon::empty().path("sort-card"))
                        .dropdown_menu_with_anchor(Corner::TopRight, move |menu, _, _| {
                            view::sort_menu(menu, sort, &page, |page, value| {
                                if let Some(picker) = page.picker_mut() {
                                    picker.sort = value
                                }
                            })
                        }),
                ),
            )
            .child(
                div()
                    .debug_selector(|| "forward-host-filter".into())
                    .rounded_md()
                    .when(!self.selected.is_empty(), |s| {
                        s.bg(rgb(palette().highlight_hover))
                    })
                    .child(
                        Button::new("forward-host-filter")
                            .ghost()
                            .icon(Icon::empty().path("tag"))
                            .dropdown_menu_with_anchor(Corner::TopRight, move |mut menu, _, _| {
                                menu = menu.label("Filter by tags");
                                for (index, tag) in names.iter().enumerate() {
                                    let page = filter.clone();
                                    let tag = tag.clone();
                                    let label = tag.clone();
                                    let item = PopupMenuItem::element(move |_, _| {
                                        div()
                                            .debug_selector(move || format!("forward-tag-{index}"))
                                            .child(label.clone())
                                    });
                                    menu =
                                        menu.item(item.checked(selected.contains(&tag)).on_click(
                                            move |_, _, cx| {
                                                let _ = page.update(cx, |p, cx| {
                                                    if let Some(picker) = p.picker_mut() {
                                                        if !picker.selected.remove(&tag) {
                                                            picker.selected.insert(tag.clone());
                                                        }
                                                        cx.notify()
                                                    }
                                                });
                                            },
                                        ));
                                }
                                menu
                            }),
                    ),
            )
    }
}

fn entry(icon_name: &'static str, title: String, subtitle: String) -> Div {
    row()
        .w_full()
        .h(px(60.))
        .flex_none()
        .px(px(10.))
        .gap(px(13.))
        .rounded_lg()
        .cursor_pointer()
        .hover(|s| s.bg(rgb(palette().hover)))
        .child(
            row()
                .size(px(40.))
                .flex_none()
                .justify_center()
                .rounded(px(12.))
                .bg(rgb(palette().badge))
                .child(icon(icon_name, 23., 0xffffff)),
        )
        .child(
            col()
                .min_w_0()
                .flex_1()
                .line_height(px(17.))
                .child(div().truncate().child(title))
                .child(
                    div()
                        .truncate()
                        .text_size(px(11.))
                        .text_color(rgb(palette().muted))
                        .child(subtitle),
                ),
        )
}

impl ForwardingPage {
    pub(in crate::hosts) fn return_from_host(
        &mut self,
        id: Option<HostId>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.load(cx);
        if let Some(picker) = &mut self.picker {
            picker.creating = false;
            if id.is_some() {
                self.set_host(id, w, cx);
                return;
            }
        }
        self.restore_focus(w, cx);
        cx.notify();
    }

    pub(super) fn parent_group(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(picker) = &mut self.picker {
            picker.up(w, cx);
        }
    }

    pub(super) fn host_picker(&self, picker: &Picker, cx: &Context<Self>) -> Div {
        picker
            .render(&self.hosts, cx)
            .w(px(DRAWER_WIDTH))
            .max_w(relative(0.48))
    }
}

impl Picker {
    fn change_group<T: PickerOwner>(
        &mut self,
        group: Option<String>,
        w: &mut Window,
        cx: &mut Context<T>,
    ) {
        self.group = group;
        self.search
            .update(cx, |state, cx| state.set_value("", w, cx));
        self.search.focus_handle(cx).focus(w);
        cx.notify();
    }

    pub(in crate::hosts) fn up<T: PickerOwner>(&mut self, w: &mut Window, cx: &mut Context<T>) {
        let parent = self
            .groups
            .iter()
            .find(|g| Some(&g.name) == self.group.as_ref())
            .and_then(|g| g.parent.clone());
        self.change_group(parent, w, cx);
    }

    pub(in crate::hosts) fn render<T: PickerOwner>(
        &self,
        choices: &[Host],
        cx: &Context<T>,
    ) -> Div {
        let picker = self;
        let search = picker.search.read(cx).value().trim().to_lowercase();
        let (groups, hosts) = picker.results(choices, &search);
        let mut list = col()
            .id("forward-hosts")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(20.))
            .py(px(18.))
            .gap(px(3.));
        if groups.is_empty() && hosts.is_empty() {
            list = list.child(
                heading("No results found")
                    .debug_selector(|| "forward-empty-hosts".into())
                    .px_2(),
            );
        }
        if !groups.is_empty() {
            list = list.child(heading("Groups").ml(px(10.)).mb(px(12.)));
            for (i, g) in groups.into_iter().enumerate() {
                let name = g.name.clone();
                let count = choices.iter().filter(|h| h.profile.group == name).count();
                let subtitle = if count == 1 {
                    "1 Host".into()
                } else {
                    format!("{count} Hosts")
                };
                list = list.child(
                    entry("groups", name.clone(), subtitle)
                        .id(("picker-group", i))
                        .debug_selector(move || format!("forward-group-{i}"))
                        .on_click(cx.listener(move |p, _, w, cx| {
                            if let Some(picker) = p.picker_mut() {
                                picker.change_group(Some(name.clone()), w, cx)
                            }
                        })),
                );
            }
            list = list.child(div().h(px(12.)).flex_none());
        }
        if !hosts.is_empty() {
            list = list.child(heading("Hosts").ml(px(10.)).mb(px(12.)));
            for host in hosts {
                let id = host.id;
                list = list.child(
                    entry("server", host.profile.label.clone(), host_subtitle(host))
                        .id(("forward-host-choice", id.0 as usize))
                        .debug_selector(move || format!("forward-host-{}", id.0))
                        .on_click(cx.listener(move |p, _, w, cx| p.pick(id, w, cx))),
                );
            }
        }
        col()
            .debug_selector(|| "forward-host-picker".into())
            .w_full()
            .h_full()
            .flex_none()
            .border_l_1()
            .border_color(rgb(palette().line))
            .bg(rgb(palette().canvas))
            .child(
                row()
                    .h(px(56.))
                    .flex_none()
                    .px(px(5.))
                    .gap(px(10.))
                    .bg(rgb(palette().surface))
                    .child(
                        action("forward-cancel-picker", "")
                            .child(icon("arrow-left", 18., palette().ink))
                            .on_click(cx.listener(|p, _, w, cx| p.back(w, cx))),
                    )
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .line_height(px(19.))
                            .child(heading("Select Host"))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(12.))
                                    .text_color(rgb(palette().muted))
                                    .child(
                                        picker
                                            .group
                                            .clone()
                                            .unwrap_or_else(|| "Personal vault".into()),
                                    ),
                            ),
                    ),
            )
            .child(picker.toolbar(cx))
            .child(list)
    }
}
