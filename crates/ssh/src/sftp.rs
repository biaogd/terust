//! File subsystem channels backed by the same authentication as interactive SSH.
mod directory;
pub mod transfer;

use crate::{SshConnection, SshIdentity};
use anyhow::{Context, Result, bail};
use russh::{Channel, ChannelMsg, client};
use tokio::sync::oneshot;

pub use russh_sftp::client::{RawSftpSession, SftpSession, error::Error as SftpError};
pub use russh_sftp::protocol::OpenFlags;
pub use russh_sftp::protocol::{FileAttributes, FileType, SftpString as RemotePath, StatusCode};

/// Only retry transport failures. A denied login, key change or rejected
/// subsystem must not repeatedly submit saved credentials.
pub fn retryable_connection_error(error: &anyhow::Error) -> bool {
    use std::io::ErrorKind;
    error.chain().any(|cause| {
        cause.is::<tokio::time::error::Elapsed>()
            || matches!(
                cause.downcast_ref::<russh::Error>(),
                Some(
                    russh::Error::Disconnect
                        | russh::Error::HUP
                        | russh::Error::ConnectionTimeout
                        | russh::Error::KeepaliveTimeout
                        | russh::Error::SendError
                )
            )
            || cause
                .downcast_ref::<std::io::Error>()
                .or_else(|| match cause.downcast_ref::<russh::Error>() {
                    Some(russh::Error::IO(e)) => Some(e),
                    _ => None,
                })
                .is_some_and(|e| {
                    matches!(
                        e.kind(),
                        ErrorKind::ConnectionRefused
                            | ErrorKind::ConnectionReset
                            | ErrorKind::ConnectionAborted
                            | ErrorKind::NetworkUnreachable
                            | ErrorKind::HostUnreachable
                            | ErrorKind::NetworkDown
                            | ErrorKind::TimedOut
                            | ErrorKind::UnexpectedEof
                            | ErrorKind::BrokenPipe
                            | ErrorKind::NotConnected
                    )
                })
    })
}

/// A file subsystem and the connection reference that keeps its transport alive.
pub struct SftpConnection<T = SftpSession> {
    session: T,
    connection: SshConnection,
}

impl AsRef<SftpSession> for SftpConnection {
    fn as_ref(&self) -> &SftpSession {
        self.filesystem()
    }
}

impl SshConnection {
    /// Open a file subsystem on a new channel of this authenticated connection.
    pub async fn open_sftp(&self) -> Result<SftpConnection> {
        self.open_sftp_with(|channel| async move {
            SftpSession::new(channel.into_stream())
                .await
                .context("SFTP initialization failed")
        })
        .await
    }

    /// The high-level session buffers the whole directory before yielding an entry.
    pub async fn open_directory_reader(&self) -> Result<SftpConnection<RawSftpSession>> {
        self.open_sftp_with(|channel| async move {
            let session = RawSftpSession::new(channel.into_stream());
            session.init().await.context("SFTP initialization failed")?;
            Ok(session)
        })
        .await
    }
}

impl<T> SftpConnection<T> {
    pub(super) async fn start<Fut: Future<Output = Result<T>>>(
        connection: SshConnection,
        mut channel: Channel<client::Msg>,
        answer: &mut oneshot::Sender<Result<Self>>,
        init: impl FnOnce(Channel<client::Msg>) -> Fut,
    ) -> Result<Self> {
        let start = async {
            channel.request_subsystem(true, "sftp").await?;
            loop {
                match channel.wait().await {
                    Some(ChannelMsg::Success) => return Ok(()),
                    Some(ChannelMsg::Failure) => bail!("The server refused the SFTP subsystem"),
                    Some(ChannelMsg::Close | ChannelMsg::Eof) | None => {
                        bail!("The server closed the SFTP channel before starting the subsystem")
                    }
                    _ => {}
                }
            }
        };
        let started = tokio::select! {
            _ = answer.closed() => Err(anyhow::anyhow!("File connection cancelled")),
            result = start => result,
        };
        if let Err(error) = started {
            let _ = channel.close().await;
            return Err(error);
        }
        let session = tokio::select! {
            _ = answer.closed() => bail!("File connection cancelled"),
            result = init(channel) => result?,
        };
        Ok(Self {
            session,
            connection,
        })
    }

    pub fn filesystem(&self) -> &T {
        &self.session
    }

    pub fn identity(&self) -> &SshIdentity {
        self.connection.identity()
    }

    pub fn is_closed(&self) -> bool {
        self.connection.is_closed()
    }
}

impl SftpConnection {
    /// End the file subsystem, releasing its reference to the SSH connection.
    pub async fn close(self) -> Result<()> {
        self.session.close().await.context("Could not close SFTP")
    }
}
