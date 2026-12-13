use super::{HostsPage, confirmation::Confirmation, editor::field, style::*};
use crate::theme::palette;
use crate::{
    icons::icon,
    ui::{col, row},
};
use gpui::{prelude::*, *};
use gpui_component::{
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
    menu::{DropdownMenu, PopupMenuItem},
};
use std::collections::{BTreeMap, HashSet};
use terust_model::HostGroup;

const DANGER_RED: u32 = 0xf25e61;

pub(super) struct GroupEditor {
    existing: Option<String>,
    scroll: ScrollHandle,
    label: Entity<InputState>,
    parent: Option<String>,
    ssh_enabled: bool,
    port: Entity<InputState>,
}

impl GroupEditor {
    pub(super) fn existing_name(&self) -> Option<&str> {
        self.existing.as_deref()
    }

    pub(super) fn render(
        &self,
        groups: &[HostGroup],
        error: Option<&str>,
        cx: &mut Context<HostsPage>,
    ) -> Stateful<Div> {
        let existing_name = self.existing.clone();
        let parent_path = self
            .parent
            .as_deref()
            .map(|name| group_path_label(groups, name));
        let inherited = inherited_parent_port(groups, self.parent.as_deref());
        let port_value = self.port.read(cx).value().trim().to_owned();
        let port_hint = if !port_value.is_empty() {
            format!("Hosts in this group inherit port {port_value} unless overridden.")
        } else if let Some((port, source)) = inherited {
            format!("Inherits port {port} from {source}.")
        } else {
            String::from("Default SSH port (22). Leave empty to inherit.")
        };

        let candidates = eligible_parents(groups, self.existing.as_deref());
        let current_parent = self.parent.clone();
        let page = cx.weak_entity();
        let more_page = cx.weak_entity();
        let protocol_page = cx.weak_entity();
        let ssh_menu_page = cx.weak_entity();

        col()
            .id("group-editor")
            .debug_selector(|| "group-editor".into())
            .w(px(DRAWER_WIDTH))
            .h_full()
            .flex_shrink_0()
            .bg(rgb(palette().canvas))
            .text_color(rgb(palette().ink))
            .text_size(px(14.))
            .border_l_1()
            .border_color(rgb(palette().line))
            .on_key_down(cx.listener(|page, event: &KeyDownEvent, w, cx| {
                if event.keystroke.key == "escape" {
                    page.finish_group(w, cx);
                    cx.stop_propagation();
                }
            }))
            .child(
                row()
                    .h(px(52.))
                    .flex_shrink_0()
                    .px_4()
                    .justify_between()
                    .bg(rgb(palette().surface))
                    .border_b_1()
                    .border_color(rgb(palette().line))
                    .child(heading(if self.existing.is_some() {
                        "Group Details"
                    } else {
                        "New Group"
                    }))
                    .child(
                        row()
                            .gap_1()
                            .map(|bar| match existing_name {
                                Some(name) => bar.child(
                                    div()
                                        .id("group-more-menu")
                                        .debug_selector(|| "group-more-menu".into())
                                        .child(
                                            Button::new("group-more")
                                                .ghost()
                                                .compact()
                                                .h(px(30.))
                                                .w(px(30.))
                                                .child(icon("more-horizontal", 16., palette().ink))
                                                .dropdown_menu_with_anchor(
                                                    Corner::TopRight,
                                                    move |menu, _, _| {
                                                        let remove_name = name.clone();
                                                        let remove_page = more_page.clone();
                                                        menu.min_w(px(180.)).item(
                                                            PopupMenuItem::element(|_, _| {
                                                                row()
                                                                    .id("group-drawer-remove")
                                                                    .debug_selector(|| {
                                                                        "group-drawer-remove".into()
                                                                    })
                                                                    .h(px(34.))
                                                                    .px_2()
                                                                    .gap_2()
                                                                    .text_color(rgb(DANGER_RED))
                                                                    .child(icon(
                                                                        "remove", 14., DANGER_RED,
                                                                    ))
                                                                    .child("Remove")
                                                            })
                                                            .on_click(move |_, w, cx| {
                                                                let _ = remove_page.update(
                                                                    cx,
                                                                    |page, cx| {
                                                                        page.prompt_remove_group(
                                                                            &remove_name,
                                                                            w,
                                                                            cx,
                                                                        );
                                                                    },
                                                                );
                                                            }),
                                                        )
                                                    },
                                                ),
                                        ),
                                ),
                                None => {
                                    bar.child(row().size(px(30.)).justify_center().child(icon(
                                        "more-horizontal",
                                        16.,
                                        palette().disabled,
                                    )))
                                }
                            })
                            .child(
                                action("close-group", "")
                                    .w(px(30.))
                                    .px_0()
                                    .justify_center()
                                    .child(icon("close-drawer", 16., palette().ink))
                                    .on_click(cx.listener(|page, _, w, cx| {
                                        page.finish_group(w, cx);
                                    })),
                            ),
                    ),
            )
            .child(
                col()
                    .id("group-editor-scroll")
                    .track_scroll(&self.scroll)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_4()
                    .px(px(15.))
                    .gap_4()
                    .child(
                        section().h(px(50.)).py_0().justify_center().child(
                            row()
                                .w_full()
                                .justify_between()
                                .child(
                                    row()
                                        .gap_3()
                                        .child(icon("vault-solid", 16., palette().ink))
                                        .child("Personal"),
                                )
                                .child(icon("chevron-down", 12., palette().ink)),
                        ),
                    )
                    .child(
                        section()
                            .gap_3()
                            .child(heading("General"))
                            .child(
                                row()
                                    .id("group-label")
                                    .debug_selector(|| "group-label".into())
                                    .w_full()
                                    .gap_2()
                                    .child(
                                        row()
                                            .size(px(36.))
                                            .flex_none()
                                            .justify_center()
                                            .rounded_lg()
                                            .bg(rgb(palette().badge))
                                            .child(icon("groups", 20., 0xffffff)),
                                    )
                                    .child(
                                        col()
                                            .id("group-label-input")
                                            .debug_selector(|| "group-label-input".into())
                                            .flex_1()
                                            .min_w_0()
                                            .child(Input::new(&self.label)),
                                    ),
                            )
                            .child(self.parent_field(
                                parent_path,
                                current_parent,
                                candidates,
                                page,
                                cx,
                            )),
                    )
                    .child(
                        section()
                            .h(px(50.))
                            .py_0()
                            .justify_center()
                            .items_center()
                            .child(
                                row()
                                    .gap_2()
                                    .text_color(rgb(palette().placeholder))
                                    .child("Share this group")
                                    .child(icon("users", 17., palette().placeholder)),
                            ),
                    )
                    .child(self.protocol_section(port_hint, protocol_page, ssh_menu_page)),
            )
            .when_some(error, |body, error| {
                body.child(
                    col()
                        .px_4()
                        .pb_3()
                        .gap_1()
                        .text_size(px(12.5))
                        .text_color(rgb(palette().error))
                        .child(error.to_owned())
                        .child(action("discard-group", "Discard unsaved changes").on_click(
                            cx.listener(|page, _, w, cx| {
                                page.group_editor = None;
                                page.error = None;
                                page.results_focus.focus(w);
                                cx.notify();
                            }),
                        )),
                )
            })
    }

    fn parent_field(
        &self,
        parent_path: Option<String>,
        current_parent: Option<String>,
        candidates: Vec<(String, String)>,
        page: WeakEntity<HostsPage>,
        cx: &mut Context<HostsPage>,
    ) -> Stateful<Div> {
        row()
            .id("group-parent-field")
            .debug_selector(|| "group-parent-field".into())
            .w_full()
            .h(px(36.))
            .px_2p5()
            .gap_2()
            .rounded_lg()
            .border_1()
            .border_color(rgb(palette().edge))
            .bg(rgb(palette().card))
            .child(icon("groups", 15., palette().muted))
            .child(
                col()
                    .id("group-parent-picker-wrap")
                    .debug_selector(|| "group-parent-picker".into())
                    .flex_1()
                    .min_w_0()
                    .child(
                        Button::new("group-parent-picker")
                            .ghost()
                            .compact()
                            .w_full()
                            .justify_start()
                            .px_0()
                            .h(px(30.))
                            .child(
                                div()
                                    .w_full()
                                    .truncate()
                                    .text_left()
                                    .text_size(px(13.5))
                                    .text_color(rgb(if parent_path.is_some() {
                                        palette().ink
                                    } else {
                                        palette().muted
                                    }))
                                    .child(
                                        parent_path
                                            .clone()
                                            .unwrap_or_else(|| "Parent Group".into()),
                                    ),
                            )
                            .dropdown_menu_with_anchor(Corner::TopLeft, move |mut menu, _, _| {
                                menu = menu.min_w(px(260.));
                                let clear_page = page.clone();
                                let is_none = current_parent.is_none();
                                menu = menu.item(
                                    PopupMenuItem::element(move |_, _| {
                                        row()
                                            .id("group-parent-none")
                                            .debug_selector(|| "group-parent-none".into())
                                            .h(px(32.))
                                            .px_2()
                                            .gap_2()
                                            .justify_between()
                                            .text_color(rgb(palette().muted))
                                            .child("No parent (Top level)")
                                            .when(is_none, |r| {
                                                r.child(icon("icons/check.svg", 13., BLUE))
                                            })
                                    })
                                    .on_click(
                                        move |_, w, cx| {
                                            let _ = clear_page.update(cx, |page, cx| {
                                                page.set_group_parent(None, w, cx);
                                            });
                                        },
                                    ),
                                );
                                for (idx, (name, display)) in candidates.iter().enumerate() {
                                    let target = name.clone();
                                    let label = display.clone();
                                    let selected = current_parent.as_deref() == Some(name.as_str());
                                    let pick_page = page.clone();
                                    menu =
                                        menu.item(
                                            PopupMenuItem::element(move |_, _| {
                                                let selector = format!("group-parent-option-{idx}");
                                                row()
                                                    .id(("group-parent-opt", idx))
                                                    .debug_selector(move || selector.clone())
                                                    .h(px(32.))
                                                    .px_2()
                                                    .gap_2()
                                                    .justify_between()
                                                    .text_color(rgb(palette().ink))
                                                    .child(div().truncate().child(label.clone()))
                                                    .when(selected, |r| {
                                                        r.child(icon("icons/check.svg", 13., BLUE))
                                                    })
                                            })
                                            .on_click(move |_, w, cx| {
                                                let _ = pick_page.update(cx, |page, cx| {
                                                    page.set_group_parent(
                                                        Some(target.clone()),
                                                        w,
                                                        cx,
                                                    );
                                                });
                                            }),
                                        );
                                }
                                menu
                            }),
                    ),
            )
            .when(self.parent.is_some(), |r| {
                r.child(
                    row()
                        .id("group-parent-clear")
                        .debug_selector(|| "group-parent-clear".into())
                        .size(px(22.))
                        .justify_center()
                        .rounded_sm()
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(palette().hover)))
                        .child(icon("close", 11., palette().muted))
                        .on_click(cx.listener(|page, _, w, cx| {
                            page.set_group_parent(None, w, cx);
                        })),
                )
            })
    }

    fn protocol_section(
        &self,
        port_hint: String,
        protocol_page: WeakEntity<HostsPage>,
        ssh_menu_page: WeakEntity<HostsPage>,
    ) -> AnyElement {
        if !self.ssh_enabled {
            return section()
                .h(px(46.))
                .p_0()
                .justify_center()
                .child(
                    col()
                        .id("group-add-protocol")
                        .debug_selector(|| "group-add-protocol".into())
                        .w_full()
                        .child(
                            Button::new("group-add-protocol-btn")
                                .ghost()
                                .w_full()
                                .h(px(46.))
                                .child(
                                    row()
                                        .gap_2()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(palette().ink))
                                        .child(icon("plus-circle", 17., palette().ink))
                                        .child("Add protocol"),
                                )
                                .dropdown_menu_with_anchor(Corner::TopLeft, move |menu, _, _| {
                                    let page = protocol_page.clone();
                                    menu.min_w(px(180.)).item(
                                        PopupMenuItem::element(|_, _| {
                                            row()
                                                .id("group-add-ssh")
                                                .debug_selector(|| "group-add-ssh".into())
                                                .h(px(34.))
                                                .px_2()
                                                .gap_2()
                                                .child(icon("terminal", 14., palette().ink))
                                                .child("SSH")
                                        })
                                        .on_click(
                                            move |_, w, cx| {
                                                let _ = page.update(cx, |page, cx| {
                                                    page.enable_group_ssh(true, w, cx);
                                                });
                                            },
                                        ),
                                    )
                                }),
                        ),
                )
                .into_any_element();
        }
        section()
            .id("group-ssh-section")
            .debug_selector(|| "group-ssh-section".into())
            .group("group-ssh")
            .child(
                row()
                    .gap_2()
                    .child(heading("SSH on"))
                    .child(
                        col()
                            .id("group-port")
                            .debug_selector(|| "group-port".into())
                            .w(px(78.))
                            .child(Input::new(&self.port)),
                    )
                    .child("port")
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("group-ssh-menu")
                            .debug_selector(|| "group-ssh-menu".into())
                            .opacity(0.)
                            .group_hover("group-ssh", |s| s.opacity(1.))
                            .child(
                                Button::new("group-ssh-protocol-menu")
                                    .ghost()
                                    .compact()
                                    .h(px(28.))
                                    .w(px(28.))
                                    .child(icon("more-horizontal", 15., palette().ink))
                                    .dropdown_menu_with_anchor(
                                        Corner::TopRight,
                                        move |menu, _, _| {
                                            let page = ssh_menu_page.clone();
                                            menu.item(
                                                PopupMenuItem::element(|_, _| {
                                                    div()
                                                        .id("group-remove-ssh")
                                                        .debug_selector(|| {
                                                            "group-remove-ssh".into()
                                                        })
                                                        .child("Remove Protocol")
                                                })
                                                .on_click(move |_, w, cx| {
                                                    let _ = page.update(cx, |page, cx| {
                                                        page.enable_group_ssh(false, w, cx);
                                                    });
                                                }),
                                            )
                                        },
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(palette().muted))
                    .child(port_hint),
            )
            .into_any_element()
    }
}

pub(super) fn group_chain(groups: &[HostGroup], group_name: &str) -> Vec<String> {
    let parent_by_name: BTreeMap<&str, Option<&str>> = groups
        .iter()
        .map(|g| (g.name.as_str(), g.parent.as_deref()))
        .collect();
    let mut chain = Vec::new();
    let mut visited = HashSet::new();
    let mut current = Some(group_name);
    while let Some(name) = current {
        if !visited.insert(name) {
            break;
        }
        chain.push(name.to_owned());
        current = parent_by_name.get(name).copied().flatten();
    }
    chain.reverse();
    chain
}

pub(super) fn group_ancestors(groups: &[HostGroup], group_name: &str) -> Vec<String> {
    let mut chain = group_chain(groups, group_name);
    chain.pop();
    chain
}

pub(super) fn group_path_label(groups: &[HostGroup], group_name: &str) -> String {
    group_chain(groups, group_name).join(" › ")
}

fn inherited_parent_port(groups: &[HostGroup], parent: Option<&str>) -> Option<(u16, String)> {
    let by_name: BTreeMap<&str, &HostGroup> = groups.iter().map(|g| (g.name.as_str(), g)).collect();
    let mut visited = HashSet::new();
    let mut current = parent;
    while let Some(name) = current {
        if !visited.insert(name) {
            break;
        }
        let group = by_name.get(name)?;
        if let Some(port) = group.ssh_port {
            return Some((port, group.name.clone()));
        }
        current = group.parent.as_deref();
    }
    None
}

fn descendants_of(groups: &[HostGroup], root: &str) -> HashSet<String> {
    let mut result = HashSet::new();
    let mut stack = vec![root.to_owned()];
    while let Some(current) = stack.pop() {
        if result.insert(current.clone()) {
            for group in groups {
                if group.parent.as_deref() == Some(current.as_str()) {
                    stack.push(group.name.clone());
                }
            }
        }
    }
    result
}

fn eligible_parents(groups: &[HostGroup], self_name: Option<&str>) -> Vec<(String, String)> {
    let excluded = self_name
        .map(|name| descendants_of(groups, name))
        .unwrap_or_default();
    let mut options: Vec<(String, String)> = groups
        .iter()
        .filter(|g| !excluded.contains(&g.name))
        .map(|g| (g.name.clone(), group_path_label(groups, &g.name)))
        .collect();
    options.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
    options
}

impl HostsPage {
    pub(super) fn move_hosts(
        &mut self,
        hosts: &[terust_model::HostId],
        group: Option<&str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.menu = None;
        match self.vault.move_hosts_to_group(hosts, group) {
            Ok(()) => {
                self.select(None);
                self.refresh_library(cx);
                self.results_focus.focus(w);
            }
            Err(error) => self.report_error(error.to_string(), cx),
        }
    }

    pub(super) fn create_group_menu(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let page = cx.weak_entity();
        div()
            .id("create-menu-trigger")
            .debug_selector(|| "create-menu".into())
            .child(
                Button::new("create-menu")
                    .ghost()
                    .compact()
                    .rounded(px(0.))
                    .h(px(30.))
                    .w(px(28.))
                    .child(icon("chevron-down", 12., palette().ink))
                    .tooltip("More ways to add hosts")
                    .dropdown_menu(move |menu, _, _| {
                        let importer = page.clone();
                        let page = page.clone();
                        menu.item(
                            PopupMenuItem::element(|_, _| {
                                row()
                                    .gap_2()
                                    .debug_selector(|| "new-group".into())
                                    .child(icon("groups", 14., palette().muted))
                                    .child("New Group")
                            })
                            .on_click(move |_, w, cx| {
                                let _ = page.update(cx, |page, cx| page.edit_group(None, w, cx));
                            }),
                        )
                        .item(
                            PopupMenuItem::element(|_, _| {
                                row()
                                    .id("hosts-import-entry")
                                    .debug_selector(|| "hosts-import-entry".into())
                                    .gap_2()
                                    .child(icon("import", 14., palette().muted))
                                    .child("Import")
                            })
                            .on_click(move |_, w, cx| {
                                let _ = importer.update(cx, |page, cx| page.show_import(w, cx));
                            }),
                        )
                        .min_w(px(184.))
                    }),
            )
    }

    pub(super) fn edit_group(
        &mut self,
        name: Option<&str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_group_editor(name, None, w, cx);
    }

    pub(super) fn new_subgroup(&mut self, parent: &str, w: &mut Window, cx: &mut Context<Self>) {
        self.open_group_editor(None, Some(parent), w, cx);
    }

    fn open_group_editor(
        &mut self,
        name: Option<&str>,
        default_parent: Option<&str>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editor.is_some() {
            self.close_editor(w, cx);
            if self.editor.is_some() {
                return;
            }
        }
        if !self.finish_group(w, cx) {
            return;
        }
        let group = name.and_then(|name| self.groups.iter().find(|group| group.name == name));
        let parent = group.map(|group| group.parent.clone()).unwrap_or_else(|| {
            default_parent
                .map(str::to_owned)
                .or_else(|| self.group.clone())
        });
        let inherited_port = inherited_parent_port(&self.groups, parent.as_deref())
            .map(|(port, _)| port)
            .unwrap_or(22);
        let port_str = group
            .and_then(|group| group.ssh_port)
            .map(|port| port.to_string())
            .unwrap_or_default();
        let label = field(name.unwrap_or(""), "Label", w, cx);
        let port = cx.new(|cx| {
            InputState::new(w, cx)
                .placeholder(inherited_port.to_string())
                .default_value(port_str)
                .validate(|s, _| {
                    s.is_empty()
                        || (s.bytes().all(|b| b.is_ascii_digit()) && s.parse::<u16>().is_ok())
                })
        });
        for input in [&label, &port] {
            cx.subscribe_in(input, w, |page, _, event: &InputEvent, w, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    page.finish_group(w, cx);
                } else if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            })
            .detach();
        }
        let editor = GroupEditor {
            existing: group.map(|group| group.name.clone()),
            scroll: ScrollHandle::new(),
            label,
            parent,
            ssh_enabled: group.is_some_and(|group| group.ssh_port.is_some()),
            port,
        };
        editor.label.focus_handle(cx).focus(w);
        self.group_editor = Some(editor);
        self.error = None;
        cx.notify();
    }

    pub(super) fn enable_group_ssh(
        &mut self,
        enabled: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = &mut self.group_editor else {
            return;
        };
        editor.ssh_enabled = enabled;
        if enabled {
            editor.port.focus_handle(cx).focus(w);
        } else {
            editor.port.update(cx, |input, cx| {
                input.set_value("", w, cx);
            });
        }
        cx.notify();
    }

    pub(super) fn set_group_parent(
        &mut self,
        parent: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let inherited = inherited_parent_port(&self.groups, parent.as_deref())
            .map(|(port, _)| port)
            .unwrap_or(22);
        if let Some(editor) = &mut self.group_editor {
            editor.parent = parent;
            editor.port.update(cx, |input, cx| {
                input.set_placeholder(inherited.to_string(), w, cx);
            });
            cx.notify();
        }
    }

    pub(super) fn prompt_remove_group(
        &mut self,
        name: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let subtree = descendants_of(&self.groups, name);
        let mut hosts: Vec<_> = self
            .hosts
            .iter()
            .filter(|host| subtree.contains(&host.profile.group))
            .collect();
        self.sort.order(&mut hosts);
        let hosts = hosts.into_iter().cloned().collect();
        self.confirm(
            Confirmation::RemoveGroup {
                group: name.to_owned(),
                hosts,
            },
            w,
            cx,
        );
    }

    pub(super) fn remove_group_confirmed(
        &mut self,
        name: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let subtree = descendants_of(&self.groups, name);
        let surviving_parent = self
            .groups
            .iter()
            .find(|g| g.name == name)
            .and_then(|g| g.parent.clone());
        match self
            .vault
            .remove_host_group(name)
            .and_then(|()| Ok((self.vault.host_groups()?, self.vault.hosts()?)))
        {
            Ok((groups, hosts)) => {
                self.groups = groups;
                self.hosts = hosts;
                if self
                    .group_editor
                    .as_ref()
                    .and_then(GroupEditor::existing_name)
                    .is_some_and(|editing| subtree.contains(editing))
                {
                    self.group_editor = None;
                }
                if self
                    .group
                    .as_deref()
                    .is_some_and(|current| subtree.contains(current))
                {
                    self.group = surviving_parent;
                }
                if let Some(forwarding) = &self.forwarding {
                    forwarding.update(cx, |page, cx| page.load(cx));
                }
                let result = self.tags.reload(&self.vault);
                self.select(None);
                self.error = result.err().map(|error| error.to_string());
            }
            Err(error) => self.report_error(error.to_string(), cx),
        }
        self.results_focus.focus(w);
        cx.notify();
    }

    pub(super) fn finish_group(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(editor) = &self.group_editor else {
            return true;
        };
        let label = editor.label.read(cx).value();
        let name = label.trim().to_owned();
        if name.is_empty() && editor.existing.is_none() {
            self.error = None;
            self.group_editor = None;
            self.results_focus.focus(w);
            cx.notify();
            return true;
        }
        let port = if editor.ssh_enabled {
            editor.port.read(cx).value().to_string()
        } else {
            String::new()
        };
        let parent = editor.parent.clone();
        let existing = editor.existing.clone();
        let result = (|| -> anyhow::Result<_> {
            let group = HostGroup {
                name: name.clone(),
                parent,
                ssh_port: Some(port.trim())
                    .filter(|value| !value.is_empty())
                    .map(|value| {
                        value
                            .parse::<u16>()
                            .map_err(|_| anyhow::anyhow!("Enter an SSH port from 1 to 65535."))
                    })
                    .transpose()?,
            };
            if let Some(previous) = &existing {
                self.vault.update_host_group(previous, &group)?;
            } else {
                self.vault.save_host_group(&group, false)?;
            }
            Ok((self.vault.host_groups()?, self.vault.hosts()?))
        })();
        match result {
            Ok((groups, hosts)) => {
                self.groups = groups;
                self.hosts = hosts;
                if let Some(previous) = existing
                    && previous != name
                    && self.group.as_deref() == Some(previous.as_str())
                {
                    self.group = Some(name);
                }
            }
            Err(error) => {
                self.report_error(error.to_string(), cx);
                return false;
            }
        }
        self.error = None;
        self.group_editor = None;
        self.results_focus.focus(w);
        cx.notify();
        true
    }
}
