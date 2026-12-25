//! The only way out of the plugin: to the hosts of the chosen supplier, with TLS, within limits.
//!
//! This is what the host of the plugin sandbox will do for a plugin (record 0001, Decision 26). Until then it's here,
//! so that a supplier is already written against it.

use std::error::Error;
use std::fmt;
use std::io::{self, ErrorKind};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use rustls::ClientConfig;
use rustls::pki_types::ServerName;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::time::{Instant, timeout, timeout_at};
use tokio_rustls::TlsConnector;
use zeroize::Zeroizing;

use crate::Secret;

const TIME_TO_CONNECT: Duration = Duration::from_secs(10);
/// For one request, from the start to the end of its answer.
const TIME_FOR_REQUEST: Duration = Duration::from_secs(30);
/// For everything on a [`Connection`]. A mail server may look long at an email before it says yes.
const TIME_FOR_CONNECTION: Duration = Duration::from_mins(2);
/// The longest answer, in bytes.
const LONGEST_ANSWER: usize = 64 * 1024;

/// A host that a supplier may reach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Host {
    /// A name in ASCII, or an IP address.
    pub name: String,
    pub port: u16,
}

impl Host {
    /// A host that answers HTTPS.
    #[must_use]
    pub fn https(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            port: 443,
        }
    }
}

/// Where the connections go in a test, whatever host they ask for.
#[cfg(feature = "testing")]
#[derive(Debug, Clone)]
pub struct StandIn {
    pub address: SocketAddr,
    /// The only certificate authority to trust, in DER. Without it, the usual ones are trusted.
    pub trust: Option<Vec<u8>>,
    /// The time for a request or a connection.
    pub limit: Duration,
}

pub struct Network {
    hosts: Vec<Host>,
    http: reqwest::Client,
    tls: Arc<ClientConfig>,
    time_for_connection: Duration,
    /// Where to connect instead, in a test.
    instead: Option<SocketAddr>,
}

impl fmt::Debug for Network {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Network")
            .field("hosts", &self.hosts)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
    Delete,
}

/// A request over HTTPS.
pub struct Request<'a> {
    pub method: Method,
    pub host: &'a str,
    /// The parts of the path. Each is written so that it stays one part, whatever is in it.
    pub path: &'a [&'a str],
    pub headers: Vec<(&'static str, Secret)>,
    pub json: Option<serde_json::Value>,
}

/// Without the path, the headers and the body, which can have an address, a key and an email in them.
impl fmt::Debug for Request<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Request")
            .field("method", &self.method)
            .field("host", &self.host)
            .finish_non_exhaustive()
    }
}

/// The answer to a [`Request`]. It's never a redirect.
#[derive(Debug)]
pub struct Response(reqwest::Response);

impl Response {
    #[must_use]
    pub fn status(&self) -> u16 {
        self.0.status().as_u16()
    }

    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.0.headers().get(name)?.to_str().ok()
    }

    /// Read the rest of the answer.
    ///
    /// # Errors
    ///
    /// Fails when it's too long, or doesn't come to an end in time.
    pub async fn body(mut self) -> Result<Vec<u8>, NetworkError> {
        let mut body = Vec::new();
        while let Some(chunk) = self.0.chunk().await.map_err(|error| classify(&error))? {
            if body.len() + chunk.len() > LONGEST_ANSWER {
                return Err(NetworkError::TooLong);
            }
            body.extend_from_slice(&chunk);
        }
        Ok(body)
    }
}

impl Network {
    pub(crate) fn new(
        hosts: Vec<Host>,
        #[cfg(feature = "testing")] stand_in: Option<StandIn>,
    ) -> Result<Self, Box<dyn Error + Send + Sync>> {
        #[cfg(not(feature = "testing"))]
        let (trust, limit, instead) = (None, None, None);
        #[cfg(feature = "testing")]
        let (trust, limit, instead) = match stand_in {
            Some(stand_in) => (stand_in.trust, Some(stand_in.limit), Some(stand_in.address)),
            None => (None, None, None),
        };
        let tls = Arc::new(tls(trust)?);
        let mut for_http = (*tls).clone();
        for_http.alpn_protocols = vec![b"http/1.1".to_vec()];
        let mut http = reqwest::Client::builder()
            .tls_backend_preconfigured(for_http)
            .https_only(true)
            .http1_only()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .user_agent("Componentor")
            .connect_timeout(TIME_TO_CONNECT)
            .timeout(limit.unwrap_or(TIME_FOR_REQUEST));
        if let Some(address) = instead {
            for host in &hosts {
                http = http.resolve(&host.name, address);
            }
        }
        Ok(Self {
            hosts,
            http: http.build()?,
            tls,
            time_for_connection: limit.unwrap_or(TIME_FOR_CONNECTION),
            instead,
        })
    }

    fn check(&self, name: &str, port: u16) -> Result<(), NetworkError> {
        if self.hosts.iter().any(|host| host.name == name && host.port == port) {
            Ok(())
        } else {
            Err(NetworkError::NotAllowed)
        }
    }

    /// Ask over HTTPS.
    ///
    /// # Errors
    ///
    /// Fails when there is no answer, or it leads somewhere else.
    pub async fn request(&self, request: Request<'_>) -> Result<Response, NetworkError> {
        self.check(request.host, 443)?;
        let mut url =
            reqwest::Url::parse(&format!("https://{}/", request.host)).map_err(|_| NetworkError::NotAllowed)?;
        url.path_segments_mut()
            .map_err(|()| NetworkError::NotAllowed)?
            .clear()
            .extend(request.path);
        let method = match request.method {
            Method::Get => reqwest::Method::GET,
            Method::Post => reqwest::Method::POST,
            Method::Put => reqwest::Method::PUT,
            Method::Delete => reqwest::Method::DELETE,
        };
        let mut asked = self.http.request(method, url).header("accept", "application/json");
        for (name, value) in &request.headers {
            let mut value =
                reqwest::header::HeaderValue::from_str(value.expose()).map_err(|_| NetworkError::NotAllowed)?;
            value.set_sensitive(true);
            asked = asked.header(*name, value);
        }
        if let Some(json) = request.json {
            asked = asked.header("content-type", "application/json").body(json.to_string());
        }
        let response = asked.send().await.map_err(|error| classify(&error))?;
        if response.status().is_redirection() {
            return Err(NetworkError::Redirected);
        }
        Ok(Response(response))
    }

    /// Open a connection for a protocol other than HTTP. It isn't secure until [`Connection::secure`].
    ///
    /// # Errors
    ///
    /// Fails when nobody answers.
    pub async fn connect(&self, name: &str, port: u16) -> Result<Connection, NetworkError> {
        self.check(name, port)?;
        let ends = Instant::now() + self.time_for_connection;
        let limit = TIME_TO_CONNECT.min(self.time_for_connection);
        let connected = match self.instead {
            Some(address) => timeout(limit, TcpStream::connect(address)).await,
            None => timeout(limit, TcpStream::connect((name, port))).await,
        };
        let stream = connected
            .map_err(|_| NetworkError::Unreachable)?
            .map_err(|_| NetworkError::Unreachable)?;
        let local = stream
            .peer_addr()
            .is_ok_and(|peer| peer.ip().to_canonical().is_loopback());
        Ok(Connection {
            stream: BufReader::new(Box::new(stream)),
            tls: Arc::clone(&self.tls),
            name: name.to_owned(),
            local,
            ends,
        })
    }
}

fn tls(trust: Option<Vec<u8>>) -> Result<ClientConfig, Box<dyn Error + Send + Sync>> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let builder = ClientConfig::builder_with_provider(Arc::clone(&provider)).with_safe_default_protocol_versions()?;
    Ok(match trust {
        Some(authority) => {
            let mut roots = rustls::RootCertStore::empty();
            roots.add(authority.into())?;
            builder.with_root_certificates(roots).with_no_client_auth()
        }
        None => rustls_platform_verifier::BuilderVerifierExt::with_platform_verifier(builder)?.with_no_client_auth(),
    })
}

trait Stream: AsyncRead + AsyncWrite + Send + Sync + Unpin {}

impl<T: AsyncRead + AsyncWrite + Send + Sync + Unpin> Stream for T {}

/// An open connection, for as long as the time for all of it lasts.
pub struct Connection {
    stream: BufReader<Box<dyn Stream>>,
    tls: Arc<ClientConfig>,
    name: String,
    local: bool,
    ends: Instant,
}

impl fmt::Debug for Connection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Connection")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl Connection {
    /// Whether the other end is this computer.
    #[must_use]
    pub const fn is_local(&self) -> bool {
        self.local
    }

    /// Turn on TLS, and check that the other end has a certificate for the name we asked for.
    ///
    /// # Errors
    ///
    /// Fails when the certificate isn't right. Also when the other end has already said more than it was asked,
    /// because someone in between could have put that there.
    pub async fn secure(self) -> Result<Self, NetworkError> {
        if !self.stream.buffer().is_empty() {
            return Err(NetworkError::NotSecure);
        }
        let name = ServerName::try_from(self.name.clone()).map_err(|_| NetworkError::NotSecure)?;
        let secure = TlsConnector::from(Arc::clone(&self.tls)).connect(name, self.stream.into_inner());
        let stream = timeout_at(self.ends, secure)
            .await
            .map_err(|_| NetworkError::TimedOut)?
            .map_err(|_| NetworkError::NotSecure)?;
        Ok(Self {
            stream: BufReader::new(Box::new(stream)),
            tls: self.tls,
            name: self.name,
            local: self.local,
            ends: self.ends,
        })
    }

    /// Read one line, without its end.
    ///
    /// # Errors
    ///
    /// Fails when the line is too long, or doesn't come in time.
    pub async fn read_line(&mut self) -> Result<String, NetworkError> {
        let mut line = Vec::new();
        let read = async {
            loop {
                let found = self.stream.fill_buf().await?;
                if found.is_empty() {
                    return Err(io::Error::from(ErrorKind::UnexpectedEof));
                }
                let end = found.iter().position(|byte| *byte == b'\n');
                let taken = end.map_or(found.len(), |end| end + 1);
                line.extend_from_slice(&found[..taken]);
                self.stream.consume(taken);
                if end.is_some() || line.len() > LONGEST_ANSWER {
                    return Ok(());
                }
            }
        };
        timeout_at(self.ends, read)
            .await
            .map_err(|_| NetworkError::TimedOut)?
            .map_err(|_| NetworkError::Interrupted)?;
        if line.len() > LONGEST_ANSWER {
            return Err(NetworkError::TooLong);
        }
        Ok(String::from_utf8_lossy(&line).trim_end_matches(['\r', '\n']).to_owned())
    }

    /// Write all of this.
    ///
    /// # Errors
    ///
    /// Fails when the other end has gone, or doesn't take it in time.
    pub async fn write(&mut self, bytes: &[u8]) -> Result<(), NetworkError> {
        let write = async {
            self.stream.write_all(bytes).await?;
            self.stream.flush().await
        };
        timeout_at(self.ends, write)
            .await
            .map_err(|_| NetworkError::TimedOut)?
            .map_err(|_| NetworkError::Interrupted)
    }

    /// Write a line that may have a password in it, and wipe it from memory afterwards.
    ///
    /// # Errors
    ///
    /// Fails as [`write`](Self::write) does. Also when there is a line break in the line, because the rest of it would
    /// be another command.
    pub async fn write_line(&mut self, line: &str) -> Result<(), NetworkError> {
        if line.contains(['\r', '\n', '\0']) {
            return Err(NetworkError::NotAllowed);
        }
        let mut whole = Zeroizing::new(Vec::with_capacity(line.len() + 2));
        whole.extend_from_slice(line.as_bytes());
        whole.extend_from_slice(b"\r\n");
        self.write(&whole).await
    }
}

/// Why there is no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkError {
    /// No connection. Nothing was sent.
    Unreachable,
    /// The other end can't prove who it is, or can't be spoken to in secret. Nothing was sent.
    NotSecure,
    /// The answer didn't come in time.
    TimedOut,
    /// The connection was cut.
    Interrupted,
    /// The answer is too long.
    TooLong,
    /// The answer leads somewhere else. We never follow it.
    Redirected,
    /// The supplier may not go there, or send this.
    NotAllowed,
}

impl NetworkError {
    /// Whether the other end may have got what a [`Request`] sent.
    #[must_use]
    pub fn may_have_arrived(self) -> bool {
        matches!(self, Self::TimedOut | Self::Interrupted | Self::TooLong)
    }
}

impl fmt::Display for NetworkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unreachable => "the supplier can't be reached",
            Self::NotSecure => "there is no secure connection to the supplier, for example because of its certificate",
            Self::TimedOut => "the supplier didn't answer in time",
            Self::Interrupted => "the connection to the supplier was cut",
            Self::TooLong => "the answer of the supplier is too long",
            Self::Redirected => "the supplier sends us to another address",
            Self::NotAllowed => "the plugin may not do this",
        })
    }
}

impl Error for NetworkError {}

fn classify(error: &reqwest::Error) -> NetworkError {
    if is_about_tls(error) {
        NetworkError::NotSecure
    } else if error.is_connect() {
        NetworkError::Unreachable
    } else if error.is_timeout() {
        NetworkError::TimedOut
    } else {
        NetworkError::Interrupted
    }
}

fn is_about_tls(error: &(dyn Error + 'static)) -> bool {
    if error.is::<rustls::Error>() {
        return true;
    }
    // An I/O error skips the error it holds when it's asked for its source.
    let held = error.downcast_ref::<io::Error>().and_then(io::Error::get_ref);
    held.map(|held| held as &(dyn Error + 'static))
        .or_else(|| error.source())
        .is_some_and(is_about_tls)
}
