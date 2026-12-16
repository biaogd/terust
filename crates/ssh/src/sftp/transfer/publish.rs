//! Desktop uploads and server-to-server copies share the same publication rules.
use super::*;
use russh_sftp::client::fs::File;

#[cfg(test)]
mod tests;

pub(super) struct Source {
    pub size: Option<u64>,
    pub mode: u32,
}

async fn previous_file(
    files: &SftpSession,
    target: &RemotePath,
    existing: ExistingFile,
) -> Result<Option<FileAttributes>> {
    if existing == ExistingFile::Keep {
        return Ok(None);
    }
    match files.symlink_metadata(target.clone()).await {
        Ok(old) => {
            ensure!(old.is_regular(), "Only regular files can be replaced");
            ensure!(
                old.uid.is_some() && old.gid.is_some(),
                "Missing target owner or group"
            );
            Ok(Some(old))
        }
        // A directory merge may contain both existing and new files.
        Err(SftpError::Status(s)) if s.status_code == StatusCode::NoSuchFile => Ok(None),
        Err(e) => Err(e).context("Read remote destination attributes"),
    }
}

pub(super) async fn temporary(
    files: &SftpSession,
    path: RemotePath,
    mode: u32,
) -> Result<(RemotePath, File), Outcome> {
    let mut attrs = FileAttributes::empty();
    attrs.permissions = Some(mode);
    match files
        .open_with_flags_and_attributes(
            path.clone(),
            OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUDE,
            attrs,
        )
        .await
    {
        Ok(file) => Ok((path, file)),
        Err(error) => {
            let rejected = matches!(error, SftpError::Status(_));
            let failure = Outcome::Failed {
                error: anyhow::Error::from(error).context("Create remote temporary file"),
                remote_partial: None,
            };
            Err(if rejected {
                failure
            } else {
                clean_remote_stage(files, path, failure).await
            })
        }
    }
}

// SFTP v3 has no umask query. Let the server apply its creation policy to an
// empty sibling. Never reuse this inode for the payload: a reader could have
// opened it before we restricted its permissions.
async fn creation_mode(
    files: &SftpSession,
    target: &RemotePath,
    requested: u32,
) -> Result<u32, Outcome> {
    let (path, mut probe) =
        temporary(files, remote_temporary_path(target, "mode"), requested).await?;
    let result = async {
        let attrs = probe.metadata().await?;
        probe.shutdown().await?;
        Ok::<_, anyhow::Error>(
            attrs.permissions.context("Missing server creation mode")? & requested,
        )
    }
    .await;
    drop(probe);
    if let Err(error) = remove_file_if_present(files, &path).await {
        return Err(Outcome::Failed {
            error: error.context("Remove empty permission probe"),
            remote_partial: Some(path),
        });
    }
    result.map_err(|error| Outcome::Failed {
        error: error.context("Determine remote file permissions"),
        remote_partial: None,
    })
}

async fn apply_attributes(
    stage: &File,
    initial: &FileAttributes,
    mode: u32,
    previous: Option<&FileAttributes>,
) -> Result<()> {
    let mut attrs = FileAttributes::empty();
    if let Some(old) = previous
        && (initial.uid, initial.gid) != (old.uid, old.gid)
    {
        attrs.uid = old.uid;
        attrs.gid = old.gid;
    }
    if initial.permissions.map(|p| p & 0o7777) != Some(mode) || attrs.uid.is_some() {
        attrs.permissions = Some(mode);
        stage
            .set_metadata(attrs)
            .await
            .context("Set remote file permissions and ownership")?;
    }
    let applied = stage.metadata().await?;
    ensure!(
        applied.permissions.map(|p| p & 0o7777) == Some(mode),
        "Server did not preserve file permissions"
    );
    if let Some(old) = previous {
        ensure!(
            (applied.uid, applied.gid) == (old.uid, old.gid),
            "Server did not preserve file owner and group"
        );
    }
    Ok(())
}

pub(super) async fn verify_target(
    files: &SftpSession,
    target: &RemotePath,
    old: &FileAttributes,
) -> Result<()> {
    let now = files.symlink_metadata(target.clone()).await?;
    ensure!(
        (now.permissions, now.uid, now.gid, now.size, now.mtime)
            == (old.permissions, old.uid, old.gid, old.size, old.mtime),
        "Destination changed during transfer"
    );
    Ok(())
}

pub(super) struct Plan {
    pub previous: Option<FileAttributes>,
    mode: Option<u32>,
    requested: u32,
}

impl Plan {
    pub async fn prepare(
        files: &SftpSession,
        target: &RemotePath,
        existing: ExistingFile,
        requested: u32,
    ) -> Result<Self, Outcome> {
        let previous = previous_file(files, target, existing)
            .await
            .map_err(|error| Outcome::Failed {
                error,
                remote_partial: None,
            })?;
        let mode = match &previous {
            Some(old) => Some(
                old.permissions.ok_or_else(|| Outcome::Failed {
                    error: anyhow::anyhow!("Missing target mode"),
                    remote_partial: None,
                })? & 0o777,
            ),
            None if requested & !0o600 == 0 => None,
            None => Some(creation_mode(files, target, requested).await?),
        };
        Ok(Self {
            previous,
            mode,
            requested,
        })
    }

    pub async fn finish(
        &self,
        files: &SftpSession,
        target: &RemotePath,
        path: &RemotePath,
        stage: &mut File,
        initial: &FileAttributes,
        cancel: &mut oneshot::Receiver<()>,
    ) -> Result<Outcome> {
        // Check before changing access and again just before publication.
        if let Some(old) = &self.previous {
            verify_target(files, target, old).await?;
        }
        if cancelled(cancel) {
            return Ok(Outcome::Cancelled);
        }
        let mode = self.mode.unwrap_or(self.requested & private_mode(initial)?);
        apply_attributes(stage, initial, mode, self.previous.as_ref()).await?;
        stage
            .shutdown()
            .await
            .context("Close remote temporary file")?;
        if let Some(old) = &self.previous {
            verify_target(files, target, old).await?;
        }
        if cancelled(cancel) {
            return Ok(Outcome::Cancelled);
        }
        if self.previous.is_some() {
            atomic_replace(files, path, target).await?;
        } else {
            files.rename(path.clone(), target.clone()).await?;
        }
        Ok(Outcome::Completed)
    }
}

pub(super) fn private_mode(initial: &FileAttributes) -> Result<u32> {
    let mode = initial.permissions.context("Missing temporary file mode")? & 0o7777;
    ensure!(mode & !0o600 == 0, "Remote temporary file is not private");
    Ok(mode)
}

pub(super) async fn copy_file(
    files: &SftpSession,
    target: &RemotePath,
    existing: ExistingFile,
    source: &mut (impl AsyncRead + Unpin),
    info: Source,
    cancel: &mut oneshot::Receiver<()>,
    progress: &watch::Sender<Progress>,
) -> Result<Outcome> {
    let plan = match Plan::prepare(files, target, existing, info.mode).await {
        Ok(plan) => plan,
        Err(failure) => return Ok(failure),
    };
    if cancelled(cancel) {
        return Ok(Outcome::Cancelled);
    }
    let (path, mut stage) = match temporary(files, remote_staging_path(target), 0o600).await {
        Ok(stage) => stage,
        Err(failure) => return Ok(failure),
    };
    let result = async {
        let initial = stage.metadata().await?;
        private_mode(&initial)?;
        if !copy(source, &mut stage, info.size, cancel, progress).await? || cancelled(cancel) {
            return Ok(Outcome::Cancelled);
        }
        plan.finish(files, target, &path, &mut stage, &initial, cancel)
            .await
    }
    .await;
    drop(stage);
    let failure = match result {
        Ok(Outcome::Completed) => return Ok(Outcome::Completed),
        Ok(other) => other,
        Err(error) => Outcome::Failed {
            error,
            remote_partial: None,
        },
    };
    Ok(clean_remote_stage(files, path, failure).await)
}
