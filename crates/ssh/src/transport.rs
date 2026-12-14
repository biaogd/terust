use std::{
    collections::VecDeque,
    io,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    task::{Context, Poll},
    time::Duration,
};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

/// russh drives both halves from one task and finishes flushing a batch before
/// polling the next packet. If an echoing peer does the same, both TCP send
/// queues can fill. Drain ciphertext while blocked, leaving parsing to russh.
pub(super) struct ReadAhead<S> {
    socket: S,
    pending: VecDeque<u8>,
    limit: usize,
    stall: Option<WriteLimit>,
}

struct WriteLimit {
    duration: Duration,
    timed_out: Arc<AtomicBool>,
    timer: Option<Pin<Box<tokio::time::Sleep>>>,
}

impl<S> ReadAhead<S> {
    pub(super) fn new(socket: S, window: u32) -> Self {
        Self {
            socket,
            pending: VecDeque::new(),
            stall: None,
            // Allow a receive window plus packet framing, with a hard bound
            // per connection regardless of the number of multiplexed shells.
            limit: window as usize + 64 * 1024,
        }
    }

    pub(super) fn limit_stalled_writes(&mut self, duration: Duration, timed_out: Arc<AtomicBool>) {
        self.stall = Some(WriteLimit {
            duration,
            timed_out,
            timer: None,
        });
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for ReadAhead<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if self.pending.is_empty() {
            return Pin::new(&mut self.socket).poll_read(cx, buf);
        }
        let (front, _) = self.pending.as_slices();
        let n = front.len().min(buf.remaining());
        buf.put_slice(&front[..n]);
        self.pending.drain(..n);
        if self.pending.is_empty() && self.pending.capacity() > 64 * 1024 {
            self.pending = VecDeque::new();
        }
        Poll::Ready(Ok(()))
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> AsyncWrite for ReadAhead<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let result = Pin::new(&mut self.socket).poll_write(cx, bytes);
        // russh cannot poll its keepalive timer while flushing a full TCP
        // buffer. Bound continuous backpressure without timing out idle shells.
        if let Some(stall) = &mut self.stall {
            if result.is_ready() {
                stall.timer = None;
            } else {
                let timer = stall
                    .timer
                    .get_or_insert_with(|| Box::pin(tokio::time::sleep(stall.duration)));
                if timer.as_mut().poll(cx).is_ready() {
                    stall.timed_out.store(true, Ordering::Release);
                    return Poll::Ready(Err(io::ErrorKind::TimedOut.into()));
                }
            }
        }
        if result.is_ready() || self.pending.len() >= self.limit {
            return result;
        }
        let mut chunk = [0; 16 * 1024];
        let n = chunk.len().min(self.limit - self.pending.len());
        let mut buf = ReadBuf::new(&mut chunk[..n]);
        if Pin::new(&mut self.socket)
            .poll_read(cx, &mut buf)?
            .is_ready()
            && !buf.filled().is_empty()
        {
            self.pending.extend(buf.filled());
            cx.waker().wake_by_ref();
        }
        Poll::Pending
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.socket).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.socket).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt, duplex};

    #[tokio::test]
    async fn continuous_write_stall_is_bounded_but_progress_resets_deadline() {
        let (socket, mut peer) = duplex(1);
        let mut client = ReadAhead::new(socket, 1024);
        let expired = Arc::new(AtomicBool::new(false));
        client.limit_stalled_writes(Duration::from_millis(100), expired.clone());
        client.write_all(&[1]).await.unwrap();
        let mut cx = Context::from_waker(std::task::Waker::noop());
        assert!(Pin::new(&mut client).poll_write(&mut cx, &[2]).is_pending());
        peer.read_u8().await.unwrap();
        client.write_all(&[2]).await.unwrap();
        assert!(client.stall.as_ref().unwrap().timer.is_none());
        let error = tokio::time::timeout(Duration::from_secs(3), client.write_all(&[3]))
            .await
            .unwrap()
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(expired.load(Ordering::Acquire));
    }

    #[tokio::test]
    async fn blocked_write_stops_reading_at_the_limit() {
        let (socket, mut peer) = duplex(32);
        let mut client = ReadAhead::new(socket, 1024);
        client.limit = 12;
        client.write_all(&[0; 32]).await.unwrap();
        peer.write_all(&[42; 32]).await.unwrap();
        let mut cx = Context::from_waker(std::task::Waker::noop());
        for _ in 0..2 {
            assert!(Pin::new(&mut client).poll_write(&mut cx, &[1]).is_pending());
            assert_eq!(client.pending.len(), 12);
        }
        let mut received = [0; 32];
        client.read_exact(&mut received).await.unwrap();
        assert_eq!(received, [42; 32]);
    }

    #[tokio::test]
    async fn simultaneous_writes_larger_than_both_socket_buffers_preserve_order() {
        let (socket, mut peer) = duplex(32);
        let mut client = ReadAhead::new(socket, 2048);
        let request: Vec<u8> = (0..=255).cycle().take(1024).collect();
        let response: Vec<u8> = request.iter().rev().copied().collect();
        tokio::time::timeout(Duration::from_secs(2), async {
            tokio::join!(
                async {
                    client.write_all(&request).await.unwrap();
                    let mut received = vec![0; response.len()];
                    client.read_exact(&mut received).await.unwrap();
                    assert_eq!(received, response);
                },
                async {
                    peer.write_all(&response).await.unwrap();
                    let mut received = vec![0; request.len()];
                    peer.read_exact(&mut received).await.unwrap();
                    assert_eq!(received, request);
                }
            );
        })
        .await
        .expect("both sides blocked on write");
    }
}
