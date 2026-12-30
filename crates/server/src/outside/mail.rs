//! A connection to a mail server. It begins without TLS or with it, or gets it midway (STARTTLS). The certificate is always
//! checked here, and nobody can turn that off.

use std::io::{Error, ErrorKind};
use std::sync::Arc;
use std::time::Duration;

use rustls::ClientConfig;
use rustls::pki_types::ServerName;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::time::{Instant, timeout, timeout_at};
use tokio_rustls::TlsConnector;

use super::{Failed, Outside, inside, is_name};

/// The ports that mail servers take email on. With any port, a setting would be a way to knock on other doors.
const PORTS: [u16; 4] = [465, 587, 2525, 25];
const TIME_TO_LOOK: Duration = Duration::from_secs(3);
const TIME_TO_CONNECT: Duration = Duration::from_secs(10);
/// For all of it. A mail server may look long at an email before it says yes.
const IN_ALL: Duration = Duration::from_mins(2);
/// The longest line of an answer, in bytes.
const LONGEST: usize = 8 * 1024;

trait Stream: AsyncRead + AsyncWrite + Send + Sync + Unpin {}

impl<T: AsyncRead + AsyncWrite + Send + Sync + Unpin> Stream for T {}

/// An open one, for as long as the time for all of it lasts.
pub struct Mail {
    /// Nothing after something has failed.
    stream: Option<BufReader<Box<dyn Stream>>>,
    name: String,
    tls: Arc<ClientConfig>,
    is_secure: bool,
    is_inside: bool,
    ends: Instant,
}

impl std::fmt::Debug for Mail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Mail")
            .field("name", &self.name)
            .field("is_secure", &self.is_secure)
            .finish_non_exhaustive()
    }
}

impl Outside {
    /// Connect to a mail server on the internet, or to one inside that whoever runs the server allows by name and port.
    ///
    /// The name is looked up once, and the connection goes to the addresses that were checked. One that leads somewhere else
    /// the next time is checked again then. An allowed name can lead anywhere in the owner's own network, because whoever
    /// allowed it trusts it, but never to where a cloud keeps its keys.
    ///
    /// # Errors
    ///
    /// Fails when nobody is there who may be asked. [`Failed::Invalid`] is for a name or a port that can't be one.
    pub async fn mail(&self, name: &str, port: u16) -> Result<Mail, Failed> {
        let is_allowed = self.mail_servers.has(name, port);
        if !is_allowed && !is_name(name) {
            return Err(if inside::is_host(name) {
                Failed::Inside
            } else {
                Failed::Invalid
            });
        }
        if !is_allowed && !PORTS.contains(&port) {
            return Err(Failed::Invalid);
        }
        let tls = self.tls().map_err(|_| Failed::NotSecure)?;
        let connect = async {
            let mut found = self.names.find(name, port).await;
            let is_anywhere = !found.is_empty();
            found.retain(|found| self.is_outside(found.ip()) || (is_allowed && inside::can_be_at(found.ip())));
            if found.is_empty() && is_anywhere {
                return Err(Failed::Inside);
            }
            for address in found {
                if let Ok(stream) = TcpStream::connect(address).await {
                    return Ok(stream);
                }
            }
            Err(Failed::Unreachable)
        };
        let connected = timeout(TIME_TO_CONNECT, connect).await;
        let stream = connected.unwrap_or(Err(Failed::Unreachable))?;
        Ok(Mail {
            stream: Some(BufReader::new(Box::new(stream))),
            name: name.to_owned(),
            tls: Arc::new(tls),
            is_secure: false,
            is_inside: is_allowed,
            ends: Instant::now() + IN_ALL,
        })
    }

    /// What somebody can be told right away about a mail server that they have typed: [`Failed::Invalid`] when it can't be
    /// one, and [`Failed::Inside`] when it's in the server's own network and isn't allowed.
    ///
    /// # Errors
    ///
    /// When there is something to say.
    pub async fn check_mail_server(&self, name: &str) -> Result<(), Failed> {
        if self.mail_servers.has_name(name) {
            return Ok(());
        }
        if !is_name(name) {
            return Err(if inside::is_host(name) {
                Failed::Inside
            } else {
                Failed::Invalid
            });
        }
        let look = self.names.find(name, PORTS[0]);
        // One that isn't found now can be there later.
        let found = timeout(TIME_TO_LOOK, look).await.unwrap_or_default();
        if !found.is_empty() && !found.iter().any(|found| self.is_outside(found.ip())) {
            return Err(Failed::Inside);
        }
        Ok(())
    }

    fn tls(&self) -> Result<ClientConfig, rustls::Error> {
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let builder = ClientConfig::builder_with_provider(provider).with_safe_default_protocol_versions()?;
        Ok(match &self.trust {
            Some(authority) => {
                let mut roots = rustls::RootCertStore::empty();
                roots.add(authority.clone().into())?;
                builder.with_root_certificates(roots).with_no_client_auth()
            }
            None => {
                rustls_platform_verifier::BuilderVerifierExt::with_platform_verifier(builder)?.with_no_client_auth()
            }
        })
    }
}

impl Mail {
    #[must_use]
    pub const fn is_secure(&self) -> bool {
        self.is_secure
    }

    /// Whether it's in the owner's own network, where one without TLS can do.
    #[must_use]
    pub const fn is_inside(&self) -> bool {
        self.is_inside
    }

    /// Turn on TLS. Fails when the other end has already said more than it was asked: somebody in between could have put
    /// that there.
    ///
    /// # Errors
    ///
    /// Then the connection is over, as after every error here.
    pub async fn secure(&mut self) -> Result<(), Failed> {
        let stream = self.stream.take().ok_or(Failed::Interrupted)?;
        if self.is_secure || !stream.buffer().is_empty() {
            return Err(Failed::NotSecure);
        }
        let name = ServerName::try_from(self.name.clone()).map_err(|_| Failed::NotSecure)?;
        let connect = TlsConnector::from(Arc::clone(&self.tls)).connect(name, stream.into_inner());
        let stream = timeout_at(self.ends, connect).await.map_err(|_| Failed::TimedOut)?;
        let stream = stream.map_err(|_| Failed::NotSecure)?;
        self.stream = Some(BufReader::new(Box::new(stream)));
        self.is_secure = true;
        Ok(())
    }

    /// One line, without its end.
    ///
    /// # Errors
    ///
    /// When it's too long, or doesn't come in time.
    pub async fn read_line(&mut self) -> Result<String, Failed> {
        let mut stream = self.stream.take().ok_or(Failed::Interrupted)?;
        let mut line = Vec::new();
        let read = async {
            loop {
                let found = stream.fill_buf().await?;
                if found.is_empty() {
                    return Err(Error::from(ErrorKind::UnexpectedEof));
                }
                let end = found.iter().position(|byte| *byte == b'\n');
                let taken = end.map_or(found.len(), |end| end + 1);
                line.extend_from_slice(&found[..taken]);
                stream.consume(taken);
                if end.is_some() || line.len() > LONGEST {
                    return Ok(());
                }
            }
        };
        let read = timeout_at(self.ends, read).await.map_err(|_| Failed::TimedOut)?;
        read.map_err(|_| Failed::Interrupted)?;
        if line.len() > LONGEST {
            return Err(Failed::TooLong);
        }
        self.stream = Some(stream);
        Ok(String::from_utf8_lossy(&line).trim_end_matches(['\r', '\n']).to_owned())
    }

    /// Exactly these.
    ///
    /// # Errors
    ///
    /// When the other end is gone, or doesn't take them in time.
    pub async fn write(&mut self, bytes: &[u8]) -> Result<(), Failed> {
        let mut stream = self.stream.take().ok_or(Failed::Interrupted)?;
        let write = async {
            stream.write_all(bytes).await?;
            stream.flush().await
        };
        let written = timeout_at(self.ends, write).await.map_err(|_| Failed::TimedOut)?;
        written.map_err(|_| Failed::Interrupted)?;
        self.stream = Some(stream);
        Ok(())
    }
}
