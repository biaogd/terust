use super::*;

enum Source {
    Inline(Vec<u8>),
    Local {
        file: fs::File,
        len: u64,
        modified: std::time::SystemTime,
    },
}

impl Source {
    async fn local(file: fs::File) -> Result<Self> {
        let meta = file.metadata().await?;
        ensure!(meta.is_file(), "not_regular_file");
        Ok(Self::Local {
            file,
            len: meta.len(),
            modified: meta.modified()?,
        })
    }

    async fn stream(self, target: &mut (impl AsyncWrite + Unpin)) -> Result<u64> {
        match self {
            Self::Inline(data) => {
                target.write_all(&data).await?;
                Ok(data.len() as u64)
            }
            Self::Local {
                mut file,
                len,
                modified,
            } => {
                let mut buffer = vec![0; 64 * 1024];
                let mut remaining = len;
                while remaining > 0 {
                    let size = remaining.min(buffer.len() as u64) as usize;
                    let read = file.read(&mut buffer[..size]).await?;
                    ensure!(read != 0, "source_changed");
                    target.write_all(&buffer[..read]).await?;
                    remaining -= read as u64;
                }
                let after = file.metadata().await?;
                ensure!(
                    after.len() == len && after.modified()? == modified,
                    "source_changed"
                );
                Ok(len)
            }
        }
    }
}

/// Stream a single already-approved, open regular file without reopening its path.
pub async fn upload_atomic(
    connection: impl AsRef<SftpSession> + Send + 'static,
    target: RemotePath,
    file: fs::File,
    previous: Option<FileAttributes>,
) -> Result<u64> {
    upload(connection, target, Source::local(file).await?, previous).await
}

/// Write an agent upload without ever opening the destination for writing.
/// The worker owns the subsystem so timeout/cancellation can still clean up.
pub async fn write_atomic(
    connection: impl AsRef<SftpSession> + Send + 'static,
    target: RemotePath,
    data: Vec<u8>,
    previous: Option<FileAttributes>,
) -> Result<()> {
    upload(connection, target, Source::Inline(data), previous).await?;
    Ok(())
}

async fn upload(
    connection: impl AsRef<SftpSession> + Send + 'static,
    target: RemotePath,
    source: Source,
    previous: Option<FileAttributes>,
) -> Result<u64> {
    let (mut reply, wait) = oneshot::channel();
    tokio::spawn(async move {
        let result = stage(connection.as_ref(), target, source, previous, &mut reply).await;
        let _ = reply.send(result);
    });
    wait.await.context("SFTP upload stopped")?
}

async fn stage(
    files: &SftpSession,
    target: RemotePath,
    source: Source,
    previous: Option<FileAttributes>,
    reply: &mut oneshot::Sender<Result<u64>>,
) -> Result<u64> {
    let path = remote_staging_path(&target);
    let mut attrs = FileAttributes::empty();
    attrs.permissions = Some(0o600);
    let mut file = files
        .open_with_flags_and_attributes(
            path.clone(),
            OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUDE,
            attrs,
        )
        .await?;
    let result = async {
        let written = source.stream(&mut file).await?;
        file.flush().await?;
        let actual = file.metadata().await?;
        ensure!(actual.size == Some(written), "Incomplete SFTP upload");
        if let Some(old) = &previous {
            let mode = old.permissions.context("Missing target permissions")?;
            ensure!(old.file_type().is_file(), "Not a regular file");
            let mut attrs = FileAttributes::empty();
            if (actual.uid, actual.gid) != (old.uid, old.gid) {
                attrs.uid = Some(old.uid.context("Missing target owner")?);
                attrs.gid = Some(old.gid.context("Missing target group")?);
            }
            attrs.permissions = Some(mode & 0o777);
            file.set_metadata(attrs).await?;
        }
        file.sync_all().await?;
        file.shutdown().await?;
        if let Some(old) = &previous {
            let now = files.symlink_metadata(target.clone()).await?;
            ensure!(
                (now.permissions, now.uid, now.gid, now.size, now.mtime)
                    == (old.permissions, old.uid, old.gid, old.size, old.mtime),
                "Destination changed during upload"
            );
        }
        Ok::<_, anyhow::Error>(written)
    };
    let ready = tokio::select! {
        biased;
        _ = reply.closed() => Err(anyhow::anyhow!("Upload cancelled")),
        result = result => result,
    };
    drop(file);
    // Once rename is sent its outcome may be unknown to a disconnected caller.
    // The visible destination is always a complete file.
    let committed = match ready {
        Err(e) => Err(e),
        Ok(_) if reply.is_closed() => Err(anyhow::anyhow!("Upload cancelled")),
        Ok(n) if previous.is_some() => atomic_replace(files, &path, &target).await.map(|()| n),
        Ok(n) => files
            .rename(path.clone(), target)
            .await
            .map(|()| n)
            .map_err(Into::into),
    };
    if committed.is_err() {
        remove_file_if_present(files, &path)
            .await
            .context("Clean up remote temporary file")?;
    }
    committed
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::{
        os::unix::{fs::PermissionsExt, io::OwnedFd, net::UnixStream},
        process::{Child, Command, Stdio},
        sync::Arc,
    };

    struct Server(Child);
    impl Drop for Server {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    async fn open(deny: &str) -> Result<(Server, Arc<SftpSession>)> {
        let (client, server) = UnixStream::pair()?;
        let mut cmd = Command::new("/usr/libexec/sftp-server");
        if !deny.is_empty() {
            cmd.args(["-P", deny]);
        }
        let child = Server(
            cmd.stdin(Stdio::from(OwnedFd::from(server.try_clone()?)))
                .stdout(Stdio::from(OwnedFd::from(server)))
                .spawn()?,
        );
        client.set_nonblocking(true)?;
        let stream = tokio::net::UnixStream::from_std(client)?;
        Ok((child, Arc::new(SftpSession::new(stream).await?)))
    }

    #[tokio::test]
    async fn changed_local_upload_is_never_published() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let source = dir.path().join("source");
        let destination = dir.path().join("destination");
        fs::write(&destination, b"original").await?;
        let target = RemotePath::from(destination.to_str().unwrap());
        let (_server, client) = open("").await?;
        for changed in [b"short".as_slice(), b"larger than before"] {
            fs::write(&source, b"initial").await?;
            let input = Source::local(fs::File::open(&source).await?).await?;
            fs::write(&source, changed).await?;
            let previous = client.metadata(target.clone()).await?;
            let error = upload(client.clone(), target.clone(), input, Some(previous))
                .await
                .unwrap_err();
            assert_eq!(error.to_string(), "source_changed");
            assert_eq!(fs::read(&destination).await?, b"original");
            assert_eq!(std::fs::read_dir(dir.path())?.count(), 2);
        }
        Ok(())
    }

    #[tokio::test]
    async fn failed_or_cancelled_upload_never_truncates_the_destination() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("target");
        fs::write(&file, b"original").await?;
        fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).await?;
        let target = RemotePath::from(file.to_str().unwrap());
        for deny in [
            "write",
            "fstat",
            "fsetstat",
            "close",
            "posix-rename",
            "cancel",
        ] {
            let (_server, client) = open(if deny == "cancel" { "" } else { deny }).await?;
            let before = client.metadata(target.clone()).await?;
            let result = if deny == "cancel" {
                let (mut reply, wait) = oneshot::channel();
                drop(wait);
                stage(
                    &client,
                    target.clone(),
                    Source::Inline(b"replacement".to_vec()),
                    Some(before),
                    &mut reply,
                )
                .await
                .map(|_| ())
            } else {
                write_atomic(client, target.clone(), vec![42; 128 * 1024], Some(before)).await
            };
            assert!(result.is_err(), "{deny}");
            assert_eq!(fs::read(&file).await?, b"original", "{deny}");
            assert_eq!(std::fs::read_dir(dir.path())?.count(), 1, "{deny}");
        }
        let (_server, client) = open("").await?;
        assert!(
            write_atomic(client.clone(), target.clone(), vec![9], None)
                .await
                .is_err()
        );
        assert_eq!(fs::read(&file).await?, b"original");
        let before = client.metadata(target.clone()).await?;
        write_atomic(client, target, vec![7; 512 * 1024], Some(before)).await?;
        assert_eq!(fs::read(&file).await?, vec![7; 512 * 1024]);
        assert_eq!(
            fs::metadata(&file).await?.permissions().mode() & 0o777,
            0o640
        );
        assert_eq!(std::fs::read_dir(dir.path())?.count(), 1);
        Ok(())
    }
}
