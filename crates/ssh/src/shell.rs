use anyhow::{Result, bail};
use russh::{Channel, ChannelMsg, client};
use terust_session::{Backend, Command, Event, ExitReason, INITIAL_SIZE};

pub(super) async fn run(
    channel: Channel<client::Msg>,
    backend: &Backend,
    term: &str,
) -> Result<ExitReason> {
    let (reader, writer) = channel.split();
    let exchange = async {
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
        writer.request_shell(true).await?;
        // A paste may wait for the SSH send window. Continue draining output in
        // parallel so an echoing program can make progress on both windows.
        tokio::select! {
            result = read_output(reader, backend) => result,
            result = write_input(&writer, backend) => result.map(|()| ExitReason::Disconnected),
        }
    };
    let result = tokio::select! {
        biased;
        _ = backend.events.closed() => Ok(ExitReason::Disconnected),
        result = exchange => result,
    };
    let _ = writer.close().await;
    result
}

async fn read_output(mut reader: russh::ChannelReadHalf, backend: &Backend) -> Result<ExitReason> {
    let mut accepted = 0;
    let mut exit = ExitReason::Disconnected;
    while let Some(message) = reader.wait().await {
        match message {
            ChannelMsg::Success => {
                accepted += 1;
                // Both the PTY and shell requests asked for acknowledgement.
                if accepted == 2 {
                    backend.events.send(Event::Connected).await?;
                }
            }
            ChannelMsg::Failure => bail!("The server refused the PTY or interactive shell."),
            ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. } => {
                backend.events.send(Event::Data(data.to_vec())).await?;
            }
            ChannelMsg::ExitStatus { exit_status } => exit = ExitReason::Exited(exit_status),
            ChannelMsg::Close => break,
            _ => {}
        }
    }
    Ok(exit)
}

async fn write_input(
    writer: &russh::ChannelWriteHalf<client::Msg>,
    backend: &Backend,
) -> Result<()> {
    while let Ok(command) = backend.commands.recv().await {
        match command {
            Command::Write(bytes) => writer.data_bytes(bytes).await?,
            Command::Resize { columns, rows } => {
                writer
                    .window_change(columns.into(), rows.into(), 0, 0)
                    .await?;
            }
        }
    }
    Ok(())
}
