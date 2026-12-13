use super::Workspace;
use crate::theme::palette;
use crate::{terminal::Terminal, ui::*};
use gpui::{prelude::*, *};
use gpui_component::resizable::{ResizableState, resizable_panel, v_resizable};
use terust_model::{SavedSession, SavedSplit};
use terust_vault::Vault;

pub(super) struct Split {
    pub(super) companion: Option<EntityId>,
    resize: Entity<ResizableState>,
    upper_ratio: f32,
    lower_focused: bool,
}

#[derive(Clone)]
pub(super) struct DraggedSession {
    pub id: EntityId,
    pub title: String,
}

impl Render for DraggedSession {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        row()
            .rounded_md()
            .px_3()
            .h(px(29.))
            .bg(rgb(palette().card))
            .child(self.title.clone())
    }
}

impl Workspace {
    pub(super) fn tab_view(&self, id: EntityId) -> Option<Entity<Terminal>> {
        self.tabs
            .iter()
            .find(|(_, view)| view.entity_id() == id)
            .map(|(_, view)| view.clone())
    }

    pub(super) fn split_owner(&self, id: EntityId) -> Option<EntityId> {
        if self.splits.contains_key(&id) {
            return Some(id);
        }
        self.splits
            .iter()
            .find_map(|(&owner, split)| (split.companion == Some(id)).then_some(owner))
    }

    pub(super) fn is_split_companion(&self, id: EntityId) -> bool {
        self.split_owner(id).is_some_and(|owner| owner != id)
    }

    pub(super) fn split_horizontal(
        &mut self,
        id: EntityId,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.split_owner(id).is_none()
            && let Some(view) = self.tab_view(id)
        {
            self.activate(Some(view.clone()), w, cx);
            if self.active.as_ref() == Some(&view) {
                self.splits.insert(
                    id,
                    Split {
                        companion: None,
                        resize: cx.new(|_| ResizableState::default()),
                        upper_ratio: 0.5,
                        lower_focused: false,
                    },
                );
                cx.notify();
            }
        }
    }

    fn place_in_split(
        &mut self,
        owner: EntityId,
        drag: &DraggedSession,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.split_owner(drag.id).is_some() {
            return;
        }
        let view = self.tab_view(drag.id);
        if let (Some(split), Some(view)) = (self.splits.get_mut(&owner), view) {
            if split.companion.is_none() {
                split.companion = Some(drag.id);
                self.activate(Some(view), w, cx);
            }
        }
    }

    pub(super) fn remove_split(&mut self, id: EntityId) -> Option<EntityId> {
        let owner = self.split_owner(id)?;
        let removed = self.splits.remove(&owner)?;
        if owner == id {
            removed.companion
        } else {
            Some(owner)
        }
    }

    pub(super) fn replace_split_session(&mut self, before: EntityId, after: EntityId) {
        if let Some(split) = self.splits.remove(&before) {
            self.splits.insert(after, split);
            if self.saved_split == Some(before) {
                self.saved_split = Some(after);
            }
        } else if let Some(owner) = self.split_owner(before) {
            if let Some(split) = self.splits.get_mut(&owner) {
                split.companion = Some(after);
            }
        }
    }

    pub(super) fn activate_tab(
        &mut self,
        view: Entity<Terminal>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let companion = self
            .splits
            .get(&view.entity_id())
            .filter(|split| split.lower_focused)
            .and_then(|split| split.companion);
        let target = companion.and_then(|id| self.tab_view(id)).unwrap_or(view);
        self.activate(Some(target), w, cx);
    }

    pub(super) fn split_view(
        &self,
        active: &Entity<Terminal>,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let owner = self.split_owner(active.entity_id())?;
        let split = self.splits.get(&owner)?;
        let top = self.tab_view(owner)?;
        let bottom = split.companion.and_then(|id| self.tab_view(id));
        let has_pair = bottom.is_some();
        let first = self.pane(top, has_pair, cx);
        let second = if let Some(view) = bottom {
            self.pane(view, true, cx)
        } else {
            self.drop_zone(owner, cx).into_any_element()
        };
        let height = (w.viewport_size().height - px(50.)).max(px(200.));
        let upper = (height * split.upper_ratio).clamp(px(100.), height - px(100.));
        let workspace = cx.weak_entity();
        Some(
            v_resizable(("session-split", owner))
                .with_state(&split.resize)
                .child(resizable_panel().size(upper).child(first))
                .child(resizable_panel().size(height - upper).child(second))
                .on_resize(move |state, _, cx| {
                    if let [upper, lower] = state.read(cx).sizes().as_slice() {
                        let ratio = *upper / (*upper + *lower);
                        let _ = workspace.update(cx, |workspace, cx| {
                            if let Some(split) = workspace.splits.get_mut(&owner) {
                                split.upper_ratio = ratio;
                                workspace.persist_active_split(cx);
                            }
                        });
                    }
                })
                .into_any_element(),
        )
    }

    fn pane(&self, view: Entity<Terminal>, show_close: bool, cx: &mut Context<Self>) -> AnyElement {
        let id = view.entity_id();
        let pick = view.clone();
        col()
            .size_full()
            .id(("split-pane", id))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |workspace, _, _, cx| {
                    if workspace.editing_host.is_none() && workspace.active.as_ref() != Some(&pick)
                    {
                        workspace.active = Some(pick.clone());
                        workspace.persist_active_split(cx);
                        cx.notify();
                    }
                }),
            )
            .child(view)
            .when(show_close, |pane| {
                pane.child(
                    div()
                        .id(("close-pane", id))
                        .absolute()
                        .top_1()
                        .right_2()
                        .px_2()
                        .rounded_md()
                        .bg(rgb(palette().card))
                        .cursor_pointer()
                        .child("×")
                        .debug_selector(|| "close-pane".into())
                        .on_click(
                            cx.listener(move |workspace, _, w, cx| workspace.close(id, w, cx)),
                        ),
                )
            })
            .into_any_element()
    }

    fn drop_zone(&self, owner: EntityId, cx: &mut Context<Self>) -> impl IntoElement {
        col()
            .id(("split-drop", owner))
            .size_full()
            .debug_selector(|| "split-drop".into())
            .bg(rgb(palette().canvas))
            .items_center()
            .justify_center()
            .gap_2()
            .child("Drag & Drop a terminal tab here to see it in a workspace view")
            .child(
                button("dismiss-split", "Dismiss", false).on_click(cx.listener(
                    move |workspace, _, _, cx| {
                        workspace.splits.remove(&owner);
                        cx.notify();
                    },
                )),
            )
            .on_drop(cx.listener(move |workspace, session, w, cx| {
                workspace.place_in_split(owner, session, w, cx)
            }))
    }

    pub(crate) fn restore_layout(&mut self, vault: Vault, w: &mut Window, cx: &mut Context<Self>) {
        let saved = vault.workspace_split();
        self.layout_vault = Some(vault);
        let saved = match saved {
            Ok(Some(saved)) => saved,
            Ok(None) => return,
            Err(error) => {
                self.hosts
                    .update(cx, |page, cx| page.report_error(error.to_string(), cx));
                return;
            }
        };
        let request = |source| match source {
            SavedSession::Local => Ok(super::OpenSession::Local),
            SavedSession::Host(id) => self.hosts.read(cx).saved_connection(id),
        };
        let (upper, lower) =
            match request(saved.upper).and_then(|upper| Ok((upper, request(saved.lower)?))) {
                Ok(requests) => requests,
                Err(error) => {
                    self.hosts
                        .update(cx, |page, cx| page.report_error(error.to_string(), cx));
                    return;
                }
            };
        let Some(first) = self.start_session(&upper, w, cx) else {
            return;
        };
        let Some(second) = self.start_session(&lower, w, cx) else {
            self.session_sources.remove(&first.1.entity_id());
            return;
        };
        let owner = first.1.entity_id();
        let focused = if saved.lower_focused {
            second.1.clone()
        } else {
            first.1.clone()
        };
        self.splits.insert(
            owner,
            Split {
                companion: Some(second.1.entity_id()),
                resize: cx.new(|_| ResizableState::default()),
                upper_ratio: saved.upper_ratio,
                lower_focused: saved.lower_focused,
            },
        );
        self.tabs.extend([first, second]);
        self.saved_split = Some(owner);
        self.activate(Some(focused), w, cx);
    }

    pub(super) fn persist_active_split(&mut self, cx: &mut Context<Self>) {
        let Some(active) = self.active.as_ref().map(Entity::entity_id) else {
            return;
        };
        let Some(owner) = self.split_owner(active) else {
            return;
        };
        let Some(split) = self.splits.get_mut(&owner) else {
            return;
        };
        let Some(companion) = split.companion else {
            return;
        };
        split.lower_focused = active == companion;
        let Some(vault) = &self.layout_vault else {
            return;
        };
        let Some((&upper, &lower)) = self
            .session_sources
            .get(&owner)
            .zip(self.session_sources.get(&companion))
        else {
            return;
        };
        let saved = SavedSplit {
            upper,
            lower,
            upper_ratio: split.upper_ratio,
            lower_focused: split.lower_focused,
        };
        if let Err(error) = vault.save_workspace_split(Some(saved)) {
            self.hosts
                .update(cx, |page, cx| page.report_error(error.to_string(), cx));
        } else {
            self.saved_split = Some(owner);
        }
    }

    pub(super) fn clear_saved_split(
        &mut self,
        id: EntityId,
        partner: Option<EntityId>,
        cx: &mut Context<Self>,
    ) {
        let Some(saved) = self.saved_split else {
            return;
        };
        if (saved == id || Some(saved) == partner)
            && let Some(vault) = &self.layout_vault
        {
            if let Err(error) = vault.save_workspace_split(None) {
                self.hosts
                    .update(cx, |page, cx| page.report_error(error.to_string(), cx));
            } else {
                self.saved_split = None;
            }
        }
    }
}
