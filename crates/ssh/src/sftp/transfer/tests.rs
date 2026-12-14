use super::*;
use russh_sftp::{
    protocol::{Data, Handle, SftpHandle, Status},
    server::{self, Handler},
};

#[test]
fn local_filename_preserves_bytes_and_rejects_ambiguous_windows_targets() {
    for name in [b"".as_slice(), b".", b"..", b"sub/file", b"/tmp", b"a\0b"] {
        assert!(local_name(name).is_err());
    }
    for name in [
        r"..\file",
        r"C:\file",
        r"\\server\file",
        "CON",
        "nul.txt",
        "lpt1.log",
        "aux .log",
        "COM²",
        "test.",
        "test ",
        "a:b",
        "file*",
        "a\nb",
    ] {
        assert!(windows_name(name.as_bytes()).is_err(), "{name:?}");
    }
    assert!(windows_name(b"\xff").is_err());
    assert_eq!(windows_name("测试.txt".as_bytes()).unwrap(), "测试.txt");
    #[cfg(unix)]
    assert_eq!(local_name(b"\xff").unwrap().as_encoded_bytes(), b"\xff");
}

#[tokio::test]
async fn directory_download_refuses_to_follow_local_links() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let outside = temp.path().join("outside");
    let destination = temp.path().join("download");
    prepare_download_dir(&outside).await?;
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, &destination)?;
    #[cfg(windows)]
    {
        let status = std::process::Command::new("cmd.exe")
            .current_dir(temp.path())
            .args(["/d", "/c", "mklink", "/J", "download", "outside"])
            .status()?;
        assert!(status.success());
    }
    assert!(prepare_download_dir(&destination).await.is_err());
    assert!(std::fs::read_dir(outside)?.next().is_none());
    Ok(())
}

// Exercise the actual wire codec and local publication without requiring an
// installed OpenSSH daemon or a particular Windows account configuration.
struct Fixture;
const CONTENT: &[u8] = b"complete fixture";

impl Handler for Fixture {
    type Error = StatusCode;
    fn unimplemented(&self) -> StatusCode {
        StatusCode::OpUnsupported
    }

    async fn open(
        &mut self,
        id: u32,
        filename: RemotePath,
        _: OpenFlags,
        _: FileAttributes,
    ) -> Result<Handle, StatusCode> {
        assert_eq!(filename.as_bytes(), b"/srv/fixture");
        Ok(Handle {
            id,
            handle: "file".into(),
        })
    }

    async fn read(
        &mut self,
        id: u32,
        _: SftpHandle,
        offset: u64,
        len: u32,
    ) -> Result<Data, StatusCode> {
        let offset = offset as usize;
        if offset >= CONTENT.len() {
            return Err(StatusCode::Eof);
        }
        let end = (offset + len as usize).min(CONTENT.len());
        Ok(Data {
            id,
            data: CONTENT[offset..end].to_vec(),
        })
    }

    async fn close(&mut self, _: u32, _: SftpHandle) -> Result<Status, StatusCode> {
        Err(StatusCode::Ok)
    }
}

#[tokio::test]
async fn sftp_download_preserves_existing_file_until_replace() -> Result<()> {
    let (client, server) = tokio::io::duplex(16384);
    server::run(server, Fixture).await;
    let files = SftpSession::new(client).await?;
    let dir = tempfile::tempdir()?;
    let destination = dir.path().join(local_name("数据 测试.txt".as_bytes())?);
    fs::write(&destination, b"original").await?;
    for mode in [ExistingFile::Keep, ExistingFile::Replace] {
        let (_cancel, mut rx) = oneshot::channel();
        let (progress, _) = watch::channel(Progress::default());
        let result = download_file(
            &files,
            &RemotePath::from("/srv/fixture"),
            &destination,
            Some(CONTENT.len() as u64),
            mode,
            &mut rx,
            &progress,
        )
        .await;
        if mode == ExistingFile::Keep {
            assert!(result.is_err());
            assert_eq!(fs::read(&destination).await?, b"original");
        } else {
            assert!(matches!(result?, Outcome::Completed));
            assert_eq!(fs::read(&destination).await?, CONTENT);
        }
        assert_eq!(std::fs::read_dir(dir.path())?.count(), 1);
    }
    Ok(())
}
