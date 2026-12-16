//! In-memory checkpoints for one desktop file. Never infer a checkpoint from
//! the destination's name or length, or replay an uncertain final rename.
use super::*;
use ring::digest;
use russh_sftp::client::fs::File;
use std::{io::SeekFrom, sync::Arc, time::SystemTime};
use tokio::{
    io::AsyncSeekExt,
    sync::{OwnedSemaphorePermit, Semaphore, mpsc},
};

pub(super) enum Command {
    Pause,
    Continue(Arc<SftpConnection>),
}

pub(super) struct Session {
    pub connection: Arc<SftpConnection>,
    pub controls: mpsc::Receiver<Command>,
    pub cancel: oneshot::Receiver<()>,
    pub progress: watch::Sender<Progress>,
    pub state: watch::Sender<JobState>,
}

enum Step {
    Pause,
    Done(Outcome),
}

#[derive(PartialEq)]
struct LocalVersion {
    size: u64,
    modified: SystemTime,
    mode: u32,
    #[cfg(unix)]
    inode: (u64, u64),
    #[cfg(unix)]
    owner: (u32, u32),
}

impl LocalVersion {
    fn new(info: std::fs::Metadata) -> Result<Self> {
        ensure!(info.is_file(), "Expected a regular local file");
        Ok(Self {
            size: info.len(),
            modified: info.modified()?,
            mode: local_mode(&info),
            #[cfg(unix)]
            inode: {
                use std::os::unix::fs::MetadataExt;
                (info.dev(), info.ino())
            },
            #[cfg(unix)]
            owner: {
                use std::os::unix::fs::MetadataExt;
                (info.uid(), info.gid())
            },
        })
    }
}

async fn local_destination(path: &Path) -> Result<Option<LocalVersion>> {
    match fs::symlink_metadata(path).await {
        Ok(info) => Ok(Some(LocalVersion::new(info)?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

struct Upload {
    source: LocalVersion,
    path: RemotePath,
    plan: publish::Plan,
    initial: Option<FileAttributes>,
}

struct Download {
    source: FileAttributes,
    stage: tempfile::NamedTempFile,
    previous: Option<LocalVersion>,
    digest: digest::Context,
}

fn disconnected(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        let io = cause.downcast_ref::<std::io::Error>();
        let sftp = cause
            .downcast_ref::<SftpError>()
            .or_else(|| io?.get_ref()?.downcast_ref::<SftpError>());
        match sftp {
            Some(SftpError::Timeout | SftpError::IO(_)) => true,
            // russh-sftp 4.0 reports a dropped in-flight request and a
            // subsequent request on the closed channel differently.
            Some(SftpError::UnexpectedBehavior(msg)) => {
                matches!(msg.as_str(), "sender dropped" | "session closed")
                    || msg.starts_with("RecvError:")
                    || msg.starts_with("SendError:")
            }
            Some(SftpError::Status(s)) => matches!(
                s.status_code,
                StatusCode::ConnectionLost | StatusCode::NoConnection
            ),
            _ => false,
        }
    })
}

impl Session {
    pub async fn run(
        &mut self,
        transfer: Transfer,
        existing: ExistingFile,
        lane: Arc<Semaphore>,
        slot: OwnedSemaphorePermit,
    ) -> Outcome {
        let mut slot = Some(slot);
        let mut upload = None;
        let mut download = None;
        let outcome = loop {
            if cancelled(&mut self.cancel) {
                break Outcome::Cancelled;
            }
            let resuming = upload.is_some() || download.is_some();
            self.state.send_replace(if resuming {
                JobState::Verifying { percent: 0 }
            } else {
                JobState::Running
            });
            let suspended = if self.connection.is_closed() {
                JobState::WaitingForConnection
            } else {
                let mut publishing = false;
                let result = match &transfer {
                    Transfer::Upload { local, remote } => {
                        self.upload(local, remote, existing, &mut upload, &mut publishing)
                            .await
                    }
                    Transfer::Download { local, remote } => {
                        self.download(local, remote, existing, &mut download).await
                    }
                    _ => unreachable!(),
                };
                match result {
                    Ok(Step::Done(outcome)) => break outcome,
                    Ok(Step::Pause) => JobState::Paused,
                    Err(error) if !publishing && disconnected(&error) => {
                        JobState::WaitingForConnection
                    }
                    Err(error) => {
                        break Outcome::Failed {
                            error,
                            remote_partial: None,
                        };
                    }
                }
            };
            drop(slot.take());
            self.state.send_replace(suspended);
            let next = loop {
                tokio::select! {
                    biased;
                    _ = &mut self.cancel => break None,
                    command = self.controls.recv() => match command {
                        Some(Command::Pause) => { self.state.send_replace(JobState::Paused); }
                        Some(Command::Continue(connection)) => break Some(connection),
                        None => break None,
                    }
                }
            };
            let Some(connection) = next else {
                break Outcome::Cancelled;
            };
            if connection.identity() != self.connection.identity() {
                break Outcome::Failed {
                    error: anyhow::anyhow!("SSH server identity or user changed"),
                    remote_partial: None,
                };
            }
            self.connection = connection;
            self.state.send_replace(JobState::Pending);
            slot = Some(tokio::select! {
                biased;
                _ = &mut self.cancel => break Outcome::Cancelled,
                slot = lane.clone().acquire_owned() => slot.unwrap(),
            });
        };
        drop(slot);
        if let Some(upload) = upload
            && !matches!(outcome, Outcome::Completed)
        {
            if matches!(outcome, Outcome::Cancelled) {
                return self.discard(upload.path).await;
            }
            return clean_remote_stage(self.connection.filesystem(), upload.path, outcome).await;
        }
        outcome
    }

    // After cancellation the only permitted operation on reconnect is
    // removing this job's private stage. Never re-enter the copy loop.
    async fn discard(&mut self, path: RemotePath) -> Outcome {
        loop {
            let Err(error) = remove_file_if_present(self.connection.filesystem(), &path).await
            else {
                return Outcome::Cancelled;
            };
            if disconnected(&error) && !self.controls.is_closed() {
                self.state.send_replace(JobState::WaitingForCleanup);
                while let Some(command) = self.controls.recv().await {
                    if let Command::Continue(connection) = command {
                        if connection.identity() != self.connection.identity() {
                            return Outcome::Failed {
                                error: anyhow::anyhow!("SSH identity changed during cleanup"),
                                remote_partial: Some(path),
                            };
                        }
                        self.connection = connection;
                        break;
                    }
                }
                if !self.controls.is_closed() {
                    continue;
                }
            }
            return Outcome::Failed {
                error: error.context("Could not remove cancelled upload"),
                remote_partial: Some(path),
            };
        }
    }

    async fn upload(
        &mut self,
        local: &Path,
        target: &RemotePath,
        existing: ExistingFile,
        checkpoint: &mut Option<Upload>,
        publishing: &mut bool,
    ) -> Result<Step> {
        let connection = self.connection.clone();
        let files = connection.filesystem();
        let mut source = fs::File::open(local).await.context("Open local source")?;
        let version = LocalVersion::new(source.metadata().await?)?;
        let total = version.size;
        let mut stage;
        let offset;
        if let Some(saved) = checkpoint {
            ensure!(
                saved.source == version,
                "Local source changed. Restart the upload."
            );
            if let Some(old) = &saved.plan.previous {
                publish::verify_target(files, target, old).await?;
            } else {
                ensure!(
                    !files.try_exists(target.clone()).await?,
                    "Destination changed during transfer"
                );
            }
            let entry = files.symlink_metadata(saved.path.clone()).await?;
            ensure!(entry.is_regular(), "Invalid upload temporary file");
            publish::private_mode(&entry)?;
            stage = files
                .open_with_flags(saved.path.clone(), OpenFlags::READ | OpenFlags::WRITE)
                .await?;
            let actual = stage.metadata().await?;
            ensure!(
                same_remote(&actual, &entry),
                "Upload temporary file changed"
            );
            if let Some(initial) = &saved.initial {
                ensure!(
                    (actual.uid, actual.gid, actual.permissions)
                        == (initial.uid, initial.gid, initial.permissions),
                    "Upload temporary file ownership changed"
                );
            }
            // russh pipelines writes. Only the length observed on the server
            // after reconnect is usable, never the number queued by write_all.
            offset = actual.size.context("Missing upload length")?;
            ensure!(
                offset <= self.progress.borrow().bytes && offset <= total,
                "Invalid upload offset"
            );
            self.progress.send_replace(Progress {
                bytes: offset,
                total: Some(total),
            });
            let mut check = Verification::new(&self.state, offset);
            if let Some(step) = self
                .verify(compare_prefix(&mut source, &mut stage, offset, &mut check))
                .await?
            {
                return Ok(step);
            }
            stage.seek(SeekFrom::Start(offset)).await?;
        } else {
            let plan = match publish::Plan::prepare(files, target, existing, version.mode).await {
                Ok(plan) => plan,
                Err(Outcome::Failed {
                    error,
                    remote_partial: None,
                }) => return Err(error),
                Err(other) => return Ok(Step::Done(other)),
            };
            let (path, file) =
                match publish::temporary(files, remote_staging_path(target), 0o600).await {
                    Ok(stage) => stage,
                    Err(other) => return Ok(Step::Done(other)),
                };
            *checkpoint = Some(Upload {
                source: version,
                path,
                plan,
                initial: None,
            });
            stage = file;
            offset = 0;
        }
        let saved = checkpoint.as_mut().unwrap();
        let initial = stage.metadata().await?;
        publish::private_mode(&initial)?;
        ensure!(
            initial.size == Some(offset),
            "Upload temporary file size changed"
        );
        saved.initial = Some(initial.clone());
        if let Some(step) = self
            .copy(&mut source, &mut stage, offset, total, None)
            .await?
        {
            return Ok(step);
        }
        ensure!(
            LocalVersion::new(fs::metadata(local).await?)? == saved.source,
            "Local source changed during upload"
        );
        let actual = stage.metadata().await?;
        ensure!(
            actual.size == Some(total)
                && same_remote(&actual, &files.symlink_metadata(saved.path.clone()).await?),
            "Incomplete or replaced upload"
        );
        *publishing = true;
        saved
            .plan
            .finish(
                files,
                target,
                &saved.path,
                &mut stage,
                &initial,
                &mut self.cancel,
            )
            .await
            .map(Step::Done)
    }

    async fn download(
        &mut self,
        local: &Path,
        remote: &RemotePath,
        existing: ExistingFile,
        checkpoint: &mut Option<Download>,
    ) -> Result<Step> {
        let connection = self.connection.clone();
        let files = connection.filesystem();
        let mut source = files
            .open(remote.clone())
            .await
            .context("Open remote source")?;
        let version = source.metadata().await?;
        ensure!(version.is_regular(), "Expected a regular remote file");
        let total = version.size.context("Missing remote file size")?;
        let previous = local_destination(local).await?;
        let offset = self.progress.borrow().bytes;
        if let Some(saved) = checkpoint {
            ensure!(
                version.mtime.is_some() && same_remote(&saved.source, &version),
                "Remote source changed. Restart the download."
            );
            ensure!(
                previous == saved.previous,
                "Local destination changed during transfer"
            );
        } else {
            ensure!(
                existing == ExistingFile::Replace || previous.is_none(),
                "Destination already exists"
            );
            let parent = local
                .parent()
                .filter(|path| !path.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            let stage = tempfile::Builder::new()
                .prefix(".terust-")
                .suffix(".part")
                .tempfile_in(parent)?;
            *checkpoint = Some(Download {
                source: version,
                stage,
                previous,
                digest: digest::Context::new(&digest::SHA256),
            });
        }
        let saved = checkpoint.as_mut().unwrap();
        let mut stage = fs::File::from_std(saved.stage.reopen()?);
        ensure!(
            stage.metadata().await?.len() == offset && offset <= total,
            "Invalid download offset"
        );
        if offset > 0
            && let Some(step) = self
                .verify(verify_download(
                    &mut stage,
                    &mut source,
                    offset,
                    &saved.digest,
                    self.state.clone(),
                ))
                .await?
        {
            return Ok(step);
        }
        if let Some(step) = self
            .copy(
                &mut source,
                &mut stage,
                offset,
                total,
                Some(&mut saved.digest),
            )
            .await?
        {
            return Ok(step);
        }
        stage.sync_all().await?;
        drop(stage);
        ensure!(
            same_remote(
                &saved.source,
                &files.symlink_metadata(remote.clone()).await?
            ),
            "Remote source changed during download"
        );
        ensure!(
            saved.stage.reopen()?.metadata()?.len() == total,
            "Incomplete download"
        );
        ensure!(
            saved.previous == local_destination(local).await?,
            "Local destination changed during transfer"
        );
        if cancelled(&mut self.cancel) {
            return Ok(Step::Done(Outcome::Cancelled));
        }
        let saved = checkpoint.take().unwrap();
        #[cfg(unix)]
        if let Some(old) = &saved.previous {
            use std::os::unix::fs::PermissionsExt;
            let file = saved.stage.as_file();
            let current = LocalVersion::new(file.metadata()?)?;
            ensure!(
                current.owner == old.owner,
                "Cannot preserve local owner and group"
            );
            file.set_permissions(std::fs::Permissions::from_mode(old.mode))?;
        }
        if saved.previous.is_some() {
            saved.stage.persist(local)
        } else {
            saved.stage.persist_noclobber(local)
        }
        .map_err(|e| e.error)
        .context("Publish downloaded file")?;
        Ok(Step::Done(Outcome::Completed))
    }

    async fn verify(&mut self, check: impl Future<Output = Result<()>>) -> Result<Option<Step>> {
        tokio::select! {
            biased;
            _ = &mut self.cancel => Ok(Some(Step::Done(Outcome::Cancelled))),
            _ = self.controls.recv() => Ok(Some(Step::Pause)),
            result = check => result.map(|()| None),
        }
    }

    async fn copy(
        &mut self,
        source: &mut (impl AsyncRead + Unpin),
        target: &mut (impl AsyncWrite + Unpin),
        mut bytes: u64,
        total: u64,
        mut hash: Option<&mut digest::Context>,
    ) -> Result<Option<Step>> {
        self.progress.send_replace(Progress {
            bytes,
            total: Some(total),
        });
        self.state.send_replace(JobState::Running);
        let mut buffer = vec![0; 64 * 1024];
        loop {
            let length = tokio::select! {
                biased;
                _ = &mut self.cancel => return Ok(Some(Step::Done(Outcome::Cancelled))),
                _ = self.controls.recv() => {
                    // A manual pause wins even if the transport also failed.
                    if let Err(error) = target.flush().await {
                        let error = anyhow::Error::from(error);
                        if !disconnected(&error) {
                            return Err(error);
                        }
                    }
                    return Ok(Some(Step::Pause));
                }
                result = source.read(&mut buffer) => result?,
            };
            if length == 0 {
                ensure!(bytes == total, "Source size changed during transfer");
                target.flush().await?;
                return Ok(None);
            }
            bytes += length as u64;
            ensure!(bytes <= total, "Source grew during transfer");
            // Publish each accepted write, including short SFTP writes, so the
            // server's actual length never exceeds the submitted byte count.
            let mut sent = 0;
            while sent < length {
                let count = target.write(&buffer[sent..length]).await?;
                ensure!(count != 0, "File write made no progress");
                sent += count;
                self.progress.send_replace(Progress {
                    bytes: bytes - (length - sent) as u64,
                    total: Some(total),
                });
            }
            if let Some(hash) = hash.as_mut() {
                hash.update(&buffer[..length]);
            }
            // Buffered reads and writes may all be ready on loopback. Give
            // progress observers and controls a turn at least once per MiB.
            const MIB: u64 = 1024 * 1024;
            if bytes % MIB < length as u64 {
                tokio::task::yield_now().await;
            }
        }
    }
}

fn same_remote(a: &FileAttributes, b: &FileAttributes) -> bool {
    (a.permissions, a.uid, a.gid, a.size, a.mtime) == (b.permissions, b.uid, b.gid, b.size, b.mtime)
}

// Keep verification independent from the transfer offset. Limit notifications
// to percentage changes, even when checking a multi-gigabyte partial.
struct Verification {
    state: watch::Sender<JobState>,
    total: u64,
    checked: u64,
    percent: u8,
}

impl Verification {
    fn new(state: &watch::Sender<JobState>, total: u64) -> Self {
        Self {
            state: state.clone(),
            total,
            checked: 0,
            percent: 0,
        }
    }

    fn advance(&mut self, bytes: usize) {
        self.checked += bytes as u64;
        let percent =
            (u128::from(self.checked) * 100 / u128::from(self.total.max(1))).min(100) as u8;
        if percent != self.percent {
            self.percent = percent;
            self.state.send_replace(JobState::Verifying { percent });
        }
    }
}

async fn compare_prefix(
    local: &mut fs::File,
    remote: &mut File,
    mut bytes: u64,
    check: &mut Verification,
) -> Result<()> {
    let mut left = vec![0; 64 * 1024];
    let mut right = vec![0; left.len()];
    while bytes > 0 {
        let len = bytes.min(left.len() as u64) as usize;
        local.read_exact(&mut left[..len]).await?;
        remote.read_exact(&mut right[..len]).await?;
        ensure!(
            left[..len] == right[..len],
            "Partial file does not match the source. Restart transfer."
        );
        check.advance(len);
        bytes -= len as u64;
    }
    Ok(())
}

async fn verify_download(
    local: &mut fs::File,
    remote: &mut File,
    offset: u64,
    expected: &digest::Context,
    state: watch::Sender<JobState>,
) -> Result<()> {
    // Hash the entire local partial without downloading it again. Check the
    // remote boundary as well as SFTP v3's second-resolution timestamps.
    let mut hash = digest::Context::new(&digest::SHA256);
    let mut buffer = vec![0; 64 * 1024];
    let samples = offset.min(2 * buffer.len() as u64);
    let mut check = Verification::new(&state, offset.saturating_add(samples));
    let mut bytes = offset;
    while bytes > 0 {
        let len = bytes.min(buffer.len() as u64) as usize;
        local.read_exact(&mut buffer[..len]).await?;
        hash.update(&buffer[..len]);
        check.advance(len);
        bytes -= len as u64;
    }
    ensure!(
        hash.finish().as_ref() == expected.clone().finish().as_ref(),
        "Partial download changed. Restart transfer."
    );
    let start = offset.saturating_sub(buffer.len() as u64);
    if start > 0 {
        local.seek(SeekFrom::Start(0)).await?;
        compare_prefix(local, remote, start.min(buffer.len() as u64), &mut check).await?;
    }
    local.seek(SeekFrom::Start(start)).await?;
    remote.seek(SeekFrom::Start(start)).await?;
    compare_prefix(local, remote, offset - start, &mut check).await
}

#[cfg(test)]
mod tests {
    use super::{JobState, Verification, watch};

    #[test]
    fn verification_only_reports_whole_percentage_changes() {
        let (state, mut rx) = watch::channel(JobState::Verifying { percent: 0 });
        let mut check = Verification::new(&state, 1000);
        check.advance(1);
        assert!(!rx.has_changed().unwrap());
        check.advance(299);
        assert!(matches!(
            *rx.borrow_and_update(),
            JobState::Verifying { percent: 30 }
        ));
        check.advance(9);
        assert!(!rx.has_changed().unwrap());
        check.advance(691);
        assert!(matches!(*rx.borrow(), JobState::Verifying { percent: 100 }));
    }
}
