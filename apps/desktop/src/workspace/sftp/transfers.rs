use super::{FileBrowser, Operation, navigation::Side, pane, valid_name};
use crate::theme::palette;
use crate::{icons::icon, ui::*};
use anyhow::{Context as _, Result, ensure};
use gpui::{prelude::*, *};
use std::{
    collections::VecDeque,
    ffi::OsStr,
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};
use terust_model::HostId;
use terust_ssh::{
    SshIdentity,
    sftp::{
        RemotePath, SftpConnection, SftpError, StatusCode,
        transfer::{
            ExistingFile, JobState, Progress, Transfer, TransferJob, TransferQueue, local_name,
            remove_partial,
        },
    },
};

#[derive(Clone)]
pub(super) enum TargetDir {
    Local(PathBuf),
    Remote(RemotePath),
}

#[derive(Clone)]
struct RemoteEndpoint {
    side: Side,
    host: HostId,
    identity: SshIdentity,
}

#[derive(Clone)]
struct CopyRequest {
    source_remote: Option<RemoteEndpoint>,
    target_remote: Option<RemoteEndpoint>,
    target_side: Side,
    kind: pane::FileKind,
    transfer: Transfer,
}

impl CopyRequest {
    fn primary_remote(&self) -> Option<&RemoteEndpoint> {
        self.target_remote.as_ref().or(self.source_remote.as_ref())
    }
}

struct PendingCopy {
    request: CopyRequest,
    retry_job: Option<usize>,
}

enum DestinationCheck {
    Existing(Option<RemotePath>),
    Duplicate,
}

struct QueuedCopy {
    request: CopyRequest,
    job: TransferJob,
    state: JobState,
    progress: Progress,
    started_at: Instant,
    dismissed: bool,
    _observer: Task<()>,
}

pub(super) struct Transfers {
    worker: TransferQueue,
    jobs: Vec<QueuedCopy>,
    pending_batch: VecDeque<CopyRequest>,
    checking: Option<Task<()>>,
    conflict: Option<PendingCopy>,
    retry_after_connect: Option<usize>,
}

impl Transfers {
    pub(super) fn busy(&self) -> bool {
        !self.pending_batch.is_empty()
            || self.checking.is_some()
            || self.conflict.is_some()
            || self.retry_after_connect.is_some()
            || self
                .jobs
                .iter()
                .any(|j| matches!(j.state, JobState::Pending | JobState::Running))
    }

    pub(super) fn new(executor: &tokio::runtime::Handle) -> Self {
        Self {
            worker: TransferQueue::new(executor),
            jobs: Vec::new(),
            pending_batch: VecDeque::new(),
            checking: None,
            conflict: None,
            retry_after_connect: None,
        }
    }

    pub(super) fn dismiss_request(&mut self) {
        self.checking = None;
        self.conflict = None;
        self.pending_batch.clear();
        self.retry_after_connect = None;
    }

    pub(super) fn has_conflict(&self) -> bool {
        self.conflict.is_some()
    }
}

pub(super) fn copy_menu_item(id: &'static str, enabled: bool) -> pane::MenuEntry {
    pane::MenuEntry::new(id, "Copy to target directory", !enabled)
}

impl FileBrowser {
    pub(super) fn can_copy_from(&self, source_side: Side) -> bool {
        if self.transfers.checking.is_some() || self.transfers.conflict.is_some() {
            return false;
        }
        let target_side = source_side.other();
        if self.picker[target_side.index()].is_open() {
            return false;
        }
        let target_ready = if let Some((client, _)) = &self.remote[target_side.index()].connection {
            !client.is_closed()
        } else if self.remote[target_side.index()].is_local() {
            self.local[target_side.index()].directory.is_some()
        } else {
            false
        };
        if !target_ready {
            return false;
        }
        if let Some((client, directory)) = &self.remote[source_side.index()].connection {
            !client.is_closed()
                && self.remote[source_side.index()]
                    .selection
                    .indices()
                    .into_iter()
                    .any(|index| {
                        directory.entries.get(index).is_some_and(|entry| {
                            matches!(
                                entry.details.kind,
                                pane::FileKind::Regular | pane::FileKind::Directory
                            )
                        })
                    })
        } else if self.remote[source_side.index()].is_local() {
            let local = &self.local[source_side.index()];
            local.directory.as_ref().is_some_and(|directory| {
                local.selection.indices().into_iter().any(|index| {
                    directory.entries.get(index).is_some_and(|entry| {
                        matches!(
                            entry.details.kind,
                            pane::FileKind::Regular | pane::FileKind::Directory
                        ) && valid_name(entry.name.as_encoded_bytes())
                    })
                })
            })
        } else {
            false
        }
    }

    pub(super) fn copy_selected(
        &mut self,
        source_side: Side,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let indices = if self.remote[source_side.index()].is_local() {
            self.local[source_side.index()].selection.indices()
        } else {
            self.remote[source_side.index()].selection.indices()
        };
        self.copy_indices(source_side, &indices, None, w, cx);
    }

    pub(super) fn copy_indices(
        &mut self,
        source_side: Side,
        indices: &[usize],
        target_override: Option<TargetDir>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if indices.is_empty()
            || self.transfers.checking.is_some()
            || self.transfers.conflict.is_some()
        {
            return;
        }
        let target_side = source_side.other();
        if self.picker[target_side.index()].is_open() {
            return;
        }

        enum TargetInfo {
            Local(PathBuf),
            Remote(RemoteEndpoint, RemotePath),
        }

        let target_info = match target_override {
            Some(TargetDir::Local(path)) => {
                if !self.remote[target_side.index()].is_local() {
                    return;
                }
                TargetInfo::Local(path)
            }
            Some(TargetDir::Remote(path)) => {
                let remote = &self.remote[target_side.index()];
                let (Some(host), Some((client, _))) = (remote.host, remote.connection.as_ref())
                else {
                    return;
                };
                if client.is_closed() {
                    return;
                }
                TargetInfo::Remote(
                    RemoteEndpoint {
                        side: target_side,
                        host,
                        identity: client.identity().clone(),
                    },
                    path,
                )
            }
            None => {
                if self.remote[target_side.index()].is_local() {
                    let Some(dir) = &self.local[target_side.index()].directory else {
                        return;
                    };
                    TargetInfo::Local(dir.path.clone())
                } else {
                    let remote = &self.remote[target_side.index()];
                    let (Some(host), Some((client, dir))) =
                        (remote.host, remote.connection.as_ref())
                    else {
                        return;
                    };
                    if client.is_closed() {
                        return;
                    }
                    TargetInfo::Remote(
                        RemoteEndpoint {
                            side: target_side,
                            host,
                            identity: client.identity().clone(),
                        },
                        dir.path.clone(),
                    )
                }
            }
        };

        let mut requests = Vec::new();
        if self.remote[source_side.index()].is_local() {
            let Some(local_dir) = &self.local[source_side.index()].directory else {
                return;
            };
            for &index in indices {
                let Some(entry) = local_dir.entries.get(index) else {
                    continue;
                };
                if !matches!(
                    entry.details.kind,
                    pane::FileKind::Regular | pane::FileKind::Directory
                ) || !valid_name(entry.name.as_encoded_bytes())
                {
                    continue;
                }
                let src = local_dir.path.join(&entry.name);
                match &target_info {
                    TargetInfo::Local(dst_dir) => requests.push(CopyRequest {
                        source_remote: None,
                        target_remote: None,
                        target_side,
                        kind: entry.details.kind,
                        transfer: Transfer::LocalCopy {
                            source: src,
                            target: dst_dir.join(&entry.name),
                        },
                    }),
                    TargetInfo::Remote(dst_ep, dst_dir) => requests.push(CopyRequest {
                        source_remote: None,
                        target_remote: Some(dst_ep.clone()),
                        target_side,
                        kind: entry.details.kind,
                        transfer: Transfer::Upload {
                            local: src,
                            remote: dst_dir.join(entry.name.as_encoded_bytes()),
                        },
                    }),
                }
            }
        } else {
            let remote = &self.remote[source_side.index()];
            let (Some(host), Some((client, remote_dir))) =
                (remote.host, remote.connection.as_ref())
            else {
                return;
            };
            if client.is_closed() {
                return;
            }
            let src_ep = RemoteEndpoint {
                side: source_side,
                host,
                identity: client.identity().clone(),
            };
            for &index in indices {
                let Some(entry) = remote_dir.entries.get(index) else {
                    continue;
                };
                if !matches!(
                    entry.details.kind,
                    pane::FileKind::Regular | pane::FileKind::Directory
                ) {
                    continue;
                }
                let name = entry.name.as_bytes();
                let src = remote_dir.path.join(name);
                match &target_info {
                    TargetInfo::Local(dst_dir) => {
                        let Ok(filename) = local_name(name) else {
                            self.error =
                                Some("Cannot save this remote filename on this device.".into());
                            cx.notify();
                            return;
                        };
                        requests.push(CopyRequest {
                            source_remote: Some(src_ep.clone()),
                            target_remote: None,
                            target_side,
                            kind: entry.details.kind,
                            transfer: Transfer::Download {
                                remote: src,
                                local: dst_dir.join(filename),
                            },
                        });
                    }
                    TargetInfo::Remote(dst_ep, dst_dir) => requests.push(CopyRequest {
                        source_remote: Some(src_ep.clone()),
                        target_remote: Some(dst_ep.clone()),
                        target_side,
                        kind: entry.details.kind,
                        transfer: Transfer::RemoteCopy {
                            source: src,
                            target: dst_dir.join(name),
                        },
                    }),
                }
            }
        }

        if requests.is_empty() {
            return;
        }
        self.transfers.pending_batch.extend(requests);
        self.process_next_copy(w, cx);
    }

    pub(super) fn drop_external_paths(
        &mut self,
        target_side: Side,
        paths: &ExternalPaths,
        target_override: Option<TargetDir>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if paths.paths().is_empty()
            || self.transfers.checking.is_some()
            || self.transfers.conflict.is_some()
            || self.picker[target_side.index()].is_open()
        {
            return;
        }
        let mut requests = Vec::new();
        if self.remote[target_side.index()].is_local() {
            let dst_dir = match target_override {
                Some(TargetDir::Local(path)) => path,
                _ => match &self.local[target_side.index()].directory {
                    Some(dir) => dir.path.clone(),
                    None => return,
                },
            };
            for path in paths.paths() {
                let Some(name) = path.file_name() else {
                    continue;
                };
                if !valid_name(name.as_encoded_bytes()) {
                    continue;
                }
                let kind = if path.is_dir() {
                    pane::FileKind::Directory
                } else {
                    pane::FileKind::Regular
                };
                requests.push(CopyRequest {
                    source_remote: None,
                    target_remote: None,
                    target_side,
                    kind,
                    transfer: Transfer::LocalCopy {
                        source: path.clone(),
                        target: dst_dir.join(name),
                    },
                });
            }
        } else {
            let remote = &self.remote[target_side.index()];
            let (Some(host), Some((client, dir))) = (remote.host, remote.connection.as_ref())
            else {
                return;
            };
            if client.is_closed() {
                return;
            }
            let dst_dir = match target_override {
                Some(TargetDir::Remote(path)) => path,
                _ => dir.path.clone(),
            };
            let dst_ep = RemoteEndpoint {
                side: target_side,
                host,
                identity: client.identity().clone(),
            };
            for path in paths.paths() {
                let Some(name) = path.file_name() else {
                    continue;
                };
                if !valid_name(name.as_encoded_bytes()) {
                    continue;
                }
                let kind = if path.is_dir() {
                    pane::FileKind::Directory
                } else {
                    pane::FileKind::Regular
                };
                requests.push(CopyRequest {
                    source_remote: None,
                    target_remote: Some(dst_ep.clone()),
                    target_side,
                    kind,
                    transfer: Transfer::Upload {
                        local: path.clone(),
                        remote: dst_dir.join(name.as_encoded_bytes()),
                    },
                });
            }
        }
        if requests.is_empty() {
            return;
        }
        self.transfers.pending_batch.extend(requests);
        self.process_next_copy(w, cx);
    }

    fn process_next_copy(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.transfers.checking.is_some() || self.transfers.conflict.is_some() {
            return;
        }
        let Some(request) = self.transfers.pending_batch.pop_front() else {
            return;
        };
        let target_client = self.connection_for(request.target_remote.as_ref());
        if request.target_remote.is_some() && target_client.is_none() {
            self.transfers.pending_batch.clear();
            return;
        }
        self.check_destination(
            PendingCopy {
                request,
                retry_job: None,
            },
            target_client,
            DestinationCheck::Existing(None),
            w,
            cx,
        );
    }

    fn connection_for(&self, endpoint: Option<&RemoteEndpoint>) -> Option<Arc<SftpConnection>> {
        let endpoint = endpoint?;
        let (client, _) = self.remote[endpoint.side.index()].connection.as_ref()?;
        (client.identity() == &endpoint.identity && !client.is_closed()).then(|| client.clone())
    }

    fn check_destination(
        &mut self,
        mut pending: PendingCopy,
        target_client: Option<Arc<SftpConnection>>,
        check: DestinationCheck,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.error = None;
        let task = self.ssh.executor().spawn(async move {
            let exists = match check {
                DestinationCheck::Existing(partial) => {
                    if let (Some(path), Some(client)) = (partial, target_client.as_ref()) {
                        remove_partial(client, &path)
                            .await
                            .context("Remove temporary remote file")?;
                    }
                    destination_exists(&pending.request.transfer, target_client.as_deref()).await?
                }
                DestinationCheck::Duplicate => {
                    pending.request.transfer =
                        available_duplicate(pending.request.transfer, target_client.as_deref())
                            .await?;
                    false
                }
            };
            Ok::<_, anyhow::Error>((exists, pending))
        });
        self.transfers.checking = Some(cx.spawn_in(w, async move |page, cx| {
            let result = task
                .await
                .context("SSH executor stopped")
                .and_then(|result| result);
            let _ = page.update_in(cx, |page, w, cx| {
                page.transfers.checking = None;
                match result {
                    Ok((true, request)) => {
                        page.transfers.conflict = Some(request);
                        if page.visible {
                            page.conflict_focus.focus(w);
                        }
                    }
                    Ok((false, request)) => {
                        page.enqueue_copy(request, ExistingFile::Keep, w, cx);
                        page.process_next_copy(w, cx);
                    }
                    Err(error) => {
                        page.transfers.pending_batch.clear();
                        page.error = Some(format!("{error:#}"));
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn resolve_copy_conflict(&mut self, replace: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(pending) = self.transfers.conflict.take() else {
            return;
        };
        if replace {
            self.enqueue_copy(pending, ExistingFile::Replace, w, cx);
            self.process_next_copy(w, cx);
        } else {
            let target_client = self.connection_for(pending.request.target_remote.as_ref());
            if pending.request.target_remote.is_some() && target_client.is_none() {
                self.transfers.pending_batch.clear();
                return;
            }
            self.check_destination(pending, target_client, DestinationCheck::Duplicate, w, cx);
        }
    }

    fn enqueue_copy(
        &mut self,
        pending: PendingCopy,
        existing: ExistingFile,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let enqueued = match &pending.request.transfer {
            Transfer::Upload { .. } => {
                let Some(client) = self.connection_for(pending.request.target_remote.as_ref())
                else {
                    self.error = Some("Remote connection is closed".into());
                    cx.notify();
                    return;
                };
                self.transfers
                    .worker
                    .enqueue(client, pending.request.transfer.clone(), existing)
            }
            Transfer::Download { .. } => {
                let Some(client) = self.connection_for(pending.request.source_remote.as_ref())
                else {
                    self.error = Some("Remote connection is closed".into());
                    cx.notify();
                    return;
                };
                self.transfers
                    .worker
                    .enqueue(client, pending.request.transfer.clone(), existing)
            }
            Transfer::LocalCopy { source, target } => {
                self.transfers
                    .worker
                    .enqueue_local(source.clone(), target.clone(), existing)
            }
            Transfer::RemoteCopy { source, target } => {
                let (Some(src), Some(dst)) = (
                    self.connection_for(pending.request.source_remote.as_ref()),
                    self.connection_for(pending.request.target_remote.as_ref()),
                ) else {
                    self.error = Some("Remote connection is closed".into());
                    cx.notify();
                    return;
                };
                self.transfers.worker.enqueue_remote_to_remote(
                    src,
                    dst,
                    source.clone(),
                    target.clone(),
                    existing,
                )
            }
        };
        let job = match enqueued {
            Ok(job) => job,
            Err(error) => {
                self.error = Some(error.to_string());
                cx.notify();
                return;
            }
        };
        let index = pending.retry_job.unwrap_or(self.transfers.jobs.len());
        let mut state = job.state().clone();
        let mut progress = job.progress().clone();
        let mut has_progress_updates = true;
        let observer = cx.spawn_in(w, async move |page, cx| {
            loop {
                let status = state.borrow_and_update().clone();
                let count = *progress.borrow_and_update();
                let completed = matches!(status, JobState::Completed);
                let final_status = !matches!(status, JobState::Pending | JobState::Running);
                let result = page.update_in(cx, |page, w, cx| {
                    let copy = &mut page.transfers.jobs[index];
                    if matches!(copy.state, JobState::Pending)
                        && matches!(status, JobState::Running)
                    {
                        copy.started_at = Instant::now();
                    }
                    copy.state = status;
                    copy.progress = count;
                    if completed {
                        page.refresh_copy_destination(index, w, cx);
                    }
                    cx.notify();
                });
                if final_status || result.is_err() {
                    break;
                }
                tokio::select! {
                    biased;
                    change = state.changed() => {
                        if change.is_err() {
                            break;
                        }
                    }
                    change = progress.changed(), if has_progress_updates => {
                        has_progress_updates = change.is_ok();
                    }
                }
            }
        });
        let copy = QueuedCopy {
            request: pending.request,
            job,
            state: JobState::Pending,
            progress: Progress::default(),
            started_at: Instant::now(),
            dismissed: false,
            _observer: observer,
        };
        if let Some(index) = pending.retry_job {
            self.transfers.jobs[index] = copy;
        } else {
            self.transfers.jobs.push(copy);
        }
        cx.notify();
    }

    fn refresh_copy_destination(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let copy = &self.transfers.jobs[index].request;
        let target_side = copy.target_side;
        match &copy.transfer {
            Transfer::Upload { remote, .. } | Transfer::RemoteCopy { target: remote, .. } => {
                let Some(target_ep) = &copy.target_remote else {
                    return;
                };
                let path = remote.as_bytes();
                let parent = path
                    .iter()
                    .rposition(|byte| *byte == b'/')
                    .map(|index| &path[..index.max(1)]);
                if let Some((_, directory)) = self.remote[target_side.index()]
                    .connection
                    .as_ref()
                    .filter(|(client, directory)| {
                        client.identity() == &target_ep.identity
                            && !client.is_closed()
                            && parent == Some(directory.path.as_bytes())
                    })
                {
                    self.run(
                        target_side,
                        Operation::Browse(directory.location().clone(), None),
                        w,
                        cx,
                    );
                }
            }
            Transfer::Download { local, .. } | Transfer::LocalCopy { target: local, .. } => {
                if self.remote[target_side.index()].is_local()
                    && let Some(directory) = self.local[target_side.index()]
                        .directory
                        .as_ref()
                        .filter(|dir| local.parent() == Some(dir.path.as_path()))
                {
                    self.open_local(target_side, directory.path.clone(), w, cx);
                }
            }
        }
    }

    fn retry_copy(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let request = self.transfers.jobs[index].request.clone();
        if self.transfers.checking.is_some() || self.transfers.conflict.is_some() {
            return;
        }
        if request.source_remote.is_none() && request.target_remote.is_none() {
            self.retry_with_connection(index, w, cx);
            return;
        }
        let needs_reconnect = [
            request.source_remote.as_ref(),
            request.target_remote.as_ref(),
        ]
        .into_iter()
        .flatten()
        .find(|endpoint| self.connection_for(Some(endpoint)).is_none())
        .cloned();
        if let Some(endpoint) = needs_reconnect {
            if self.remote[endpoint.side.index()].login.is_some() {
                return;
            }
            self.connect_on(endpoint.side, endpoint.host, w, cx);
            if self.remote[endpoint.side.index()].login.is_some() {
                self.transfers.retry_after_connect = Some(index);
            }
        } else {
            self.retry_with_connection(index, w, cx);
        }
    }

    pub(super) fn resume_transfer(&mut self, side: Side, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(index) = self.transfers.retry_after_connect.filter(|&i| {
            self.transfers.jobs[i]
                .request
                .primary_remote()
                .is_some_and(|ep| ep.side == side)
                || self.transfers.jobs[i]
                    .request
                    .source_remote
                    .as_ref()
                    .is_some_and(|ep| ep.side == side)
        }) {
            self.transfers.retry_after_connect = None;
            self.retry_with_connection(index, w, cx);
        }
    }

    fn retry_with_connection(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let copy = &self.transfers.jobs[index];
        for endpoint in [
            copy.request.source_remote.as_ref(),
            copy.request.target_remote.as_ref(),
        ]
        .into_iter()
        .flatten()
        {
            let Some((client, _)) = self.remote[endpoint.side.index()].connection.as_ref() else {
                return;
            };
            if client.identity() != &endpoint.identity {
                self.error = Some(
                    "The SSH server identity or username changed. Select the file again.".into(),
                );
                cx.notify();
                return;
            }
        }
        let partial = match &copy.state {
            JobState::Failed { remote_partial, .. } => remote_partial.clone(),
            JobState::Cancelled => None,
            _ => return,
        };
        let target_client = self.connection_for(copy.request.target_remote.as_ref());
        self.check_destination(
            PendingCopy {
                request: copy.request.clone(),
                retry_job: Some(index),
            },
            target_client,
            DestinationCheck::Existing(partial),
            w,
            cx,
        );
    }

    fn stop_conflict(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.transfers.conflict = None;
        self.transfers.pending_batch.clear();
        self.focus.focus(w);
        cx.notify();
    }

    fn skip_conflict(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.transfers.conflict = None;
        self.focus.focus(w);
        self.process_next_copy(w, cx);
        cx.notify();
    }

    pub(super) fn transfer_conflict(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let pending = self.transfers.conflict.as_ref()?;
        let name = destination_name(&pending.request.transfer);
        Some(
            div()
                .id("sftp-conflict-dialog")
                .debug_selector(|| "sftp-conflict-dialog".into())
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x202d494f))
                .track_focus(&self.conflict_focus)
                .on_key_down(cx.listener(|page, event: &KeyDownEvent, w, cx| {
                    if event.keystroke.key == "escape" {
                        page.stop_conflict(w, cx);
                    }
                    cx.stop_propagation();
                }))
                .child(
                    col()
                        .w(px(470.))
                        .max_w_full()
                        .rounded(px(12.))
                        .overflow_hidden()
                        .shadow_lg()
                        .bg(rgb(palette().card))
                        .child(
                            row()
                                .h(px(52.))
                                .px_5()
                                .bg(rgb(0x22263a))
                                .child(
                                    div()
                                        .flex_1()
                                        .text_size(px(16.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(0xffffff))
                                        .child("File already exists"),
                                )
                                .child(
                                    row()
                                        .id("sftp-conflict-close")
                                        .size(px(26.))
                                        .justify_center()
                                        .rounded_md()
                                        .cursor_pointer()
                                        .hover(|s| s.bg(rgba(0xffffff1a)))
                                        .child(icon("close", 13., 0xffffff))
                                        .on_click(cx.listener(|page, _, w, cx| {
                                            page.stop_conflict(w, cx)
                                        })),
                                ),
                        )
                        .child(
                            col()
                                .p_5()
                                .gap_5()
                                .child(
                                    div()
                                        .text_size(px(13.5))
                                        .line_height(px(20.))
                                        .text_color(rgb(palette().ink))
                                        .child(format!(
                                            "An item named \"{name}\" already exists in this location.\nDo you want to replace it with the one you are moving?"
                                        )),
                                )
                                .child(
                                    row()
                                        .gap_2()
                                        .child(
                                            pane::action_button(
                                                "sftp-transfer-stop",
                                                "Stop",
                                                pane::DANGER,
                                                0xffffff,
                                                pane::DANGER_HOVER,
                                            )
                                            .on_click(cx.listener(|page, _, w, cx| {
                                                page.stop_conflict(w, cx)
                                            })),
                                        )
                                        .child(div().flex_1())
                                        .child(
                                            pane::action_button(
                                                "sftp-transfer-skip",
                                                "Skip",
                                                palette().card,
                                                palette().ink,
                                                palette().table_header,
                                            )
                                            .px_3()
                                            .on_click(cx.listener(|page, _, w, cx| {
                                                page.skip_conflict(w, cx)
                                            })),
                                        )
                                        .child(
                                            pane::action_button(
                                                "sftp-transfer-replace",
                                                "Replace",
                                                palette().control,
                                                palette().ink,
                                                palette().selected,
                                            )
                                            .on_click(cx.listener(|page, _, w, cx| {
                                                page.focus.focus(w);
                                                page.resolve_copy_conflict(true, w, cx);
                                            })),
                                        )
                                        .child(
                                            pane::action_button(
                                                "sftp-transfer-duplicate",
                                                "Duplicate",
                                                pane::PRIMARY,
                                                0xffffff,
                                                pane::PRIMARY_HOVER,
                                            )
                                            .on_click(cx.listener(|page, _, w, cx| {
                                                page.focus.focus(w);
                                                page.resolve_copy_conflict(false, w, cx);
                                            })),
                                        ),
                                ),
                        ),
                ),
        )
    }

    pub(super) fn transfer_controls(&self, cx: &mut Context<Self>) -> Div {
        let mut panel = col().w_full();
        let visible_jobs: Vec<(usize, &QueuedCopy)> = self
            .transfers
            .jobs
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, copy)| !copy.dismissed)
            .collect();
        if !visible_jobs.is_empty() {
            let queue = col()
                .id("sftp-transfer-queue")
                .w_full()
                .overflow_y_scroll()
                .max_h(px(160.))
                .min_h_0()
                .children(
                    visible_jobs
                        .into_iter()
                        .map(|(index, copy)| self.transfer_job_row(index, copy, cx)),
                );
            panel = panel
                .border_t_1()
                .border_color(rgb(palette().line))
                .bg(rgb(palette().control))
                .child(queue);
        }
        panel
    }

    fn transfer_job_row(
        &self,
        index: usize,
        copy: &QueuedCopy,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let progress = copy.progress;
        let fraction = progress.total.and_then(|total| {
            (total > 0).then(|| (progress.bytes as f32 / total as f32).clamp(0.0, 1.0))
        });
        let name = destination_name(&copy.request.transfer);
        let left_stats = match &copy.state {
            JobState::Pending => Some(String::from("Queued")),
            JobState::Running => Some(format_running_stats(progress, copy.started_at)),
            JobState::Completed => {
                let done_bytes = progress.total.unwrap_or(progress.bytes);
                Some(format!("Completed · {}", pane::file_size(done_bytes)))
            }
            JobState::Cancelled => Some(String::from("Cancelled")),
            JobState::Failed { .. } => None,
        };
        let right_controls = match &copy.state {
            JobState::Pending | JobState::Running => row()
                .flex_none()
                .gap_3()
                .child(
                    div()
                        .w(px(180.))
                        .h(px(4.))
                        .flex_none()
                        .rounded_full()
                        .overflow_hidden()
                        .bg(rgb(palette().edge))
                        .child(
                            div()
                                .h_full()
                                .w(relative(fraction.unwrap_or(0.0)))
                                .bg(rgb(pane::PRIMARY)),
                        ),
                )
                .child(
                    transfer_ghost_button(
                        ("sftp-transfer-cancel", index),
                        "sftp-transfer-cancel",
                        "Discard",
                        palette().ink,
                    )
                    .on_click(cx.listener(move |page, _, _, cx| {
                        page.transfers.jobs[index].job.cancel();
                        cx.notify();
                    })),
                ),
            JobState::Failed { error, .. } => row()
                .flex_none()
                .gap_3()
                .child(
                    div()
                        .max_w(px(280.))
                        .truncate()
                        .text_size(px(12.))
                        .text_color(rgb(pane::DANGER))
                        .child(error.clone()),
                )
                .child(
                    transfer_ghost_button(
                        ("sftp-transfer-retry", index),
                        "sftp-transfer-retry",
                        "Retry",
                        pane::PRIMARY,
                    )
                    .on_click(cx.listener(move |page, _, w, cx| page.retry_copy(index, w, cx))),
                )
                .child(
                    transfer_ghost_button(
                        ("sftp-transfer-dismiss", index),
                        "sftp-transfer-dismiss",
                        "Discard",
                        palette().ink,
                    )
                    .on_click(cx.listener(move |page, _, _, cx| {
                        page.transfers.jobs[index].dismissed = true;
                        cx.notify();
                    })),
                ),
            JobState::Cancelled => row()
                .flex_none()
                .gap_3()
                .child(
                    transfer_ghost_button(
                        ("sftp-transfer-retry", index),
                        "sftp-transfer-retry",
                        "Retry",
                        pane::PRIMARY,
                    )
                    .on_click(cx.listener(move |page, _, w, cx| page.retry_copy(index, w, cx))),
                )
                .child(
                    transfer_ghost_button(
                        ("sftp-transfer-dismiss", index),
                        "sftp-transfer-dismiss",
                        "Discard",
                        palette().ink,
                    )
                    .on_click(cx.listener(move |page, _, _, cx| {
                        page.transfers.jobs[index].dismissed = true;
                        cx.notify();
                    })),
                ),
            JobState::Completed => row().flex_none().child(
                transfer_ghost_button(
                    ("sftp-transfer-dismiss", index),
                    "sftp-transfer-dismiss",
                    "Dismiss",
                    palette().muted,
                )
                .on_click(cx.listener(move |page, _, _, cx| {
                    page.transfers.jobs[index].dismissed = true;
                    cx.notify();
                })),
            ),
        };
        row()
            .id(("sftp-transfer-job", index))
            .w_full()
            .min_w_0()
            .h(px(40.))
            .px_4()
            .gap_4()
            .text_size(px(12.))
            .child(
                row()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .gap_2()
                    .child(div().flex_none().child(pane::file_icon(
                        copy.request.kind,
                        OsStr::new(&name),
                        false,
                    )))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(palette().ink))
                            .child(name),
                    )
                    .when_some(left_stats, |r, stats| {
                        r.child(
                            div()
                                .flex_none()
                                .text_size(px(12.))
                                .text_color(rgb(palette().muted))
                                .child(stats),
                        )
                    }),
            )
            .child(right_controls)
            .debug_selector(move || format!("sftp-transfer-job-{index}"))
    }
}

fn transfer_ghost_button(
    id: (&'static str, usize),
    selector: &'static str,
    label: &'static str,
    color: u32,
) -> Stateful<Div> {
    row()
        .id(id)
        .debug_selector(move || selector.to_owned())
        .h(px(26.))
        .px_2()
        .rounded_md()
        .cursor_pointer()
        .text_size(px(12.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(color))
        .hover(|s| s.bg(rgb(palette().selected)))
        .child(label)
}

fn format_running_stats(progress: Progress, started_at: Instant) -> String {
    let size = progress.total.map_or_else(
        || pane::file_size(progress.bytes),
        |total| {
            format!(
                "{}/{}",
                pane::file_size(progress.bytes),
                pane::file_size(total)
            )
        },
    );
    let elapsed = started_at.elapsed().as_secs_f64();
    if elapsed < 0.25 || progress.bytes == 0 {
        return size;
    }
    let bytes_per_sec = progress.bytes as f64 / elapsed;
    if bytes_per_sec < 1.0 {
        return size;
    }
    let speed = format!("{}/s", pane::file_size(bytes_per_sec as u64));
    if let Some(total) = progress.total
        && total > progress.bytes
    {
        let remaining_secs = ((total - progress.bytes) as f64 / bytes_per_sec).ceil() as u64;
        return format!(
            "{size},  {speed},  {} remaining",
            format_eta(remaining_secs)
        );
    }
    format!("{size},  {speed}")
}

fn format_eta(secs: u64) -> String {
    match secs {
        0 => String::from("less than a second"),
        1 => String::from("about ~1 second"),
        2..=59 => format!("about ~{secs} seconds"),
        60..=119 => String::from("about ~1 minute"),
        120..=3599 => format!("about ~{} minutes", (secs + 30) / 60),
        _ => {
            let hours = (secs + 1800) / 3600;
            if hours == 1 {
                String::from("about ~1 hour")
            } else {
                format!("about ~{hours} hours")
            }
        }
    }
}

fn destination_name(transfer: &Transfer) -> String {
    match transfer {
        Transfer::Upload { remote, .. } | Transfer::RemoteCopy { target: remote, .. } => {
            String::from_utf8_lossy(
                remote
                    .as_bytes()
                    .rsplit(|byte| *byte == b'/')
                    .next()
                    .unwrap_or_default(),
            )
            .into_owned()
        }
        Transfer::Download { local, .. } | Transfer::LocalCopy { target: local, .. } => local
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
    }
}

async fn destination_exists(
    transfer: &Transfer,
    target_client: Option<&SftpConnection>,
) -> Result<bool> {
    match transfer {
        Transfer::Upload { remote, .. } | Transfer::RemoteCopy { target: remote, .. } => {
            let client = target_client.context("Missing remote destination connection")?;
            match client.filesystem().symlink_metadata(remote.clone()).await {
                Ok(_) => Ok(true),
                Err(SftpError::Status(status)) if status.status_code == StatusCode::NoSuchFile => {
                    Ok(false)
                }
                Err(error) => Err(error).context("Check remote destination"),
            }
        }
        Transfer::Download { local, .. } | Transfer::LocalCopy { target: local, .. } => {
            local_exists(local).await
        }
    }
}

async fn local_exists(path: &Path) -> Result<bool> {
    match tokio::fs::symlink_metadata(path).await {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error).context("Check local destination"),
    }
}

fn copy_name(name: &[u8]) -> Result<Vec<u8>> {
    let mut copy = b"Copy of ".to_vec();
    copy.extend_from_slice(name);
    ensure!(
        copy.len() <= 255,
        "No available copy name fits the filename limit"
    );
    Ok(copy)
}

async fn available_duplicate(
    mut transfer: Transfer,
    target_client: Option<&SftpConnection>,
) -> Result<Transfer> {
    loop {
        match &mut transfer {
            Transfer::Upload { remote, .. } | Transfer::RemoteCopy { target: remote, .. } => {
                let path = remote.as_bytes();
                let start = path
                    .iter()
                    .rposition(|byte| *byte == b'/')
                    .map_or(0, |index| index + 1);
                let mut copy = path[..start].to_vec();
                copy.extend(copy_name(&path[start..])?);
                *remote = RemotePath::from(copy);
            }
            Transfer::Download { local, .. } | Transfer::LocalCopy { target: local, .. } => {
                let name = copy_name(
                    local
                        .file_name()
                        .context("Missing filename")?
                        .as_encoded_bytes(),
                )?;
                local.set_file_name(local_name(&name)?);
            }
        }
        if !destination_exists(&transfer, target_client).await? {
            return Ok(transfer);
        }
    }
}
