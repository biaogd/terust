use super::connect_openssh;
use anyhow::Result;
use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    path::Path,
};
use tempfile::tempdir;
use terust_ssh::sftp::{
    SftpConnection,
    transfer::{ExistingFile, Outcome, Progress, Transfer},
};
use tokio::sync::{oneshot, watch};

fn write(path: &Path, mode: u32, data: &[u8]) -> Result<()> {
    fs::write(path, data)?;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
    Ok(())
}

fn attributes(path: &Path) -> Result<(u32, u32, u32)> {
    let info = fs::metadata(path)?;
    Ok((info.mode() & 0o7777, info.uid(), info.gid()))
}

fn upload(local: &Path, target: &Path) -> Transfer {
    Transfer::Upload {
        local: local.to_owned(),
        remote: target.to_str().unwrap().into(),
    }
}

async fn run(files: &SftpConnection, transfer: Transfer, existing: ExistingFile) -> Outcome {
    let (_cancel, stop) = oneshot::channel();
    let (progress, _) = watch::channel(Progress::default());
    transfer.run(files, existing, stop, progress).await
}

fn complete(outcome: Outcome) {
    assert!(matches!(outcome, Outcome::Completed), "{outcome:?}");
}

#[tokio::test]
async fn sftp_new_files_follow_source_and_server_mask_but_replacements_keep_target() -> Result<()> {
    for mask in [0o022, 0o077] {
        let dir = tempdir()?;
        let config = format!("Subsystem sftp internal-sftp -u {mask:04o}");
        let (_server, ssh) = connect_openssh(dir.path(), &config).await?;
        let files = ssh.open_sftp().await?;
        let local = dir.path().join("source");
        let remote = dir.path().join("target");
        fs::create_dir(&remote)?;
        for mode in [0o644, 0o755, 0o666, 0o600, 0o400, 0o4755] {
            let local = dir.path().join(format!("source-{mode:o}"));
            let target = remote.join("文件");
            write(&local, mode, b"new")?;
            complete(run(&files, upload(&local, &target), ExistingFile::Keep).await);
            assert_eq!(
                attributes(&target)?.0,
                mode & 0o777 & !mask,
                "source {mode:o}, server umask {mask:o}"
            );
            assert_eq!(fs::read(&target)?, b"new");
            fs::remove_file(target)?;
        }
        for (mode, previous) in [
            (0o644, 0o755),
            (0o755, 0o640),
            (0o755, 0o600),
            (0o644, 0o444),
        ] {
            let target = remote.join("existing");
            write(&local, mode, b"new")?;
            write(&target, previous, b"old")?;
            let original = attributes(&target)?;
            complete(run(&files, upload(&local, &target), ExistingFile::Replace).await);
            assert_eq!(attributes(&target)?, original);
            assert_eq!(fs::read(&target)?, b"new");
            fs::remove_file(target)?;
        }
        assert_eq!(fs::read_dir(remote)?.count(), 0);
    }
    Ok(())
}

#[tokio::test]
async fn sftp_staging_is_private_and_a_concurrent_permission_change_aborts_replace() -> Result<()> {
    let dir = tempdir()?;
    let (_server, ssh) =
        connect_openssh(dir.path(), "Subsystem sftp internal-sftp -u 0022").await?;
    let files = ssh.open_sftp().await?;
    let local = dir.path().join("source");
    let remote = dir.path().join("remote");
    fs::create_dir(&remote)?;
    let target = remote.join("existing");
    write(&local, 0o755, &vec![42; 2 * 1024 * 1024])?;
    for cancel in [true, false] {
        write(&target, 0o644, b"original")?;
        let (stop, receiver) = oneshot::channel();
        let (progress, mut updates) = watch::channel(Progress::default());
        let transfer = upload(&local, &target);
        let copy = transfer.run(&files, ExistingFile::Replace, receiver, progress);
        let inspect = async {
            updates.wait_for(|p| p.bytes > 0).await?;
            let stage = fs::read_dir(&remote)?
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .find(|p| p.extension().is_some_and(|ext| ext == "part"))
                .expect("private staging file");
            assert_eq!(attributes(&stage)?.0, 0o600);
            assert_eq!(fs::read(&target)?, b"original");
            if cancel {
                stop.send(()).unwrap();
            } else {
                fs::set_permissions(&target, fs::Permissions::from_mode(0o640))?;
                // Keep the sender alive until the transfer finishes.
                while updates.changed().await.is_ok() {}
            }
            Ok::<_, anyhow::Error>(())
        };
        let (outcome, inspected) = tokio::join!(copy, inspect);
        inspected?;
        if cancel {
            assert!(matches!(outcome, Outcome::Cancelled), "{outcome:?}");
            assert_eq!(attributes(&target)?.0, 0o644);
        } else {
            assert!(matches!(outcome, Outcome::Failed { .. }), "{outcome:?}");
            assert_eq!(attributes(&target)?.0, 0o640);
        }
        assert_eq!(fs::read(&target)?, b"original");
        assert_eq!(fs::read_dir(&remote)?.count(), 1);
    }
    Ok(())
}

#[tokio::test]
async fn sftp_recursive_upload_and_cross_server_copy_resolve_each_file() -> Result<()> {
    let a = tempdir()?;
    let b = tempdir()?;
    let (_server_a, ssh_a) =
        connect_openssh(a.path(), "Subsystem sftp internal-sftp -u 0022").await?;
    let (_server_b, ssh_b) =
        connect_openssh(b.path(), "Subsystem sftp internal-sftp -u 0027").await?;
    let source = ssh_a.open_sftp().await?;
    let destination = ssh_b.open_sftp().await?;
    let local = a.path().join("local");
    let remote = a.path().join("uploaded");
    let target = b.path().join("copied");
    for path in [&local, &remote, &target] {
        fs::create_dir_all(path.join("nested"))?;
    }
    write(&local.join("nested/run"), 0o755, b"script")?;
    write(&local.join("config"), 0o644, b"update")?;
    write(&remote.join("config"), 0o640, b"initial")?;
    write(&target.join("config"), 0o600, b"original")?;
    complete(run(&source, upload(&local, &remote), ExistingFile::Replace).await);
    assert_eq!(attributes(&remote.join("nested/run"))?.0, 0o755);
    assert_eq!(attributes(&remote.join("config"))?.0, 0o640);
    let (_cancel, stop) = oneshot::channel();
    let (progress, _) = watch::channel(Progress::default());
    complete(
        Transfer::run_remote_to_remote(
            &source,
            &destination,
            &remote.to_str().unwrap().into(),
            &target.to_str().unwrap().into(),
            ExistingFile::Replace,
            stop,
            progress,
        )
        .await,
    );
    assert_eq!(attributes(&target.join("nested/run"))?.0, 0o750);
    assert_eq!(attributes(&target.join("config"))?.0, 0o600);
    assert_eq!(fs::read(target.join("config"))?, b"update");
    assert_eq!(fs::read(target.join("nested/run"))?, b"script");
    let duplicate = a.path().join("duplicate");
    let transfer = Transfer::RemoteCopy {
        source: remote.join("nested/run").to_str().unwrap().into(),
        target: duplicate.to_str().unwrap().into(),
    };
    complete(run(&source, transfer.clone(), ExistingFile::Keep).await);
    assert_eq!(attributes(&duplicate)?.0, 0o755);
    write(&duplicate, 0o640, b"old")?;
    complete(run(&source, transfer, ExistingFile::Replace).await);
    assert_eq!(attributes(&duplicate)?.0, 0o640);
    assert_eq!(fs::read(duplicate)?, b"script");
    Ok(())
}

#[tokio::test]
async fn sftp_denied_metadata_change_and_symlink_leave_destination_intact() -> Result<()> {
    let dir = tempdir()?;
    let (_server, ssh) = connect_openssh(
        dir.path(),
        "Subsystem sftp internal-sftp -u 0022 -P fsetstat",
    )
    .await?;
    let files = ssh.open_sftp().await?;
    let local = dir.path().join("local");
    let remote = dir.path().join("remote");
    fs::create_dir(&remote)?;
    let target = remote.join("target");
    let link = remote.join("link");
    write(&local, 0o755, b"new")?;
    write(&target, 0o640, b"old")?;
    symlink(&target, &link)?;
    let original = attributes(&target)?;
    for path in [&target, &link, &remote.join("absent")] {
        let outcome = run(&files, upload(&local, path), ExistingFile::Replace).await;
        assert!(
            matches!(
                outcome,
                Outcome::Failed {
                    remote_partial: None,
                    ..
                }
            ),
            "{outcome:?}"
        );
        assert_eq!(attributes(&target)?, original);
        assert_eq!(fs::read(&target)?, b"old");
        assert_eq!(fs::read_link(&link)?, target);
        assert_eq!(fs::read_dir(&remote)?.count(), 2);
    }
    let source_dir = dir.path().join("folder");
    let folder_link = dir.path().join("remote-link");
    fs::create_dir(&source_dir)?;
    write(&source_dir.join("private"), 0o600, b"private")?;
    symlink(&remote, &folder_link)?;
    let result = run(
        &files,
        upload(&source_dir, &folder_link),
        ExistingFile::Replace,
    )
    .await;
    assert!(matches!(result, Outcome::Failed { .. }), "{result:?}");
    assert!(!remote.join("private").exists());
    Ok(())
}
