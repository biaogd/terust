use super::{Confirmation, HostsPage, KeyDraft, KeyForm};
use crate::hosts::{Editor, credentials::Kind, style::*};
use crate::{
    icons::icon,
    theme::palette,
    ui::{col, row},
};
use gpui::{prelude::*, *};
use gpui_component::{
    Disableable,
    button::{Button, ButtonVariants},
    input::Escape as InputEscape,
};
use terust_model::{Authentication, KeyId};
use zeroize::Zeroizing;

pub(in crate::hosts) struct Enrollment {
    label: String,
    marker: std::sync::Arc<()>,
    cancel: Option<tokio::sync::oneshot::Sender<()>>,
}

impl HostsPage {
    pub(in crate::hosts) fn create_credential(
        &mut self,
        kind: Kind,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let label = editor.query.read(cx).value().trim().to_owned();
        if label.is_empty() {
            return;
        }
        self.error = None;
        if kind == Kind::Certificate {
            let mut form = self.build_key_form(None, w, cx);
            form.for_host = true;
            form.label
                .update(cx, |input, cx| input.set_value(label, w, cx));
            form.private_key.focus_handle(cx).focus(w);
            self.key_draft = Some(KeyDraft::Form(Box::new(form)));
        } else if kind == Kind::Fido {
            editor.focus.focus(w);
            editor.fido = Some(Enrollment {
                label,
                marker: Default::default(),
                cancel: None,
            });
            self.enroll_device(w, cx);
        }
        cx.notify();
    }

    fn enroll_device(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let Some(enrollment) = editor.fido.as_mut() else {
            return;
        };
        if enrollment.cancel.is_some() {
            return;
        }
        self.error = None;
        let (cancel, mut cancelled) = tokio::sync::oneshot::channel();
        enrollment.cancel = Some(cancel);
        let marker = enrollment.marker.clone();
        let task = cx.background_executor().spawn(async move {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            runtime.block_on(async {
                tokio::select! {
                    biased;
                    _ = &mut cancelled => anyhow::bail!("Enrollment cancelled"),
                    result = terust_ssh::enroll_fido() => result,
                }
            })
        });
        cx.spawn_in(w, async move |page, cx| {
            let result = task.await;
            let _ = page.update_in(cx, |page, w, cx| {
                let Some(enrollment) = page.editor.as_mut().and_then(|e| e.fido.as_mut()) else {
                    return;
                };
                if !std::sync::Arc::ptr_eq(&marker, &enrollment.marker) {
                    return;
                }
                enrollment.cancel = None;
                let label = enrollment.label.clone();
                let result = result.and_then(|key| {
                    let public = terust_ssh::openssh_public_key(&key, None)?.unwrap_or_default();
                    page.vault
                        .import_key(&label, &key, Some("FIDO2"), &public, "")
                });
                page.finish_enrollment(result, w, cx);
            });
        })
        .detach();
        cx.notify();
    }

    fn finish_enrollment(
        &mut self,
        result: anyhow::Result<KeyId>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(id) => {
                self.key_draft = None;
                self.error = None;
                if let Some(editor) = &mut self.editor {
                    editor.fido = None;
                }
                self.reload_keys(cx);
                self.attach_key(Authentication::ManagedKey { id }, w, cx);
            }
            Err(e) => self.report_error(e.to_string(), cx),
        }
    }

    fn save_certificate(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(KeyDraft::Form(form)) = &self.key_draft else {
            return;
        };
        if !form.for_host || form.loading {
            return;
        }
        let key = Zeroizing::new(form.private_key.read(cx).text().to_string());
        let cert = form.certificate.read(cx).value();
        let result = terust_ssh::validate_certificate(&cert, &key).and_then(|()| {
            let info = terust_ssh::inspect_private_key(&key)?;
            self.vault.import_key(
                form.label.read(cx).value().trim(),
                &key,
                info.algorithm,
                info.public_key.as_deref().unwrap_or(""),
                &cert,
            )
        });
        self.finish_enrollment(result, w, cx);
    }

    pub(in crate::hosts) fn cancel_enrollment(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(editor) = &mut self.editor
            && editor.fido.take().is_some()
        {
            self.error = None;
            editor.focus.focus(w);
            cx.notify();
            return true;
        }
        if matches!(&self.key_draft, Some(KeyDraft::Form(f)) if f.for_host) {
            self.confirm(Confirmation::DiscardKey, w, cx);
            return true;
        }
        false
    }

    fn set_private_text(&mut self, generate: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(KeyDraft::Form(form)) = &self.key_draft else {
            return;
        };
        let value = if generate {
            match terust_ssh::generate_ed25519_key("", 4) {
                Ok(key) => key.to_string(),
                Err(e) => return self.report_error(e.to_string(), cx),
            }
        } else {
            let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
                return;
            };
            text
        };
        form.private_key
            .update(cx, |s, cx| s.set_value(value, w, cx));
    }

    pub(in crate::hosts) fn enrollment_panel(
        &self,
        editor: &Editor,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let form = match &self.key_draft {
            Some(KeyDraft::Form(f)) if f.for_host => Some(f.as_ref()),
            _ => None,
        };
        if form.is_none() && editor.fido.is_none() {
            return None;
        }
        let panel = col()
            .id("host-key-editor")
            .size_full()
            .overflow_y_scroll()
            .p_3()
            .gap_3()
            .capture_action(cx.listener(|page, _: &InputEscape, w, cx| {
                page.cancel_enrollment(w, cx);
                cx.stop_propagation();
            }))
            .capture_key_down(cx.listener(|page, e: &KeyDownEvent, w, cx| {
                if e.keystroke.key == "escape" {
                    page.cancel_enrollment(w, cx);
                    w.prevent_default();
                    cx.stop_propagation();
                }
            }))
            .child(
                row()
                    .gap_2()
                    .child(
                        action("credential-back", "")
                            .child(icon("chevron-left", 16., palette().ink))
                            .on_click(cx.listener(|page, _, w, cx| {
                                page.cancel_enrollment(w, cx);
                            })),
                    )
                    .child("New Key")
                    .child(div().flex_1())
                    .when_some(form, |r, f| {
                        let enabled = ready(f, cx);
                        r.child(
                            div().debug_selector(|| "save-certificate".into()).child(
                                Button::new("save-certificate")
                                    .primary()
                                    .label("Save")
                                    .disabled(!enabled)
                                    .on_click(
                                        cx.listener(|page, _, w, cx| page.save_certificate(w, cx)),
                                    ),
                            ),
                        )
                    }),
            )
            .when_some(self.error.clone(), |p, e| {
                p.child(div().text_sm().text_color(rgb(palette().error)).child(e))
            });
        Some(if let Some(f) = form {
            panel
                .child(
                    row()
                        .gap_2()
                        .child(
                            action("certificate-paste", "Paste").on_click(
                                cx.listener(|p, _, w, cx| p.set_private_text(false, w, cx)),
                            ),
                        )
                        .child(
                            action("certificate-import", "Import")
                                .on_click(cx.listener(|p, _, w, cx| p.choose_key_file(w, cx))),
                        )
                        .child(
                            action("certificate-generate", "Generate").on_click(
                                cx.listener(|p, _, w, cx| p.set_private_text(true, w, cx)),
                            ),
                        ),
                )
                .child(self.key_form_body(f, w, cx))
        } else {
            panel.child(
                col()
                    .debug_selector(|| "fido-device".into())
                    .items_center()
                    .gap_3()
                    .p_3()
                    .child(icon("fido2", 28., palette().muted))
                    .child("Insert FIDO2 device")
                    .child(
                        div()
                            .text_sm()
                            .child("Connect your FIDO2 device and touch it when prompted."),
                    )
                    .when(self.error.is_some(), |p| {
                        p.child(
                            action("retry-fido", "Retry")
                                .on_click(cx.listener(|page, _, w, cx| page.enroll_device(w, cx))),
                        )
                    }),
            )
        })
    }
}

fn ready(form: &KeyForm, cx: &App) -> bool {
    !form.loading
        && form.info.is_some()
        && !form.label.read(cx).value().trim().is_empty()
        && !form.certificate.read(cx).value().trim().is_empty()
}
