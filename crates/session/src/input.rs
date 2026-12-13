use super::Command;
use async_channel::{Receiver, RecvError, Sender, TryRecvError, TrySendError};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

// Reserve the entire paste before accepting any of its bytes. In particular,
// never strand a shell halfway through a bracketed paste on queue saturation.
const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_WRITES: usize = 4096;
const CHUNK: usize = 64 * 1024;
#[derive(Default)]
struct Pending {
    writes: VecDeque<Vec<u8>>,
    bytes: usize,
    size: Option<(u16, u16)>,
}

#[derive(Clone)]
pub struct CommandSender {
    wake: Sender<()>,
    queue: Arc<Mutex<Pending>>,
}
#[derive(Clone)]
pub struct CommandReceiver {
    wake: Receiver<()>,
    queue: Arc<Mutex<Pending>>,
}

pub(super) fn channel() -> (CommandSender, CommandReceiver) {
    let (tx, rx) = async_channel::bounded(1);
    let queue = Arc::new(Mutex::new(Pending::default()));
    (
        CommandSender {
            wake: tx,
            queue: queue.clone(),
        },
        CommandReceiver { wake: rx, queue },
    )
}

impl CommandSender {
    pub fn try_send(&self, command: Command) -> Result<(), TrySendError<Command>> {
        let mut q = self.queue.lock().unwrap();
        if self.wake.is_closed() {
            return Err(TrySendError::Closed(command));
        }
        match command {
            Command::Resize { columns, rows } => q.size = Some((columns, rows)),
            Command::Write(bytes) => {
                if bytes.is_empty() {
                    return Ok(());
                }
                // A UTF-8 boundary can move back by at most three bytes.
                let needed = if bytes.len() <= CHUNK {
                    1
                } else {
                    bytes.len().div_ceil(CHUNK - 3)
                };
                if bytes.len() > MAX_BYTES - q.bytes || needed > MAX_WRITES - q.writes.len() {
                    return Err(TrySendError::Full(Command::Write(bytes)));
                }
                q.bytes += bytes.len();
                if bytes.len() <= CHUNK {
                    q.writes.push_back(bytes.into_boxed_slice().into_vec());
                } else if let Ok(mut text) = std::str::from_utf8(&bytes) {
                    // Non-UTF-8 serial devices transcode each command separately.
                    while !text.is_empty() {
                        let (part, rest) = text.split_at(text.floor_char_boundary(CHUNK));
                        q.writes.push_back(part.as_bytes().to_vec());
                        text = rest;
                    }
                } else {
                    q.writes.extend(bytes.chunks(CHUNK).map(<[u8]>::to_vec));
                }
            }
        }
        // A full signal channel already guarantees a wakeup.
        let _ = self.wake.try_send(());
        Ok(())
    }
    pub(super) fn close(&self) {
        let mut q = self.queue.lock().unwrap();
        self.wake.close();
        *q = Pending::default();
    }
}
impl CommandReceiver {
    pub fn is_closed(&self) -> bool {
        self.wake.is_closed()
    }
    pub fn close(&self) -> bool {
        self.wake.close()
    }
    pub fn try_recv(&self) -> Result<Command, TryRecvError> {
        let mut q = self.queue.lock().unwrap();
        if self.is_closed() {
            return Err(TryRecvError::Closed);
        }
        if let Some((columns, rows)) = q.size.take() {
            return Ok(Command::Resize { columns, rows });
        }
        let bytes = q.writes.pop_front().ok_or(TryRecvError::Empty)?;
        q.bytes -= bytes.len();
        Ok(Command::Write(bytes))
    }
    pub async fn recv(&self) -> Result<Command, RecvError> {
        loop {
            match self.try_recv() {
                Ok(cmd) => return Ok(cmd),
                Err(TryRecvError::Closed) => return Err(RecvError),
                Err(TryRecvError::Empty) => self.wake.recv().await?,
            }
        }
    }
    pub fn recv_blocking(&self) -> Result<Command, RecvError> {
        loop {
            match self.try_recv() {
                Ok(cmd) => return Ok(cmd),
                Err(TryRecvError::Closed) => return Err(RecvError),
                Err(TryRecvError::Empty) => self.wake.recv_blocking()?,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stalled_backend_bounds_bytes_and_preserves_complete_pastes() {
        let (s, b) = crate::channel();
        let input = s.input();
        for _ in 0..256 {
            input.try_send(Command::Write(vec![4; 32768])).unwrap();
        }
        assert!(matches!(
            s.send(Command::Write(vec![1; 4])),
            Err(TrySendError::Full(_))
        ));
        for n in 1..=500 {
            s.send(Command::Resize {
                columns: n,
                rows: 10,
            })
            .unwrap();
        }
        assert!(matches!(
            b.commands.try_recv(),
            Ok(Command::Resize {
                columns: 500,
                rows: 10
            })
        ));
        for _ in 0..256 {
            assert!(matches!(b.commands.try_recv(),Ok(Command::Write(v)) if v==vec![4;32768]));
        }
        assert!(b.commands.try_recv().is_err());
        assert!(s.send(Command::Write(vec![0; MAX_BYTES + 1])).is_err());
        let paste = vec![9; 2 * CHUNK + 17];
        s.send(Command::Write(paste.clone())).unwrap();
        let mut received = Vec::new();
        while let Ok(Command::Write(bytes)) = b.commands.try_recv() {
            assert!(bytes.len() <= CHUNK);
            received.extend(bytes);
        }
        assert_eq!(received, paste);
        drop(s);
        assert!(input.try_send(Command::Write(vec![1])).is_err());
        assert!(b.commands.recv_blocking().is_err());
    }
    #[test]
    fn chunk_boundaries_preserve_serial_text_and_raw_binary() {
        let (s, b) = crate::channel();
        for (bytes, text) in [
            ("中𠀀".repeat(CHUNK).into_bytes(), true),
            (vec![0xff; 2 * CHUNK + 1], false),
        ] {
            s.send(Command::Write(bytes.clone())).unwrap();
            let mut out = Vec::new();
            while let Ok(Command::Write(part)) = b.commands.try_recv() {
                if text {
                    assert!(std::str::from_utf8(&part).is_ok());
                }
                assert!(part.len() <= CHUNK);
                out.extend(part);
            }
            assert_eq!(out, bytes);
        }
    }

    #[test]
    fn stalled_backend_bounds_tiny_writes() {
        let (s, b) = crate::channel();
        for _ in 0..MAX_WRITES {
            s.send(Command::Write(vec![1])).unwrap();
        }
        assert!(s.send(Command::Write(vec![2])).is_err());
        b.commands.recv_blocking().unwrap();
        s.send(Command::Write(vec![3])).unwrap();
    }
}
