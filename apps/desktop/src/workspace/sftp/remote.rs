use super::{
    Directory, Edit, Entry, FileBrowser, Operation,
    navigation::{self, Navigate, Side},
    pane::{self, DraggedFiles},
    permissions::PermissionTarget,
    transfers::{self, TargetDir},
};
use crate::theme::palette;
use crate::ui::col;
use gpui::{prelude::*, *};
use gpui_component::{
    button::{Button, ButtonVariants},
    input::Input,
    menu::{DropdownMenu, PopupMenu},
};
use terust_ssh::sftp::RemotePath;

#[derive(Clone)]
enum FileAction {
    Run(Operation),
    Create,
    Rename(RemotePath),
    Delete(Vec<(RemotePath, bool)>),
    Close,
}

impl Directory {
    fn open_entry(&self, entry: &Entry) -> Option<Operation> {
        let path = self.location().join(&entry.name);
        match entry.details.kind {
            pane::FileKind::Directory => Some(Operation::Browse(path, None)),
            pane::FileKind::Link => Some(Operation::OpenLink(path)),
            _ => None,
        }
    }
}

impl FileBrowser {
    #[cfg(all(test, unix))]
    pub(in super::super) fn remote_directory_path(&self) -> Option<&std::path::Path> {
        self.remote_directory_on(Side::Right)
    }

    #[cfg(all(test, unix))]
    pub(in super::super) fn remote_directory_on(&self, side: Side) -> Option<&std::path::Path> {
        Some(
            self.remote[side.index()]
                .connection
                .as_ref()?
                .1
                .path
                .as_ref(),
        )
    }

    #[cfg(all(test, unix))]
    pub(in super::super) fn has_remote_path_editor(&self) -> bool {
        self.remote[Side::Right.index()].editing_path
    }

    #[cfg(all(test, unix))]
    pub(in super::super) fn remote_location_on(&self, side: Side) -> Option<&std::path::Path> {
        Some(
            self.remote[side.index()]
                .connection
                .as_ref()?
                .1
                .location()
                .as_ref(),
        )
    }

    #[cfg(all(test, unix))]
    pub(in super::super) fn remote_link_sizes(&self, side: Side) -> Vec<Option<u64>> {
        let pane = &self.remote[side.index()];
        let (_, directory) = pane.connection.as_ref().unwrap();
        directory
            .visible_rows(self.sorting[side.index()], "", pane.show_hidden)
            .into_iter()
            .map(|index| &directory.entries[index])
            .filter(|entry| matches!(entry.details.kind, pane::FileKind::Link))
            .map(|entry| entry.details.size)
            .collect()
    }

    #[cfg(all(test, unix))]
    pub(in super::super) fn remote_visible_names(&self) -> Vec<String> {
        let remote = &self.remote[Side::Right.index()];
        let directory = &remote.connection.as_ref().unwrap().1;
        directory
            .visible_rows(self.sorting[Side::Right.index()], "", remote.show_hidden)
            .into_iter()
            .map(|index| directory.entries[index].name.to_string_lossy().into_owned())
            .collect()
    }

    fn remote_visible_rows(&self, side: Side, cx: &App) -> Vec<usize> {
        let remote = &self.remote[side.index()];
        let Some((_, directory)) = &remote.connection else {
            return Vec::new();
        };
        let query = remote.filter.read(cx).value().trim().to_lowercase();
        directory.visible_rows(self.sorting[side.index()], &query, remote.show_hidden)
    }

    pub(super) fn remote_select_all(&mut self, side: Side, cx: &mut Context<Self>) {
        let rows = self.remote_visible_rows(side, cx);
        self.remote[side.index()].selection.select_all(&rows);
        cx.notify();
    }

    pub(super) fn remote_step_selection(
        &mut self,
        side: Side,
        delta: isize,
        cx: &mut Context<Self>,
    ) {
        let rows = self.remote_visible_rows(side, cx);
        if self.remote[side.index()]
            .selection
            .step(&rows, delta)
            .is_some()
        {
            cx.notify();
        }
    }

    pub(super) fn remote_open_selected(
        &mut self,
        side: Side,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(operation) = self.remote[side.index()]
            .connection
            .as_ref()
            .and_then(|(_, dir)| {
                let index = self.remote[side.index()].selection.single()?;
                let entry = dir.entries.get(index)?;
                dir.open_entry(entry)
            })
        else {
            return;
        };
        self.run(side, operation, w, cx);
    }

    pub(super) fn remote_start_delete(
        &mut self,
        side: Side,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items: Vec<(RemotePath, bool)> = self.remote[side.index()]
            .connection
            .as_ref()
            .map(|(_, dir)| {
                self.remote[side.index()]
                    .selection
                    .indices()
                    .into_iter()
                    .filter_map(|index| {
                        let entry = dir.entries.get(index)?;
                        Some((
                            dir.path.join(&entry.name),
                            entry.details.kind.is_directory(),
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default();
        if !items.is_empty() {
            self.edit(side, Edit::Remove(items), w, cx);
        }
    }

    fn move_remote_indices(
        &mut self,
        side: Side,
        indices: &[usize],
        target_dir: RemotePath,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let moves: Vec<(RemotePath, RemotePath)> = self.remote[side.index()]
            .connection
            .as_ref()
            .map(|(_, dir)| {
                indices
                    .iter()
                    .filter_map(|&index| {
                        let entry = dir.entries.get(index)?;
                        let from = dir.path.join(&entry.name);
                        let to = target_dir.join(&entry.name);
                        let within = target_dir
                            .as_bytes()
                            .strip_prefix(from.as_bytes())
                            .is_some_and(|tail| tail.is_empty() || tail.starts_with(b"/"));
                        (from != to && !within).then_some((from, to))
                    })
                    .collect()
            })
            .unwrap_or_default();
        if !moves.is_empty() {
            self.run(side, Operation::MoveMany(moves), w, cx);
        }
    }

    fn apply_remote_path(&mut self, side: Side, w: &mut Window, cx: &mut Context<Self>) {
        let Some((_, directory)) = self.remote[side.index()]
            .connection
            .as_ref()
            .filter(|_| self.remote[side.index()].editing_path)
        else {
            return;
        };
        let value = self.remote[side.index()].path.read(cx).value();
        if value.is_empty() {
            return;
        }
        let destination = if value.starts_with('/') {
            RemotePath::from(value.to_string())
        } else {
            directory.location().join(value.as_bytes())
        };
        self.remote[side.index()].editing_path = false;
        self.focus.focus(w);
        self.run(side, Operation::Browse(destination, None), w, cx);
    }

    fn edit_remote_path(&mut self, side: Side, w: &mut Window, cx: &mut Context<Self>) {
        let remote = &mut self.remote[side.index()];
        let Some((_, directory)) = &remote.connection else {
            return;
        };
        remote.editing_path = true;
        remote.path.update(cx, |input, cx| {
            input.set_value(
                navigation::editable_path(directory.location().as_bytes()),
                w,
                cx,
            );
            input.focus_handle(cx).focus(w);
        });
        cx.notify();
    }

    fn navigate_remote(
        &mut self,
        side: Side,
        action: Navigate,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            Navigate::Directory(path) => {
                self.run(side, Operation::Browse(path.into(), None), w, cx)
            }
            Navigate::History(direction) => {
                if let Some(path) = self.remote[side.index()].history.target(direction).cloned() {
                    self.run(side, Operation::Browse(path, Some(direction)), w, cx);
                }
            }
            Navigate::EditPath => self.edit_remote_path(side, w, cx),
            Navigate::SubmitPath => self.apply_remote_path(side, w, cx),
            Navigate::DismissPath => {
                self.remote[side.index()].editing_path = false;
                cx.notify();
            }
        }
    }

    fn toggle_remote_hidden(&mut self, side: Side, cx: &mut Context<Self>) {
        let remote = &mut self.remote[side.index()];
        remote.show_hidden = !remote.show_hidden;
        if !remote.show_hidden
            && let Some((_, directory)) = &remote.connection
        {
            remote.selection.retain(|index| {
                directory
                    .entries
                    .get(index)
                    .is_some_and(|entry| !entry.name.as_bytes().starts_with(b"."))
            });
        }
        cx.notify();
    }

    fn remote_menu_items(
        &self,
        side: Side,
        kind: pane::MenuKind,
        page: WeakEntity<Self>,
    ) -> Vec<pane::MenuEntry> {
        let remote = &self.remote[side.index()];
        let Some((_, directory)) = &remote.connection else {
            return Vec::new();
        };
        let ready = remote.job.is_none() && remote.edit.is_none();
        let hidden = remote.show_hidden;
        let can_copy = ready && self.can_copy_from(side);
        let directory_path = directory.location().clone();
        let single_entry = remote
            .selection
            .single()
            .and_then(|index| directory.entries.get(index));
        let selected_entries: Vec<&Entry> = remote
            .selection
            .indices()
            .into_iter()
            .filter_map(|index| directory.entries.get(index))
            .collect();

        let item = |selector: &'static str,
                    label: &'static str,
                    choice: Option<FileAction>,
                    danger: bool| {
            let target = page.clone();
            let disabled =
                choice.is_none() || (!ready && !matches!(choice, Some(FileAction::Close)));
            let entry = if danger {
                pane::MenuEntry::danger(selector, label, disabled)
            } else {
                pane::MenuEntry::new(selector, label, disabled)
            };
            entry.on_click(move |w, cx| {
                if let Some(action) = choice.clone() {
                    let _ = target.update(cx, |page, cx| match action {
                        FileAction::Run(operation) => page.run(side, operation, w, cx),
                        FileAction::Create => page.edit(side, Edit::Create, w, cx),
                        FileAction::Rename(path) => page.edit(side, Edit::Rename(path), w, cx),
                        FileAction::Delete(items) => page.edit(side, Edit::Remove(items), w, cx),
                        FileAction::Close => page.disconnect(side, w, cx),
                    });
                }
            })
        };

        let has_directory = selected_entries
            .iter()
            .any(|entry| entry.details.kind.is_directory());
        let hide_open = has_directory || selected_entries.len() > 1;
        let open = single_entry
            .and_then(|entry| directory.open_entry(entry))
            .map(FileAction::Run);
        let rename = single_entry.map(|entry| FileAction::Rename(directory.path.join(&entry.name)));
        let remove = (!selected_entries.is_empty()).then(|| {
            FileAction::Delete(
                selected_entries
                    .iter()
                    .map(|entry| {
                        (
                            directory.path.join(&entry.name),
                            entry.details.kind.is_directory(),
                        )
                    })
                    .collect(),
            )
        });
        let perm_target = single_entry.map(|entry| {
            (
                vec![PermissionTarget::Remote(directory.path.join(&entry.name))],
                entry.name.to_string_lossy().into_owned(),
                entry.details.permissions.unwrap_or(0o644),
            )
        });

        let mut items = Vec::new();
        if !hide_open {
            items.push(item("sftp-menu-open", "Open", open, false));
            items.push(pane::MenuEntry::new(
                "sftp-menu-open-with",
                "Open with...",
                true,
            ));
        }

        let copy_page = page.clone();
        items.push(
            transfers::copy_menu_item("sftp-download", can_copy).on_click(move |w, cx| {
                let _ = copy_page.update(cx, |page, cx| page.copy_selected(side, w, cx));
            }),
        );
        items.push(item("sftp-menu-rename", "Rename", rename, false));
        items.push(item("sftp-menu-delete", "Delete", remove, true));
        items.push(item(
            "sftp-menu-refresh",
            "Refresh",
            Some(FileAction::Run(Operation::Browse(directory_path, None))),
            false,
        ));
        items.push(item(
            "sftp-menu-new-folder",
            "New Folder",
            Some(FileAction::Create),
            false,
        ));

        if kind == pane::MenuKind::Actions {
            let toggle_hidden = page.clone();
            items.push(
                pane::MenuEntry::hidden_files(side, hidden).on_click(move |_, cx| {
                    let _ = toggle_hidden.update(cx, |page, cx| {
                        page.toggle_remote_hidden(side, cx);
                    });
                }),
            );
        }

        let perm_page = page.clone();
        items.push(
            pane::MenuEntry::new(
                "sftp-menu-permissions",
                "Edit Permissions",
                !ready || perm_target.is_none(),
            )
            .on_click(move |w, cx| {
                if let Some((targets, title, initial_mode)) = &perm_target {
                    let _ = perm_page.update(cx, |page, cx| {
                        page.open_permissions(
                            side,
                            targets.clone(),
                            title.clone(),
                            *initial_mode,
                            w,
                            cx,
                        )
                    });
                }
            }),
        );

        if kind == pane::MenuKind::Actions {
            let select_all = page.clone();
            items.push(
                pane::MenuEntry::new("sftp-menu-select-all", "Select All", !ready).on_click(
                    move |_, cx| {
                        let _ = select_all.update(cx, |page, cx| page.remote_select_all(side, cx));
                    },
                ),
            );
            items.push(item(
                "sftp-menu-close",
                "Close",
                Some(FileAction::Close),
                true,
            ));
        }
        items
    }

    fn show_remote_context_menu(
        &mut self,
        side: Side,
        position: Point<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = self.remote_menu_items(side, pane::MenuKind::Context, cx.weak_entity());
        self.show_context_menu(position, items, w, cx);
    }

    pub(super) fn remote_files(
        &self,
        side: Side,
        directory: &Directory,
        wide: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let remote = &self.remote[side.index()];
        let query = remote.filter.read(cx).value().trim().to_lowercase();
        let visible =
            directory.visible_rows(self.sorting[side.index()], &query, remote.show_hidden);
        let visible_for_clicks = visible.clone();
        pane::pane()
            .child(
                pane::toolbar(pane::endpoint_button(
                    side,
                    remote.label.clone().unwrap_or_default(),
                    "server",
                    cx,
                ))
                .child(pane::filter(&remote.filter).debug_selector(move || side.id("filter")))
                .child(self.remote_actions(side, cx)),
            )
            .child(navigation::location(
                side,
                directory.location().as_bytes(),
                &remote.history,
                remote.editing_path.then_some(&remote.path),
                remote.job.is_some() || remote.edit.is_some(),
                Self::navigate_remote,
                cx,
            ))
            .when_some(remote.edit.as_ref(), |pane, edit| {
                let removing = matches!(edit, Edit::Remove(..));
                pane.child(
                    pane::navigation()
                        .h(px(44.))
                        .gap_2()
                        .map(|bar| match edit {
                            Edit::Remove(items) => {
                                let prompt = if items.len() == 1 {
                                    format!("Delete {}?", items[0].0.to_string_lossy())
                                } else {
                                    format!("Delete {} selected items?", items.len())
                                };
                                bar.child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(px(13.))
                                        .text_color(rgb(palette().ink))
                                        .child(prompt),
                                )
                            }
                            _ => bar.child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .capture_key_down(cx.listener(
                                        move |page, event: &KeyDownEvent, w, cx| {
                                            if event.keystroke.key == "enter" {
                                                cx.stop_propagation();
                                                page.apply(side, w, cx);
                                            } else if event.keystroke.key == "escape" {
                                                cx.stop_propagation();
                                                page.remote[side.index()].edit = None;
                                                page.focus.focus(w);
                                                cx.notify();
                                            }
                                        },
                                    ))
                                    .child(Input::new(&remote.filename)),
                            ),
                        })
                        .child(
                            pane::action_button(
                                "sftp-apply",
                                if removing { "Delete" } else { "Confirm" },
                                if removing {
                                    pane::DANGER
                                } else {
                                    pane::PRIMARY
                                },
                                0xffffff,
                                if removing {
                                    pane::DANGER_HOVER
                                } else {
                                    pane::PRIMARY_HOVER
                                },
                            )
                            .h(px(30.))
                            .px_3()
                            .on_click(cx.listener(move |page, _, w, cx| page.apply(side, w, cx))),
                        )
                        .child(
                            pane::action_button(
                                "sftp-cancel",
                                "Cancel",
                                palette().control,
                                palette().ink,
                                palette().selected,
                            )
                            .h(px(30.))
                            .px_3()
                            .on_click(cx.listener(
                                move |page, _, w, cx| {
                                    page.remote[side.index()].edit = None;
                                    page.focus.focus(w);
                                    cx.notify();
                                },
                            )),
                        ),
                )
            })
            .child(pane::table_heading(
                side,
                wide,
                self.sorting[side.index()],
                cx,
            ))
            .child(
                col()
                    .id("sftp-list")
                    .debug_selector(move || side.id("list"))
                    .track_scroll(&remote.scroll)
                    .overflow_y_scroll()
                    .flex_1()
                    .min_h_0()
                    .drag_over::<DraggedFiles>(move |style, drag, _, _| {
                        if drag.source_side != side {
                            style
                                .bg(rgb(palette().highlight))
                                .border_2()
                                .border_color(rgb(pane::PRIMARY))
                        } else {
                            style
                        }
                    })
                    .drag_over::<ExternalPaths>(|style, _, _, _| {
                        style
                            .bg(rgb(palette().highlight))
                            .border_2()
                            .border_color(rgb(pane::PRIMARY))
                    })
                    .on_drop(cx.listener(move |page, drag: &DraggedFiles, w, cx| {
                        if drag.source_side != side {
                            page.copy_indices(drag.source_side, &drag.indices, None, w, cx);
                        }
                    }))
                    .on_drop(cx.listener(move |page, paths: &ExternalPaths, w, cx| {
                        page.drop_external_paths(side, paths, None, w, cx);
                    }))
                    .on_click(cx.listener(move |page, _, w, cx| {
                        page.focused_side = side;
                        page.focus.focus(w);
                        page.remote[side.index()].selection.clear();
                        cx.notify();
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |page, event: &MouseDownEvent, w, cx| {
                            page.focused_side = side;
                            page.focus.focus(w);
                            page.remote[side.index()].selection.clear();
                            page.show_remote_context_menu(side, event.position, w, cx);
                        }),
                    )
                    .when_some(remote_parent(directory.location()), |list, parent| {
                        let drop_parent = remote_parent(&directory.path).unwrap_or(parent.clone());
                        list.child(
                            pane::parent_row(side)
                                .drag_over::<DraggedFiles>(move |style, drag, _, _| {
                                    if drag.source_side == side {
                                        style
                                            .bg(rgb(palette().highlight_hover))
                                            .border_1()
                                            .border_color(rgb(pane::PRIMARY))
                                    } else {
                                        style
                                    }
                                })
                                .on_drop(cx.listener(move |page, drag: &DraggedFiles, w, cx| {
                                    if drag.source_side == side {
                                        page.move_remote_indices(
                                            side,
                                            &drag.indices,
                                            drop_parent.clone(),
                                            w,
                                            cx,
                                        );
                                    } else {
                                        page.copy_indices(
                                            drag.source_side,
                                            &drag.indices,
                                            None,
                                            w,
                                            cx,
                                        );
                                    }
                                }))
                                .on_drop(cx.listener(move |page, paths: &ExternalPaths, w, cx| {
                                    page.drop_external_paths(side, paths, None, w, cx);
                                }))
                                .on_click(cx.listener(move |page, event: &ClickEvent, w, cx| {
                                    cx.stop_propagation();
                                    if page.remote[side.index()].edit.is_none() {
                                        page.remote[side.index()].selection.clear();
                                        page.focused_side = side;
                                        page.focus.focus(w);
                                        if event.click_count() >= 2 {
                                            page.run(
                                                side,
                                                Operation::Browse(parent.clone(), None),
                                                w,
                                                cx,
                                            );
                                        }
                                        cx.notify();
                                    }
                                })),
                        )
                    })
                    .children(visible.into_iter().enumerate().map(|(position, index)| {
                        let entry = &directory.entries[index];
                        let operation = directory.open_entry(entry);
                        let is_dir = entry.details.kind.is_directory();
                        let entry_path = directory.path.join(&entry.name);
                        let drag_indices = remote.selection.drag_indices(index);
                        let drag_payload = DraggedFiles {
                            source_side: side,
                            indices: drag_indices,
                            label: entry.name.to_string_lossy().into_owned(),
                            kind: entry.details.kind,
                        };
                        let visible_click = visible_for_clicks.clone();
                        let drop_dir = entry_path.clone();
                        let drop_ext_dir = entry_path;
                        pane::file_row(
                            ("sftp-entry", index),
                            entry.display_name(),
                            entry.details,
                            wide,
                            remote.selection.contains(index),
                        )
                        .debug_selector(move || side.id(&format!("entry-{position}")))
                        .on_drag(drag_payload, |drag, _, _, cx| cx.new(|_| drag.clone()))
                        .when(is_dir, |row| {
                            row.drag_over::<DraggedFiles>(move |style, drag, _, _| {
                                if drag.source_side == side && drag.indices.contains(&index) {
                                    style
                                } else {
                                    style
                                        .bg(rgb(palette().highlight_hover))
                                        .border_1()
                                        .border_color(rgb(pane::PRIMARY))
                                }
                            })
                            .drag_over::<ExternalPaths>(|style, _, _, _| {
                                style
                                    .bg(rgb(palette().highlight_hover))
                                    .border_1()
                                    .border_color(rgb(pane::PRIMARY))
                            })
                            .on_drop(cx.listener(move |page, drag: &DraggedFiles, w, cx| {
                                if drag.source_side != side {
                                    page.copy_indices(
                                        drag.source_side,
                                        &drag.indices,
                                        Some(TargetDir::Remote(drop_dir.clone())),
                                        w,
                                        cx,
                                    );
                                } else {
                                    page.move_remote_indices(
                                        side,
                                        &drag.indices,
                                        drop_dir.clone(),
                                        w,
                                        cx,
                                    );
                                }
                            }))
                            .on_drop(cx.listener(
                                move |page, paths: &ExternalPaths, w, cx| {
                                    page.drop_external_paths(
                                        side,
                                        paths,
                                        Some(TargetDir::Remote(drop_ext_dir.clone())),
                                        w,
                                        cx,
                                    );
                                },
                            ))
                        })
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |page, event: &MouseDownEvent, w, cx| {
                                cx.stop_propagation();
                                page.focused_side = side;
                                page.focus.focus(w);
                                page.remote[side.index()]
                                    .selection
                                    .select_for_context_menu(index);
                                page.show_remote_context_menu(side, event.position, w, cx);
                            }),
                        )
                        .on_click(cx.listener(
                            move |page, event: &ClickEvent, w, cx| {
                                cx.stop_propagation();
                                if page.remote[side.index()].edit.is_none()
                                    && page.remote[side.index()].job.is_none()
                                {
                                    page.focused_side = side;
                                    page.focus.focus(w);
                                    let modifiers = event.modifiers();
                                    let selection = &mut page.remote[side.index()].selection;
                                    if modifiers.platform || modifiers.control {
                                        selection.toggle(index);
                                    } else if modifiers.shift {
                                        selection.select_range(&visible_click, index);
                                    } else {
                                        selection.select_only(index);
                                        if event.click_count() >= 2
                                            && let Some(operation) = &operation
                                        {
                                            page.run(side, operation.clone(), w, cx);
                                        }
                                    }
                                    cx.notify();
                                }
                            },
                        ))
                    })),
            )
    }

    fn remote_actions(&self, side: Side, cx: &Context<Self>) -> impl IntoElement + use<> {
        let page = cx.weak_entity();
        div()
            .id("sftp-remote-actions-trigger")
            .debug_selector(move || side.id("actions"))
            .child(
                Button::new("sftp-remote-actions")
                    .ghost()
                    .compact()
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(palette().ink))
                            .child("Actions"),
                    )
                    .child(crate::icons::icon("chevron-down", 10., palette().ink))
                    .dropdown_menu_with_anchor(Corner::TopRight, move |menu, _, cx| {
                        let Some(entity) = page.upgrade() else {
                            return menu;
                        };
                        entity
                            .read(cx)
                            .remote_menu_items(side, pane::MenuKind::Actions, page.clone())
                            .into_iter()
                            .map(pane::MenuEntry::into_popup_item)
                            .fold(menu.min_w(pane::MENU_WIDTH), PopupMenu::item)
                    }),
            )
    }
}

pub(super) fn remote_parent(path: &RemotePath) -> Option<RemotePath> {
    let bytes = path.as_bytes();
    let end = bytes.iter().rposition(|&c| c != b'/')?;
    let slash = bytes[..=end].iter().rposition(|&c| c == b'/')?;
    Some(RemotePath::from(&bytes[..slash.max(1)]))
}
