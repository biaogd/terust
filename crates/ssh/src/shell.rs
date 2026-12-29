use anyhow::{Context, Result};
use russh::{Channel, ChannelMsg, client};
use std::path::PathBuf;
use terust_session::codec::{Charset, Decoder};
use terust_session::{Backend, Command, Event, ExitReason, INITIAL_SIZE};
use tokio::sync::watch;

#[derive(Clone, Default)]
pub(super) struct Options {
    pub command: Option<String>,
    pub encoding: Option<String>,
    pub environment: Vec<(String, String)>,
    pub agent_forwarding: bool,
}

pub(super) async fn run(
    channel: Channel<client::Msg>,
    backend: &Backend,
    term: &str,
    options: Options,
    agent: &watch::Sender<Option<PathBuf>>,
) -> Result<ExitReason> {
    let (mut reader, writer) = channel.split();
    let forwarding = options.agent_forwarding;
    let exchange = async {
        let encoding = Charset::new(options.encoding.as_deref().unwrap_or("UTF-8"))?;
        let path = if options.agent_forwarding {
            let path = std::env::var_os("SSH_AUTH_SOCK")
                .filter(|s| !s.is_empty())
                .map(PathBuf::from);
            #[cfg(windows)]
            let path = path.or_else(|| Some(PathBuf::from(r"\\.\pipe\openssh-ssh-agent")));
            Some(path.context("Agent forwarding requires SSH_AUTH_SOCK. Start an SSH agent or disable forwarding.")?)
        } else {
            None
        };
        writer
            .request_pty(
                true,
                term,
                INITIAL_SIZE.0.into(),
                INITIAL_SIZE.1.into(),
                0,
                0,
                &[],
            )
            .await?;
        for (name, value) in options.environment {
            // OpenSSH may silently ignore names outside AcceptEnv.
            writer.set_env(false, name, value).await?;
        }
        if path.is_some() {
            writer.agent_forward(true).await?;
        }
        let command = options.command.is_some();
        if let Some(command) = options.command {
            // Never dispatch the command if the server denied the PTY.
            if !matches!(reader.wait().await, Some(ChannelMsg::Success)) {
                return Ok(ExitReason::Failed("The server refused the PTY.".into()));
            }
            writer.exec(true, command).await?;
        } else {
            writer.request_shell(true).await?;
        }
        // A paste may wait for the SSH send window. Continue draining output in
        // parallel so an echoing program can make progress on both windows.
        tokio::select! {
            result = read_output(reader, backend, path, agent, encoding.decoder(), command) => result,
            result = write_input(&writer, backend,&encoding) => result.map(|()| ExitReason::Disconnected),
        }
    };
    let result = tokio::select! {
        biased;
        _ = backend.events.closed() => Ok(ExitReason::Disconnected),
        result = exchange => result,
    };
    if forwarding {
        let _ = agent.send(None);
    }
    let _ = writer.close().await;
    result
}

async fn read_output(
    mut reader: russh::ChannelReadHalf,
    backend: &Backend,
    mut path: Option<PathBuf>,
    agent: &watch::Sender<Option<PathBuf>>,
    mut decoder: Decoder,
    command: bool,
) -> Result<ExitReason> {
    let expected = if path.is_some() { 3 } else { 2 };
    let mut accepted = usize::from(command);
    let mut exit = ExitReason::Disconnected;
    while let Some(message) = reader.wait().await {
        match message {
            ChannelMsg::Success => {
                accepted += 1;
                if accepted == 2 && path.is_some() {
                    agent.send(path.take())?;
                }
                if accepted == expected {
                    backend.events.send(Event::Connected).await?;
                }
            }
            ChannelMsg::Failure => {
                let reason = match accepted {
                    _ if command => "The server refused the terminal command.",
                    0 => "The server refused the PTY. Check the account's terminal permissions.",
                    1 if path.is_some() => "The server refused SSH agent forwarding.",
                    _ => {
                        "The server refused the interactive shell. Check the account's login shell."
                    }
                };
                return Ok(ExitReason::Failed(reason.into()));
            }
            ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. } => {
                let output = decoder.decode(&data, false)?;
                if !output.is_empty() {
                    backend.events.send(Event::Data(output)).await?;
                }
            }
            ChannelMsg::ExitStatus { exit_status } => exit = ExitReason::Exited(exit_status),
            ChannelMsg::Close => break,
            _ => {}
        }
    }
    let tail = decoder.decode(&[], true)?;
    if !tail.is_empty() {
        backend.events.send(Event::Data(tail)).await?;
    }
    if accepted < expected && matches!(exit, ExitReason::Disconnected) {
        return Ok(ExitReason::Failed(
            "SSH login succeeded, but the channel closed before the shell started.\nCheck terminal permissions and the account's login shell.".into(),
        ));
    }
    Ok(exit)
}

async fn write_input(
    writer: &russh::ChannelWriteHalf<client::Msg>,
    backend: &Backend,
    encoding: &Charset,
) -> Result<()> {
    while let Ok(command) = backend.commands.recv().await {
        match command {
            Command::Write(bytes) => writer.data_bytes(encoding.encode(bytes)?).await?,
            Command::Resize { columns, rows } => {
                writer
                    .window_change(columns.into(), rows.into(), 0, 0)
                    .await?;
            }
        }
    }
    Ok(())
}
