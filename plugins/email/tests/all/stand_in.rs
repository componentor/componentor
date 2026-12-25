//! Servers that pretend to be a supplier.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use componentor_email::StandIn;
use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair};
use rustls::ServerConfig;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

/// Long enough for a slow computer.
pub const PATIENT: Duration = Duration::from_secs(20);
/// For what never comes, but long enough for all that comes before it.
pub const IMPATIENT: Duration = Duration::from_secs(2);

pub trait Stream: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Stream for T {}

/// A server's certificate for one name, and the authority that made it.
pub struct Certificate {
    acceptor: TlsAcceptor,
    pub authority: Vec<u8>,
}

impl Certificate {
    pub fn of(name: &str) -> Self {
        Self::made(name, false)
    }

    pub fn expired(name: &str) -> Self {
        Self::made(name, true)
    }

    fn made(name: &str, expired: bool) -> Self {
        let mut authority = CertificateParams::new(Vec::<String>::new()).unwrap();
        authority.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        let authority_key = KeyPair::generate().unwrap();
        let authority_certificate = authority.self_signed(&authority_key).unwrap();
        let issuer = Issuer::new(authority, authority_key);
        let mut params = CertificateParams::new(vec![name.to_owned()]).unwrap();
        if expired {
            params.not_after = rcgen::date_time_ymd(2020, 1, 1);
        }
        let key = KeyPair::generate().unwrap();
        let certificate = params.signed_by(&key, &issuer).unwrap();
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![certificate.der().clone()], key.serialize_der().try_into().unwrap())
            .unwrap();
        Self {
            acceptor: TlsAcceptor::from(Arc::new(config)),
            authority: authority_certificate.der().to_vec(),
        }
    }
}

/// How the pretend web server answers.
#[derive(Clone)]
pub enum Reply {
    /// Exactly this.
    Says(String),
    /// Nothing, but it stays on the line.
    Silent,
    /// It hangs up once it has read the request.
    HangsUp,
    /// This, and then words without end.
    Endless(String),
}

impl Reply {
    pub fn status(status: u16) -> Self {
        Self::with(status, "", "")
    }

    pub fn with(status: u16, headers: &str, body: &str) -> Self {
        Self::Says(format!(
            "HTTP/1.1 {status} Any\r\n{headers}content-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        ))
    }
}

#[derive(Debug, Clone)]
pub struct Asked {
    pub line: String,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

/// A pretend web server with TLS.
pub struct Web {
    pub address: SocketAddr,
    authority: Vec<u8>,
    asked: Arc<Mutex<Vec<Asked>>>,
}

impl Web {
    /// Each request gets the next reply, and the last one again after that.
    pub async fn start(certificate: Certificate, replies: Vec<Reply>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let asked = Arc::<Mutex<Vec<Asked>>>::default();
        let web = Self {
            address: listener.local_addr().unwrap(),
            authority: certificate.authority,
            asked: Arc::clone(&asked),
        };
        tokio::spawn(async move {
            loop {
                let (stream, _) = listener.accept().await.unwrap();
                let (acceptor, asked, replies) = (certificate.acceptor.clone(), Arc::clone(&asked), replies.clone());
                tokio::spawn(async move {
                    let Ok(stream) = acceptor.accept(stream).await else {
                        return;
                    };
                    let mut stream = BufReader::new(stream);
                    let Some(request) = read_request(&mut stream).await else {
                        return;
                    };
                    let reply = {
                        let mut asked = asked.lock().unwrap();
                        asked.push(request);
                        replies[(asked.len() - 1).min(replies.len() - 1)].clone()
                    };
                    match reply {
                        Reply::Says(text) => {
                            let _ = stream.write_all(text.as_bytes()).await;
                            let _ = stream.shutdown().await;
                        }
                        Reply::Silent => std::future::pending().await,
                        Reply::HangsUp => {}
                        Reply::Endless(start) => {
                            let _ = stream.write_all(start.as_bytes()).await;
                            while stream.write_all(&[b'a'; 4096]).await.is_ok() {}
                        }
                    }
                });
            }
        });
        web
    }

    pub fn stand_in(&self, limit: Duration) -> StandIn {
        StandIn {
            address: self.address,
            trust: Some(self.authority.clone()),
            limit,
        }
    }

    pub fn asked(&self) -> Vec<Asked> {
        self.asked.lock().unwrap().clone()
    }
}

async fn read_request(stream: &mut (impl AsyncBufReadExt + Unpin)) -> Option<Asked> {
    let mut first = String::new();
    stream.read_line(&mut first).await.ok()?;
    let mut headers = HashMap::new();
    loop {
        let mut line = String::new();
        stream.read_line(&mut line).await.ok()?;
        let Some((name, value)) = line.trim_end().split_once(": ") else {
            break;
        };
        headers.insert(name.to_ascii_lowercase(), value.to_owned());
    }
    let length = headers
        .get("content-length")
        .map_or(0, |length| length.parse().unwrap());
    let mut body = vec![0; length];
    stream.read_exact(&mut body).await.ok()?;
    Some(Asked {
        line: first.trim_end().to_owned(),
        headers,
        body,
    })
}

/// How the pretend mail server behaves. Everything it isn't told, it does right.
#[derive(Clone, Default)]
pub struct Manners {
    /// TLS from the start.
    pub secure: bool,
    /// What it offers before and after TLS is on, one per line.
    pub offers: &'static str,
    pub offers_secured: &'static str,
    /// What it says instead, by the word that begins the command. `hello` is the greeting, and `.` the end of an
    /// email. An empty one means that it hangs up, and `...` that it never answers.
    pub instead: Vec<(&'static str, String)>,
}

/// A pretend mail server.
pub struct Mail {
    pub address: SocketAddr,
    authority: Vec<u8>,
    heard: Arc<Mutex<Vec<String>>>,
}

impl Mail {
    pub async fn start(certificate: Certificate, manners: Manners) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let heard = Arc::<Mutex<Vec<String>>>::default();
        let mail = Self {
            address: listener.local_addr().unwrap(),
            authority: certificate.authority,
            heard: Arc::clone(&heard),
        };
        tokio::spawn(async move {
            loop {
                let (stream, _) = listener.accept().await.unwrap();
                let (acceptor, heard, manners) = (certificate.acceptor.clone(), Arc::clone(&heard), manners.clone());
                tokio::spawn(async move {
                    let mut stream: Box<dyn Stream> = Box::new(stream);
                    let mut secured = manners.secure;
                    if secured {
                        let Ok(secure) = acceptor.accept(stream).await else {
                            return;
                        };
                        stream = Box::new(secure);
                    }
                    if !say(&mut stream, &manners, "hello", "220 hi\r\n").await {
                        return;
                    }
                    let mut stream = BufReader::new(stream);
                    loop {
                        let mut line = String::new();
                        if stream.read_line(&mut line).await.unwrap_or(0) == 0 {
                            return;
                        }
                        let line = line.trim_end().to_owned();
                        heard.lock().unwrap().push(line.clone());
                        let word = line.split(' ').next().unwrap().to_owned();
                        let usual = match word.as_str() {
                            "EHLO" => {
                                let offers = if secured {
                                    manners.offers_secured
                                } else {
                                    manners.offers
                                };
                                let mut lines = String::from("250-hi\r\n");
                                for offer in offers.lines() {
                                    lines += &format!("250-{offer}\r\n");
                                }
                                lines + "250 HELP\r\n"
                            }
                            "DATA" => "354 go on\r\n".into(),
                            "STARTTLS" => "220 go on\r\n".into(),
                            "AUTH" if line == "AUTH LOGIN" => "334 VXNlcm5hbWU6\r\n".into(),
                            "AUTH" => "235 welcome\r\n".into(),
                            _ => "250 fine\r\n".to_owned(),
                        };
                        if !say(stream.get_mut(), &manners, &word, &usual).await {
                            return;
                        }
                        match line.as_str() {
                            "STARTTLS" => {
                                let Ok(secure) = acceptor.accept(stream.into_inner()).await else {
                                    return;
                                };
                                stream = BufReader::new(Box::new(secure));
                                secured = true;
                            }
                            "AUTH LOGIN" => {
                                for answer in ["334 UGFzc3dvcmQ6\r\n", "235 welcome\r\n"] {
                                    let mut line = String::new();
                                    stream.read_line(&mut line).await.unwrap();
                                    heard.lock().unwrap().push(line.trim_end().to_owned());
                                    stream.get_mut().write_all(answer.as_bytes()).await.unwrap();
                                }
                            }
                            "DATA" => {
                                let mut email = String::new();
                                loop {
                                    let mut line = String::new();
                                    if stream.read_line(&mut line).await.unwrap_or(0) == 0 {
                                        return;
                                    }
                                    if line == ".\r\n" {
                                        break;
                                    }
                                    email += &line;
                                }
                                heard.lock().unwrap().push(email);
                                if !say(stream.get_mut(), &manners, ".", "250 queued\r\n").await {
                                    return;
                                }
                            }
                            _ => {}
                        }
                    }
                });
            }
        });
        mail
    }

    pub fn stand_in(&self, limit: Duration) -> StandIn {
        StandIn {
            address: self.address,
            trust: Some(self.authority.clone()),
            limit,
        }
    }

    pub fn heard(&self) -> Vec<String> {
        self.heard.lock().unwrap().clone()
    }
}

/// Whether to go on.
async fn say(stream: &mut Box<dyn Stream>, manners: &Manners, word: &str, usual: &str) -> bool {
    let instead = manners.instead.iter().find(|(other, _)| *other == word);
    let text = instead.map_or(usual, |(_, text)| text);
    match text {
        "" => false,
        "..." => std::future::pending().await,
        text if text.ends_with('…') => {
            let text = text.trim_end_matches('…');
            while stream.write_all(text.as_bytes()).await.is_ok() {}
            false
        }
        text => stream.write_all(text.as_bytes()).await.is_ok() && stream.flush().await.is_ok(),
    }
}
