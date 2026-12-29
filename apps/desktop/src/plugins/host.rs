//! Dispatch per-window requests. Only the foreground pump enters the guest.
//! Jobs may finish out of order or be dropped while output is in flight.
use super::{Access, Input, manager::Catalog};
use anyhow::{Context as _, Result, ensure};
use async_channel::{Receiver, Sender};
use gpui::{AsyncWindowContext, ClipboardItem, PromptLevel, Task, Timer};
use gpui_component::Theme;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use terust_plugin_sdk::host::{Id, Op, Reply, Request};
use terust_ssh::{ExecEvent, ShellLease};

const MAX_BYTES: usize = 256 * 1024;
type Delivery = (u64, Input);

struct Job {
    ticket: u64,
    dialog: bool,
    _task: Task<()>,
}
pub(super) struct Host {
    access: Access,
    tx: Sender<Delivery>,
    rx: Receiver<Delivery>,
    jobs: HashMap<Id, Job>,
    ticket: u64,
}
impl Host {
    pub fn new(access: Access) -> Self {
        let (tx, rx) = async_channel::bounded(64);
        Self {
            access,
            tx,
            rx,
            jobs: HashMap::new(),
            ticket: 0,
        }
    }
    pub async fn next(&mut self) -> Input {
        loop {
            let (ticket, input) = self.rx.recv().await.expect("Host retains sender");
            let id = match &input {
                Input::Chunk { id, .. } | Input::Reply(id, _) => *id,
                _ => unreachable!(),
            };
            let Some(job) = self.jobs.get(&id) else {
                continue;
            };
            if job.ticket != ticket {
                continue;
            }
            if matches!(input, Input::Reply(..)) {
                self.jobs.remove(&id);
            }
            return input;
        }
    }
    pub fn disconnect(&mut self) {
        self.jobs.clear();
    }
    pub fn submit(
        &mut self,
        request: Request,
        pressed: bool,
        cx: &AsyncWindowContext,
    ) -> Result<()> {
        let Request { id, op } = request;
        if op == Op::Cancel {
            self.jobs.remove(&id);
            return Ok(());
        }
        ensure!(!self.jobs.contains_key(&id), "Duplicate request id {id}");
        ensure!(self.jobs.len() < 16, "Too many pending requests");
        let access = self.access.clone();
        let dialog = matches!(op, Op::Notify(_) | Op::Confirm(_));
        let busy = dialog && self.jobs.values().any(|job| job.dialog);
        self.ticket += 1;
        let ticket = self.ticket;
        let tx = self.tx.clone();
        let task = cx.spawn(async move |cx| {
            let run = async {
                access.check()?;
                ensure!(
                    access.plugin.info.allows(&op),
                    "Permission denied: {}",
                    op.permission().unwrap_or("")
                );
                ensure!(!busy, "A confirmation is already pending");
                match op {
                    Op::OpenTerminal(_) => {
                        anyhow::bail!("Upgrade this plugin to use the ABI 8 Terminal component.")
                    }
                    Op::CanRepeat(command) => Ok(Reply::Confirmed(
                        access.plugin.info.review(&command, false).is_ok(),
                    )),
                    Op::Exec { command, stream } => {
                        access.plugin.info.review(&command, pressed)?;
                        let channel = stream.then(|| (tx.clone(), ticket, id));
                        execute(&access.lease, access.revoked.clone(), command, channel).await
                    }
                    Op::After(ms) => {
                        ensure!((25..=86400000).contains(&ms), "Timer outside 25 ms to 24 h");
                        Timer::after(Duration::from_millis(ms.into())).await;
                        Ok(Reply::Done)
                    }
                    Op::Session => {
                        let ssh = access.lease.connection().context("SSH session closed")?;
                        let identity = ssh.identity();
                        Ok(Reply::Session {
                            username: identity.username.clone(),
                            endpoint: identity.endpoint.to_string(),
                        })
                    }
                    Op::Theme => Ok(Reply::Theme {
                        dark: cx.update(|_, cx| Theme::global(cx).is_dark())?,
                    }),
                    Op::Get(_) | Op::Put(..) | Op::Delete(_) => cx.update(|_, cx| {
                        cx.global_mut::<Catalog>()
                            .registry
                            .storage(&access.plugin, &op)
                    })?,
                    Op::ClipboardRead => {
                        ensure!(pressed, "Clipboard read requires a click");
                        let text =
                            cx.update(|_, cx| cx.read_from_clipboard().and_then(|i| i.text()))?;
                        ensure!(
                            text.as_ref().is_none_or(|s| s.len() <= MAX_BYTES),
                            "Clipboard text too large"
                        );
                        Ok(Reply::Value(text))
                    }
                    Op::ClipboardWrite(text) => {
                        ensure!(
                            pressed && text.len() <= MAX_BYTES,
                            "Clipboard write requires a click and at most 256 KiB"
                        );
                        cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string(text)))?;
                        Ok(Reply::Done)
                    }
                    Op::Notify(ref text) | Op::Confirm(ref text) => {
                        ensure!(
                            pressed && text.len() <= 1024,
                            "Dialog requires a click and at most 1024 bytes"
                        );
                        let confirm = matches!(op, Op::Confirm(_));
                        let buttons: &[&str] = if confirm { &["Cancel", "OK"] } else { &["OK"] };
                        let answer = cx.update(|w, cx| {
                            w.prompt(
                                PromptLevel::Info,
                                &format!("Plugin · {}", access.plugin.info.id),
                                Some(text),
                                buttons,
                                cx,
                            )
                        })?;
                        let result = answer.await;
                        Ok(if confirm {
                            Reply::Confirmed(result == Ok(1))
                        } else {
                            Reply::Done
                        })
                    }
                    Op::Log(text) => {
                        ensure!(text.len() <= 1024, "Log entry too long");
                        eprintln!("[plugin {}] {text:?}", access.plugin.info.id);
                        Ok(Reply::Done)
                    }
                    Op::Cancel => unreachable!(),
                }
            };
            let reply = run.await.map_err(|e: anyhow::Error| format!("{e:#}"));
            let _ = tx.send((ticket, Input::Reply(id, reply))).await;
        });
        self.jobs.insert(
            id,
            Job {
                ticket,
                dialog: dialog && !busy,
                _task: task,
            },
        );
        Ok(())
    }
}

async fn execute(
    lease: &ShellLease,
    revoked: Receiver<()>,
    cmd: String,
    stream: Option<(Sender<Delivery>, u64, Id)>,
) -> Result<Reply> {
    let ssh = lease.connection().context("SSH session closed")?;
    let output = Arc::new(Mutex::new((Vec::new(), Vec::new())));
    let sink = output.clone();
    let guard = lease.clone();
    let live = Arc::new(());
    let active = Arc::downgrade(&live);
    let mut bytes = 0;
    let exec = ssh.exec_with_events(cmd, move |event| {
        match event {
            ExecEvent::Dispatching => ensure!(
                active.upgrade().is_some() && !revoked.is_closed() && guard.connection().is_some(),
                "SSH request revoked"
            ),
            ExecEvent::Output { stderr, data } => {
                bytes += data.len();
                ensure!(bytes <= MAX_BYTES, "Output exceeds 256 KiB");
                if let Some((tx, ticket, id)) = &stream {
                    tx.try_send((
                        *ticket,
                        Input::Chunk {
                            id: *id,
                            stderr,
                            data: data.to_vec(),
                        },
                    ))
                    .map_err(|_| anyhow::anyhow!("Stream consumer too slow"))?;
                } else {
                    let mut out = sink.lock().unwrap();
                    if stderr {
                        out.1.extend_from_slice(data)
                    } else {
                        out.0.extend_from_slice(data)
                    }
                }
            }
            _ => {}
        }
        Ok(())
    });
    let code = tokio::select! {
        biased;
        _=lease.closed()=>anyhow::bail!("SSH session closed"),
        _=Timer::after(Duration::from_secs(30))=>anyhow::bail!("SSH timed out. Check the remote state."),
        result=exec=>result?,
    };
    drop(live);
    let (stdout, stderr) = std::mem::take(&mut *output.lock().unwrap());
    Ok(Reply::Exit {
        code,
        stdout,
        stderr,
    })
}
