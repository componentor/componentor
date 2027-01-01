//! The internet, as a server on this computer plays it, for what this server fetches at an address that someone chose.
//! No test asks anyone outside. Next to it is a second server, which plays one inside the network that nobody may reach.

use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};

use app::outside::{Names, Outside};
use async_trait::async_trait;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Notify;

/// What a server that remembers something answers to a whole request.
pub type Plays = dyn Fn(&str) -> (u16, String) + Send + Sync;

/// What a server says to a path. The whole answer, or one that goes on forever or stops in the middle.
#[derive(Clone)]
pub enum Says {
    File(Vec<u8>),
    /// Go there instead.
    Go(String),
    Status(u16),
    /// The start of a picture, and then more of it without an end.
    Endless(Vec<u8>),
    /// The start of a file that is longer, and then nothing more, for as long as someone waits.
    Silence(Vec<u8>),
    /// Less than it promised.
    CutOff(Vec<u8>),
    /// All of the request itself, with a header that has a part of it.
    Echo,
    /// Half of a file, and the other half as soon as the test lets it go on.
    Pauses(Vec<u8>, Arc<Pause>),
    /// What it works out from the request.
    Plays(Arc<Plays>),
}

/// A moment in the middle of a file.
#[derive(Default)]
pub struct Pause {
    /// Half of it is sent.
    pub reached: Notify,
    pub go_on: Notify,
}

#[derive(Default)]
struct Known {
    /// Where each name leads, the first time and after that. The last one stays.
    names: BTreeMap<String, Vec<SocketAddr>>,
    pages: BTreeMap<String, Says>,
    /// Which names were looked up, and what was asked for with which headers.
    looked_up: Vec<String>,
    asked: Vec<String>,
}

#[derive(Clone)]
pub struct Internet {
    known: Arc<Mutex<Known>>,
    here: SocketAddr,
    inside: SocketAddr,
    /// How often someone came to the server inside.
    visits: Arc<Mutex<usize>>,
}

pub const PICTURES: &str = "pictures.example";

impl Internet {
    pub async fn start() -> Self {
        let here = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        // Not the address that stands in for the internet, so it's as private as it really is.
        let inside = match TcpListener::bind("[::1]:0").await {
            Ok(listener) => listener,
            Err(_) => TcpListener::bind("127.0.0.2:0").await.unwrap(),
        };
        let internet = Self {
            known: Arc::default(),
            here: here.local_addr().unwrap(),
            inside: inside.local_addr().unwrap(),
            visits: Arc::default(),
        };
        internet.name(PICTURES, &[internet.here]);
        internet.name("inside.example", &[internet.inside]);
        let known = Arc::clone(&internet.known);
        tokio::spawn(async move {
            while let Ok((stream, _)) = here.accept().await {
                tokio::spawn(answer(stream, Arc::clone(&known)));
            }
        });
        let visits = Arc::clone(&internet.visits);
        tokio::spawn(async move {
            while inside.accept().await.is_ok() {
                *visits.lock().unwrap() += 1;
            }
        });
        internet
    }

    /// A name that leads to these addresses, one after the other, each time that it's looked up.
    pub fn name(&self, name: &str, addresses: &[SocketAddr]) {
        self.known.lock().unwrap().names.insert(name.into(), addresses.to_vec());
    }

    /// The addresses of the two servers.
    pub fn servers(&self) -> (SocketAddr, SocketAddr) {
        (self.here, self.inside)
    }

    pub fn page(&self, path: &str, says: Says) {
        self.known.lock().unwrap().pages.insert(path.into(), says);
    }

    pub fn looked_up(&self) -> usize {
        self.known.lock().unwrap().looked_up.len()
    }

    /// Every request, with its headers.
    pub fn asked(&self) -> Vec<String> {
        self.known.lock().unwrap().asked.clone()
    }

    pub fn visits_inside(&self) -> usize {
        *self.visits.lock().unwrap()
    }

    pub fn outside(&self) -> Outside {
        let stand_in = IpAddr::V4(Ipv4Addr::LOCALHOST);
        Outside::played_by(stand_in, Arc::new(self.clone()))
    }
}

#[async_trait]
impl Names for Internet {
    async fn find(&self, name: &str, _: u16) -> Vec<SocketAddr> {
        let mut known = self.known.lock().unwrap();
        known.looked_up.push(name.into());
        let Some(addresses) = known.names.get_mut(name) else {
            return Vec::new();
        };
        if addresses.len() > 1 {
            vec![addresses.remove(0)]
        } else {
            addresses.clone()
        }
    }
}

async fn answer(mut stream: TcpStream, known: Arc<Mutex<Known>>) -> std::io::Result<()> {
    let mut request = Vec::new();
    while !request.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        if stream.read(&mut byte).await? == 0 {
            return Ok(());
        }
        request.push(byte[0]);
    }
    let length = String::from_utf8_lossy(&request).to_lowercase();
    let length = length
        .split("content-length: ")
        .nth(1)
        .and_then(|rest| rest.lines().next()?.parse().ok());
    let mut body = vec![0; length.unwrap_or(0)];
    stream.read_exact(&mut body).await?;
    request.extend(body);
    let request = String::from_utf8_lossy(&request).into_owned();
    let path = request.split(' ').nth(1).unwrap_or_default().to_owned();
    let says = {
        let mut known = known.lock().unwrap();
        known.asked.push(request.clone());
        // A page of its own for these questions, or the one for all.
        let page = known
            .pages
            .get(&path)
            .or_else(|| known.pages.get(path.split('?').next()?));
        page.cloned().unwrap_or(Says::Status(404))
    };
    let head = |status: u16, rest: &str| format!("HTTP/1.1 {status} X\r\nconnection: close\r\n{rest}\r\n");
    let file = |length: usize| head(200, &format!("content-type: image/png\r\ncontent-length: {length}\r\n"));
    match says {
        Says::File(bytes) => {
            stream.write_all(file(bytes.len()).as_bytes()).await?;
            stream.write_all(&bytes).await
        }
        Says::Echo => {
            let first = request.lines().find(|line| line.starts_with("authorization: "));
            let head = head(
                200,
                &format!(
                    "x-got: {}\r\ncontent-length: {}\r\n",
                    first.unwrap_or_default(),
                    request.len()
                ),
            );
            stream.write_all(head.as_bytes()).await?;
            stream.write_all(request.as_bytes()).await
        }
        Says::Go(there) => {
            let head = head(302, &format!("location: {there}\r\ncontent-length: 0\r\n"));
            stream.write_all(head.as_bytes()).await
        }
        Says::Status(status) => {
            let head = head(status, "content-length: 6\r\n");
            stream.write_all(head.as_bytes()).await?;
            stream.write_all(b"secret").await
        }
        Says::Endless(start) => {
            stream.write_all(head(200, "").as_bytes()).await?;
            stream.write_all(&start).await?;
            // It ends when nobody listens any more.
            loop {
                stream.write_all(&[7; 64 * 1024]).await?;
            }
        }
        Says::Silence(start) => {
            stream.write_all(file(start.len() + 1_000).as_bytes()).await?;
            stream.write_all(&start).await?;
            // Until the other one goes away.
            let _ = stream.read(&mut [0]).await?;
            Ok(())
        }
        Says::CutOff(start) => {
            stream.write_all(file(start.len() + 1_000).as_bytes()).await?;
            stream.write_all(&start).await
        }
        Says::Pauses(bytes, pause) => {
            let (one, other) = bytes.split_at(bytes.len() / 2);
            stream.write_all(file(bytes.len()).as_bytes()).await?;
            stream.write_all(one).await?;
            pause.reached.notify_one();
            pause.go_on.notified().await;
            stream.write_all(other).await
        }
        Says::Plays(plays) => {
            let (status, body) = plays(&request);
            let head = head(
                status,
                &format!("content-type: application/json\r\ncontent-length: {}\r\n", body.len()),
            );
            stream.write_all(head.as_bytes()).await?;
            stream.write_all(body.as_bytes()).await
        }
    }
}
