//! Serving beside another version of the same program, on one socket (Componentor patch, see `COMPONENTOR_PATCHES.md`).
//!
//! The program that starts both holds the socket. This one answers on an address of its own first, takes connections from
//! the socket when it's told to, and leaves them to the next one when it's told that. What it has begun by then goes on for
//! as long as it takes.
//!
//! **What keeps it is only what still moves.** A request has the time that its route gives it, and one connection has at most
//! one more of them. An answer has as long as anything of it arrives, and is given up when nothing has for five times `body_timeout`.
//! Whoever wants an end to a very slow one stops this server.
//!
//! **No request is lost between the two.** A connection that waits for its next request stays open: closing it could cross
//! with a request on its way. Its next answer says that the connection ends there, and until one comes, `idle_timeout`
//! counts as always.

use std::convert::Infallible;
use std::io;
use std::net::SocketAddr;
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::serve::Listener as _;
use futures_util::future::BoxFuture;
use futures_util::{FutureExt as _, future::FusedFuture as _};
use http::{HeaderValue, Response, header::CONNECTION};
use hyper::Request;
use hyper::body::{Body as _, Incoming};
use hyper::server::conn::http1;
use hyper_util::rt::{TokioIo, TokioTimer};
use hyper_util::service::TowerToHyperService;
use tokio::sync::watch;
use tower::{Service as _, ServiceExt};

use super::Application;
use super::connections::{Connection, LONGEST, LimitedListener, TimedBody};
use super::console::{close_database, finish};
use super::shutdown_signal;
use crate::console::{Console, ConsoleInternals as _};
use crate::context::{Context, Internals};

/// How a server takes over from one that runs, and leaves to the next.
#[allow(missing_debug_implementations, reason = "it holds futures")]
pub struct Handover {
    /// The socket that visitors come to. Others may hold it too.
    pub listener: std::net::TcpListener,
    /// Where this server answers until it's opened.
    pub private: std::net::TcpListener,
    /// Completes when it may take visitors. Its ticks begin then too.
    pub opened: BoxFuture<'static, ()>,
    /// Completes when another one takes them.
    pub left: BoxFuture<'static, ()>,
}

/// How long closing the database may take when everything else was cut off. SQLite writes its log into the database then,
/// after whoever else is closing it.
const TO_CLOSE: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    Serving,
    /// Another one takes the visitors. What has begun goes on.
    Leaving,
    Stopping,
    /// The time for that is over. Every connection ends, so that nothing keeps the database from being closed.
    CutOff,
}

impl Application {
    /// Serve as [`serve`](Self::serve) does, on a socket that others may hold too.
    ///
    /// # Errors
    ///
    /// Returns an error when the application fails to boot, or the sockets can't be used.
    pub async fn serve_handover(self, handover: Handover) -> io::Result<()> {
        let shared = Arc::clone(&self.shared);
        let result = async {
            self.check_auth_pages().map_err(io::Error::other)?;
            self.boot().await.map_err(io::Error::other)?;
            self.hand_over(handover, &mut Console::terminal(), shutdown_signal())
                .await
        }
        .await;
        finish(&shared, shutdown_signal()).await;
        result
    }

    async fn hand_over(
        self,
        handover: Handover,
        console: &mut Console,
        shutdown: impl Future<Output = ()> + Send + 'static,
    ) -> io::Result<()> {
        let Handover {
            listener,
            private,
            opened,
            left,
        } = handover;
        let address = listener.local_addr()?;
        let settings = &self.config().server;
        let (grace, most, idle, body_timeout) = (
            settings.shutdown_timeout,
            settings.max_connections,
            settings.idle_timeout,
            settings.body_timeout,
        );
        let body_timeout = (!body_timeout.is_zero()).then_some((*body_timeout).min(LONGEST));
        let listen = |listener: std::net::TcpListener| {
            listener.set_nonblocking(true)?;
            let listener = tokio::net::TcpListener::from_std(listener)?;
            Ok::<_, io::Error>(LimitedListener::new(listener, most).with_patience(body_timeout))
        };
        let (mut listener, mut private) = (Some(listen(listener)?), Some(listen(private)?));
        let shared = Arc::clone(&self.shared);

        let mut builder = http1::Builder::new();
        if idle.is_zero() {
            builder.header_read_timeout(None);
        } else {
            builder
                .timer(TokioTimer::new())
                .header_read_timeout((*idle).min(LONGEST));
        }
        let stage = watch::Sender::new(Stage::Serving);
        let mut make = self.router.clone().into_make_service_with_connect_info::<SocketAddr>();
        // Each connection holds one of these.
        let (open, mut all_closed) = tokio::sync::mpsc::channel::<Infallible>(1);

        let mut shutdown = pin!(shutdown.fuse());
        let mut opened = pin!(opened.fuse());
        let mut left = pin!(left.fuse());
        let is_stopping = loop {
            let (io, address) = tokio::select! {
                biased;
                () = &mut shutdown => break true,
                () = &mut left => break false,
                () = &mut opened, if !opened.is_terminated() => {
                    private = None;
                    crate::task::ticks::start(
                        &Context::new(Arc::clone(&shared), None),
                        crate::foundation::Host::Server,
                    );
                    console.info(format!("Server running at `http://{address}`. Press Ctrl+C to stop."));
                    continue;
                }
                connection = accept(&mut private) => connection,
                connection = accept(&mut listener), if opened.is_terminated() => connection,
            };
            ServiceExt::<SocketAddr>::ready(&mut make)
                .await
                .unwrap_or_else(|never| match never {});
            let service = make.call(address).await.unwrap_or_else(|never| match never {});
            let place = open.clone();
            let (is_leaving, mut stage, mut last) = (stage.subscribe(), stage.subscribe(), stage.subscribe());
            let service = service
                .map_request(move |request: Request<Incoming>| {
                    request.map(|body| match body_timeout {
                        Some(timeout) if !body.is_end_stream() => Body::new(TimedBody::new(body, timeout)),
                        _ => Body::new(body),
                    })
                })
                .map_response(move |mut response: Response<Body>| {
                    if *is_leaving.borrow() >= Stage::Leaving && !response.headers().contains_key(CONNECTION) {
                        response
                            .headers_mut()
                            .insert(CONNECTION, HeaderValue::from_static("close"));
                    }
                    response
                });
            let builder = builder.clone();
            tokio::spawn(async move {
                let service = TowerToHyperService::new(service);
                let mut connection = pin!(builder.serve_connection(TokioIo::new(io), service).with_upgrades());
                // One that waits for its next request ends by its time, if there is one.
                let ends_at = if idle.is_zero() {
                    Stage::Leaving
                } else {
                    Stage::Stopping
                };
                let ends = async { drop(stage.wait_for(|stage| *stage >= ends_at).await) };
                let served = async {
                    tokio::select! {
                        _ = connection.as_mut() => {}
                        () = ends => {
                            connection.as_mut().graceful_shutdown();
                            let _ = connection.as_mut().await;
                        }
                    }
                };
                tokio::select! {
                    () = served => {}
                    _ = last.wait_for(|stage| *stage >= Stage::CutOff) => {}
                }
                drop(place);
            });
        };
        stage.send_replace(if is_stopping { Stage::Stopping } else { Stage::Leaving });
        drop((listener, private, open));

        let mut finished = pin!(async {
            let _ = all_closed.recv().await;
            // Only now, because what is in progress may begin more work.
            shared.shutdown.begin();
            shared.shutdown.background_finished().await;
            shared.part::<crate::task::ticks::Ticking>().finish(&shared).await;
            close_database(&shared).await;
        });
        if !is_stopping {
            tokio::select! {
                () = &mut finished => return Ok(()),
                () = &mut shutdown => {}
            }
        }
        // From here as `serve_on` does it.
        stage.send_replace(Stage::Stopping);
        shared.shutdown.begin();
        console.info(format!("Stopping. Waiting up to {grace} for the work in progress."));
        if tokio::time::timeout(*grace, &mut finished).await.is_err() {
            console.warn(format!("Stopped with work still in progress after {grace}."));
            shared.shutdown.cut_off();
            stage.send_replace(Stage::CutOff);
            if tokio::time::timeout(TO_CLOSE, finished).await.is_err() {
                console.warn("The database couldn't be closed in time.");
            }
        }
        Ok(())
    }
}

/// The next connection, and never one without a listener.
async fn accept(listener: &mut Option<LimitedListener>) -> (Connection, SocketAddr) {
    match listener {
        Some(listener) => listener.accept().await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::sse::EventStream;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::net::TcpStream;
    use tokio::sync::{Notify, oneshot};
    use tokio::task::JoinHandle;

    const REQUEST: &[u8] = b"GET / HTTP/1.1\r\nHost: localhost\r\n\r\n";

    struct Server {
        private: SocketAddr,
        open: Option<oneshot::Sender<()>>,
        leave: Option<oneshot::Sender<()>>,
        stop: Option<oneshot::Sender<()>>,
        task: JoinHandle<io::Result<()>>,
        /// Lets a slow answer go on.
        release: Arc<Notify>,
        entered: Arc<Notify>,
    }

    /// A server that says its name, on a socket that others have too.
    fn server(name: &'static str, socket: &std::net::TcpListener, idle: Duration) -> Server {
        let (release, entered) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
        let waits = (Arc::clone(&release), Arc::clone(&entered));
        let app = Application::configure()
            .replace_env(crate::config::Env::from_iter([("APP_KEY", "")]))
            .with_config(move |config, _| {
                config.server.idle_timeout = idle.into();
                config.server.shutdown_timeout = GRACE.into();
                config.server.body_timeout = (PATIENCE / 5).into();
            })
            .with_routing(move |routing, _| {
                routing.api_prefix("");
                routing.api(move |route| {
                    route.get("/", move || async move { name });
                    route.get("/large", move || async move { "x".repeat(LARGE) });
                    route.get("/slow", move || {
                        let (release, entered) = waits.clone();
                        async move {
                            entered.notify_one();
                            release.notified().await;
                            name
                        }
                    });
                    route.get("/stream", move || async move {
                        EventStream::channel(async move |events| {
                            events.send(name).await?;
                            std::future::pending::<crate::Result<()>>().await
                        })
                    });
                });
            })
            .create();
        let private = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = private.local_addr().unwrap();
        let ((open, opened), (leave, left)) = (oneshot::channel(), oneshot::channel());
        let (stop, stopped) = oneshot::channel::<()>();
        let handover = Handover {
            listener: socket.try_clone().unwrap(),
            private,
            opened: until(opened),
            left: until(left),
        };
        let task = tokio::spawn(async move { app.hand_over(handover, &mut Console::captured(), until(stopped)).await });
        Server {
            private: address,
            open: Some(open),
            leave: Some(leave),
            stop: Some(stop),
            task,
            release,
            entered,
        }
    }

    fn until(told: oneshot::Receiver<()>) -> BoxFuture<'static, ()> {
        Box::pin(async move {
            if told.await.is_err() {
                std::future::pending().await
            }
        })
    }

    fn tell(way: &mut Option<oneshot::Sender<()>>) {
        way.take().unwrap().send(()).unwrap();
    }

    async fn connect(address: SocketAddr, request: &[u8]) -> TcpStream {
        let mut stream = TcpStream::connect(address).await.unwrap();
        stream.write_all(request).await.unwrap();
        stream
    }

    /// Read one answer, up to these words. The connection may stay open.
    async fn answer(stream: &mut TcpStream, last: &str) -> String {
        let mut text = String::new();
        let mut byte = [0];
        while !text.ends_with(last) {
            let read = tokio::time::timeout(Duration::from_secs(10), stream.read(&mut byte)).await;
            assert_eq!(read.expect("it answers").unwrap(), 1, "it ended after: {text}");
            text.push(byte[0].into());
        }
        text
    }

    async fn ended(server: Server) {
        let ended = tokio::time::timeout(Duration::from_secs(10), server.task).await;
        ended.expect("it ends").unwrap().unwrap();
    }

    const GRACE: Duration = Duration::from_secs(2);
    const IDLE: Duration = Duration::from_millis(300);
    /// For a visitor who doesn't read. Longer than a test waits for the end of a server, unless it's about just that.
    const PATIENCE: Duration = Duration::from_secs(12);
    /// More than the system keeps for a connection.
    const LARGE: usize = 64 * 1024 * 1024;

    /// Asks for something large and reads only the beginning of it.
    async fn deaf(address: SocketAddr) -> TcpStream {
        let mut stream = connect(address, b"GET /large HTTP/1.1\r\nHost: localhost\r\n\r\n").await;
        answer(&mut stream, "\r\n\r\n").await;
        stream
    }

    #[tokio::test]
    async fn whoever_does_not_read_keeps_no_server_that_leaves() {
        let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut one = server("one", &socket, IDLE);
        tell(&mut one.open);
        let _deaf = deaf(socket.local_addr().unwrap()).await;
        tell(&mut one.leave);
        tokio::time::sleep(PATIENCE).await;
        ended(one).await;
    }

    #[tokio::test]
    async fn whoever_does_not_read_is_given_up_at_all_times() {
        let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut one = server("one", &socket, IDLE);
        tell(&mut one.open);
        let mut deaf = deaf(socket.local_addr().unwrap()).await;
        tokio::time::sleep(PATIENCE * 3 / 2).await;
        let read = tokio::time::timeout(Duration::from_secs(10), async {
            let (mut buffer, mut read) = (vec![0; 1024 * 1024], 0);
            loop {
                match deaf.read(&mut buffer).await {
                    Ok(0) | Err(_) => break read,
                    Ok(some) => read += some,
                }
            }
        });
        assert!(read.await.expect("it's over") < LARGE);
        tell(&mut one.stop);
        ended(one).await;
    }

    #[tokio::test]
    async fn visitors_wait_until_a_server_is_opened_and_its_starter_is_answered_before() {
        let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut one = server("one", &socket, IDLE);
        let mut visitor = connect(socket.local_addr().unwrap(), REQUEST).await;
        let mut starter = connect(one.private, REQUEST).await;
        assert!(answer(&mut starter, "one").await.starts_with("HTTP/1.1 200"));
        tell(&mut one.open);
        assert!(answer(&mut visitor, "one").await.starts_with("HTTP/1.1 200"));
        assert!(
            TcpStream::connect(one.private).await.is_err(),
            "nobody else needs that one"
        );
        tell(&mut one.stop);
        ended(one).await;
    }

    #[tokio::test]
    async fn what_has_begun_goes_on_and_a_connection_is_never_closed_without_a_word() {
        let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = socket.local_addr().unwrap();
        let mut one = server("one", &socket, Duration::from_secs(60));
        let mut two = server("two", &socket, IDLE);
        tell(&mut one.open);
        let mut waiting = connect(address, REQUEST).await;
        assert!(!answer(&mut waiting, "one").await.contains("connection: close"));
        let mut slow = connect(address, b"GET /slow HTTP/1.1\r\nHost: localhost\r\n\r\n").await;
        one.entered.notified().await;

        tell(&mut two.open);
        tell(&mut one.leave);
        // Until the first one has heard it, either may answer.
        loop {
            let mut new = connect(address, REQUEST).await;
            answer(&mut new, "\r\n\r\n").await;
            let mut name = [0; 3];
            new.read_exact(&mut name).await.unwrap();
            if &name == b"two" {
                break;
            }
        }
        // This one was open, so the first one answers once more, and says that it's the last time.
        waiting.write_all(REQUEST).await.unwrap();
        assert!(answer(&mut waiting, "one").await.contains("connection: close"));
        assert_eq!(waiting.read(&mut [0]).await.unwrap(), 0);
        assert!(!one.task.is_finished(), "somebody still waits for an answer");
        one.release.notify_one();
        assert!(answer(&mut slow, "one").await.contains("connection: close"));
        ended(one).await;
        tell(&mut two.stop);
        ended(two).await;
    }

    #[tokio::test]
    async fn a_quiet_connection_keeps_a_server_for_as_long_as_it_always_may() {
        let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        for idle in [IDLE, Duration::ZERO] {
            let mut one = server("one", &socket, idle);
            tell(&mut one.open);
            let mut quiet = connect(socket.local_addr().unwrap(), REQUEST).await;
            answer(&mut quiet, "one").await;
            tell(&mut one.leave);
            ended(one).await;
            assert_eq!(quiet.read(&mut [0]).await.unwrap(), 0);
        }
    }

    /// The database is closed after the connections, so nothing may hold on to one.
    #[tokio::test]
    async fn whoever_does_not_read_is_cut_off_when_a_stop_takes_too_long() {
        let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut one = server("one", &socket, IDLE);
        tell(&mut one.open);
        let mut deaf = deaf(socket.local_addr().unwrap()).await;
        tell(&mut one.stop);
        let since = std::time::Instant::now();
        ended(one).await;
        assert!(since.elapsed() < GRACE + TO_CLOSE, "closing didn't wait for anybody");
        let read = tokio::time::timeout(Duration::from_secs(10), async {
            let (mut buffer, mut read) = (vec![0; 1024 * 1024], 0);
            while let Ok(some @ 1..) = deaf.read(&mut buffer).await {
                read += some;
            }
            read
        });
        assert!(read.await.expect("it's over") < LARGE);
    }

    #[tokio::test]
    async fn a_server_that_leaves_can_still_be_stopped() {
        let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut one = server("one", &socket, Duration::from_secs(60));
        tell(&mut one.open);
        let mut stream = connect(
            socket.local_addr().unwrap(),
            b"GET /stream HTTP/1.1\r\nHost: localhost\r\n\r\n",
        )
        .await;
        answer(&mut stream, "one").await;
        tell(&mut one.leave);
        tell(&mut one.stop);
        ended(one).await;
    }
}
