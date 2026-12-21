use anyhow::{Context, Result, ensure};
use std::sync::{Arc, Mutex};
use terust_model::{SshOptions, SshTarget};
use terust_session::{Backend, Event, ExitReason, Session};
use terust_ssh::{ExecEvent, SshClient};
use terust_vault::LoginCredentials;
use zeroize::Zeroizing;

pub(super) fn open(
    client: SshClient,
    target: SshTarget,
    credentials: &LoginCredentials,
    command: String,
    term: &'static str,
) -> Session {
    let (session, backend) = terust_session::channel();
    let password = credentials.password.clone();
    let direct = credentials.jumps.is_empty() && credentials.options.proxy.is_none();
    let utf8 = credentials.options.encoding.as_deref().unwrap_or("UTF-8") == "UTF-8";
    client.executor().clone().spawn(async move {
        let events = backend.events.clone();
        let start = async {
            ensure!(
                direct,
                "Mosh requires a direct UDP route. Choose Connect → with SSH for a proxy or jump host."
            );
            ensure!(utf8, "Select UTF-8 for Mosh or connect with SSH.");
            let program = terust_pty::MoshClient::locate()?;
            let connection = client.connect(target, password, &backend.events).await?;
            let peer = connection.direct_peer().context("Mosh requires a direct SSH connection.")?.ip();
            let (port, key) = bootstrap(&connection, command).await?;
            drop(connection);
            start_client(program, peer, port, key, term, backend).await
        };
        tokio::select! {
            _ = events.closed() => (),
            result = start => if let Err(error)=result {
                let _ = events.send(Event::Finished(ExitReason::Failed(format!("{error:#}")))).await;
            }
        }
    });
    session
}

async fn start_client(
    program: terust_pty::MoshClient,
    peer: std::net::IpAddr,
    port: u16,
    key: Zeroizing<String>,
    term: &'static str,
    backend: Backend,
) -> Result<()> {
    tokio::task::spawn_blocking(move || {
        if backend.events.is_closed() {
            return Ok(());
        }
        program.start(peer, port, &key, term, backend)
    })
    .await?
}

async fn bootstrap(
    connection: &terust_ssh::SshConnection,
    command: String,
) -> Result<(u16, Zeroizing<String>)> {
    let command = if command.trim().is_empty() {
        SshOptions::MOSH_DEFAULT.to_owned()
    } else {
        command
    };
    // The bootstrap output contains a session secret. Never pass it to the
    // terminal, transcript, diagnostics or command line.
    let buffer = Arc::new(Mutex::new(Zeroizing::new(Vec::<u8>::new())));
    let output = buffer.clone();
    let request = connection.exec_with_events(command, move |event| {
        if let ExecEvent::Output {
            stderr: false,
            data,
        } = event
        {
            let mut bytes = output.lock().unwrap();
            ensure!(
                bytes.len() + data.len() <= 16384,
                "Mosh server response too large."
            );
            bytes.extend_from_slice(data);
        }
        Ok(())
    });
    let status = tokio::time::timeout(std::time::Duration::from_secs(15), request)
        .await
        .context("Mosh server did not start in time.")??;
    ensure!(
        status == 0,
        "Could not start mosh-server. Check the remote installation and command."
    );
    parse(&buffer.lock().unwrap())
}

fn parse(bytes: &[u8]) -> Result<(u16, Zeroizing<String>)> {
    let text = std::str::from_utf8(bytes).context("Invalid Mosh response.")?;
    let mut matches = text
        .lines()
        .filter_map(|line| line.strip_prefix("MOSH CONNECT "));
    let mut parts = matches
        .next()
        .context("Missing Mosh connection details.")?
        .split_ascii_whitespace();
    let port = parts
        .next()
        .and_then(|p| p.parse::<u16>().ok())
        .filter(|p| *p != 0)
        .context("Invalid Mosh port.")?;
    let key = parts.next().context("Missing Mosh session key.")?;
    ensure!(
        matches.next().is_none()
            && parts.next().is_none()
            && key.len() == 22
            && key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/')),
        "Invalid Mosh connection details."
    );
    Ok((port, Zeroizing::new(key.to_owned())))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn p2_mosh_bootstrap_never_accepts_extra_arguments() {
        let valid = "MOSH CONNECT 60001 ABCDEFGHIJKLMNOPQRSTUA";
        let (port, key) = parse(format!("banner\r\n{valid}\r\n").as_bytes()).unwrap();
        assert_eq!(port, 60001);
        assert_eq!(key.len(), 22);
        for invalid in [
            format!("{valid} --help"),
            format!("{valid}\n{valid}"),
            valid.replace("60001", "0"),
            valid.replace("60001", "65536"),
            valid.replace("AB", "-$"),
        ] {
            assert!(parse(invalid.as_bytes()).is_err());
        }
    }
}
