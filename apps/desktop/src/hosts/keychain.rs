mod enrollment;
mod view;
pub(super) use enrollment::Enrollment;

use super::{HostsPage, confirmation::Confirmation, editor::field};
use anyhow::{Context as _, Result, ensure};
use gpui::{prelude::*, *};
use gpui_component::input::{InputEvent, InputState};
use std::{
    fs::File,
    future::Future,
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};
use terust_model::{KeyDetails, KeyEntry, KeyId};
use terust_ssh::PrivateKeyInfo;
use zeroize::Zeroizing;

const MAX_KEY_BYTES: u64 = 256 * 1024;

pub(super) enum KeyDraft {
    Form(Box<KeyForm>),
    Generate(KeyGeneration),
}

pub(super) struct KeyForm {
    for_host: bool,
    id: Option<KeyId>,
    label: Entity<InputState>,
    passphrase: Entity<InputState>,
    pub(super) private_key: Entity<InputState>,
    public_key: Entity<InputState>,
    certificate: Entity<InputState>,
    info: Option<PrivateKeyInfo>,
    pub(super) private_error: Option<String>,
    source_request: usize,
    loading: bool,
    dirty: bool,
    material_changed: bool,
    saving: Option<Task<()>>,
    unlocking: Option<Task<()>>,
}

impl KeyForm {
    fn incomplete(&self, cx: &App) -> bool {
        self.info.is_none() || (self.id.is_some() && self.label.read(cx).value().trim().is_empty())
    }
}

struct LoadedKeyFile {
    private: Zeroizing<String>,
    info: PrivateKeyInfo,
}

pub(super) struct KeyGeneration {
    label: Entity<InputState>,
    passphrase: Entity<InputState>,
    rounds: Entity<InputState>,
    loading: bool,
}

fn multiline_field(value: &str, w: &mut Window, cx: &mut Context<HostsPage>) -> Entity<InputState> {
    cx.new(|cx| {
        InputState::new(w, cx)
            .multi_line(true)
            .soft_wrap(true)
            .default_value(value.to_owned())
    })
}

fn load_key_file(path: &Path) -> Result<LoadedKeyFile> {
    ensure!(path.is_file(), "Choose a private key file");
    let file = File::open(path).context("Could not open the private key file")?;
    let mut private = Zeroizing::new(String::new());
    file.take(MAX_KEY_BYTES + 1).read_to_string(&mut private)?;
    ensure!(
        private.len() as u64 <= MAX_KEY_BYTES,
        "The private key is too large"
    );
    let info = terust_ssh::inspect_private_key(&private)?;
    Ok(LoadedKeyFile { private, info })
}

pub(super) fn key_type_label(algorithm: Option<&str>) -> String {
    match algorithm {
        Some(algo) if !algo.trim().is_empty() => format!("Type {}", algo.trim().to_uppercase()),
        _ => "Type unknown".into(),
    }
}

fn default_key_label(info: Option<&PrivateKeyInfo>) -> String {
    match info.and_then(|info| info.algorithm) {
        Some(algo) => key_type_label(Some(algo)),
        None => "SSH key".into(),
    }
}

impl HostsPage {
    pub(super) fn show_keychain(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.finish_snippets(w, cx)
            || !self.finish_group(w, cx)
            || !self.finish_forward_edit(w, cx)
        {
            return;
        }
        if self.editor.is_some() {
            self.close_editor(w, cx);
            if self.editor.is_some() {
                return;
            }
        }
        self.known_hosts = None;
        self.logs = None;
        self.keychain_open = true;
        self.forwarding_open = false;
        self.snippets_open = false;
        self.error = None;
        self.reload_keys(cx);
        self.results_focus.focus(w);
        cx.notify();
    }

    pub(super) fn reload_keys(&mut self, cx: &mut Context<Self>) {
        match self.vault.keys() {
            Ok(keys) => self.keys = keys,
            Err(error) => self.report_error(error.to_string(), cx),
        }
    }

    fn build_key_form(
        &mut self,
        details: Option<&KeyDetails>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> KeyForm {
        let id = details.map(|key| key.id);
        let label = field(details.map_or("", |key| &key.label), "", w, cx);
        let passphrase = field("", "", w, cx);
        passphrase.update(cx, |input, cx| input.set_masked(true, w, cx));
        let private_value = details.map_or("", |key| key.private_key.as_str());
        let private_key = multiline_field(private_value, w, cx);
        let public_key = multiline_field(details.map_or("", |key| &key.public_key), w, cx);
        let certificate = multiline_field(details.map_or("", |key| &key.certificate), w, cx);

        let (info, private_error) = inspect_private_text(private_value);

        for input in [&label, &private_key, &public_key, &certificate] {
            let is_private = *input == private_key;
            let is_label = *input == label;
            let form_marker = label.clone();
            cx.subscribe_in(input, w, move |page, _, event: &InputEvent, _, cx| {
                let matches_form = matches!(
                    &page.key_draft,
                    Some(KeyDraft::Form(form)) if form.label == form_marker
                );
                if !matches_form {
                    return;
                }
                match event {
                    InputEvent::Change => {
                        if let Some(KeyDraft::Form(form)) = &mut page.key_draft {
                            if is_private {
                                let text = form.private_key.read(cx).value();
                                (form.info, form.private_error) = inspect_private_text(&text);
                            }
                            if !is_label {
                                form.unlocking = None;
                            }
                            form.dirty = true;
                            form.material_changed |= !is_label;
                            form.saving = None;
                            if form.id.is_some() && !form.incomplete(cx) {
                                let marker = form.label.clone();
                                let timer =
                                    cx.background_executor().timer(Duration::from_millis(500));
                                form.saving = Some(cx.spawn(async move |page, cx| {
                                    timer.await;
                                    let _ = page.update(cx, |page, cx| {
                                        if matches!(
                                            &page.key_draft,
                                            Some(KeyDraft::Form(form)) if form.label == marker
                                        ) {
                                            page.persist_key_form(cx);
                                        }
                                    });
                                }));
                            }
                        }
                        cx.notify();
                    }
                    InputEvent::Focus | InputEvent::Blur => cx.notify(),
                    InputEvent::PressEnter { .. } => {}
                }
            })
            .detach();
        }

        let form_marker = label.clone();
        cx.subscribe_in(&passphrase, w, move |page, _, event: &InputEvent, w, cx| {
            let matches_form = matches!(
                &page.key_draft,
                Some(KeyDraft::Form(form)) if form.label == form_marker
            );
            if !matches_form {
                return;
            }
            match event {
                InputEvent::Focus | InputEvent::Blur => cx.notify(),
                InputEvent::Change => {
                    if let Some(KeyDraft::Form(form)) = &mut page.key_draft {
                        form.unlocking = None;
                    }
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => page.unlock_public_key(false, w, cx),
            }
        })
        .detach();

        KeyForm {
            for_host: false,
            id,
            label,
            passphrase,
            private_key,
            public_key,
            certificate,
            info,
            private_error,
            source_request: 0,
            loading: false,
            dirty: false,
            material_changed: false,
            saving: None,
            unlocking: None,
        }
    }

    fn start_import(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.close_key_drawer(w, cx) {
            return;
        }
        let form = self.build_key_form(None, w, cx);
        form.private_key.focus_handle(cx).focus(w);
        self.selected_key = None;
        self.key_draft = Some(KeyDraft::Form(Box::new(form)));
        self.error = None;
        cx.notify();
    }

    fn choose_key_file(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import from key file".into()),
        });
        self.read_key(
            async move { Ok(selection.await??.and_then(|paths| paths.into_iter().next())) },
            w,
            cx,
        );
    }

    fn drop_key_file(&mut self, paths: &ExternalPaths, w: &mut Window, cx: &mut Context<Self>) {
        let [path] = paths.paths() else {
            self.report_error("Choose one private key file".into(), cx);
            return;
        };
        let path = path.clone();
        self.read_key(async move { Ok(Some(path)) }, w, cx);
    }

    fn read_key(
        &mut self,
        selection: impl Future<Output = Result<Option<PathBuf>>> + 'static,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(KeyDraft::Form(form)) = &mut self.key_draft else {
            return;
        };
        form.source_request += 1;
        form.loading = true;
        let request = form.source_request;
        let label = form.label.clone();
        self.error = None;
        cx.notify();
        cx.spawn_in(w, async move |page, cx| {
            let result = async {
                let Some(path) = selection.await? else {
                    return Ok::<_, anyhow::Error>(None);
                };
                let name = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("SSH key")
                    .to_owned();
                let loaded = cx
                    .background_executor()
                    .spawn(async move { load_key_file(&path) })
                    .await?;
                Ok(Some((name, loaded)))
            }
            .await;
            let _ = page.update_in(cx, |page, w, cx| {
                let Some(KeyDraft::Form(form)) = &mut page.key_draft else {
                    return;
                };
                if form.label != label || form.source_request != request {
                    return;
                }
                form.loading = false;
                match result {
                    Ok(Some((name, loaded))) => {
                        if form.label.read(cx).value().trim().is_empty() {
                            form.label
                                .update(cx, |input, cx| input.set_value(name, w, cx));
                        }
                        let private_text = loaded.private.to_string();
                        form.private_key
                            .update(cx, |input, cx| input.set_value(private_text, w, cx));
                        form.info = Some(loaded.info);
                        form.private_error = None;
                        form.dirty = true;
                        form.material_changed = true;
                        form.private_key.focus_handle(cx).focus(w);
                        page.error = None;
                        cx.notify();
                    }
                    Ok(None) => {
                        form.private_key.focus_handle(cx).focus(w);
                        cx.notify();
                    }
                    Err(error) => {
                        form.private_key.focus_handle(cx).focus(w);
                        page.report_error(error.to_string(), cx);
                    }
                }
            });
        })
        .detach();
    }

    fn persist_key_form(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(KeyDraft::Form(form)) = &mut self.key_draft else {
            return true;
        };
        if !form.dirty {
            return true;
        }
        let Some(info) = &form.info else {
            return false;
        };
        let label_raw = form.label.read(cx).value();
        let label = label_raw.trim();
        if form.loading || (form.id.is_some() && label.is_empty()) {
            return false;
        }
        let label = if label.is_empty() {
            default_key_label(Some(info))
        } else {
            label.to_owned()
        };
        let result = match form.id {
            Some(id) if !form.material_changed => {
                self.vault.rename_private_key(id, &label).map(|()| id)
            }
            Some(id) => self
                .vault
                .update_key(
                    id,
                    &label,
                    &Zeroizing::new(form.private_key.read(cx).text().to_string()),
                    info.algorithm,
                    &form.public_key.read(cx).value(),
                    &form.certificate.read(cx).value(),
                )
                .map(|()| id),
            None => self.vault.import_key(
                &label,
                &Zeroizing::new(form.private_key.read(cx).text().to_string()),
                info.algorithm,
                &form.public_key.read(cx).value(),
                &form.certificate.read(cx).value(),
            ),
        };
        match result {
            Ok(id) => {
                if let Some(KeyDraft::Form(form)) = &mut self.key_draft {
                    form.id = Some(id);
                    form.dirty = false;
                    form.material_changed = false;
                    form.saving = None;
                }
                self.selected_key = Some(id);
                self.error = None;
                self.reload_keys(cx);
                cx.notify();
                true
            }
            Err(error) => {
                self.report_error(error.to_string(), cx);
                false
            }
        }
    }

    fn close_key_drawer(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.key_draft.is_none() {
            return true;
        }
        if let Some(KeyDraft::Form(form)) = &self.key_draft {
            if form.id.is_some() && form.dirty && form.incomplete(cx) {
                self.confirm(Confirmation::DiscardKey, w, cx);
                return false;
            }
            if !form.loading && form.info.is_some() && !self.persist_key_form(cx) {
                return false;
            }
        }
        self.dismiss_key_drawer(w, cx);
        true
    }

    pub(super) fn finish_key_edit(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        match &self.key_draft {
            Some(KeyDraft::Form(form)) if form.id.is_some() => self.close_key_drawer(w, cx),
            Some(_) => {
                self.dismiss_key_drawer(w, cx);
                true
            }
            None => true,
        }
    }

    pub(super) fn dismiss_key_drawer(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.key_draft = None;
        self.error = None;
        if let Some(editor) = &self.editor {
            editor.focus.focus(w);
        } else {
            self.results_focus.focus(w);
        }
        cx.notify();
    }

    fn start_key_generation(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.close_key_drawer(w, cx) {
            return;
        }
        let label = field("", "", w, cx);
        let passphrase = field("", "", w, cx);
        let rounds = field("100", "", w, cx);
        passphrase.update(cx, |input, cx| input.set_masked(true, w, cx));
        for input in [&label, &passphrase, &rounds] {
            cx.subscribe(input, |_, _, event: &InputEvent, cx| {
                if matches!(
                    event,
                    InputEvent::Change | InputEvent::Focus | InputEvent::Blur
                ) {
                    cx.notify();
                }
            })
            .detach();
        }
        label.focus_handle(cx).focus(w);
        self.key_draft = Some(KeyDraft::Generate(KeyGeneration {
            label,
            passphrase,
            rounds,
            loading: false,
        }));
        self.error = None;
        cx.notify();
    }

    fn generate_key(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(KeyDraft::Generate(draft)) = &mut self.key_draft else {
            return;
        };
        if draft.loading {
            return;
        }
        let label = draft.label.read(cx).value().trim().to_string();
        if label.is_empty() {
            self.report_error("Enter a key label".into(), cx);
            return;
        }
        let passphrase = Zeroizing::new(draft.passphrase.read(cx).value().to_string());
        let rounds = draft.rounds.read(cx).value().trim().parse().unwrap_or(0);
        if !passphrase.is_empty() && !(1..=1000).contains(&rounds) {
            self.report_error("Enter 1 to 1000 rounds".into(), cx);
            return;
        }
        let source = draft.label.clone();
        draft.loading = true;
        self.error = None;
        cx.notify();
        let key = cx
            .background_executor()
            .spawn(async move { terust_ssh::generate_ed25519_key(&passphrase, rounds) });
        cx.spawn_in(w, async move |page, cx| {
            let key = key.await;
            let _ = page.update_in(cx, |page, w, cx| {
                let Some(KeyDraft::Generate(draft)) = &mut page.key_draft else {
                    return;
                };
                if draft.label != source {
                    return;
                }
                draft.loading = false;
                let saved = key.and_then(|key| {
                    let public = terust_ssh::openssh_public_key(&key, None)
                        .ok()
                        .flatten()
                        .unwrap_or_default();
                    page.vault
                        .import_key(&label, &key, Some("Ed25519"), &public, "")
                });
                match saved {
                    Ok(id) => page.edit_key(id, w, cx),
                    Err(error) => page.report_error(error.to_string(), cx),
                }
            });
        })
        .detach();
    }

    fn edit_key(&mut self, id: KeyId, w: &mut Window, cx: &mut Context<Self>) {
        if !self.close_key_drawer(w, cx) {
            return;
        }
        self.reload_keys(cx);
        let details = match self.vault.key_details(id) {
            Ok(details) => details,
            Err(error) => {
                self.report_error(error.to_string(), cx);
                return;
            }
        };
        let form = self.build_key_form(Some(&details), w, cx);
        form.private_key.focus_handle(cx).focus(w);
        self.selected_key = Some(id);
        self.key_draft = Some(KeyDraft::Form(Box::new(form)));
        self.error = None;
        cx.notify();
    }

    fn copy_public_key(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(KeyDraft::Form(form)) = &self.key_draft else {
            return;
        };
        let current_public = form.public_key.read(cx).value().trim().to_owned();
        if !current_public.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(current_public));
            return;
        }
        if let Some(public_key) = form.info.as_ref().and_then(|info| info.public_key.clone()) {
            cx.write_to_clipboard(ClipboardItem::new_string(public_key));
            return;
        }
        self.unlock_public_key(true, w, cx);
    }

    fn unlock_public_key(&mut self, copy: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(KeyDraft::Form(form)) = &mut self.key_draft else {
            return;
        };
        let secret = Zeroizing::new(form.passphrase.read(cx).text().to_string());
        if secret.is_empty() {
            if copy {
                self.report_error("Enter the passphrase to unlock the public key".into(), cx);
            }
            return;
        }
        let material = Zeroizing::new(form.private_key.read(cx).text().to_string());
        let marker = form.label.clone();
        let job = cx
            .background_executor()
            .spawn(async move { terust_ssh::openssh_public_key(&material, Some(&secret)) });
        form.unlocking = Some(cx.spawn_in(w, async move |page, cx| {
            let unlocked = job.await;
            let _ = page.update_in(cx, |page, w, cx| {
                let Some(KeyDraft::Form(form)) = &mut page.key_draft else {
                    return;
                };
                if form.label != marker {
                    return;
                }
                match unlocked {
                    Ok(Some(public_key)) => {
                        if copy {
                            cx.write_to_clipboard(ClipboardItem::new_string(public_key.clone()));
                        } else if form.public_key.read(cx).value().trim().is_empty() {
                            form.public_key
                                .update(cx, |input, cx| input.set_value(public_key.clone(), w, cx));
                        }
                        if let Some(info) = &mut form.info {
                            info.public_key = Some(public_key);
                        }
                        page.error = None;
                        cx.notify();
                    }
                    _ => page.report_error("Unable to unlock private key".into(), cx),
                }
            });
        }));
    }

    pub(super) fn finish_key_removal(
        &mut self,
        id: KeyId,
        accept: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if accept {
            match self.vault.remove_private_key(id) {
                Ok(()) => {
                    if self.selected_key == Some(id) {
                        self.selected_key = None;
                    }
                    if matches!(&self.key_draft, Some(KeyDraft::Form(form)) if form.id == Some(id))
                    {
                        self.key_draft = None;
                    }
                    self.error = None;
                    self.reload_keys(cx);
                }
                Err(error) => self.report_error(error.to_string(), cx),
            }
        }
        self.results_focus.focus(w);
    }

    pub(super) fn visible_keys(&self, cx: &App) -> impl Iterator<Item = &KeyEntry> {
        let query = self.key_search.read(cx).value().trim().to_lowercase();
        self.keys
            .iter()
            .filter(move |key| key.label.to_lowercase().contains(&query))
    }
}

fn inspect_private_text(text: &str) -> (Option<PrivateKeyInfo>, Option<String>) {
    if text.trim().is_empty() {
        return (None, None);
    }
    if text.len() as u64 > MAX_KEY_BYTES {
        return (None, Some("The private key is too large".into()));
    }
    match terust_ssh::inspect_private_key(text) {
        Ok(info) => (Some(info), None),
        Err(_) => (None, Some("Incorrect format".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::{HostsPage, KeyDraft};
    use gpui::{AppContext, Focusable, Modifiers, TestAppContext, px, size};
    use gpui_component::Root;
    use std::{
        path::Path,
        time::{Duration, Instant},
    };
    use terust_vault::Vault;

    #[gpui::test]
    fn keychain_file_import_preview_is_saved_when_the_drawer_closes(cx: &mut TestAppContext) {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ed25519-fixture");
        let private = terust_ssh::generate_ed25519_key("", 100).unwrap();
        std::fs::write(&path, private.as_bytes()).unwrap();
        let expected = terust_ssh::openssh_public_key(&private, None).unwrap();
        let vault = Vault::open(Path::new(":memory:")).unwrap();

        cx.update(gpui_component::init);
        let mut page = None;
        let (_, w) = cx.add_window_view(|w, cx| {
            let view = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
            page = Some(view.clone());
            Root::new(view, w, cx)
        });
        let page = page.unwrap();
        w.simulate_resize(size(px(1100.), px(850.)));
        page.update_in(w, |page, w, cx| {
            page.show_keychain(w, cx);
            page.start_import(w, cx);
            page.read_key(async move { Ok(Some(path)) }, w, cx);
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            w.run_until_parked();
            let ready = w.update(|w, cx| {
                let Some(KeyDraft::Form(form)) = &page.read(cx).key_draft else {
                    panic!("Expected the import drawer to stay open");
                };
                if let Some(info) = &form.info {
                    assert_eq!(info.public_key, expected);
                    assert_eq!(form.label.read(cx).value().as_ref(), "ed25519-fixture");
                    assert_eq!(
                        form.private_key.read(cx).value().trim(),
                        private.as_str().trim()
                    );
                    assert!(form.private_key.focus_handle(cx).is_focused(w));
                    true
                } else {
                    false
                }
            });
            if ready {
                break;
            }
            assert!(Instant::now() < deadline, "Key file never loaded");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(vault.keys().unwrap().is_empty());
        let close = w.debug_bounds("close-key-drawer").unwrap().center();
        w.simulate_click(close, Modifiers::default());
        w.run_until_parked();
        let keys = vault.keys().unwrap();
        assert_eq!(keys.len(), 1);
        assert_eq!(keys[0].label, "ed25519-fixture");
        assert_eq!(keys[0].algorithm.as_deref(), Some("Ed25519"));
        w.update(|w, cx| {
            assert!(page.read(cx).key_draft.is_none());
            assert!(page.read(cx).results_focus.is_focused(w));
        });
    }
}
