use super::{
    Editor, HostId, HostsPage, InputEvent, field,
    forwarding::picker::{Picker, PickerOwner},
    style::*,
};
use crate::{
    icons::icon,
    theme::palette,
    ui::{col, row},
};
use gpui::{prelude::*, *};

pub(super) struct Draft {
    hops: Vec<HostId>,
    picker: Option<Picker>,
}

impl HostsPage {
    fn hop_label(&self, id: HostId) -> String {
        self.hosts
            .iter()
            .find(|h| h.id == id)
            .map(|h| h.profile.label.clone())
            .unwrap_or_else(|| "Missing host".into())
    }

    fn finish_chain(&mut self, save: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let Some(draft) = editor.chain.take() else {
            return;
        };
        editor.focus.focus(w);
        if save {
            let old = std::mem::replace(&mut editor.host_chain, draft.hops);
            if editor.id.is_some() && !editor.address_missing(cx) {
                match self.persist(cx) {
                    Ok(_) => self.error = None,
                    Err(error) => {
                        if let Some(editor) = &mut self.editor {
                            editor.host_chain = old;
                        }
                        self.report_error(error.to_string(), cx);
                    }
                }
            }
        }
        cx.notify();
    }

    fn choose_jump(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let search = field("", "Search", w, cx);
        cx.subscribe(&search, |_, _, _: &InputEvent, cx| cx.notify())
            .detach();
        let picker = match Picker::new(search, &self.vault) {
            Ok(picker) => picker,
            Err(error) => return self.report_error(error.to_string(), cx),
        };
        if let Some(editor) = &mut self.editor
            && let Some(chain) = &mut editor.chain
        {
            chain.picker = Some(picker);
            editor.focus.focus(w);
            cx.notify();
        }
    }

    pub(super) fn return_to_chain(
        &mut self,
        id: Option<HostId>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(parent) = self.editor.as_mut().and_then(|e| e.parent.take()) else {
            return false;
        };
        parent.focus.focus(w);
        self.editor = Some(*parent);
        self.error = None;
        if let Some(id) = id {
            self.pick(id, w, cx);
        }
        cx.notify();
        true
    }
}

impl PickerOwner for HostsPage {
    fn picker_mut(&mut self) -> Option<&mut Picker> {
        self.editor.as_mut()?.chain.as_mut()?.picker.as_mut()
    }

    fn new_host(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        // A pending autosave belongs to the destination, never to the nested form.
        if let Some(editor) = &mut self.editor
            && editor.saving.take().is_some()
            && !editor.address_missing(cx)
            && let Err(error) = self.persist(cx)
        {
            return self.report_error(error.to_string(), cx);
        }
        let parent = self.editor.take();
        if let Err(error) = self.open_editor(None, w, cx) {
            self.editor = parent;
            return self.report_error(error.to_string(), cx);
        }
        if let Some(editor) = &mut self.editor {
            editor.parent = parent.map(Box::new);
            editor.address.focus_handle(cx).focus(w);
        }
    }

    fn pick(&mut self, id: HostId, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(editor) = &mut self.editor
            && let Some(draft) = &mut editor.chain
        {
            draft.hops.insert(0, id);
            draft.picker = None;
            editor.focus.focus(w);
            cx.notify();
        }
    }

    fn back(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(editor) = &mut self.editor
            && let Some(draft) = &mut editor.chain
        {
            if let Some(picker) = &mut draft.picker
                && picker.group.is_some()
            {
                picker.up(w, cx);
            } else {
                draft.picker = None;
                editor.focus.focus(w);
                cx.notify();
            }
        }
    }
}

impl Editor {
    pub(super) fn chain_field(
        &self,
        page: &HostsPage,
        cx: &Context<HostsPage>,
    ) -> impl IntoElement + use<> {
        let empty = self.host_chain.is_empty();
        let label = if empty {
            "Host Chaining".to_owned()
        } else {
            self.host_chain
                .iter()
                .map(|&id| page.hop_label(id))
                .collect::<Vec<_>>()
                .join(" → ")
        };
        row()
            .id("host-chain")
            .debug_selector(|| "Host Chaining".into())
            .h(px(36.))
            .px_2()
            .gap_1()
            .rounded_lg()
            .border_1()
            .border_color(rgb(palette().edge))
            .text_color(rgb(if empty {
                palette().placeholder
            } else {
                palette().ink
            }))
            .hover(|s| s.bg(rgb(palette().hover)))
            .cursor_pointer()
            .child(icon("groups", 14., palette().muted))
            .child(div().min_w_0().flex_1().truncate().child(label))
            .on_click(cx.listener(|page, _, w, cx| {
                if let Some(editor) = &mut page.editor {
                    editor.chain = Some(Draft {
                        hops: editor.host_chain.clone(),
                        picker: None,
                    });
                    editor.focus.focus(w);
                    cx.notify();
                }
            }))
    }
}

impl Draft {
    pub(super) fn render(&self, editor: &Editor, page: &HostsPage, cx: &Context<HostsPage>) -> Div {
        if let Some(picker) = &self.picker {
            let choices = page
                .hosts
                .iter()
                .filter(|h| Some(h.id) != editor.id && !self.hops.contains(&h.id))
                .cloned()
                .collect::<Vec<_>>();
            return picker.render(&choices, cx);
        }
        let mut labels = self
            .hops
            .iter()
            .map(|&id| page.hop_label(id))
            .collect::<Vec<_>>();
        let label = editor.label.read(cx).value();
        labels.push(if label.trim().is_empty() {
            editor.address.read(cx).value().to_string()
        } else {
            label.to_string()
        });
        let dirty = editor.host_chain != self.hops;
        let mut path = col()
            .id("chain-path")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(15.))
            .child(
                section()
                    .flex_none()
                    .gap(px(10.))
                    .child(div().line_height(px(21.)).child(format!(
                        "Adding another host will create a connection to {}",
                        labels[0]
                    )))
                    .child(
                        action("chain-add", "Add a Host")
                            .h(px(36.))
                            .justify_center()
                            .bg(rgb(palette().hover))
                            .on_click(cx.listener(|p, _, w, cx| p.choose_jump(w, cx))),
                    ),
            );
        for label in labels {
            path = path
                .child(row().flex_none().h(px(45.)).justify_center().child(icon(
                    "arrow-down",
                    17.,
                    palette().muted,
                )))
                .child(
                    row()
                        .h(px(60.))
                        .flex_none()
                        .gap(px(10.))
                        .px(px(10.))
                        .rounded_xl()
                        .bg(rgb(palette().surface))
                        .child(
                            row()
                                .size(px(40.))
                                .flex_none()
                                .rounded_xl()
                                .justify_center()
                                .bg(rgb(palette().badge))
                                .child(icon("server", 22., 0xffffff)),
                        )
                        .child(div().min_w_0().truncate().child(label)),
                );
        }
        col()
            .size_full()
            .debug_selector(|| "edit-chain".into())
            .child(
                row()
                    .h(px(56.))
                    .flex_none()
                    .px(px(8.))
                    .gap_2()
                    .bg(rgb(palette().surface))
                    .child(
                        action("chain-back", "")
                            .child(icon("arrow-left", 18., palette().ink))
                            .on_click(
                                cx.listener(|page, _, w, cx| page.finish_chain(false, w, cx)),
                            ),
                    )
                    .child(heading("Edit Chain").flex_1())
                    .child(
                        action("chain-save", "Save")
                            .bg(rgb(BLUE))
                            .text_color(rgb(0xffffff))
                            .h(px(25.))
                            .when(!dirty, |s| s.opacity(0.45).cursor_default())
                            .when(dirty, |s| {
                                s.on_click(
                                    cx.listener(|page, _, w, cx| page.finish_chain(true, w, cx)),
                                )
                            }),
                    ),
            )
            .child(path)
            .child(
                div().px(px(15.)).pb(px(20.)).child(
                    action("chain-clear", "Clear")
                        .h(px(36.))
                        .justify_center()
                        .bg(rgb(0xf15d62))
                        .text_color(rgb(0xffffff))
                        .when(self.hops.is_empty(), |s| s.opacity(0.45).cursor_default())
                        .when(!self.hops.is_empty(), |s| {
                            s.on_click(cx.listener(|page, _, _, cx| {
                                if let Some(chain) =
                                    page.editor.as_mut().and_then(|e| e.chain.as_mut())
                                {
                                    chain.hops.clear();
                                    cx.notify();
                                }
                            }))
                        }),
                ),
            )
    }
}
