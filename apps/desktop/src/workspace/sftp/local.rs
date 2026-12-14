use super::{
    FileBrowser,
    navigation::{self, Direction, History, Navigate, Side},
    pane::{self, DraggedFiles, FileDetails, FileKind, Selection},
    permissions::PermissionTarget,
    transfers::{TargetDir, copy_menu_item},
};
use crate::theme::palette;
use crate::ui::*;
use anyhow::{Context as _, Result};
use gpui::{prelude::*, *};
use gpui_component::{
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
    menu::{DropdownMenu, PopupMenu},
};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

#[cfg(unix)]
use std::os::unix::{ffi::OsStringExt, fs::MetadataExt};
#[cfg(windows)]
use terust_platform::windows::rename_exclusive;

pub(super) struct LocalEntry {
    pub name: OsString,
    pub details: FileDetails,
}

pub(super) struct LocalDirectory {
    pub path: PathBuf,
    pub entries: Vec<LocalEntry>,
}

// System openers can run programs. Limit handoff to regular local documents.
#[cfg(any(test, not(target_os = "macos")))]
fn check_document(path: &Path) -> Result<()> {
    anyhow::ensure!(path.is_absolute(), "Expected a local file path");
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    anyhow::ensure!(
        matches!(
            ext.to_ascii_lowercase().as_str(),
            "txt"
                | "log"
                | "md"
                | "csv"
                | "json"
                | "toml"
                | "yaml"
                | "yml"
                | "pdf"
                | "png"
                | "jpg"
                | "jpeg"
                | "gif"
                | "webp"
        ),
        "Only common text, image and PDF files can be opened here"
    );
    let meta = path.symlink_metadata()?;
    anyhow::ensure!(meta.is_file(), "Expected a regular file");
    #[cfg(unix)]
    anyhow::ensure!(meta.mode() & 0o111 == 0, "Cannot open executable files");
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        anyhow::ensure!(
            meta.file_attributes() & 0x400 == 0,
            "Cannot open reparse points"
        );
        anyhow::ensure!(
            !path
                .file_name()
                .unwrap_or_default()
                .as_encoded_bytes()
                .contains(&b':'),
            "Cannot open alternate streams"
        );
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum LocalRead {
    Browse,
    History(Direction),
    Link,
}

enum LocalEdit {
    Create,
    Rename(PathBuf),
    Remove(Vec<(PathBuf, bool)>),
}

enum LocalChange {
    Create(PathBuf),
    Rename(PathBuf, PathBuf),
    Remove(PathBuf, bool),
}

#[cfg(unix)]
fn rename_exclusive(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let from = CString::new(from.as_os_str().as_bytes())?;
    let to = CString::new(to.as_os_str().as_bytes())?;
    // SAFETY: both C strings live through this synchronous call. Never fall
    // back to a check followed by an overwriting rename on unsupported volumes.
    #[cfg(target_os = "macos")]
    let rc = unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) };
    #[cfg(target_os = "linux")]
    let rc = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    return Err(std::io::ErrorKind::Unsupported.into());
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    if rc == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

fn apply_changes(changes: Vec<LocalChange>) -> Result<()> {
    let count = changes.len();
    for (index, change) in changes.into_iter().enumerate() {
        let (path, result) = match change {
            LocalChange::Create(path) => {
                let r = std::fs::create_dir(&path);
                (path, r)
            }
            LocalChange::Rename(from, to) => {
                if from == to {
                    continue;
                }
                let r = rename_exclusive(&from, &to);
                (to, r)
            }
            LocalChange::Remove(path, folder) => {
                let r = if folder {
                    std::fs::remove_dir_all(&path)
                } else {
                    std::fs::remove_file(&path)
                };
                (path, r)
            }
        };
        result.with_context(|| {
            format!(
                "{} of {count} completed. Stopped at {}",
                index,
                path.display()
            )
        })?;
    }
    Ok(())
}

fn navigation_path(path: &Path) -> std::borrow::Cow<'_, [u8]> {
    #[cfg(unix)]
    return path.as_os_str().as_encoded_bytes().into();
    #[cfg(windows)]
    {
        let text = path.to_string_lossy().replace('\\', "/");
        let path = if let Some(unc) = text.strip_prefix("//?/UNC/") {
            format!("//{unc}")
        } else {
            text.strip_prefix("//?/").unwrap_or(&text).to_owned()
        };
        path.into_bytes().into()
    }
}

impl LocalDirectory {
    fn open(path: &Path) -> Result<Self> {
        let path = path.canonicalize().context("Open local folder")?;
        let mut entries = std::fs::read_dir(&path)
            .context("Read local folder")?
            .filter_map(|entry| {
                let entry = entry.ok()?;
                let name = entry.file_name();
                let kind = match entry.file_type().ok()? {
                    ty if ty.is_dir() => FileKind::Directory,
                    ty if ty.is_file() => FileKind::Regular,
                    ty if ty.is_symlink() => FileKind::Link,
                    _ => FileKind::Other,
                };
                let metadata = entry.metadata().ok();
                let modified = metadata
                    .as_ref()
                    .and_then(|metadata| metadata.modified().ok())
                    .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                    .and_then(|duration| i64::try_from(duration.as_secs()).ok());
                Some(LocalEntry {
                    name,
                    details: FileDetails {
                        kind,
                        modified,
                        #[cfg(unix)]
                        permissions: metadata.as_ref().map(MetadataExt::mode),
                        #[cfg(windows)]
                        permissions: None,
                        size: metadata
                            .filter(|_| kind.has_size())
                            .map(|metadata| metadata.len()),
                    },
                })
            })
            .collect::<Vec<_>>();
        entries.sort_by(|a, b| {
            b.details
                .kind
                .is_directory()
                .cmp(&a.details.kind.is_directory())
                .then_with(|| a.name.cmp(&b.name))
        });
        Ok(Self { path, entries })
    }
}

pub(super) struct LocalPane {
    pub directory: Option<LocalDirectory>,
    pub selection: Selection,
    reading: Option<Task<()>>,
    history: History<PathBuf>,
    show_hidden: bool,
    scroll: ScrollHandle,
    editing: bool,
    edit: Option<LocalEdit>,
    filename: Entity<InputState>,
    path: Entity<InputState>,
    pub(super) filter: Entity<InputState>,
    pub error: Option<String>,
}

impl LocalPane {
    pub(super) fn new(side: Side, w: &mut Window, cx: &mut Context<FileBrowser>) -> Self {
        let filename = cx.new(|cx| InputState::new(w, cx).placeholder("Name"));
        let path = cx.new(|cx| InputState::new(w, cx).placeholder("Local folder path"));
        let filter = cx.new(|cx| InputState::new(w, cx).placeholder("Filter"));
        cx.subscribe(&path, move |page, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Blur) && page.local[side.index()].editing {
                page.local[side.index()].editing = false;
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(&filter, move |page, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                page.local[side.index()].selection.clear();
                cx.notify();
            }
        })
        .detach();
        Self {
            directory: None,
            selection: Selection::default(),
            reading: None,
            history: History::new(),
            show_hidden: false,
            scroll: ScrollHandle::new(),
            editing: false,
            edit: None,
            filename,
            path,
            filter,
            error: None,
        }
    }

    pub(super) fn active_input(&self) -> Option<&Entity<InputState>> {
        if self.editing {
            Some(&self.path)
        } else if matches!(self.edit, Some(LocalEdit::Create | LocalEdit::Rename(..))) {
            Some(&self.filename)
        } else {
            None
        }
    }
}

impl FileBrowser {
    #[cfg(all(test, unix))]
    pub(in super::super) fn local_directory_path(&self) -> Option<&Path> {
        self.local_path(Side::Left)
    }

    #[cfg(test)]
    pub(in crate::workspace) fn local_path(&self, side: Side) -> Option<&Path> {
        Some(&self.local[side.index()].directory.as_ref()?.path)
    }

    pub(super) fn reset_local(&mut self, side: Side, w: &mut Window, cx: &mut Context<Self>) {
        let local = &mut self.local[side.index()];
        local.reading = None;
        local.directory = None;
        local.selection.clear();
        local.error = None;
        local.history = History::new();
        local.show_hidden = false;
        local.editing = false;
        local.edit = None;
        local
            .filter
            .update(cx, |input, cx| input.set_value("", w, cx));
        self.load_local_home(side, w, cx);
    }

    pub(super) fn load_local_home(&mut self, side: Side, w: &mut Window, cx: &mut Context<Self>) {
        if self.local[side.index()].directory.is_none()
            && self.local[side.index()].reading.is_none()
            && self.local[side.index()].error.is_none()
        {
            let path = std::env::home_dir().unwrap_or_else(|| PathBuf::from("."));
            self.open_local(side, path, w, cx);
        }
    }

    pub(in crate::workspace) fn open_local(
        &mut self,
        side: Side,
        path: PathBuf,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.read_local(side, path, LocalRead::Browse, w, cx);
    }

    fn open_local_entry(
        &mut self,
        side: Side,
        path: PathBuf,
        kind: FileKind,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match kind {
            FileKind::Directory => self.open_local(side, path, w, cx),
            FileKind::Link => self.read_local(side, path, LocalRead::Link, w, cx),
            FileKind::Regular => {
                #[cfg(target_os = "macos")]
                {
                    let mut command = std::process::Command::new("open");
                    if let Some(ext) = path.extension().and_then(|s| s.to_str())
                        && let Some(app) = crate::preferences::get(cx)
                            .associations
                            .get(&ext.to_lowercase())
                            .filter(|p| p.is_dir())
                    {
                        command.arg("-a").arg(app);
                    }
                    if let Err(error) = command.arg(&path).spawn() {
                        self.local[side.index()].error = Some(format!("Open file: {error}"));
                        cx.notify();
                    }
                }
                #[cfg(not(target_os = "macos"))]
                cx.spawn(async move |page, cx| {
                    let result = cx
                        .background_executor()
                        .spawn(async move { check_document(&path).map(|()| path) })
                        .await;
                    let _ = page.update(cx, |page, cx| {
                        page.local[side.index()].error = match result {
                            Ok(path) => {
                                cx.open_with_system(&path);
                                None
                            }
                            Err(error) => Some(format!("Open file: {error}")),
                        };
                        cx.notify();
                    });
                })
                .detach();
            }
            _ => {}
        }
    }

    fn open_local_with_app(
        &mut self,
        side: Side,
        path: PathBuf,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        #[cfg(target_os = "macos")]
        {
            let prompt = cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: Some("Choose Application".into()),
            });
            cx.spawn_in(w, async move |page, cx| {
                let Ok(Ok(Some(paths))) = prompt.await else {
                    return;
                };
                let Some(app) = paths.into_iter().next() else {
                    return;
                };
                let result = cx
                    .background_executor()
                    .spawn(async move {
                        let status = std::process::Command::new("open")
                            .arg("-a")
                            .arg(&app)
                            .arg(&path)
                            .status()?;
                        anyhow::ensure!(status.success(), "Application could not open this file");
                        Ok::<_, anyhow::Error>((path, app))
                    })
                    .await;
                let _ = page.update(cx, |page, cx| {
                    let result = result.and_then(|(path, app)| {
                        if let Some(ext) = path
                            .extension()
                            .and_then(|s| s.to_str())
                            .filter(|s| !s.is_empty())
                            && cx.has_global::<crate::preferences::Store>()
                        {
                            crate::preferences::change(cx, |p| {
                                p.associations.insert(ext.to_lowercase(), app);
                            })?;
                        }
                        Ok(())
                    });
                    if let Err(error) = result {
                        page.local[side.index()].error = Some(format!("Open with: {error}"));
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (side, path, w, cx);
        }
    }

    fn read_local(
        &mut self,
        side: Side,
        path: PathBuf,
        mode: LocalRead,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.local[side.index()].reading.is_some() {
            return;
        }
        let task = cx.background_executor().spawn(async move {
            if matches!(mode, LocalRead::Link)
                && !std::fs::metadata(&path)
                    .context("Failed to open a file or directory")?
                    .is_dir()
            {
                return Ok(None);
            }
            LocalDirectory::open(&path).map(Some)
        });
        self.local[side.index()].reading = Some(cx.spawn_in(w, async move |page, cx| {
            let result = task.await;
            let _ = page.update(cx, |page, cx| {
                let local = &mut page.local[side.index()];
                local.reading = None;
                match result {
                    Ok(Some(directory)) => {
                        if local.directory.as_ref().map(|previous| &previous.path)
                            != Some(&directory.path)
                        {
                            local.scroll.set_offset(point(px(0.), px(0.)));
                        }
                        let direction = match mode {
                            LocalRead::History(direction) => Some(direction),
                            _ => None,
                        };
                        local.history.commit(directory.path.clone(), direction);
                        local.directory = Some(directory);
                        local.selection.clear();
                        local.error = None;
                    }
                    Ok(None) => local.error = None,
                    Err(error) => local.error = Some(format!("{error:#}")),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn local_visible_rows(&self, side: Side, cx: &App) -> Vec<usize> {
        let local = &self.local[side.index()];
        let Some(directory) = &local.directory else {
            return Vec::new();
        };
        let query = local.filter.read(cx).value().trim().to_lowercase();
        self.sorting[side.index()].rows(
            directory
                .entries
                .iter()
                .map(|entry| (entry.name.as_os_str(), entry.details)),
            &query,
            local.show_hidden,
        )
    }

    pub(super) fn local_select_all(&mut self, side: Side, cx: &mut Context<Self>) {
        let rows = self.local_visible_rows(side, cx);
        self.local[side.index()].selection.select_all(&rows);
        cx.notify();
    }

    pub(super) fn local_step_selection(
        &mut self,
        side: Side,
        delta: isize,
        cx: &mut Context<Self>,
    ) {
        let rows = self.local_visible_rows(side, cx);
        if self.local[side.index()]
            .selection
            .step(&rows, delta)
            .is_some()
        {
            cx.notify();
        }
    }

    pub(super) fn local_open_selected(
        &mut self,
        side: Side,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((path, kind)) = self.local[side.index()].directory.as_ref().and_then(|dir| {
            let index = self.local[side.index()].selection.single()?;
            let entry = dir.entries.get(index)?;
            Some((dir.path.join(&entry.name), entry.details.kind))
        }) else {
            return;
        };
        self.open_local_entry(side, path, kind, w, cx);
    }

    pub(super) fn local_start_delete(
        &mut self,
        side: Side,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items: Vec<_> = self.local[side.index()]
            .directory
            .as_ref()
            .map(|dir| {
                self.local[side.index()]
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
            self.edit_local(side, LocalEdit::Remove(items), w, cx);
        }
    }

    fn edit_local(&mut self, side: Side, edit: LocalEdit, w: &mut Window, cx: &mut Context<Self>) {
        let local = &mut self.local[side.index()];
        if local.reading.is_some() {
            return;
        }
        local.filename.update(cx, |input, cx| {
            let value = match &edit {
                LocalEdit::Rename(path) => path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                _ => String::new(),
            };
            input.set_value(value, w, cx);
            if !matches!(edit, LocalEdit::Remove(..)) {
                input.focus_handle(cx).focus(w);
            }
        });
        local.edit = Some(edit);
        cx.notify();
    }

    fn apply_local_edit(&mut self, side: Side, w: &mut Window, cx: &mut Context<Self>) {
        let Some(directory_path) = self.local[side.index()]
            .directory
            .as_ref()
            .map(|dir| dir.path.clone())
        else {
            return;
        };
        let Some(edit) = self.local[side.index()].edit.take() else {
            return;
        };
        let changes = match edit {
            LocalEdit::Remove(items) => items
                .into_iter()
                .map(|(path, folder)| LocalChange::Remove(path, folder))
                .collect(),
            edit => {
                let name = self.local[side.index()].filename.read(cx).value();
                if terust_ssh::sftp::transfer::local_name(name.as_bytes()).is_err() {
                    self.local[side.index()].edit = Some(edit);
                    self.local[side.index()].error = Some("Enter a file or folder name".into());
                    cx.notify();
                    return;
                }
                let to = directory_path.join(name.as_str());
                vec![if let LocalEdit::Rename(from) = edit {
                    LocalChange::Rename(from, to)
                } else {
                    LocalChange::Create(to)
                }]
            }
        };
        self.focus.focus(w);
        self.run_local_changes(side, directory_path, changes, w, cx);
    }

    fn run_local_changes(
        &mut self,
        side: Side,
        path: PathBuf,
        changes: Vec<LocalChange>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.local[side.index()].reading.is_some() {
            return;
        }
        let destination = changes.iter().find_map(|op| match op {
            LocalChange::Rename(_, to) => to.parent().map(Path::to_path_buf),
            _ => None,
        });
        let task = cx.background_executor().spawn(async move {
            let result = apply_changes(changes);
            let listing = LocalDirectory::open(&path);
            (path, result, listing)
        });
        self.local[side.index()].reading = Some(cx.spawn_in(w, async move |page, cx| {
            let (path, result, listing) = task.await;
            let _ = page.update_in(cx, |page, w, cx| {
                let local = &mut page.local[side.index()];
                local.reading = None;
                local.selection.clear();
                local.error = result.err().map(|e| format!("{e:#}"));
                match listing {
                    Ok(dir) => local.directory = Some(dir),
                    Err(e) => {
                        local.directory = None;
                        local.error =
                            Some(format!("{} {e:#}", local.error.take().unwrap_or_default()));
                    }
                }
                let other = side.other();
                if let Some(peer) = page.local[other.index()]
                    .directory
                    .as_ref()
                    .map(|d| d.path.clone())
                    && (peer == path || destination.as_ref() == Some(&peer))
                    && page.local[other.index()].edit.is_none()
                {
                    page.open_local(other, peer, w, cx);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn move_local_indices(
        &mut self,
        side: Side,
        indices: &[usize],
        target_dir: PathBuf,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(current_dir) = self.local[side.index()]
            .directory
            .as_ref()
            .map(|dir| dir.path.clone())
        else {
            return;
        };
        let moves: Vec<(PathBuf, PathBuf)> = self.local[side.index()]
            .directory
            .as_ref()
            .map(|dir| {
                indices
                    .iter()
                    .filter_map(|&index| {
                        let entry = dir.entries.get(index)?;
                        let from = dir.path.join(&entry.name);
                        let to = target_dir.join(&entry.name);
                        (from != to && !target_dir.starts_with(&from)).then_some((from, to))
                    })
                    .collect()
            })
            .unwrap_or_default();
        if moves.is_empty() {
            return;
        }
        let changes = moves
            .into_iter()
            .map(|(from, to)| LocalChange::Rename(from, to))
            .collect();
        self.run_local_changes(side, current_dir, changes, w, cx);
    }

    fn edit_local_path(&mut self, side: Side, w: &mut Window, cx: &mut Context<Self>) {
        let current = self.local[side.index()]
            .directory
            .as_ref()
            .map(|directory| navigation::editable_path(&navigation_path(&directory.path)))
            .unwrap_or_default();
        self.local[side.index()].editing = true;
        self.local[side.index()].path.update(cx, |input, cx| {
            input.set_value(current, w, cx);
            input.focus_handle(cx).focus(w);
        });
        cx.notify();
    }

    fn apply_local_path(&mut self, side: Side, w: &mut Window, cx: &mut Context<Self>) {
        let path = self.local[side.index()].path.read(cx).value();
        if self.local[side.index()].editing && !path.is_empty() {
            let mut destination = PathBuf::from(path.as_str());
            if let Some(directory) = &self.local[side.index()].directory {
                destination = directory.path.join(destination);
            }
            self.local[side.index()].editing = false;
            self.focus.focus(w);
            self.open_local(side, destination, w, cx);
        }
    }

    fn navigate_local(
        &mut self,
        side: Side,
        action: Navigate,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            Navigate::Directory(path) => {
                #[cfg(unix)]
                let path = OsString::from_vec(path);
                #[cfg(windows)]
                let Ok(path) = String::from_utf8(path) else {
                    return;
                };
                self.open_local(side, path.into(), w, cx)
            }
            Navigate::History(direction) => {
                if let Some(path) = self.local[side.index()].history.target(direction).cloned() {
                    self.read_local(side, path, LocalRead::History(direction), w, cx);
                }
            }
            Navigate::EditPath => self.edit_local_path(side, w, cx),
            Navigate::SubmitPath => self.apply_local_path(side, w, cx),
            Navigate::DismissPath => {
                self.local[side.index()].editing = false;
                cx.notify();
            }
        }
    }

    fn local_menu_items(
        &self,
        side: Side,
        kind: pane::MenuKind,
        page: WeakEntity<Self>,
    ) -> Vec<pane::MenuEntry> {
        let local = &self.local[side.index()];
        let ready = local.reading.is_none() && local.edit.is_none() && local.directory.is_some();
        let hidden = local.show_hidden;
        let can_copy = ready && self.can_copy_from(side);
        let single_entry = local.directory.as_ref().and_then(|directory| {
            let index = local.selection.single()?;
            let entry = directory.entries.get(index)?;
            Some((directory.path.join(&entry.name), entry.details))
        });
        let selected_items: Vec<(PathBuf, FileDetails)> = local
            .directory
            .as_ref()
            .map(|directory| {
                local
                    .selection
                    .indices()
                    .into_iter()
                    .filter_map(|index| {
                        let entry = directory.entries.get(index)?;
                        Some((directory.path.join(&entry.name), entry.details))
                    })
                    .collect()
            })
            .unwrap_or_default();

        let has_directory = selected_items
            .iter()
            .any(|(_, details)| details.kind.is_directory());
        let hide_open = has_directory || selected_items.len() > 1;
        let open_target = single_entry
            .as_ref()
            .filter(|(_, details)| matches!(details.kind, FileKind::Regular | FileKind::Link))
            .map(|(path, details)| (path.clone(), details.kind));
        let open_with_target = single_entry
            .as_ref()
            .filter(|(_, details)| matches!(details.kind, FileKind::Regular | FileKind::Link))
            .map(|(path, _)| path.clone());
        let rename_target = single_entry.as_ref().map(|(path, _)| path.clone());
        let delete_targets: Vec<(PathBuf, bool)> = selected_items
            .iter()
            .map(|(path, details)| (path.clone(), details.kind.is_directory()))
            .collect();
        let perm_target = single_entry.as_ref().map(|(path, details)| {
            (
                vec![PermissionTarget::Local(path.clone())],
                path.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                details.permissions.unwrap_or(0o644),
            )
        });

        let mut items = Vec::new();
        if !hide_open {
            let open_page = page.clone();
            items.push(
                pane::MenuEntry::new("sftp-menu-open", "Open", !ready || open_target.is_none())
                    .on_click(move |w, cx| {
                        if let Some((path, kind)) = &open_target {
                            let _ = open_page.update(cx, |page, cx| {
                                page.open_local_entry(side, path.clone(), *kind, w, cx)
                            });
                        }
                    }),
            );
            let open_with_page = page.clone();
            items.push(
                pane::MenuEntry::new(
                    "sftp-menu-open-with",
                    "Open with...",
                    !cfg!(target_os = "macos") || !ready || open_with_target.is_none(),
                )
                .on_click(move |w, cx| {
                    if let Some(path) = &open_with_target {
                        let _ = open_with_page.update(cx, |page, cx| {
                            page.open_local_with_app(side, path.clone(), w, cx)
                        });
                    }
                }),
            );
        }

        let copy_page = page.clone();
        items.push(
            copy_menu_item("sftp-upload", can_copy).on_click(move |w, cx| {
                let _ = copy_page.update(cx, |page, cx| page.copy_selected(side, w, cx));
            }),
        );

        let rename_page = page.clone();
        items.push(
            pane::MenuEntry::new(
                "sftp-menu-rename",
                "Rename",
                !ready || rename_target.is_none(),
            )
            .on_click(move |w, cx| {
                if let Some(path) = &rename_target {
                    let _ = rename_page.update(cx, |page, cx| {
                        page.edit_local(side, LocalEdit::Rename(path.clone()), w, cx)
                    });
                }
            }),
        );

        let delete_page = page.clone();
        items.push(
            pane::MenuEntry::danger(
                "sftp-menu-delete",
                "Delete",
                !ready || delete_targets.is_empty(),
            )
            .on_click(move |w, cx| {
                if !delete_targets.is_empty() {
                    let _ = delete_page.update(cx, |page, cx| {
                        page.edit_local(side, LocalEdit::Remove(delete_targets.clone()), w, cx)
                    });
                }
            }),
        );

        let refresh_page = page.clone();
        items.push(
            pane::MenuEntry::new("sftp-menu-refresh", "Refresh", !ready).on_click(move |w, cx| {
                let _ = refresh_page.update(cx, |page, cx| {
                    if let Some(directory) = &page.local[side.index()].directory {
                        page.open_local(side, directory.path.clone(), w, cx);
                    }
                });
            }),
        );

        let new_folder_page = page.clone();
        items.push(
            pane::MenuEntry::new("sftp-menu-new-folder", "New Folder", !ready).on_click(
                move |w, cx| {
                    let _ = new_folder_page.update(cx, |page, cx| {
                        page.edit_local(side, LocalEdit::Create, w, cx)
                    });
                },
            ),
        );

        if kind == pane::MenuKind::Actions {
            let toggle_hidden_page = page.clone();
            items.push(
                pane::MenuEntry::hidden_files(side, hidden).on_click(move |_, cx| {
                    let _ = toggle_hidden_page.update(cx, |page, cx| {
                        page.toggle_local_hidden(side, cx);
                    });
                }),
            );
        }

        let perm_page = page.clone();
        items.push(
            pane::MenuEntry::new(
                "sftp-menu-permissions",
                "Edit Permissions",
                cfg!(windows) || !ready || perm_target.is_none(),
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
            let select_all_page = page.clone();
            items.push(
                pane::MenuEntry::new("sftp-menu-select-all", "Select All", !ready).on_click(
                    move |_, cx| {
                        let _ =
                            select_all_page.update(cx, |page, cx| page.local_select_all(side, cx));
                    },
                ),
            );
            items.push(pane::MenuEntry::danger("sftp-menu-close", "Close", true));
        }
        items
    }

    fn show_local_context_menu(
        &mut self,
        side: Side,
        position: Point<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = self.local_menu_items(side, pane::MenuKind::Context, cx.weak_entity());
        self.show_context_menu(position, items, w, cx);
    }

    fn toggle_local_hidden(&mut self, side: Side, cx: &mut Context<Self>) {
        let local = &mut self.local[side.index()];
        local.show_hidden = !local.show_hidden;
        if !local.show_hidden
            && let Some(directory) = &local.directory
        {
            local.selection.retain(|index| {
                directory
                    .entries
                    .get(index)
                    .is_some_and(|entry| !entry.name.as_encoded_bytes().starts_with(b"."))
            });
        }
        cx.notify();
    }

    fn local_actions(&self, side: Side, cx: &Context<Self>) -> impl IntoElement + use<> {
        let page = cx.weak_entity();
        div()
            .id("sftp-local-actions-trigger")
            .debug_selector(move || side.id("actions"))
            .child(
                Button::new("sftp-local-actions")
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
                            .local_menu_items(side, pane::MenuKind::Actions, page.clone())
                            .into_iter()
                            .map(pane::MenuEntry::into_popup_item)
                            .fold(menu.min_w(pane::MENU_WIDTH), PopupMenu::item)
                    }),
            )
    }

    pub(super) fn local_files(&self, side: Side, wide: bool, cx: &mut Context<Self>) -> Div {
        let local = &self.local[side.index()];
        let query = local.filter.read(cx).value().trim().to_lowercase();
        pane::pane()
            .child(
                pane::toolbar(pane::endpoint_button(side, "Local", "local-host", cx))
                    .child(pane::filter(&local.filter).debug_selector(move || side.id("filter")))
                    .child(self.local_actions(side, cx)),
            )
            .when_some(local.error.as_ref(), |pane, error| {
                pane.child(
                    div()
                        .px_4()
                        .py_1()
                        .bg(rgb(palette().error_bg))
                        .text_color(rgb(palette().error))
                        .text_size(px(12.5))
                        .child(error.clone()),
                )
            })
            .child(navigation::location(
                side,
                &local
                    .directory
                    .as_ref()
                    .map_or_else(|| (&b"/"[..]).into(), |dir| navigation_path(&dir.path)),
                &local.history,
                local.editing.then_some(&local.path),
                local.reading.is_some() || local.edit.is_some(),
                Self::navigate_local,
                cx,
            ))
            .when_some(local.edit.as_ref(), |pane, edit| {
                let removing = matches!(edit, LocalEdit::Remove(..));
                pane.child(
                    pane::navigation()
                        .h(px(44.))
                        .gap_2()
                        .map(|bar| match edit {
                            LocalEdit::Remove(items) => {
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
                                                page.apply_local_edit(side, w, cx);
                                            } else if event.keystroke.key == "escape" {
                                                cx.stop_propagation();
                                                page.local[side.index()].edit = None;
                                                page.focus.focus(w);
                                                cx.notify();
                                            }
                                        },
                                    ))
                                    .child(Input::new(&local.filename)),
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
                            .on_click(
                                cx.listener(move |page, _, w, cx| {
                                    page.apply_local_edit(side, w, cx)
                                }),
                            ),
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
                                    page.local[side.index()].edit = None;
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
            .when_some(local.directory.as_ref(), |pane, directory| {
                let visible = self.sorting[side.index()].rows(
                    directory
                        .entries
                        .iter()
                        .map(|entry| (entry.name.as_os_str(), entry.details)),
                    &query,
                    local.show_hidden,
                );
                let visible_for_clicks = visible.clone();
                pane.child(
                    col()
                        .id("sftp-local-list")
                        .debug_selector(move || side.id("list"))
                        .track_scroll(&local.scroll)
                        .overflow_y_scroll()
                        .min_h_0()
                        .flex_1()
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
                            page.local[side.index()].selection.clear();
                            cx.notify();
                        }))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |page, event: &MouseDownEvent, w, cx| {
                                page.focused_side = side;
                                page.focus.focus(w);
                                page.local[side.index()].selection.clear();
                                page.show_local_context_menu(side, event.position, w, cx);
                            }),
                        )
                        .when_some(
                            directory.path.parent().map(Path::to_owned),
                            |list, parent| {
                                let drop_parent = parent.clone();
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
                                        .on_drop(cx.listener(
                                            move |page, drag: &DraggedFiles, w, cx| {
                                                if drag.source_side == side {
                                                    page.move_local_indices(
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
                                            },
                                        ))
                                        .on_drop(cx.listener(
                                            move |page, paths: &ExternalPaths, w, cx| {
                                                page.drop_external_paths(side, paths, None, w, cx);
                                            },
                                        ))
                                        .on_click(cx.listener(
                                            move |page, event: &ClickEvent, w, cx| {
                                                cx.stop_propagation();
                                                page.local[side.index()].selection.clear();
                                                page.focused_side = side;
                                                page.focus.focus(w);
                                                if event.click_count() >= 2 {
                                                    page.open_local(side, parent.clone(), w, cx);
                                                }
                                                cx.notify();
                                            },
                                        )),
                                )
                            },
                        )
                        .children(visible.into_iter().map(|index| {
                            let entry = &directory.entries[index];
                            let path = directory.path.join(&entry.name);
                            let kind = entry.details.kind;
                            let is_dir = kind.is_directory();
                            let drag_indices = local.selection.drag_indices(index);
                            let drag_payload = DraggedFiles {
                                source_side: side,
                                indices: drag_indices,
                                label: entry.name.to_string_lossy().into_owned(),
                                kind,
                            };
                            let visible_click = visible_for_clicks.clone();
                            let drop_path = path.clone();
                            let drop_ext_path = path.clone();
                            pane::file_row(
                                ("sftp-local-entry", index),
                                &entry.name,
                                entry.details,
                                wide,
                                local.selection.contains(index),
                            )
                            .debug_selector(move || side.id(&format!("entry-{index}")))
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
                                            Some(TargetDir::Local(drop_path.clone())),
                                            w,
                                            cx,
                                        );
                                    } else {
                                        page.move_local_indices(
                                            side,
                                            &drag.indices,
                                            drop_path.clone(),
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
                                            Some(TargetDir::Local(drop_ext_path.clone())),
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
                                    page.local[side.index()]
                                        .selection
                                        .select_for_context_menu(index);
                                    page.show_local_context_menu(side, event.position, w, cx);
                                }),
                            )
                            .on_click(cx.listener(
                                move |page, event: &ClickEvent, w, cx| {
                                    cx.stop_propagation();
                                    if page.local[side.index()].reading.is_none()
                                        && page.local[side.index()].edit.is_none()
                                    {
                                        page.focused_side = side;
                                        page.focus.focus(w);
                                        let modifiers = event.modifiers();
                                        let selection = &mut page.local[side.index()].selection;
                                        if modifiers.platform || modifiers.control {
                                            selection.toggle(index);
                                        } else if modifiers.shift {
                                            selection.select_range(&visible_click, index);
                                        } else {
                                            selection.select_only(index);
                                            if event.click_count() >= 2 {
                                                page.open_local_entry(
                                                    side,
                                                    path.clone(),
                                                    kind,
                                                    w,
                                                    cx,
                                                );
                                            }
                                        }
                                        cx.notify();
                                    }
                                },
                            ))
                        })),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use super::FileKind;
    use super::{LocalChange, LocalDirectory, apply_changes, rename_exclusive};
    use std::fs;
    #[cfg(unix)]
    use std::os::unix::fs::symlink;

    #[test]
    fn system_opener_only_receives_regular_documents() {
        let fixture = tempfile::tempdir().unwrap();
        let path = fixture.path().join("一份 test & notes.TXT");
        fs::write(&path, "fixture").unwrap();
        super::check_document(&path).unwrap();
        for name in [
            "a.exe",
            "b.txt.lnk",
            "c.bat",
            "d.url",
            "e.desktop",
            "f.sh",
            "g",
        ] {
            let file = fixture.path().join(name);
            fs::write(&file, "fixture").unwrap();
            assert!(super::check_document(&file).is_err());
        }
        let folder = fixture.path().join("folder.pdf");
        fs::create_dir(&folder).unwrap();
        assert!(super::check_document(&folder).is_err());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let link = fixture.path().join("link.txt");
            symlink(&path, &link).unwrap();
            assert!(super::check_document(&link).is_err());
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
            assert!(super::check_document(&path).is_err());
        }
    }

    #[test]
    fn rename_excludes_existing_files_and_dangling_links() {
        let fixture = tempfile::tempdir().unwrap();
        let path = fixture.path();
        let source = path.join("source");
        let to = path.join("target");
        fs::write(&source, "safe").unwrap();
        #[cfg(unix)]
        {
            symlink("missing", &to).unwrap();
            assert!(rename_exclusive(&source, &to).is_err());
            assert!(to.is_symlink());
            fs::remove_file(&to).unwrap();
        }
        fs::write(&to, "original").unwrap();
        assert!(rename_exclusive(&source, &to).is_err());
        assert_eq!(fs::read(&source).unwrap(), b"safe");
        assert_eq!(fs::read(&to).unwrap(), b"original");
        let renamed = path.join("新文件.txt");
        rename_exclusive(&source, &renamed).unwrap();
        assert_eq!(fs::read(renamed).unwrap(), b"safe");
        assert!(!source.exists());
    }

    #[cfg(windows)]
    #[test]
    fn windows_canonical_paths_are_editable() {
        use std::path::Path;
        for (native, shown) in [
            (r"\\?\C:\资料", "C:/资料"),
            (r"\\?\UNC\host\share\folder", "//host/share/folder"),
        ] {
            assert_eq!(
                super::navigation_path(Path::new(native)).as_ref(),
                shown.as_bytes()
            );
        }
    }

    #[test]
    fn batch_stops_at_conflict_and_reports_partial_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let folder = path.join("folder");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("inside"), "ok").unwrap();
        let error = apply_changes(vec![
            LocalChange::Remove(folder, true),
            LocalChange::Remove(path.join("missing"), false),
            LocalChange::Create(path.join("skipped")),
        ])
        .unwrap_err();
        assert!(error.to_string().contains("1 of 3"));
        assert!(LocalDirectory::open(path).unwrap().entries.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn lists_link_metadata_even_when_the_target_is_missing() {
        let fixture = tempfile::tempdir().unwrap();
        let path = fixture.path();
        fs::create_dir(path.join("folder")).unwrap();
        fs::write(path.join("file.txt"), b"target contents").unwrap();
        for (name, target) in [
            ("01-folder", "folder"),
            ("02-file.txt", "file.txt"),
            ("03-broken", "absent"),
        ] {
            symlink(target, path.join(name)).unwrap();
        }
        let directory = LocalDirectory::open(path).unwrap();
        assert_eq!(directory.entries[0].name, "folder");
        for (entry, expected_size) in directory.entries[1..4].iter().zip([6, 8, 6]) {
            assert_eq!(entry.details.kind, FileKind::Link);
            assert_eq!(entry.details.size, Some(expected_size));
            assert_eq!(entry.details.permissions.unwrap() & 0o170000, 0o120000);
        }
    }
}
