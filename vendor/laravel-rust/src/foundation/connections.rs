use std::io;
use std::net::SocketAddr;
use std::pin::{Pin, pin};
use std::sync::Arc;
use std::task::{Context, Poll, ready};
use std::time::Duration;

use axum::body::Body;
use axum::serve::Listener;
use futures_util::FutureExt as _;
use hyper::Request;
use hyper::body::{Body as _, Bytes, Frame, Incoming, SizeHint};
use hyper::server::conn::http1;
use hyper_util::rt::{TokioIo, TokioTimer};
use hyper_util::service::TowerToHyperService;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};
use tokio::time::{Instant, Sleep};
use tower::{Service as _, ServiceExt};

use crate::http::request::BodyTimedOut;

/// A listener that accepts a connection only while fewer than its limit are open.
///
/// Connections past the limit wait in the operating system's accept queue, where they cost the
/// process no memory, until an open connection closes.
pub(super) struct LimitedListener {
    listener: TcpListener,
    open: Option<Arc<Semaphore>>,
    /// How long a connection may go on when nothing that was sent arrives.
    patience: Option<Duration>,
}

impl LimitedListener {
    /// Accept at most `max` connections at once, or any number when `max` is `0`.
    pub(super) fn new(listener: TcpListener, max: usize) -> Self {
        Self {
            listener,
            open: (max > 0).then(|| Arc::new(Semaphore::new(max.min(Semaphore::MAX_PERMITS)))),
            patience: None,
        }
    }

    /// End connections that nobody reads from (Componentor patch, see `COMPONENTOR_PATCHES.md`).
    pub(super) fn with_patience(mut self, patience: Option<Duration>) -> Self {
        self.patience = patience.map(|patience| patience.saturating_mul(FOR_AN_ANSWER).min(LONGEST));
        self
    }
}

impl Listener for LimitedListener {
    type Io = Connection;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Connection, SocketAddr) {
        // The semaphore is never closed, so acquiring only waits...
        let permit = match &self.open {
            Some(open) => Arc::clone(open).acquire_owned().await.ok(),
            None => None,
        };
        let (stream, address) = Listener::accept(&mut self.listener).await;
        // Send each response chunk as soon as it's written, rather than wait to fill a packet...
        let _ = stream.set_nodelay(true);

        (
            Connection {
                stream,
                _permit: permit,
                sending: Sending::new(self.patience),
            },
            address,
        )
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }
}

/// How many times as long as a body that comes in an answer may stand still. Whoever reads slowly has megabytes waiting on
/// their own computer first, and that asks for more only when a good part of them is read. Until then nothing moves, and
/// nobody here can see why.
const FOR_AN_ANSWER: u32 = 5;

/// How often is looked whether something has arrived, in each patience.
const LOOKS: u32 = 4;

/// The longest wait that the arithmetic of deadlines can take.
pub(super) const LONGEST: Duration = Duration::from_secs(365 * 24 * 60 * 60);

pub(super) async fn serve(
    mut listener: LimitedListener,
    router: axum::Router,
    idle: Option<Duration>,
    body_timeout: Option<Duration>,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> io::Result<()> {
    let mut make = router.into_make_service_with_connect_info::<SocketAddr>();
    // Only HTTP/1: hyper-util's auto builder reads a connection's first bytes with no time limit...
    let mut builder = http1::Builder::new();
    // A huge value would overflow the deadline arithmetic and panic every connection...
    if let Some(idle) = idle {
        builder.timer(TokioTimer::new()).header_read_timeout(idle.min(LONGEST));
    } else {
        builder.header_read_timeout(None);
    }
    let body_timeout = body_timeout.map(|timeout| timeout.min(LONGEST));

    let (signal_tx, signal_rx) = watch::channel(());
    tokio::spawn(async move {
        shutdown.await;
        drop(signal_rx);
    });
    let (close_tx, close_rx) = watch::channel(());

    loop {
        let (io, address) = tokio::select! {
            connection = listener.accept() => connection,
            () = signal_tx.closed() => break,
        };

        ServiceExt::<SocketAddr>::ready(&mut make)
            .await
            .unwrap_or_else(|never| match never {});
        let service = make
            .call(address)
            .await
            .unwrap_or_else(|never| match never {})
            .map_request(move |request: Request<Incoming>| {
                request.map(|body| match body_timeout {
                    Some(timeout) if !body.is_end_stream() => Body::new(TimedBody::new(body, timeout)),
                    _ => Body::new(body),
                })
            });
        let service = TowerToHyperService::new(service);
        let builder = builder.clone();
        let signal_tx = signal_tx.clone();
        let close_rx = close_rx.clone();

        tokio::spawn(async move {
            let mut connection = pin!(builder.serve_connection(TokioIo::new(io), service).with_upgrades());
            let mut signal_closed = pin!(signal_tx.closed().fuse());

            loop {
                tokio::select! {
                    _ = connection.as_mut() => break,
                    () = &mut signal_closed => connection.as_mut().graceful_shutdown(),
                }
            }

            drop(close_rx);
        });
    }

    drop(close_rx);
    drop(listener);
    close_tx.closed().await;
    Ok(())
}

pub(super) struct TimedBody {
    body: Option<Incoming>,
    timeout: Duration,
    sleep: Option<Pin<Box<Sleep>>>,
    waiting_since: Option<Instant>,
    waited: Duration,
    received: usize,
}

impl TimedBody {
    const PROGRESS: usize = 16 * 1024;

    pub(super) const fn new(body: Incoming, timeout: Duration) -> Self {
        Self {
            body: Some(body),
            timeout,
            sleep: None,
            waiting_since: None,
            waited: Duration::ZERO,
            received: 0,
        }
    }
}

impl hyper::body::Body for TimedBody {
    type Data = Bytes;
    type Error = Box<dyn std::error::Error + Send + Sync>;

    fn poll_frame(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Result<Frame<Bytes>, Self::Error>>> {
        let this = &mut *self;
        let Some(body) = &mut this.body else {
            return Poll::Ready(None);
        };

        if let Poll::Ready(frame) = Pin::new(body).poll_frame(cx) {
            if let Some(since) = this.waiting_since.take() {
                this.waited += since.elapsed();
            }
            if let Some(Ok(frame)) = &frame {
                this.received += frame.data_ref().map_or(0, Bytes::len);
                if this.received >= Self::PROGRESS {
                    this.received -= Self::PROGRESS;
                    this.waited = Duration::ZERO;
                }
            }
            if frame.is_none() {
                this.body = None;
                this.sleep = None;
            }
            return Poll::Ready(frame.map(|frame| frame.map_err(Into::into)));
        }

        if this.waiting_since.is_none() {
            let now = Instant::now();
            let deadline = now + this.timeout.saturating_sub(this.waited);
            match &mut this.sleep {
                Some(sleep) => sleep.as_mut().reset(deadline),
                None => this.sleep = Some(Box::pin(tokio::time::sleep_until(deadline))),
            }
            this.waiting_since = Some(now);
        }

        ready!(this.sleep.as_mut().expect("sleep armed above").as_mut().poll(cx));
        this.body = None;
        this.sleep = None;
        this.waiting_since = None;
        Poll::Ready(Some(Err(BodyTimedOut.into())))
    }

    fn is_end_stream(&self) -> bool {
        self.body.as_ref().is_none_or(hyper::body::Body::is_end_stream)
    }

    fn size_hint(&self) -> SizeHint {
        self.body
            .as_ref()
            .map_or_else(SizeHint::default, hyper::body::Body::size_hint)
    }
}

/// An accepted connection, which frees its place under the limit when hyper drops it, including
/// after an upgrade or a streamed response.
pub(super) struct Connection {
    stream: TcpStream,
    _permit: Option<OwnedSemaphorePermit>,
    sending: Sending,
}

/// How an answer gets away (Componentor patch). It may take as long as it likes while anything of it arrives, however
/// little. When nothing has arrived for as long as the patience says, nobody reads it, and the connection is ended.
///
/// The system says that by what still waits in it. That it takes no more from this program says nothing: it keeps
/// megabytes for a fast connection, and asks for more only when a good part of them has gone. On a line that has become
/// slow, that takes minutes.
struct Sending {
    patience: Option<Duration>,
    /// While the system takes nothing more.
    waiting: Option<Waiting>,
}

struct Waiting {
    look: Pin<Box<Sleep>>,
    /// What waited in the system the last time, and since when that is so.
    left: Option<usize>,
    since: Instant,
}

impl Sending {
    const fn new(patience: Option<Duration>) -> Self {
        Self {
            patience,
            waiting: None,
        }
    }

    fn watch(
        &mut self,
        cx: &mut Context<'_>,
        stream: &TcpStream,
        written: Poll<io::Result<usize>>,
    ) -> Poll<io::Result<usize>> {
        if written.is_ready() {
            self.waiting = None;
            return written;
        }
        let Some(patience) = self.patience else {
            return Poll::Pending;
        };
        let waiting = self.waiting.get_or_insert_with(|| Waiting {
            look: Box::pin(tokio::time::sleep(patience / LOOKS)),
            left: on_its_way(stream),
            since: Instant::now(),
        });
        loop {
            ready!(waiting.look.as_mut().poll(cx));
            let left = on_its_way(stream);
            let now = Instant::now();
            // Nothing is added while this waits, so any less means that something has arrived.
            let has_moved = waiting.left.zip(left).is_none_or(|(before, left)| left < before);
            if has_moved {
                waiting.left = left;
                waiting.since = now;
            } else if now - waiting.since >= patience {
                return Poll::Ready(Err(io::Error::new(io::ErrorKind::TimedOut, "nobody reads the answer")));
            }
            waiting.look.as_mut().reset(now + patience / LOOKS);
        }
    }
}

/// How much the system has taken for this connection that the other side doesn't have yet. Nothing where it can't say, and
/// then nobody is cut off.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn on_its_way(stream: &TcpStream) -> Option<usize> {
    use std::os::fd::AsRawFd as _;

    let mut bytes: libc::c_int = 0;
    // SAFETY: the socket is open, and the system writes one number of this size.
    let asked = unsafe { libc::ioctl(stream.as_raw_fd(), libc::TIOCOUTQ, &raw mut bytes) };
    (asked == 0).then(|| usize::try_from(bytes).ok()).flatten()
}

#[cfg(target_vendor = "apple")]
fn on_its_way(stream: &TcpStream) -> Option<usize> {
    use std::os::fd::AsRawFd as _;

    let mut bytes: libc::c_int = 0;
    let mut size = libc::socklen_t::try_from(size_of::<libc::c_int>()).ok()?;
    // SAFETY: the socket is open, and the system writes at most as much as the size says.
    let asked = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_NWRITE,
            (&raw mut bytes).cast(),
            &raw mut size,
        )
    };
    (asked == 0).then(|| usize::try_from(bytes).ok()).flatten()
}

#[cfg(not(any(target_os = "linux", target_os = "android", target_vendor = "apple")))]
const fn on_its_way(_: &TcpStream) -> Option<usize> {
    None
}

impl AsyncRead for Connection {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_read(cx, buf)
    }
}

impl AsyncWrite for Connection {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        let this = &mut *self;
        let written = Pin::new(&mut this.stream).poll_write(cx, buf);
        this.sending.watch(cx, &this.stream, written)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        let this = &mut *self;
        let written = Pin::new(&mut this.stream).poll_write_vectored(cx, bufs);
        this.sending.watch(cx, &this.stream, written)
    }

    fn is_write_vectored(&self) -> bool {
        self.stream.is_write_vectored()
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    #[tokio::test]
    async fn accepted_connections_have_nodelay_set() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let mut listener = LimitedListener::new(listener, 0);

        let _client = TcpStream::connect(address).await.unwrap();
        let (connection, _) = Listener::accept(&mut listener).await;

        assert!(connection.stream.nodelay().unwrap());
    }

    const PATIENCE: Duration = Duration::from_secs(2);

    /// The other side, and a task that sends it this much with that patience.
    async fn sending(bytes: usize) -> (TcpStream, tokio::task::JoinHandle<io::Result<()>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let mut listener = LimitedListener::new(listener, 0).with_patience(Some(PATIENCE / FOR_AN_ANSWER));
        let client = TcpStream::connect(address).await.unwrap();
        let (mut connection, _) = Listener::accept(&mut listener).await;
        let sent = tokio::spawn(async move { connection.write_all(&vec![7; bytes]).await });
        (client, sent)
    }

    #[tokio::test]
    async fn an_answer_that_arrives_slowly_arrives_whole() {
        const SIZE: usize = 24 * 1024 * 1024;
        let (mut client, sent) = sending(SIZE).await;
        // Fast at first, so that the system keeps as much for this connection as it ever does.
        let mut buffer = vec![0; 1024 * 1024];
        let mut read = 0;
        while read < SIZE / 3 {
            read += client.read(&mut buffer).await.unwrap();
        }
        // Then many times the patience, with far less in each than what the system waits for before it takes more.
        let mut few = vec![0; 256 * 1024];
        for _ in 0..24 {
            tokio::time::sleep(PATIENCE / 8).await;
            client.read_exact(&mut few).await.unwrap();
            read += few.len();
        }
        loop {
            match client.read(&mut buffer).await.unwrap() {
                0 => break,
                some => read += some,
            }
        }
        sent.await.unwrap().unwrap();
        assert_eq!(read, SIZE);
    }

    #[tokio::test]
    async fn an_answer_that_nobody_reads_is_given_up() {
        let (_client, sent) = sending(64 * 1024 * 1024).await;
        let sent = tokio::time::timeout(Duration::from_secs(20), sent).await;
        let error = sent.expect("it's given up").unwrap().unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    }
}
