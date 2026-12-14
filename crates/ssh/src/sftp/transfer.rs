use super::{RemotePath, SftpConnection, SftpError, StatusCode};

mod queue;
mod staged;
#[cfg(test)]
mod tests;
use anyhow::{Context, Result, ensure};
pub use queue::{JobState, TransferJob, TransferQueue};
use russh_sftp::{
    client::SftpSession,
    protocol::{FileAttributes, OpenFlags},
};
pub use staged::write_atomic;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use tokio::{
    fs,
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    sync::{oneshot, watch},
};

/// An SFTP entry must remain exactly one filename when joined to a local
/// directory. Unix preserves raw bytes. Windows must reject ambiguous names.
pub fn local_name(bytes: &[u8]) -> Result<&OsStr> {
    ensure!(
        !matches!(bytes, b"" | b"." | b"..") && !bytes.contains(&0) && !bytes.contains(&b'/'),
        "Invalid filename"
    );
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Ok(OsStr::from_bytes(bytes))
    }
    #[cfg(windows)]
    windows_name(bytes).map(OsStr::new)
}

#[cfg(any(windows, test))]
fn windows_name(bytes: &[u8]) -> Result<&str> {
    let name = std::str::from_utf8(bytes).context("Windows requires a Unicode filename")?;
    let stem = name
        .split('.')
        .next()
        .unwrap()
        .trim_end()
        .to_ascii_uppercase();
    let device = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|p| {
        stem.strip_prefix(p).is_some_and(|n| {
            matches!(
                n,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    });
    ensure!(
        !device
            && !name.ends_with(['.', ' '])
            && !name.chars().any(|c| c < ' ' || r#"<>:"/\|?*"#.contains(c)),
        "Invalid Windows filename"
    );
    Ok(name)
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ExistingFile {
    #[default]
    Keep,
    Replace,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Transfer {
    Upload {
        local: PathBuf,
        remote: RemotePath,
    },
    Download {
        remote: RemotePath,
        local: PathBuf,
    },
    LocalCopy {
        source: PathBuf,
        target: PathBuf,
    },
    RemoteCopy {
        source: RemotePath,
        target: RemotePath,
    },
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Progress {
    pub bytes: u64,
    pub total: Option<u64>,
}

#[derive(Debug)]
pub enum Outcome {
    Completed,
    Cancelled,
    Failed {
        error: anyhow::Error,
        remote_partial: Option<RemotePath>,
    },
}

impl Transfer {
    /// Copy using a temporary sibling of the destination and publish only after a complete copy.
    pub async fn run(
        &self,
        connection: &SftpConnection,
        existing: ExistingFile,
        mut cancel: oneshot::Receiver<()>,
        progress: watch::Sender<Progress>,
    ) -> Outcome {
        if cancelled(&mut cancel) {
            return Outcome::Cancelled;
        }
        let files = connection.filesystem();
        match self {
            Self::Upload { local, remote } => {
                upload(files, local, remote, existing, &mut cancel, &progress).await
            }
            Self::Download { remote, local } => {
                download(files, remote, local, existing, &mut cancel, &progress)
                    .await
                    .unwrap_or_else(|error| Outcome::Failed {
                        error,
                        remote_partial: None,
                    })
            }
            Self::LocalCopy { source, target } => {
                local_copy(source, target, existing, &mut cancel, &progress)
                    .await
                    .unwrap_or_else(|error| Outcome::Failed {
                        error,
                        remote_partial: None,
                    })
            }
            Self::RemoteCopy { source, target } => {
                remote_copy(
                    files,
                    files,
                    source,
                    target,
                    existing,
                    &mut cancel,
                    &progress,
                )
                .await
            }
        }
    }

    pub async fn run_local(
        source: &Path,
        target: &Path,
        existing: ExistingFile,
        mut cancel: oneshot::Receiver<()>,
        progress: watch::Sender<Progress>,
    ) -> Outcome {
        if cancelled(&mut cancel) {
            return Outcome::Cancelled;
        }
        local_copy(source, target, existing, &mut cancel, &progress)
            .await
            .unwrap_or_else(|error| Outcome::Failed {
                error,
                remote_partial: None,
            })
    }

    pub async fn run_remote_to_remote(
        source_connection: &SftpConnection,
        target_connection: &SftpConnection,
        source: &RemotePath,
        target: &RemotePath,
        existing: ExistingFile,
        mut cancel: oneshot::Receiver<()>,
        progress: watch::Sender<Progress>,
    ) -> Outcome {
        if cancelled(&mut cancel) {
            return Outcome::Cancelled;
        }
        remote_copy(
            source_connection.filesystem(),
            target_connection.filesystem(),
            source,
            target,
            existing,
            &mut cancel,
            &progress,
        )
        .await
    }
}

/// Retry cleaning up a temporary file whose connection failed during upload.
pub async fn remove_partial(connection: &SftpConnection, path: &RemotePath) -> Result<()> {
    remove_file_if_present(connection.filesystem(), path).await
}

async fn remove_file_if_present(files: &SftpSession, path: &RemotePath) -> Result<()> {
    match files.remove_file(path.clone()).await {
        Ok(()) => Ok(()),
        Err(SftpError::Status(status)) if status.status_code == StatusCode::NoSuchFile => Ok(()),
        Err(error) => Err(error.into()),
    }
}

async fn upload(
    files: &SftpSession,
    local: &Path,
    remote: &RemotePath,
    existing: ExistingFile,
    cancel: &mut oneshot::Receiver<()>,
    progress: &watch::Sender<Progress>,
) -> Outcome {
    let info = match fs::metadata(local).await {
        Ok(info) => info,
        Err(error) => {
            return Outcome::Failed {
                error: anyhow::Error::from(error).context("Read local source"),
                remote_partial: None,
            };
        }
    };
    if info.is_dir() {
        return upload_dir(files, local, remote, existing, cancel, progress).await;
    }
    upload_file(files, local, remote, existing, cancel, progress).await
}

async fn upload_dir(
    files: &SftpSession,
    local_root: &Path,
    remote_root: &RemotePath,
    existing: ExistingFile,
    cancel: &mut oneshot::Receiver<()>,
    progress: &watch::Sender<Progress>,
) -> Outcome {
    let mut stack = vec![(local_root.to_path_buf(), remote_root.clone())];
    while let Some((local_dir, remote_dir)) = stack.pop() {
        if cancelled(cancel) {
            return Outcome::Cancelled;
        }
        if let Err(error) = ensure_remote_dir(files, &remote_dir).await {
            return Outcome::Failed {
                error,
                remote_partial: None,
            };
        }
        let mut entries = match fs::read_dir(&local_dir).await {
            Ok(entries) => entries,
            Err(error) => {
                return Outcome::Failed {
                    error: anyhow::Error::from(error).context("Read local folder"),
                    remote_partial: None,
                };
            }
        };
        while let Some(entry) = match entries.next_entry().await {
            Ok(entry) => entry,
            Err(error) => {
                return Outcome::Failed {
                    error: anyhow::Error::from(error).context("Read local folder entry"),
                    remote_partial: None,
                };
            }
        } {
            if cancelled(cancel) {
                return Outcome::Cancelled;
            }
            let file_type = match entry.file_type().await {
                Ok(ty) => ty,
                Err(error) => {
                    return Outcome::Failed {
                        error: anyhow::Error::from(error).context("Read local entry type"),
                        remote_partial: None,
                    };
                }
            };
            let child_local = entry.path();
            let child_remote = remote_dir.join(entry.file_name().as_encoded_bytes());
            if file_type.is_dir() {
                stack.push((child_local, child_remote));
            } else if file_type.is_file() {
                match upload_file(
                    files,
                    &child_local,
                    &child_remote,
                    existing,
                    cancel,
                    progress,
                )
                .await
                {
                    Outcome::Completed => {}
                    outcome => return outcome,
                }
            }
        }
    }
    Outcome::Completed
}

async fn ensure_remote_dir(files: &SftpSession, path: &RemotePath) -> Result<()> {
    match files.create_dir(path.clone()).await {
        Ok(()) => Ok(()),
        Err(SftpError::Status(_)) => {
            let meta = files
                .metadata(path.clone())
                .await
                .context("Create remote folder")?;
            ensure!(meta.is_dir(), "Target path is not a folder");
            Ok(())
        }
        Err(error) => Err(anyhow::Error::from(error).context("Create remote folder")),
    }
}

async fn upload_file(
    files: &SftpSession,
    local: &Path,
    remote: &RemotePath,
    existing: ExistingFile,
    cancel: &mut oneshot::Receiver<()>,
    progress: &watch::Sender<Progress>,
) -> Outcome {
    let opened = async {
        let mut source = fs::File::open(local).await.context("Open local source")?;
        let info = source.metadata().await?;
        ensure!(info.is_file(), "Select a regular local file");
        let path = remote_staging_path(remote);
        let mut attributes = FileAttributes::empty();
        attributes.permissions = Some(0o600);
        let stage = files
            .open_with_flags_and_attributes(
                path.clone(),
                OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUDE,
                attributes,
            )
            .await;
        let mut stage = match stage {
            Ok(stage) => stage,
            Err(error) => {
                let was_rejected = matches!(error, SftpError::Status(_));
                let outcome = Outcome::Failed {
                    error: anyhow::Error::from(error).context("Create remote temporary file"),
                    remote_partial: None,
                };
                return Ok(if was_rejected {
                    outcome
                } else {
                    clean_remote_stage(files, path, outcome).await
                });
            }
        };
        let result = async {
            let completed =
                copy(&mut source, &mut stage, Some(info.len()), cancel, progress).await?;
            stage
                .shutdown()
                .await
                .context("Close remote temporary file")?;
            Ok::<_, anyhow::Error>(completed)
        }
        .await;
        drop(stage);
        let outcome = match result {
            Ok(true) if !cancelled(cancel) => {
                let committed = match existing {
                    ExistingFile::Keep => files
                        .rename(path.clone(), remote.clone())
                        .await
                        .map_err(Into::into),
                    ExistingFile::Replace => atomic_replace(files, &path, remote).await,
                };
                match committed {
                    Ok(()) => return Ok(Outcome::Completed),
                    Err(error) => Outcome::Failed {
                        error,
                        remote_partial: None,
                    },
                }
            }
            Ok(_) => Outcome::Cancelled,
            Err(error) => Outcome::Failed {
                error,
                remote_partial: None,
            },
        };
        Ok(clean_remote_stage(files, path, outcome).await)
    };
    opened.await.unwrap_or_else(|error| Outcome::Failed {
        error,
        remote_partial: None,
    })
}

async fn clean_remote_stage(files: &SftpSession, path: RemotePath, outcome: Outcome) -> Outcome {
    let Err(cleanup) = remove_file_if_present(files, &path).await else {
        return outcome;
    };
    let error = match outcome {
        Outcome::Failed { error, .. } => {
            error.context(format!("Remote temporary file cleanup failed: {cleanup}"))
        }
        _ => cleanup.context("Cancelled upload could not clean up its remote temporary file"),
    };
    Outcome::Failed {
        error,
        remote_partial: Some(path),
    }
}

fn remote_staging_path(target: &RemotePath) -> RemotePath {
    let bytes = target.as_bytes();
    let prefix = bytes
        .iter()
        .rposition(|&byte| byte == b'/')
        .map_or(&[][..], |i| &bytes[..=i]);
    let mut name = prefix.to_vec();
    name.extend_from_slice(format!(".terust-{:032x}.part", rand::random::<u128>()).as_bytes());
    RemotePath::from(name)
}

async fn atomic_replace(files: &SftpSession, path: &RemotePath, target: &RemotePath) -> Result<()> {
    ensure!(
        files.posix_rename(path.clone(), target.clone()).await?,
        "The server does not support atomic replacement"
    );
    Ok(())
}

async fn download(
    files: &SftpSession,
    remote: &RemotePath,
    local: &Path,
    existing: ExistingFile,
    cancel: &mut oneshot::Receiver<()>,
    progress: &watch::Sender<Progress>,
) -> Result<Outcome> {
    let info = files
        .metadata(remote.clone())
        .await
        .context("Read remote source information")?;
    if info.is_dir() {
        return download_dir(files, remote, local, existing, cancel, progress).await;
    }
    download_file(files, remote, local, info.size, existing, cancel, progress).await
}

async fn download_dir(
    files: &SftpSession,
    remote_root: &RemotePath,
    local_root: &Path,
    existing: ExistingFile,
    cancel: &mut oneshot::Receiver<()>,
    progress: &watch::Sender<Progress>,
) -> Result<Outcome> {
    let mut stack = vec![(remote_root.clone(), local_root.to_path_buf())];
    while let Some((remote_dir, local_dir)) = stack.pop() {
        if cancelled(cancel) {
            return Ok(Outcome::Cancelled);
        }
        prepare_download_dir(&local_dir).await?;
        let entries = files
            .read_dir(remote_dir.clone())
            .await
            .context("Read remote folder")?;
        for entry in entries {
            if cancelled(cancel) {
                return Ok(Outcome::Cancelled);
            }
            let name = entry.file_name();
            if matches!(name.as_bytes(), b"" | b"." | b"..") {
                continue;
            }
            let child_remote = remote_dir.join(name.as_bytes());
            let child_local = local_dir.join(local_name(name.as_bytes())?);
            match entry.file_type() {
                super::FileType::Dir => stack.push((child_remote, child_local)),
                super::FileType::File => {
                    match download_file(
                        files,
                        &child_remote,
                        &child_local,
                        entry.metadata().size,
                        existing,
                        cancel,
                        progress,
                    )
                    .await?
                    {
                        Outcome::Completed => {}
                        outcome => return Ok(outcome),
                    }
                }
                _ => {}
            }
        }
    }
    Ok(Outcome::Completed)
}

async fn prepare_download_dir(path: &Path) -> Result<()> {
    fs::create_dir_all(path)
        .await
        .context("Create local folder")?;
    let metadata = fs::symlink_metadata(path).await?;
    ensure!(metadata.is_dir(), "Invalid download folder");
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        ensure!(
            metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
            "Cannot download into a directory junction"
        );
    }
    Ok(())
}

async fn download_file(
    files: &SftpSession,
    remote: &RemotePath,
    local: &Path,
    size: Option<u64>,
    existing: ExistingFile,
    cancel: &mut oneshot::Receiver<()>,
    progress: &watch::Sender<Progress>,
) -> Result<Outcome> {
    let parent = local
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut source = files
        .open(remote.clone())
        .await
        .context("Open remote source")?;
    let temporary = tempfile::Builder::new()
        .prefix(".terust-")
        .suffix(".part")
        .tempfile_in(parent)?;
    let (file, path) = temporary.into_parts();
    let mut stage = fs::File::from_std(file);
    if !copy(&mut source, &mut stage, size, cancel, progress).await? {
        return Ok(Outcome::Cancelled);
    }
    stage
        .sync_all()
        .await
        .context("Save local temporary file")?;
    drop(stage);
    if cancelled(cancel) {
        return Ok(Outcome::Cancelled);
    }
    match existing {
        ExistingFile::Keep => path.persist_noclobber(local),
        ExistingFile::Replace => path.persist(local),
    }
    // The persistence error owns the staging path. Drop it before returning
    // so keeping the error in a transfer job cannot retain a partial file.
    .map_err(|err| err.error)
    .context("Publish downloaded file")?;
    Ok(Outcome::Completed)
}

async fn local_copy(
    source: &Path,
    target: &Path,
    existing: ExistingFile,
    cancel: &mut oneshot::Receiver<()>,
    progress: &watch::Sender<Progress>,
) -> Result<Outcome> {
    ensure!(source != target, "Source and destination are the same");
    let info = fs::metadata(source).await.context("Read local source")?;
    if info.is_dir() {
        let canonical_source = fs::canonicalize(source)
            .await
            .unwrap_or_else(|_| source.to_path_buf());
        if let Some(parent) = target.parent()
            && let Ok(canonical_parent) = fs::canonicalize(parent).await
        {
            ensure!(
                !canonical_parent.starts_with(&canonical_source),
                "Cannot copy a folder into itself"
            );
        }
        let mut stack = vec![(source.to_path_buf(), target.to_path_buf())];
        while let Some((src_dir, dst_dir)) = stack.pop() {
            if cancelled(cancel) {
                return Ok(Outcome::Cancelled);
            }
            fs::create_dir_all(&dst_dir)
                .await
                .context("Create local folder")?;
            let mut entries = fs::read_dir(&src_dir).await.context("Read local folder")?;
            while let Some(entry) = entries.next_entry().await.context("Read local entry")? {
                if cancelled(cancel) {
                    return Ok(Outcome::Cancelled);
                }
                let ty = entry.file_type().await.context("Read local entry type")?;
                let child_src = entry.path();
                let child_dst = dst_dir.join(entry.file_name());
                if ty.is_dir() {
                    stack.push((child_src, child_dst));
                } else if ty.is_file() {
                    match local_copy_file(&child_src, &child_dst, existing, cancel, progress)
                        .await?
                    {
                        Outcome::Completed => {}
                        outcome => return Ok(outcome),
                    }
                }
            }
        }
        return Ok(Outcome::Completed);
    }
    local_copy_file(source, target, existing, cancel, progress).await
}

async fn local_copy_file(
    source_path: &Path,
    target_path: &Path,
    existing: ExistingFile,
    cancel: &mut oneshot::Receiver<()>,
    progress: &watch::Sender<Progress>,
) -> Result<Outcome> {
    ensure!(
        source_path != target_path,
        "Source and destination are the same"
    );
    let mut source = fs::File::open(source_path)
        .await
        .context("Open local source")?;
    let info = source.metadata().await?;
    ensure!(info.is_file(), "Select a regular local file");
    let parent = target_path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let temporary = tempfile::Builder::new()
        .prefix(".terust-")
        .suffix(".part")
        .tempfile_in(parent)?;
    let (file, path) = temporary.into_parts();
    let mut stage = fs::File::from_std(file);
    if !copy(&mut source, &mut stage, Some(info.len()), cancel, progress).await? {
        return Ok(Outcome::Cancelled);
    }
    stage
        .sync_all()
        .await
        .context("Save local temporary file")?;
    drop(stage);
    if cancelled(cancel) {
        return Ok(Outcome::Cancelled);
    }
    match existing {
        ExistingFile::Keep => path.persist_noclobber(target_path),
        ExistingFile::Replace => path.persist(target_path),
    }
    .map_err(|err| err.error)
    .context("Publish copied file")?;
    Ok(Outcome::Completed)
}

async fn remote_copy(
    source_files: &SftpSession,
    target_files: &SftpSession,
    source: &RemotePath,
    target: &RemotePath,
    existing: ExistingFile,
    cancel: &mut oneshot::Receiver<()>,
    progress: &watch::Sender<Progress>,
) -> Outcome {
    let info = match source_files.metadata(source.clone()).await {
        Ok(info) => info,
        Err(error) => {
            return Outcome::Failed {
                error: anyhow::Error::from(error).context("Read remote source information"),
                remote_partial: None,
            };
        }
    };
    if info.is_dir() {
        let mut stack = vec![(source.clone(), target.clone())];
        while let Some((src_dir, dst_dir)) = stack.pop() {
            if cancelled(cancel) {
                return Outcome::Cancelled;
            }
            if let Err(error) = ensure_remote_dir(target_files, &dst_dir).await {
                return Outcome::Failed {
                    error,
                    remote_partial: None,
                };
            }
            let entries = match source_files.read_dir(src_dir.clone()).await {
                Ok(entries) => entries,
                Err(error) => {
                    return Outcome::Failed {
                        error: anyhow::Error::from(error).context("Read remote folder"),
                        remote_partial: None,
                    };
                }
            };
            for entry in entries {
                if cancelled(cancel) {
                    return Outcome::Cancelled;
                }
                let name = entry.file_name();
                if matches!(name.as_bytes(), b"" | b"." | b"..") {
                    continue;
                }
                let child_src = src_dir.join(name.as_bytes());
                let child_dst = dst_dir.join(name.as_bytes());
                match entry.file_type() {
                    super::FileType::Dir => stack.push((child_src, child_dst)),
                    super::FileType::File => {
                        match remote_copy_file(
                            source_files,
                            target_files,
                            &child_src,
                            &child_dst,
                            entry.metadata().size,
                            existing,
                            cancel,
                            progress,
                        )
                        .await
                        {
                            Outcome::Completed => {}
                            outcome => return outcome,
                        }
                    }
                    _ => {}
                }
            }
        }
        return Outcome::Completed;
    }
    remote_copy_file(
        source_files,
        target_files,
        source,
        target,
        info.size,
        existing,
        cancel,
        progress,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn remote_copy_file(
    source_files: &SftpSession,
    target_files: &SftpSession,
    source: &RemotePath,
    target: &RemotePath,
    size: Option<u64>,
    existing: ExistingFile,
    cancel: &mut oneshot::Receiver<()>,
    progress: &watch::Sender<Progress>,
) -> Outcome {
    let opened = async {
        let mut reader = source_files
            .open(source.clone())
            .await
            .context("Open remote source")?;
        let path = remote_staging_path(target);
        let mut attributes = FileAttributes::empty();
        attributes.permissions = Some(0o600);
        let stage = target_files
            .open_with_flags_and_attributes(
                path.clone(),
                OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUDE,
                attributes,
            )
            .await;
        let mut stage = match stage {
            Ok(stage) => stage,
            Err(error) => {
                let was_rejected = matches!(error, SftpError::Status(_));
                let outcome = Outcome::Failed {
                    error: anyhow::Error::from(error).context("Create remote temporary file"),
                    remote_partial: None,
                };
                return Ok(if was_rejected {
                    outcome
                } else {
                    clean_remote_stage(target_files, path, outcome).await
                });
            }
        };
        let result = async {
            let completed = copy(&mut reader, &mut stage, size, cancel, progress).await?;
            stage
                .shutdown()
                .await
                .context("Close remote temporary file")?;
            Ok::<_, anyhow::Error>(completed)
        }
        .await;
        drop(stage);
        let outcome = match result {
            Ok(true) if !cancelled(cancel) => {
                let committed = match existing {
                    ExistingFile::Keep => target_files
                        .rename(path.clone(), target.clone())
                        .await
                        .map_err(Into::into),
                    ExistingFile::Replace => atomic_replace(target_files, &path, target).await,
                };
                match committed {
                    Ok(()) => return Ok(Outcome::Completed),
                    Err(error) => Outcome::Failed {
                        error,
                        remote_partial: None,
                    },
                }
            }
            Ok(_) => Outcome::Cancelled,
            Err(error) => Outcome::Failed {
                error,
                remote_partial: None,
            },
        };
        Ok(clean_remote_stage(target_files, path, outcome).await)
    };
    opened.await.unwrap_or_else(|error| Outcome::Failed {
        error,
        remote_partial: None,
    })
}

fn cancelled(cancel: &mut oneshot::Receiver<()>) -> bool {
    !matches!(cancel.try_recv(), Err(oneshot::error::TryRecvError::Empty))
}

async fn copy(
    source: &mut (impl AsyncRead + Unpin),
    target: &mut (impl AsyncWrite + Unpin),
    total: Option<u64>,
    cancel: &mut oneshot::Receiver<()>,
    progress: &watch::Sender<Progress>,
) -> Result<bool> {
    let mut bytes = 0;
    progress.send_replace(Progress { bytes, total });
    let mut buffer = vec![0; 64 * 1024];
    tokio::select! {
        biased;
        _ = cancel => Ok(false),
        result = async {
            loop {
                let length = source.read(&mut buffer).await?;
                if length == 0 {
                    ensure!(total.is_none_or(|total| total == bytes), "Source size changed during transfer");
                    target.flush().await?;
                    return Ok(true);
                }
                target.write_all(&buffer[..length]).await?;
                bytes += length as u64;
                progress.send_replace(Progress { bytes, total });
            }
        } => result,
    }
}
