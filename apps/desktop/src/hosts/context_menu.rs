use super::{Destination, HostLaunch, HostsPage, OpenFiles, confirmation::Confirmation};
use crate::ui::row;
use gpui::{prelude::*, *};
use gpui_component::{
    Icon,
    menu::{PopupMenu, PopupMenuItem},
};
use terust_model::HostId;

const WIDTH: f32 = 270.;

pub(super) struct HostMenu {
    position: Point<Pixels>,
    view: Entity<PopupMenu>,
    _dismiss: Subscription,
    _shortcuts: Subscription,
}

impl HostMenu {
    pub(super) fn render(&self) -> impl IntoElement + use<> {
        deferred(
            div().absolute().inset_0().occlude().child(
                anchored()
                    .position(self.position)
                    .snap_to_window_with_margin(px(6.))
                    .child(self.view.clone()),
            ),
        )
        .with_priority(1)
    }
}

fn entry(label: &'static str, hint: &'static str, glyph: &'static str) -> PopupMenuItem {
    PopupMenuItem::element(move |_, _| {
        row()
            .id(label)
            .debug_selector(move || format!("host-menu-{label}"))
            .h(px(38.))
            .flex_1()
            .justify_between()
            .child(label)
            .child(div().text_size(px(12.)).child(hint))
    })
    .icon(Icon::empty().path(glyph))
}

#[derive(Clone, Copy)]
enum Command {
    Connect,
    Ssh,
    Launch(Destination),
    CopyLink,
    OpenFiles,
    Edit,
    Duplicate(usize),
    Remove,
}

impl HostsPage {
    pub(super) fn show_editor_menu(
        &mut self,
        position: Point<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = &self.editor else { return };
        let enabled = editor.id.is_some() && !editor.address_missing(cx);
        let add_telnet = editor.id.is_some() && !editor.telnet.enabled;
        let page = cx.weak_entity();
        let item =
            move |name, glyph, run: fn(&mut HostsPage, &mut Window, &mut Context<HostsPage>)| {
                let entry = entry(name, "", glyph);
                if !enabled {
                    return entry.disabled(true);
                }
                let page = page.clone();
                entry.on_click(move |_, w, cx| {
                    let _ = page.update(cx, |page, cx| {
                        page.menu = None;
                        if let Some(editor) = &page.editor {
                            editor.focus.focus(w);
                            run(page, w, cx);
                            cx.notify();
                        }
                    });
                })
            };
        let view = PopupMenu::build(w, cx, move |menu, _, _| {
            menu.min_w(140.)
                .max_w(156.)
                .item(item("Connect", "plug", |page, _, cx| {
                    page.connect_from_editor(cx)
                }))
                .when(add_telnet, |menu| {
                    menu.item(item("Add Telnet", "plus-circle", |page, w, cx| {
                        page.enable_telnet(true, w, cx);
                    }))
                })
                .item(item("Duplicate", "duplicate", |page, _, cx| {
                    if let Err(error) = page
                        .persist(cx)
                        .and_then(|host| page.duplicate_records(&[host.id]))
                    {
                        page.report_error(error.to_string(), cx);
                    }
                }))
                .item(item("Remove", "remove", |page, w, cx| {
                    if let Some(editor) = &page.editor
                        && let Some(id) = editor.id
                        && let Some(host) = page.hosts.iter().find(|host| host.id == id)
                    {
                        if host.revision != editor.revision {
                            page.report_error(
                                "Host changed. Reopen it before removing it.".into(),
                                cx,
                            );
                            return;
                        }
                        page.confirm(Confirmation::Remove(vec![host.clone()]), w, cx);
                    }
                }))
        });
        let dismiss = cx.subscribe_in(&view, w, |s, _, _: &DismissEvent, w, cx| {
            s.menu = None;
            if s.dialog.is_none()
                && let Some(editor) = &s.editor
            {
                editor.focus.focus(w);
            }
            cx.notify();
        });
        let focus = view.focus_handle(cx);
        focus.focus(w);
        let page = cx.weak_entity();
        let shortcuts = cx.intercept_keystrokes(move |event, w, cx| {
            if focus.is_focused(w) && event.keystroke.key == "escape" {
                let _ = page.update(cx, |s, cx| {
                    s.menu = None;
                    s.close_editor(w, cx);
                });
                cx.stop_propagation();
            }
        });
        self.menu = Some(HostMenu {
            position: point(position.x - px(98.), position.y + px(12.)),
            view,
            _dismiss: dismiss,
            _shortcuts: shortcuts,
        });
        cx.notify();
    }

    pub(super) fn show_host_menu(
        &mut self,
        id: HostId,
        index: usize,
        position: Point<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editor.is_some() {
            self.close_editor(w, cx);
            if self.editor.is_some() {
                return;
            }
        }
        if !self.is_selected(id) {
            self.select(Some(id));
        }
        let bulk = !self.additional_selection.is_empty();
        let selection = self.selected_hosts(cx);
        let mosh = selection.iter().all(|(id, _)| self.mosh_hosts.contains(id));
        let telnet = selection.iter().all(|(id, _)| {
            self.hosts
                .iter()
                .any(|h| h.id == *id && h.profile.telnet.is_some())
        });
        let workspaces = self.workspace_targets.clone();
        let page = cx.weak_entity();
        let item = move |label, hint, glyph, command| {
            let page = page.clone();
            entry(label, hint, glyph).on_click(move |event, w, cx| {
                let command = if matches!(command, Command::Connect) && event.modifiers().alt {
                    Command::Launch(Destination::Window)
                } else {
                    command
                };
                let _ = page.update(cx, |s, cx| s.run_host_command(id, command, w, cx));
            })
        };
        let submenu_item = item.clone();
        let workspace_item = item.clone();
        let workspace_page = cx.weak_entity();
        let group_choices: Vec<_> = self.groups.iter().map(|group| group.name.clone()).collect();
        let copy_groups = std::iter::once(String::new())
            .chain(group_choices.iter().cloned())
            .map(|group| (self.launcher_path(&group), group))
            .collect::<Vec<_>>();
        let copy_page = cx.weak_entity();
        let moving: Vec<_> = self
            .hosts
            .iter()
            .filter(|host| self.is_selected(host.id))
            .map(|host| host.id)
            .collect();
        let moving_page = cx.weak_entity();
        let view = PopupMenu::build(w, cx, move |menu, w, cx| {
            menu.min_w(WIDTH)
                .max_w(WIDTH)
                .item(item("Quick Connect", "↵", "terminal", Command::Connect))
                .submenu_with_icon(
                    Some(Icon::empty().path("terminal")),
                    "Connect",
                    w,
                    cx,
                    move |menu, _, _| {
                        menu.item(submenu_item("with SSH", "", "terminal", Command::Ssh))
                            .when(mosh, |menu| {
                                menu.item(submenu_item(
                                    "with Mosh",
                                    "",
                                    "bolt",
                                    Command::Launch(Destination::Mosh),
                                ))
                            })
                            .when(telnet, |menu| {
                                menu.item(submenu_item(
                                    "with Telnet",
                                    "Plain text",
                                    "terminal",
                                    Command::Launch(Destination::Telnet),
                                ))
                            })
                            .item(
                                submenu_item("with SFTP", "", "folder", Command::OpenFiles)
                                    .disabled(bulk),
                            )
                            .item(submenu_item(
                                "in a new window",
                                "⌥",
                                "terminal",
                                Command::Launch(Destination::Window),
                            ))
                    },
                )
                .submenu_with_icon(
                    Some(Icon::empty().path("grid")),
                    "Add to Workspace",
                    w,
                    cx,
                    move |menu, _, _| {
                        let mut menu = menu.item(workspace_item(
                            "New Workspace",
                            "",
                            "grid",
                            Command::Launch(Destination::Workspace(None)),
                        ));
                        if !bulk {
                            for (owner, title) in &workspaces {
                                let owner = *owner;
                                let page = workspace_page.clone();
                                menu = menu.item(PopupMenuItem::new(title.clone()).on_click(
                                    move |_, w, cx| {
                                        let _ = page.update(cx, |s, cx| {
                                            s.run_host_command(
                                                id,
                                                Command::Launch(Destination::Workspace(Some(
                                                    owner,
                                                ))),
                                                w,
                                                cx,
                                            )
                                        });
                                    },
                                ));
                            }
                        }
                        menu
                    },
                )
                .when(!bulk, |menu| {
                    menu.item(item("Edit Host Details", "E", "pencil", Command::Edit))
                })
                .item(entry("Collaborate", "", "groups").disabled(true))
                .submenu_with_icon(
                    Some(Icon::empty().path("forward")),
                    "Move to",
                    w,
                    cx,
                    move |mut menu, _, _| {
                        for group in
                            std::iter::once(None).chain(group_choices.iter().cloned().map(Some))
                        {
                            let label = group.as_deref().unwrap_or("Ungrouped").to_owned();
                            let page = moving_page.clone();
                            let targets = moving.clone();
                            menu =
                                menu.item(PopupMenuItem::new(label).on_click(move |_, w, cx| {
                                    let _ = page.update(cx, |page, cx| {
                                        page.move_hosts(&targets, group.as_deref(), w, cx);
                                    });
                                }));
                        }
                        menu
                    },
                )
                .submenu_with_icon(
                    Some(Icon::empty().path("duplicate")),
                    "Copy to",
                    w,
                    cx,
                    move |mut menu, _, _| {
                        for (label, group) in copy_groups.iter().cloned() {
                            let page = copy_page.clone();
                            let ids = selection.iter().map(|(id, _)| *id).collect::<Vec<_>>();
                            menu =
                                menu.item(PopupMenuItem::new(label).on_click(move |_, w, cx| {
                                    let _ = page.update(cx, |s, cx| {
                                        s.menu = None;
                                        s.card_focus.focus(w);
                                        match s.vault.copy_hosts(&ids, Some(&group)) {
                                            Ok(_) => s.refresh_library(cx),
                                            Err(e) => s.report_error(e.to_string(), cx),
                                        }
                                    });
                                }));
                        }
                        menu
                    },
                )
                .item(item(
                    "Duplicate",
                    "",
                    "duplicate",
                    Command::Duplicate(index),
                ))
                .when(!bulk, |menu| {
                    menu.item(item("Copy Link", "", "link", Command::CopyLink))
                })
                .item(item("Remove", "", "remove", Command::Remove))
        });
        let dismiss = cx.subscribe_in(&view, w, |s, _, _: &DismissEvent, w, cx| {
            s.menu = None;
            s.card_focus.focus(w);
            cx.notify();
        });
        let focus = view.focus_handle(cx);
        focus.focus(w);
        let page = cx.weak_entity();
        let mut navigated = false;
        let shortcuts = cx.intercept_keystrokes(move |event, w, cx| {
            if !focus.is_focused(w) || event.keystroke.modifiers != Modifiers::default() {
                return;
            }
            let command = match event.keystroke.key.as_str() {
                "e" if !bulk => Command::Edit,
                "enter" if !navigated && w.mouse_position() == position => Command::Connect,
                "up" | "down" | "left" | "right" => {
                    navigated = true;
                    return;
                }
                _ => return,
            };
            let _ = page.update(cx, |s, cx| s.run_host_command(id, command, w, cx));
            cx.stop_propagation();
        });
        self.menu = Some(HostMenu {
            position: point(position.x - px(WIDTH / 2.), position.y),
            view,
            _dismiss: dismiss,
            _shortcuts: shortcuts,
        });
        cx.notify();
    }

    fn run_host_command(
        &mut self,
        id: HostId,
        command: Command,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.menu = None;
        self.card_focus.focus(w);
        cx.notify();
        let Some(host) = self.hosts.iter().find(|h| h.id == id).cloned() else {
            return;
        };
        match command {
            Command::Launch(destination) => {
                let hosts = self.selected_hosts(cx);
                if !hosts.is_empty() {
                    cx.emit(HostLaunch { hosts, destination });
                }
            }
            Command::CopyLink => match self.vault.host_link(id) {
                Ok(link) => cx.write_to_clipboard(ClipboardItem::new_string(link)),
                Err(e) => self.report_error(e.to_string(), cx),
            },
            Command::Connect if self.is_selected(id) => self.connect_selected(cx),
            Command::Ssh => self.connect_selection(true, cx),
            Command::Connect => self.connect_host(host, cx),
            Command::OpenFiles => cx.emit(OpenFiles(id)),
            Command::Edit => self.edit(Some(&host), w, cx),
            Command::Duplicate(index) => {
                let mut originals: Vec<_> = self
                    .hosts
                    .iter()
                    .filter(|h| self.is_selected(h.id))
                    .collect();
                self.sort.order(&mut originals);
                let ids: Vec<_> = originals.iter().map(|host| host.id).collect();
                match self.duplicate_records(&ids) {
                    Ok(()) => {
                        self.duplicate_focus_index = Some(index);
                        self.error = None;
                    }
                    Err(error) => self.report_error(error.to_string(), cx),
                }
            }
            Command::Remove => {
                let mut targets: Vec<_> = self
                    .hosts
                    .iter()
                    .filter(|host| self.is_selected(host.id))
                    .collect();
                self.sort.order(&mut targets);
                let targets = targets.into_iter().cloned().collect();
                self.confirm(Confirmation::Remove(targets), w, cx);
            }
        }
    }

    fn duplicate_records(&mut self, ids: &[HostId]) -> anyhow::Result<()> {
        self.vault.duplicate_hosts(ids)?;
        self.hosts = self.vault.hosts()?;
        self.tags.reload(&self.vault)
    }
}
