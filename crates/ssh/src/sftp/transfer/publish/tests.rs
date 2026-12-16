use super::*;
use russh_sftp::{
    protocol::{Attrs, Handle, SftpHandle, Status},
    server::{self, Handler},
};

// Vary UID and GID independently of the local test account. Some servers
// acknowledge FSETSTAT even when their policy ignores ownership changes.
struct OwnershipServer {
    applied: FileAttributes,
    ignore_owner: bool,
}

impl Handler for OwnershipServer {
    type Error = StatusCode;

    fn unimplemented(&self) -> StatusCode {
        StatusCode::OpUnsupported
    }

    async fn open(
        &mut self,
        id: u32,
        _: RemotePath,
        _: OpenFlags,
        _: FileAttributes,
    ) -> Result<Handle, StatusCode> {
        Ok(Handle {
            id,
            handle: "stage".into(),
        })
    }

    async fn fstat(&mut self, id: u32, _: SftpHandle) -> Result<Attrs, StatusCode> {
        Ok(Attrs {
            id,
            attrs: self.applied.clone(),
        })
    }

    async fn fsetstat(
        &mut self,
        _: u32,
        _: SftpHandle,
        attrs: FileAttributes,
    ) -> Result<Status, StatusCode> {
        self.applied.permissions = attrs.permissions;
        if !self.ignore_owner {
            self.applied.uid = attrs.uid;
            self.applied.gid = attrs.gid;
        }
        Err(StatusCode::Ok)
    }

    async fn close(&mut self, _: u32, _: SftpHandle) -> Result<Status, StatusCode> {
        Err(StatusCode::Ok)
    }
}

#[tokio::test]
async fn restore_both_ids_and_check_the_server_applied_them() -> Result<()> {
    let initial = FileAttributes {
        permissions: Some(0o100600),
        uid: Some(41),
        gid: Some(42),
        ..Default::default()
    };
    let old = FileAttributes {
        uid: Some(51),
        gid: Some(52),
        ..initial.clone()
    };
    for ignore_owner in [true, false] {
        let (client, stream) = tokio::io::duplex(16384);
        server::run(
            stream,
            OwnershipServer {
                applied: initial.clone(),
                ignore_owner,
            },
        )
        .await;
        let files = SftpSession::new(client).await?;
        let mut stage = files.create("/stage").await?;
        let result = apply_attributes(&stage, &initial, 0o600, Some(&old)).await;
        if ignore_owner {
            assert!(result.unwrap_err().to_string().contains("owner and group"));
        } else {
            result?;
            let attrs = stage.metadata().await?;
            assert_eq!((attrs.uid, attrs.gid), (old.uid, old.gid));
        }
        stage.shutdown().await?;
    }
    Ok(())
}
