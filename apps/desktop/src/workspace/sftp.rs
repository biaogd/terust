mod local;
mod navigation;
mod pane;
mod permissions;
mod picker;
mod remote;
mod transfers;

use crate::theme::palette;
use crate::{
    hosts::{HostsPage, OpenSession},
    terminal::{SessionAction, SessionKind, Terminal},
    ui::*,
};
use anyhow::{Context as _, Result, ensure};
use gpui::{prelude::*, *};
use gpui_component::input::{InputEvent, InputState};
use local::LocalPane;
pub(super) use navigation::Side;
use navigation::{Direction, History};
use pane::{FileDetails, FileKind, Selection, SortOrder};
use permissions::PermissionsEditor;
use picker::HostPicker;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use terust_model::HostId;
use terust_ssh::{
    SshClient,
    sftp::{FileAttributes, FileType, RemotePath, SftpConnection},
};
use transfers::Transfers;

struct Entry {
    #[cfg(windows)]
    display_name: std::ffi::OsString,
    name: RemotePath,
    details: FileDetails,
}

impl Entry {
    fn display_name(&self) -> &std::ffi::OsStr {
        #[cfg(unix)]
        return self.name.as_ref();
        #[cfg(windows)]
        &self.display_name
    }
}

// Remote paths are always slash-delimited byte strings, including on Windows.
fn remote_alias(path: &[u8]) -> Option<RemotePath> {
    if !path.starts_with(b"/") {
        return None;
    }
    let mut alias = Vec::with_capacity(path.len());
    for part in path.split(|&c| c == b'/') {
        match part {
            b"" | b"." => {}
            b".." => return None,
            _ => {
                alias.push(b'/');
                alias.extend_from_slice(part);
            }
        }
    }
    if alias.is_empty() {
        alias.push(b'/');
    }
    Some(RemotePath::from(alias))
}

#[cfg(test)]
mod path_tests {
    use super::{RemotePath, remote, remote_alias};
    #[test]
    fn remote_paths_keep_posix_separators_and_raw_bytes() {
        let input = b"//data/./a\\b/\xff/";
        let path = remote_alias(input).unwrap();
        assert_eq!(path.as_bytes(), b"/data/a\\b/\xff");
        assert_eq!(
            remote::remote_parent(&path).unwrap().as_bytes(),
            b"/data/a\\b"
        );
        assert!(remote::remote_parent(&RemotePath::from("/")).is_none());
        assert_eq!(remote_alias(b"/.").unwrap().as_bytes(), b"/");
        assert!(remote_alias(b"/data/../other").is_none());
        assert!(remote_alias(br"C:\local").is_none());
    }
}

struct Directory {
    path: RemotePath,
    alias: Option<RemotePath>,
    entries: Vec<Entry>,
}

impl Directory {
    // Keep the path used for navigation while file actions use the resolved directory.
    fn location(&self) -> &RemotePath {
        self.alias.as_ref().unwrap_or(&self.path)
    }

    fn visible_rows(&self, sorting: SortOrder, query: &str, show_hidden: bool) -> Vec<usize> {
        sorting.rows(
            self.entries
                .iter()
                .map(|entry| (entry.display_name(), entry.details)),
            query,
            show_hidden,
        )
    }

    async fn read(client: &SftpConnection, requested: RemotePath) -> Result<Self> {
        let fs = client.filesystem();
        let path = fs.canonicalize(requested.clone()).await?;
        let alias = remote_alias(requested.as_bytes()).filter(|request| request != &path);
        let entries = fs
            .read_dir(path.clone())
            .await?
            .filter_map(|entry| {
                let name = entry.file_name();
                let kind = match entry.file_type() {
                    FileType::Dir => FileKind::Directory,
                    FileType::File => FileKind::Regular,
                    FileType::Symlink => FileKind::Link,
                    FileType::Other => FileKind::Other,
                };
                valid_name(name.as_bytes()).then(|| Entry {
                    #[cfg(windows)]
                    display_name: name.to_string_lossy().into_owned().into(),
                    name,
                    details: FileDetails {
                        kind,
                        modified: entry.metadata().mtime.map(i64::from),
                        permissions: entry.metadata().permissions,
                        size: entry.metadata().size.filter(|_| kind.has_size()),
                    },
                })
            })
            .collect();
        Ok(Self {
            path,
            alias,
            entries,
        })
    }
}

fn valid_name(bytes: &[u8]) -> bool {
    !matches!(bytes, b"" | b"." | b"..") && !bytes.iter().any(|byte| matches!(byte, 0 | b'/'))
}

#[derive(Clone)]
enum Operation {
    Browse(RemotePath, Option<Direction>),
    OpenLink(RemotePath),
    Create(RemotePath),
    Rename(RemotePath, RemotePath),
    RemoveMany(Vec<(RemotePath, bool)>),
    MoveMany(Vec<(RemotePath, RemotePath)>),
    Chmod(Vec<RemotePath>, u32),
}

enum Edit {
    Create,
    Rename(RemotePath),
    Remove(Vec<(RemotePath, bool)>),
}

struct RemotePane {
    login: Option<Entity<Terminal>>,
    connection: Option<(Arc<SftpConnection>, Directory)>,
    host: Option<HostId>,
    label: Option<String>,
    filter: Entity<InputState>,
    path: Entity<InputState>,
    editing_path: bool,
    history: History<RemotePath>,
    show_hidden: bool,
    scroll: ScrollHandle,
    job: Option<Task<()>>,
    selection: Selection,
    edit: Option<Edit>,
    filename: Entity<InputState>,
    error: Option<String>,
}

impl RemotePane {
    fn new(side: Side, w: &mut Window, cx: &mut Context<FileBrowser>) -> Self {
        let filename = cx.new(|cx| InputState::new(w, cx).placeholder("Name"));
        let path = cx.new(|cx| InputState::new(w, cx).placeholder("Remote folder path"));
        let filter = cx.new(|cx| InputState::new(w, cx).placeholder("Filter"));
        cx.subscribe(&filter, move |page, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                page.remote[side.index()].selection.clear();
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(&path, move |page, _, event: &InputEvent, cx| {
            let remote = &mut page.remote[side.index()];
            if matches!(event, InputEvent::Blur) && remote.editing_path {
                remote.editing_path = false;
                cx.notify();
            }
        })
        .detach();
        Self {
            login: None,
            connection: None,
            host: None,
            label: None,
            filter,
            path,
            editing_path: false,
            history: History::new(),
            show_hidden: false,
            scroll: ScrollHandle::new(),
            job: None,
            selection: Selection::default(),
            edit: None,
            filename,
            error: None,
        }
    }

    fn reset(&mut self, w: &mut Window, cx: &mut App) {
        self.job = None;
        self.login = None;
        self.connection = None;
        self.host = None;
        self.label = None;
        self.editing_path = false;
        self.history = History::new();
        self.show_hidden = false;
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.filter
            .update(cx, |input, cx| input.set_value("", w, cx));
        self.selection.clear();
        self.edit = None;
        self.error = None;
    }

    fn is_local(&self) -> bool {
        self.label.is_none()
    }

    fn active_input(&self) -> Option<&Entity<InputState>> {
        if self.editing_path {
            Some(&self.path)
        } else if matches!(self.edit, Some(Edit::Create | Edit::Rename(..))) {
            Some(&self.filename)
        } else {
            None
        }
    }
}

#[derive(Default)]
pub(super) struct FileBrowserState {
    local_locations: [Option<PathBuf>; 2],
    sorting: [SortOrder; 2],
}

struct SftpContextMenu {
    position: Point<Pixels>,
    view: Entity<pane::ContextMenuView>,
    _dismiss: Subscription,
}

pub(super) struct FileBrowser {
    hosts: Entity<HostsPage>,
    ssh: SshClient,
    picker: [HostPicker; 2],
    focused_side: Side,
    focus: FocusHandle,
    conflict_focus: FocusHandle,
    permissions: Option<PermissionsEditor>,
    context_menu: Option<SftpContextMenu>,
    visible: bool,
    remote: [RemotePane; 2],
    local: [LocalPane; 2],
    sorting: [SortOrder; 2],
    error: Option<String>,
    transfers: Transfers,
}

impl FileBrowser {
    pub(super) fn transferring(&self) -> bool {
        self.transfers.busy()
    }

    pub(super) fn new(
        hosts: Entity<HostsPage>,
        ssh: SshClient,
        state: &FileBrowserState,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let local = Side::ALL.map(|side| LocalPane::new(side, w, cx));
        let remote = Side::ALL.map(|side| RemotePane::new(side, w, cx));
        let picker = Side::ALL.map(|side| HostPicker::new(side, w, cx));
        let transfers = Transfers::new(ssh.executor());
        let mut browser = Self {
            hosts,
            ssh,
            picker,
            focused_side: Side::Left,
            focus: cx.focus_handle(),
            conflict_focus: cx.focus_handle(),
            permissions: None,
            context_menu: None,
            visible: false,
            remote,
            local,
            sorting: state.sorting,
            error: None,
            transfers,
        };
        for (side, path) in Side::ALL.into_iter().zip(&state.local_locations) {
            if let Some(path) = path {
                browser.open_local(side, path.clone(), w, cx);
            }
        }
        browser
    }

    pub(super) fn take_focus(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.visible = true;
        for side in Side::ALL {
            if self.remote[side.index()].is_local() {
                self.load_local_home(side, w, cx);
            }
        }
        self.focus_current(w, cx);
        cx.notify();
    }

    pub(super) fn focus_filter(&self, w: &mut Window, cx: &App) {
        let i = self.focused_side.index();
        if self.transfers.has_conflict()
            || self.permissions.is_some()
            || self.picker[i].is_open()
            || self.remote[i].login.is_some()
        {
            return;
        }
        if self.remote[i].is_local() {
            self.local[i].filter.focus_handle(cx).focus(w);
        } else if self.remote[i].connection.is_some() {
            self.remote[i].filter.focus_handle(cx).focus(w);
        }
    }

    fn focus_current(&self, w: &mut Window, cx: &App) {
        let index = self.focused_side.index();
        if self.transfers.has_conflict() {
            self.conflict_focus.focus(w);
        } else if let Some(permissions) = &self.permissions {
            permissions.focus(w);
        } else if self.picker[index].is_open() {
            self.picker[index].focus(w);
        } else if let Some(login) = &self.remote[index].login {
            login.read(cx).take_focus(w, cx);
        } else if self.remote[index].is_local()
            && let Some(input) = self.local[index].active_input()
        {
            input.read(cx).focus_handle(cx).focus(w);
        } else if !self.remote[index].is_local()
            && let Some(input) = self.remote[index].active_input()
        {
            input.read(cx).focus_handle(cx).focus(w);
        } else {
            self.focus.focus(w);
        }
    }

    pub(super) fn hide(&mut self) {
        self.visible = false;
        self.context_menu = None;
    }

    #[cfg(test)]
    pub(in super::super) fn has_context_menu(&self) -> bool {
        self.context_menu.is_some()
    }

    #[cfg(test)]
    pub(in super::super) fn local_selected_count(&self, side: Side) -> usize {
        self.local[side.index()].selection.indices().len()
    }

    fn show_context_menu(
        &mut self,
        position: Point<Pixels>,
        items: Vec<pane::MenuEntry>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if items.is_empty() {
            return;
        }
        let view = cx.new(|cx| pane::ContextMenuView::new(items, cx));
        let dismiss = cx.subscribe_in(&view, w, |page, _, _: &DismissEvent, w, cx| {
            page.context_menu = None;
            page.focus_current(w, cx);
            cx.notify();
        });
        view.focus_handle(cx).focus(w);
        self.context_menu = Some(SftpContextMenu {
            position,
            view,
            _dismiss: dismiss,
        });
        cx.notify();
    }

    pub(super) fn state(&self) -> FileBrowserState {
        FileBrowserState {
            local_locations: Side::ALL.map(|side| {
                let index = side.index();
                self.local[index]
                    .directory
                    .as_ref()
                    .filter(|_| self.remote[index].is_local())
                    .map(|directory| directory.path.clone())
            }),
            sorting: self.sorting,
        }
    }

    fn disconnect(&mut self, side: Side, w: &mut Window, cx: &mut Context<Self>) {
        let index = side.index();
        let was_connected = self.remote[index].connection.is_some();
        self.remote[index].reset(w, cx);
        self.picker[index].close();
        self.transfers.dismiss_request();
        if was_connected {
            self.reset_local(side, w, cx);
        } else {
            self.load_local_home(side, w, cx);
        }
        if self.visible && self.focused_side == side {
            self.focus_current(w, cx);
        }
        cx.notify();
    }

    pub(super) fn connect(&mut self, id: HostId, w: &mut Window, cx: &mut Context<Self>) {
        self.connect_on(Side::Right, id, w, cx);
    }

    fn connect_on(&mut self, side: Side, id: HostId, w: &mut Window, cx: &mut Context<Self>) {
        let index = side.index();
        let request = self.hosts.read(cx).saved_connection(id);
        let (profile, credentials) = match request {
            Ok(OpenSession::Ssh(profile, credentials, _)) => (profile, credentials),
            Ok(OpenSession::Local) => return,
            Err(error) => {
                self.error = Some(error.to_string());
                cx.notify();
                return;
            }
        };
        let (session, backend) = terust_session::channel();
        let title = profile.label.clone();
        let login = cx.new(|cx| {
            Terminal::new(session, profile.target.to_string(), SessionKind::Ssh, w, cx)
                .for_files(title.clone())
        });
        cx.subscribe_in(&login, w, move |page, current, action, w, cx| {
            if page.remote[index].login.as_ref() != Some(current) {
                return;
            }
            match action {
                SessionAction::Close => page.disconnect(side, w, cx),
                SessionAction::Restart { .. } => page.connect_on(side, id, w, cx),
                _ => {}
            }
        })
        .detach();
        self.remote[index].reset(w, cx);
        self.remote[index].login = Some(login.clone());
        self.remote[index].label = Some(title);
        self.picker[index].close();
        self.focused_side = side;
        if self.visible {
            self.focus_current(w, cx);
        }
        self.error = None;
        self.transfers.dismiss_request();
        let ssh = self
            .ssh
            .for_login(credentials.keys)
            .proxy(credentials.options.proxy)
            .via(credentials.jumps);
        let password = credentials.password;
        let task = self.ssh.executor().spawn(async move {
            tokio::select! {
                _ = backend.events.closed() => Ok(None),
                result = async {
                    let connection = ssh.connect(profile.target, password, &backend.events).await?;
                    let sftp = connection.open_sftp().await?;
                    let initial = Directory::read(&sftp, RemotePath::from(".")).await?;
                    Ok::<_, anyhow::Error>(Some((Arc::new(sftp), initial)))
                } => result,
            }
        });
        self.remote[index].job = Some(cx.spawn_in(w, async move |page, cx| {
            let result = task
                .await
                .context("SSH executor stopped")
                .and_then(|result| result);
            let _ = page.update_in(cx, |page, w, cx| {
                if page.remote[index].login.as_ref() != Some(&login) {
                    return;
                }
                let pane = &mut page.remote[index];
                pane.job = None;
                match result {
                    Ok(Some(remote)) => {
                        pane.history.commit(remote.1.location().clone(), None);
                        pane.connection = Some(remote);
                        pane.host = Some(id);
                        pane.login = None;
                        if page.visible && page.focused_side == side {
                            page.focus_current(w, cx);
                        }
                        page.resume_transfer(side, w, cx);
                    }
                    Ok(None) => page.disconnect(side, w, cx),
                    Err(error) => {
                        page.transfers.dismiss_request();
                        login.update(cx, |login, cx| {
                            login.report_reconnect_error(format!("{error:#}"), cx)
                        });
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn edit(&mut self, side: Side, edit: Edit, w: &mut Window, cx: &mut Context<Self>) {
        let pane = &mut self.remote[side.index()];
        pane.filename.update(cx, |input, cx| {
            let value = match &edit {
                Edit::Rename(path) => path
                    .as_bytes()
                    .rsplit(|byte| *byte == b'/')
                    .next()
                    .and_then(|name| std::str::from_utf8(name).ok())
                    .unwrap_or_default()
                    .to_owned(),
                _ => String::new(),
            };
            input.set_value(value, w, cx);
            if !matches!(edit, Edit::Remove(..)) {
                input.focus_handle(cx).focus(w);
            }
        });
        pane.edit = Some(edit);
        cx.notify();
    }

    fn apply(&mut self, side: Side, w: &mut Window, cx: &mut Context<Self>) {
        let pane = &mut self.remote[side.index()];
        let Some((_, directory)) = &pane.connection else {
            return;
        };
        let Some(edit) = &pane.edit else { return };
        let operation = match edit {
            Edit::Remove(items) => Operation::RemoveMany(items.clone()),
            Edit::Create | Edit::Rename(_) => {
                let name = pane.filename.read(cx).value();
                if !valid_name(name.as_bytes()) {
                    pane.error = Some("Enter a file or folder name".into());
                    cx.notify();
                    return;
                }
                let target = directory.path.join(name.as_bytes());
                match edit {
                    Edit::Rename(from) => Operation::Rename(from.clone(), target),
                    _ => Operation::Create(target),
                }
            }
        };
        pane.edit = None;
        self.focus.focus(w);
        self.run(side, operation, w, cx);
    }

    fn run(&mut self, side: Side, operation: Operation, w: &mut Window, cx: &mut Context<Self>) {
        let pane = &mut self.remote[side.index()];
        let Some((client, current)) = &pane.connection else {
            return;
        };
        if pane.job.is_some() {
            return;
        }
        let client = client.clone();
        let mut destination = current.location().clone();
        let direction = match &operation {
            Operation::Browse(_, direction) => *direction,
            _ => None,
        };
        pane.error = None;
        let task = self.ssh.executor().spawn(async move {
            let fs = client.filesystem();
            match operation {
                Operation::Browse(path, _) => destination = path,
                Operation::OpenLink(path) => {
                    if !fs
                        .metadata(path.clone())
                        .await
                        .context("Failed to open a file or directory")?
                        .is_dir()
                    {
                        return Ok(None);
                    }
                    destination = path;
                }
                Operation::Create(path) => fs.create_dir(path).await?,
                Operation::Rename(from, to) if from != to => {
                    ensure!(
                        !fs.try_exists(to.clone()).await?,
                        "That name is already in use"
                    );
                    fs.rename(from, to).await?;
                }
                Operation::Rename(..) => {}
                Operation::RemoveMany(items) => {
                    for (path, is_dir) in items {
                        remove_remote_entry(fs, path, is_dir).await?;
                    }
                }
                Operation::MoveMany(moves) => {
                    for (from, to) in moves {
                        if from == to {
                            continue;
                        }
                        ensure!(
                            !fs.try_exists(to.clone()).await?,
                            "That name is already in use"
                        );
                        fs.rename(from, to).await?;
                    }
                }
                Operation::Chmod(paths, mode) => {
                    let mut attrs = FileAttributes::empty();
                    attrs.permissions = Some(mode);
                    for path in paths {
                        fs.set_metadata(path, attrs.clone())
                            .await
                            .context("Edit remote permissions")?;
                    }
                }
            }
            Directory::read(&client, destination).await.map(Some)
        });
        pane.job = Some(cx.spawn_in(w, async move |page, cx| {
            let result = task
                .await
                .context("SSH executor stopped")
                .and_then(|result| result);
            let _ = page.update(cx, |page, cx| {
                let pane = &mut page.remote[side.index()];
                pane.job = None;
                match result {
                    Ok(Some(directory)) => {
                        if let Some((_, current)) = &mut pane.connection {
                            if current.location() != directory.location() {
                                pane.scroll.set_offset(point(px(0.), px(0.)));
                            }
                            pane.history.commit(directory.location().clone(), direction);
                            *current = directory;
                            pane.selection.clear();
                        }
                    }
                    Ok(None) => {}
                    Err(error) => pane.error = Some(format!("{error:#}")),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn handle_key_down(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if !self.focus.is_focused(w) || self.transfers.has_conflict() || self.permissions.is_some()
        {
            return;
        }
        let side = self.focused_side;
        if self.picker[side.index()].is_open() || self.remote[side.index()].login.is_some() {
            return;
        }
        let key = event.keystroke.key.as_str();
        let platform = event.keystroke.modifiers == Modifiers::secondary_key();
        if platform && key == "a" {
            self.select_all_on(side, cx);
            cx.stop_propagation();
            return;
        }
        if platform && key == "r" {
            self.refresh_on(side, w, cx);
            cx.stop_propagation();
            return;
        }
        if (cfg!(target_os = "macos") && platform && key == "backspace") || key == "delete" {
            self.start_delete_selected(side, w, cx);
            cx.stop_propagation();
            return;
        }
        if event.keystroke.modifiers != Modifiers::default() {
            return;
        }
        match key {
            "down" => {
                self.step_selection(side, 1, cx);
                cx.stop_propagation();
            }
            "up" => {
                self.step_selection(side, -1, cx);
                cx.stop_propagation();
            }
            "enter" => {
                self.open_selected_on(side, w, cx);
                cx.stop_propagation();
            }
            "backspace" => {
                self.go_parent_on(side, w, cx);
                cx.stop_propagation();
            }
            "escape" => {
                if self.remote[side.index()].is_local() {
                    self.local[side.index()].selection.clear();
                } else {
                    self.remote[side.index()].selection.clear();
                }
                cx.notify();
                cx.stop_propagation();
            }
            _ => {}
        }
    }

    fn select_all_on(&mut self, side: Side, cx: &mut Context<Self>) {
        if self.remote[side.index()].is_local() {
            self.local_select_all(side, cx);
        } else {
            self.remote_select_all(side, cx);
        }
    }

    fn refresh_on(&mut self, side: Side, w: &mut Window, cx: &mut Context<Self>) {
        if self.remote[side.index()].is_local() {
            if let Some(dir) = &self.local[side.index()].directory {
                self.open_local(side, dir.path.clone(), w, cx);
            }
        } else if let Some((_, dir)) = &self.remote[side.index()].connection {
            let loc = dir.location().clone();
            self.run(side, Operation::Browse(loc, None), w, cx);
        }
    }

    fn start_delete_selected(&mut self, side: Side, w: &mut Window, cx: &mut Context<Self>) {
        if self.remote[side.index()].is_local() {
            self.local_start_delete(side, w, cx);
        } else {
            self.remote_start_delete(side, w, cx);
        }
    }

    fn step_selection(&mut self, side: Side, delta: isize, cx: &mut Context<Self>) {
        if self.remote[side.index()].is_local() {
            self.local_step_selection(side, delta, cx);
        } else {
            self.remote_step_selection(side, delta, cx);
        }
    }

    fn open_selected_on(&mut self, side: Side, w: &mut Window, cx: &mut Context<Self>) {
        if self.remote[side.index()].is_local() {
            self.local_open_selected(side, w, cx);
        } else {
            self.remote_open_selected(side, w, cx);
        }
    }

    fn go_parent_on(&mut self, side: Side, w: &mut Window, cx: &mut Context<Self>) {
        if self.remote[side.index()].is_local() {
            if let Some(parent) = self.local[side.index()]
                .directory
                .as_ref()
                .and_then(|dir| dir.path.parent().map(Path::to_owned))
            {
                self.open_local(side, parent, w, cx);
            }
        } else if let Some(parent) = self.remote[side.index()]
            .connection
            .as_ref()
            .and_then(|(_, dir)| remote::remote_parent(dir.location()))
        {
            self.run(side, Operation::Browse(parent, None), w, cx);
        }
    }

    fn render_pane(
        &self,
        side: Side,
        wide: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let remote = &self.remote[side.index()];
        col()
            .id(SharedString::from(side.id("pane")))
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .capture_any_mouse_down(cx.listener(move |page, _, _, _| page.focused_side = side))
            .when_some(remote.error.as_ref(), |pane, error| {
                pane.child(
                    div()
                        .debug_selector(move || side.id("error"))
                        .px_3()
                        .py_1()
                        .bg(rgb(palette().error_bg))
                        .text_color(rgb(palette().error))
                        .child(error.clone()),
                )
            })
            .child(if self.picker[side.index()].is_open() {
                self.host_picker(side, cx)
            } else if let Some(login) = &remote.login {
                pane::pane().child(login.clone())
            } else if let Some((_, directory)) = &remote.connection {
                self.remote_files(side, directory, wide, cx)
            } else {
                self.local_files(side, wide, cx)
            })
    }
}

async fn remove_remote_entry(
    fs: &terust_ssh::sftp::SftpSession,
    path: RemotePath,
    is_dir: bool,
) -> Result<()> {
    if !is_dir {
        fs.remove_file(path).await?;
        return Ok(());
    }
    let mut stack = vec![(path, false)];
    while let Some((dir, expanded)) = stack.pop() {
        if expanded {
            fs.remove_dir(dir).await?;
            continue;
        }
        stack.push((dir.clone(), true));
        for entry in fs.read_dir(dir.clone()).await? {
            let name = entry.file_name();
            if matches!(name.as_bytes(), b"" | b"." | b"..") {
                continue;
            }
            let child = dir.join(name.as_bytes());
            if matches!(entry.file_type(), FileType::Dir) {
                stack.push((child, false));
            } else {
                fs.remove_file(child).await?;
            }
        }
    }
    Ok(())
}

impl Render for FileBrowser {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let wide = w.viewport_size().width >= px(1060.);
        col()
            .relative()
            .size_full()
            .track_focus(&self.focus)
            .when(
                self.focus.is_focused(w)
                    && !self.transfers.has_conflict()
                    && self.permissions.is_none(),
                |page| {
                    page.on_action(
                        cx.listener(|s, _: &gpui_component::input::SelectAll, _, cx| {
                            s.select_all_on(s.focused_side, cx)
                        }),
                    )
                    .on_action(cx.listener(
                        |s, _: &gpui_component::input::Delete, w, cx| {
                            s.start_delete_selected(s.focused_side, w, cx)
                        },
                    ))
                },
            )
            .on_key_down(cx.listener(Self::handle_key_down))
            .bg(rgb(palette().card))
            .text_color(rgb(palette().ink))
            .when_some(self.error.as_ref(), |body, error| {
                body.child(
                    div()
                        .px_3()
                        .py_2()
                        .bg(rgb(palette().error_bg))
                        .text_color(rgb(palette().error))
                        .child(error.clone()),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.render_pane(Side::Left, wide, cx))
                    .child(div().w(px(1.)).flex_none().bg(rgb(palette().line)))
                    .child(self.render_pane(Side::Right, wide, cx)),
            )
            .child(self.transfer_controls(cx))
            .when_some(self.transfer_conflict(cx), |body, modal| body.child(modal))
            .when_some(self.permissions_modal(cx), |body, modal| body.child(modal))
            .when_some(self.context_menu.as_ref(), |body, menu| {
                body.child(
                    deferred(
                        div().absolute().inset_0().occlude().child(
                            anchored()
                                .position(menu.position)
                                .snap_to_window_with_margin(px(8.))
                                .child(
                                    div()
                                        .id("sftp-context-menu")
                                        .debug_selector(|| "sftp-context-menu".to_owned())
                                        .child(menu.view.clone()),
                                ),
                        ),
                    )
                    .with_priority(1),
                )
            })
    }
}
