use super::*;
use russh_sftp::{
    protocol::{File, Handle, Name, SftpHandle, Status},
    server::{self, Handler},
};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

#[derive(Default)]
struct Counts {
    reads: AtomicUsize,
    closes: AtomicUsize,
}

enum Mode {
    Directory(usize),
    Error,
    Empty,
    Cancel,
}

struct Server {
    counts: Arc<Counts>,
    mode: Mode,
    receiver: Option<oneshot::Receiver<Result<Entries>>>,
}

impl Handler for Server {
    type Error = StatusCode;
    fn unimplemented(&self) -> StatusCode {
        StatusCode::OpUnsupported
    }
    async fn opendir(&mut self, id: u32, _: RemotePath) -> Result<Handle, StatusCode> {
        Ok(Handle {
            id,
            handle: "directory".into(),
        })
    }
    async fn readdir(&mut self, id: u32, handle: SftpHandle) -> Result<Name, StatusCode> {
        assert_eq!(handle.as_bytes(), b"directory");
        let offset = self.counts.reads.fetch_add(1, Ordering::SeqCst) * 64;
        let mut files = vec![];
        match self.mode {
            Mode::Error => return Err(StatusCode::Failure),
            Mode::Empty => {}
            Mode::Cancel => {
                drop(self.receiver.take());
                files.push(File::dummy("late"));
            }
            Mode::Directory(total) => {
                if offset == 0 {
                    files.extend([File::dummy("."), File::dummy("..")]);
                } else if offset >= total {
                    return Err(StatusCode::Eof);
                }
                files
                    .extend((offset..(offset + 64).min(total)).map(|i| File::dummy(i.to_string())));
            }
        }
        Ok(Name { id, files })
    }
    async fn close(&mut self, _: u32, handle: SftpHandle) -> Result<Status, StatusCode> {
        assert_eq!(handle.as_bytes(), b"directory");
        self.counts.closes.fetch_add(1, Ordering::SeqCst);
        Err(StatusCode::Ok)
    }
}

async fn listing(mode: Mode, reads: usize) -> Result<Entries> {
    let (client, server) = tokio::io::duplex(16384);
    let (mut answer, receiver) = oneshot::channel();
    let counts = Arc::new(Counts::default());
    server::run(
        server,
        Server {
            counts: counts.clone(),
            mode,
            receiver: Some(receiver),
        },
    )
    .await;
    let fs = RawSftpSession::new(client);
    fs.init().await.unwrap();
    let result = read_prefix(&fs, "/".into(), 501, &mut answer).await;
    assert_eq!(counts.reads.load(Ordering::SeqCst), reads);
    assert_eq!(counts.closes.load(Ordering::SeqCst), 1);
    result
}

#[tokio::test]
async fn stops_requesting_batches_at_the_first_extra_entry() -> Result<()> {
    for (size, reads) in [(0, 2), (500, 9), (501, 8), (100_000, 8)] {
        let entries = listing(Mode::Directory(size), reads).await?;
        assert_eq!(entries.len(), size.min(501));
        for (i, (name, _)) in entries.iter().enumerate() {
            assert_eq!(name.as_bytes(), i.to_string().as_bytes());
        }
    }
    Ok(())
}

#[tokio::test]
async fn closes_on_error_empty_reply_and_cancellation() {
    for mode in [Mode::Error, Mode::Empty, Mode::Cancel] {
        assert!(listing(mode, 1).await.is_err());
    }
}
