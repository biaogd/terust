use super::*;
use std::{
    io::Write,
    os::unix::fs::{PermissionsExt, symlink},
    path::PathBuf,
};
use terust_ssh::sftp::{
    SftpConnection,
    transfer::{ExistingFile, JobState, Transfer, TransferJob, TransferQueue},
};
use tokio::time::timeout;

async fn paused(
    queue: &TransferQueue,
    connection: Arc<SftpConnection>,
    transfer: Transfer,
    existing: ExistingFile,
) -> Result<TransferJob> {
    let job = queue.enqueue_resumable(connection, transfer, existing)?;
    timeout(Duration::from_secs(8), async {
        job.progress()
            .clone()
            .wait_for(|progress| progress.bytes >= 256 * 1024)
            .await
            .with_context(|| format!("Before pause: {:?}", job.state().borrow()))?;
        job.pause();
        let state = job
            .state()
            .clone()
            .wait_for(|s| matches!(s, JobState::Paused) || s.finished())
            .await?
            .clone();
        ensure!(matches!(state, JobState::Paused), "{state:?}");
        Ok::<_, anyhow::Error>(())
    })
    .await??;
    Ok(job)
}

fn partial(dir: &Path) -> Result<PathBuf> {
    fs::read_dir(dir)?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|ext| ext == "part"))
        .context("Missing checkpoint")
}

async fn finished(job: &TransferJob) -> Result<JobState> {
    let mut states = job.state().clone();
    let state = timeout(Duration::from_secs(10), states.wait_for(JobState::finished))
        .await??
        .clone();
    Ok(state)
}

fn transfer(upload: bool, source: &Path, target: &Path) -> Transfer {
    if upload {
        Transfer::Upload {
            local: source.into(),
            remote: target.to_str().unwrap().into(),
        }
    } else {
        Transfer::Download {
            remote: source.to_str().unwrap().into(),
            local: target.into(),
        }
    }
}

#[tokio::test]
async fn pause_yields_queue_resume_twice_and_cancel() -> Result<()> {
    let root = tempdir()?;
    let (_server, ssh) =
        connect_openssh(root.path(), "Subsystem sftp internal-sftp -u 0022").await?;
    let client = Arc::new(ssh.open_sftp().await?);
    let dir = root.path().join("files");
    fs::create_dir(&dir)?;
    let source = dir.join("source");
    let target = dir.join("target");
    let data: Vec<u8> = (0..8 * 1024 * 1024 + 43).map(|n| (n % 253) as u8).collect();
    fs::write(&source, &data)?;
    fs::set_permissions(&source, fs::Permissions::from_mode(0o775))?;
    let queue = TransferQueue::new(&tokio::runtime::Handle::current());
    for upload in [true, false] {
        let request = transfer(upload, &source, &target);
        let job = paused(&queue, client.clone(), request.clone(), ExistingFile::Keep).await?;
        let path = partial(&dir)?;
        let size = fs::metadata(&path)?.len();
        assert_eq!(size, job.progress().borrow().bytes);
        assert!(!target.exists());
        let other = root.path().join("other");
        let independent =
            queue.enqueue_local(source.clone(), other.clone(), ExistingFile::Replace)?;
        assert!(matches!(finished(&independent).await?, JobState::Completed));
        assert_eq!(fs::metadata(&path)?.len(), size);
        job.resume(client.clone())?;
        timeout(
            Duration::from_secs(6),
            job.progress().clone().wait_for(|p| p.bytes > size + 65536),
        )
        .await?
        .with_context(|| {
            format!(
                "First resume (upload={upload}, offset={size}): {:?}",
                job.state().borrow()
            )
        })?;
        job.pause();
        timeout(
            Duration::from_secs(6),
            job.state()
                .clone()
                .wait_for(|s| matches!(s, JobState::Paused)),
        )
        .await?
        .with_context(|| format!("Second pause (upload={upload}): {:?}", job.state().borrow()))?;
        assert!(fs::metadata(&path)?.len() > size);
        job.resume(client.clone())?;
        let result = finished(&job).await?;
        ensure!(matches!(result, JobState::Completed), "{result:?}");
        assert_eq!(fs::read(&target)?, data);
        if upload {
            assert_eq!(fs::metadata(&target)?.permissions().mode() & 0o777, 0o755);
        }
        assert!(!path.exists());
        fs::write(&target, b"keep me")?;
        let mut job = paused(&queue, client.clone(), request, ExistingFile::Replace).await?;
        let path = partial(&dir)?;
        job.cancel();
        assert!(matches!(finished(&job).await?, JobState::Cancelled));
        assert!(!path.exists());
        assert_eq!(fs::read(&target)?, b"keep me");
        fs::remove_file(&target)?;
    }
    Ok(())
}

#[tokio::test]
async fn never_publish_changed_files_or_follow_a_substituted_link() -> Result<()> {
    let root = tempdir()?;
    let (_server, ssh) = connect_openssh(root.path(), "Subsystem sftp internal-sftp").await?;
    let client = Arc::new(ssh.open_sftp().await?);
    let queue = TransferQueue::new(&tokio::runtime::Handle::current());
    let data = vec![0x55; 5 * 1024 * 1024];
    for upload in [true, false] {
        for change in ["source", "target", "partial", "link", "oversize", "missing"] {
            let dir = tempdir()?;
            let source = dir.path().join("source");
            let target = dir.path().join("target");
            fs::write(&source, &data)?;
            fs::write(&target, b"existing")?;
            let job = paused(
                &queue,
                client.clone(),
                transfer(upload, &source, &target),
                ExistingFile::Replace,
            )
            .await?;
            let part = partial(dir.path())?;
            match change {
                "source" => fs::write(&source, b"shorter")?,
                "target" => fs::write(&target, b"edited by another process")?,
                "partial" => fs::OpenOptions::new()
                    .write(true)
                    .open(&part)?
                    .write_all(b"bad")?,
                "link" => {
                    fs::remove_file(&part)?;
                    symlink(&target, &part)?;
                }
                "oversize" => fs::OpenOptions::new()
                    .write(true)
                    .open(&part)?
                    .set_len(data.len() as u64 + 1)?,
                "missing" => fs::remove_file(&part)?,
                _ => unreachable!(),
            }
            job.resume(client.clone())?;
            let result = finished(&job).await?;
            ensure!(
                matches!(result, JobState::Failed { .. }),
                "{change}: {result:?}"
            );
            assert!(!part.exists());
            let expected: &[u8] = if change == "target" {
                b"edited by another process"
            } else {
                b"existing"
            };
            assert_eq!(fs::read(&target)?, expected);
        }
    }
    Ok(())
}

#[tokio::test]
async fn refuse_a_different_endpoint_even_with_the_same_server_key() -> Result<()> {
    let data = tempdir()?;
    let (_server, connection) =
        connect_openssh(data.path(), "Subsystem sftp internal-sftp").await?;
    let port = connection.identity().endpoint.port;
    let relay = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let proxy = relay.local_addr()?.port();
    let task = tokio::spawn(async move {
        let (mut a, _) = relay.accept().await?;
        let mut b = tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await?;
        tokio::io::copy_bidirectional(&mut a, &mut b).await
    });
    let other =
        connect_openssh_port(&data.path().join("identity"), proxy, std::env::var("USER")?).await?;
    assert_eq!(
        other.identity().fingerprint,
        connection.identity().fingerprint
    );
    let source = data.path().join("source");
    let target = data.path().join("target");
    fs::write(&source, vec![0; 4 * 1024 * 1024])?;
    let queue = TransferQueue::new(&tokio::runtime::Handle::current());
    let job = paused(
        &queue,
        Arc::new(connection.open_sftp().await?),
        transfer(true, &source, &target),
        ExistingFile::Keep,
    )
    .await?;
    job.resume(Arc::new(other.open_sftp().await?))?;
    assert!(matches!(finished(&job).await?, JobState::Failed { .. }));
    assert!(!target.exists());
    assert!(partial(data.path()).is_err());
    task.abort();
    Ok(())
}
