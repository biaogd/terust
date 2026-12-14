//! Login shell backed by the platform PTY. Blocking reads and writes run off the UI thread.
pub mod serial;
use anyhow::{Context, Result};
use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use std::{
    io::{Read, Write},
    thread,
};
use terust_session::{Backend, Command, Event, ExitReason, INITIAL_SIZE, Session};
fn pty_size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        cols,
        rows,
        pixel_width: 0,
        pixel_height: 0,
    }
}

pub fn open() -> Result<Session> {
    open_with_term("xterm-256color")
}

pub fn open_with_term(term: &str) -> Result<Session> {
    let (
        session,
        Backend {
            commands: rx,
            events,
        },
    ) = terust_session::channel();
    let pair = native_pty_system().openpty(pty_size(INITIAL_SIZE.0, INITIAL_SIZE.1))?;
    let mut cmd = CommandBuilder::new_default_prog();
    cmd.env("TERM", term);
    cmd.env("COLORTERM", "truecolor");
    if let Some(home) = std::env::home_dir() {
        cmd.cwd(home);
    }
    let mut reader = pair.master.try_clone_reader()?;
    let mut writer = pair.master.take_writer()?;
    let mut child = pair
        .slave
        .spawn_command(cmd)
        .context("Starting the login shell")?;
    drop(pair.slave);
    let finish = events.clone();
    let end_input = rx.clone();
    // ConPTY can keep the output pipe open until its master is dropped. Wake
    // the writer on process exit so EOF and the exit status cannot deadlock.
    #[cfg(windows)]
    let mut killer = child.clone_killer();
    #[cfg(windows)]
    let waiter = {
        let input = rx.clone();
        thread::spawn(move || {
            let status = child.wait();
            input.close();
            status
        })
    };
    thread::spawn(move || {
        while let Ok(input) = rx.recv_blocking() {
            let result = match input {
                Command::Write(bytes) => writer
                    .write_all(&bytes)
                    .and_then(|_| writer.flush())
                    .map_err(Into::into),
                Command::Resize {
                    columns: cols,
                    rows,
                } => pair.master.resize(pty_size(cols, rows)),
            };
            if result.is_err() {
                break;
            }
        }
        #[cfg(windows)]
        let _ = killer.kill();
        #[cfg(unix)]
        {
            if matches!(child.try_wait(), Ok(None)) {
                let _ = child.kill();
            }
            let status = child
                .wait()
                .map(|s| ExitReason::Exited(s.exit_code()))
                .unwrap_or_else(|e| ExitReason::Failed(e.to_string()));
            let _ = finish.send_blocking(Event::Finished(status));
        }
    });
    thread::spawn(move || {
        let mut buf = [0; 16384];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if events
                        .send_blocking(Event::Data(buf[..n].to_vec()))
                        .is_err()
                    {
                        break;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        end_input.close();
        #[cfg(windows)]
        {
            let status = match waiter.join() {
                Ok(Ok(s)) => ExitReason::Exited(s.exit_code()),
                Ok(Err(e)) => ExitReason::Failed(e.to_string()),
                Err(_) => ExitReason::Failed("Shell wait failed".into()),
            };
            let _ = finish.send_blocking(Event::Finished(status));
        }
    });
    Ok(session)
}
