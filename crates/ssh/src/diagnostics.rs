//! Add context where the failure occurs, keeping transport errors downcastable
//! for the SFTP retry policy. Only the first TCP peer is resolved locally.
use anyhow::{Context, Error, Result, ensure};
use russh::{Disconnect, Error as SshError};
use std::{io::ErrorKind, time::Duration};
use terust_model::Endpoint;
use tokio::{
    net::{TcpStream, lookup_host},
    time::{Instant, timeout_at},
};

pub(super) async fn connect(
    endpoint: &Endpoint,
    proxy: bool,
    limit: Duration,
) -> Result<TcpStream> {
    let peer = if proxy { "proxy" } else { "SSH server" };
    let seconds = limit.as_secs();
    // DNS and all address attempts share the original connection budget.
    let deadline = Instant::now() + limit;
    let lookup = lookup_host((endpoint.address.as_str(), endpoint.port));
    let addresses = timeout_at(deadline, lookup)
        .await
        .with_context(|| format!(
            "DNS lookup for {peer} {endpoint} timed out after {seconds}s.\nCheck DNS and VPN settings"
        ))?
        .with_context(|| format!(
            "Could not resolve {peer} {endpoint}.\nCheck the host name, DNS and VPN settings"
        ))?
        .collect::<Vec<_>>();
    ensure!(
        !addresses.is_empty(),
        "DNS returned no addresses for {peer} {endpoint}.\nCheck the host name and DNS settings."
    );
    timeout_at(deadline, TcpStream::connect(addresses.as_slice()))
        .await
        .with_context(|| format!(
            "Connection timed out after {seconds}s reaching {peer} {endpoint}.\nCheck the network route, VPN and firewall rules"
        ))?
        .map_err(|error| {
            let hint = match error.kind() {
                ErrorKind::ConnectionRefused => {
                    "TCP connection refused. Check the port and whether the service is listening."
                }
                ErrorKind::NetworkUnreachable | ErrorKind::HostUnreachable | ErrorKind::NetworkDown => {
                    "No network route. Check the address, network and VPN."
                }
                ErrorKind::TimedOut => {
                    "TCP connection timed out. Check the network route and firewall rules."
                }
                _ => "TCP connection failed. Check network access and the port.",
            };
            Error::new(error).context(format!(
                "Could not reach {peer} {endpoint}.\n{hint}\nSystem error"
            ))
        })
}

fn server_reason(reason: &Disconnect) -> String {
    let hint = match reason {
        Disconnect::TooManyConnections => {
            "Wait before retrying and check the server's connection limit."
        }
        Disconnect::HostNotAllowedToConnect => "Check the server's source IP access rules.",
        Disconnect::IllegalUserName | Disconnect::NoMoreAuthMethodsAvailable => {
            "Check the username and the authentication methods allowed for this account."
        }
        Disconnect::ProtocolVersionNotSupported | Disconnect::KeyExchangeFailed => {
            "Check the server's SSH version and supported algorithms."
        }
        _ => "Check the SSH server logs for the disconnect reason.",
    };
    format!("Server sent SSH disconnect ({reason:?}).\n{hint}")
}

pub(super) fn handshake(error: Error, reason: Option<&Disconnect>, elapsed: Duration) -> Error {
    if let Some(reason) = reason {
        return error.context(format!(
            "SSH handshake failed. {}\nDetail",
            server_reason(reason)
        ));
    }
    let hint = match error.downcast_ref::<SshError>() {
        Some(SshError::Disconnect | SshError::HUP) => {
            return error.context(format!(
                "TCP connected. SSH handshake interrupted after {} ms.\nThe connection closed before login.\nCheck that the port serves SSH and review server logs and access rules.\nDetail",
                elapsed.as_millis()
            ));
        }
        Some(SshError::IO(_)) => {
            "Network error during the SSH handshake.\nCheck the SSH port, network path and server logs."
        }
        Some(SshError::Version) => {
            "Invalid SSH greeting. Check the SSH port and proxy configuration."
        }
        Some(SshError::NoCommonAlgo { .. } | SshError::Kex | SshError::KexInit) => {
            "SSH negotiation failed. Check the algorithms supported by the server."
        }
        Some(
            SshError::ConnectionTimeout | SshError::KeepaliveTimeout | SshError::InactivityTimeout,
        ) => "SSH handshake timed out. Check the SSH service and network path.",
        Some(_) => "SSH handshake failed. Check the server logs.",
        // Trust decisions and local vault failures already explain what happened.
        None => return error,
    };
    error.context(format!("TCP connected. {hint}\nDetail"))
}

pub(super) fn authentication(error: Error, reason: Option<&Disconnect>) -> Error {
    if let Some(reason) = reason {
        return error.context(format!(
            "SSH authentication interrupted. {}\nDetail",
            server_reason(reason)
        ));
    }
    if matches!(
        error.downcast_ref::<SshError>(),
        Some(
            SshError::Disconnect
                | SshError::HUP
                | SshError::SendError
                | SshError::RecvError
                | SshError::IO(_)
        )
    ) {
        return error.context("Connection interrupted during SSH authentication.\nCheck the account's login policy and SSH server logs.\nDetail");
    }
    error
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disconnects_retain_stage_and_retry_classification() {
        let error = handshake(SshError::Disconnect.into(), None, Duration::from_millis(53));
        assert!(
            error
                .to_string()
                .contains("handshake interrupted after 53 ms")
        );
        assert!(crate::sftp::retryable_connection_error(&error));
        let reason = Disconnect::TooManyConnections;
        let error = authentication(SshError::Disconnect.into(), Some(&reason));
        assert!(error.to_string().contains("authentication"));
        assert!(error.to_string().contains("connection limit"));
        assert!(crate::sftp::retryable_connection_error(&error));
    }

    #[test]
    fn trust_and_auth_cancellation_keep_their_original_messages() {
        let error = handshake(anyhow::anyhow!("Host key rejected"), None, Duration::ZERO);
        assert_eq!(error.to_string(), "Host key rejected");
        let error = authentication(anyhow::anyhow!("Authentication cancelled"), None);
        assert_eq!(error.to_string(), "Authentication cancelled");
    }
}
