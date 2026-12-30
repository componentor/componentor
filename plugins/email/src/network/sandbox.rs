//! The same through the site. It never gets a key: it says where one goes (record 0018, Decision 23).

use componentor_plugin_sdk::network::{self as site, NoAnswer};

use super::{Host, Method, NetworkError, Request};
use crate::Words;

/// The setting in which the owner types the mail server. The plugin has a permission for whatever is in it.
const MAIL_SERVER: &str = "smtp_host";

impl From<NoAnswer> for NetworkError {
    fn from(why: NoAnswer) -> Self {
        match why {
            NoAnswer::Unreachable => Self::Unreachable,
            NoAnswer::Inside => Self::Inside,
            NoAnswer::NotSecure => Self::NotSecure,
            NoAnswer::TimedOut => Self::TimedOut,
            NoAnswer::Interrupted => Self::Interrupted,
            NoAnswer::TooLong => Self::TooLong,
            NoAnswer::Redirected => Self::Redirected,
        }
    }
}

fn came<T>(asked: Result<Result<T, NoAnswer>, componentor_plugin_sdk::Error>) -> Result<T, NetworkError> {
    asked.map_err(|_| NetworkError::NotAllowed)?.map_err(Into::into)
}

/// The site checks the hosts, and also here nothing else is asked for.
#[derive(Debug)]
pub struct Network {
    hosts: Vec<Host>,
}

#[derive(Debug)]
pub struct Response(site::Response);

impl Response {
    #[must_use]
    pub fn status(&self) -> u16 {
        self.0.status
    }

    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        let mut headers = self.0.headers.iter();
        headers
            .find(|(one, _)| one.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    #[allow(clippy::unused_async)] // As the other one.
    pub async fn body(self) -> Result<Vec<u8>, NetworkError> {
        Ok(self.0.body.into_bytes())
    }
}

#[allow(clippy::unused_async)]
impl Network {
    pub const fn new(hosts: Vec<Host>) -> Result<Self, NetworkError> {
        Ok(Self { hosts })
    }

    fn check(&self, name: &str, port: u16) -> Result<(), NetworkError> {
        let is_ours = self.hosts.iter().any(|host| host.name == name && host.port == port);
        is_ours.then_some(()).ok_or(NetworkError::NotAllowed)
    }

    pub async fn request(&self, request: Request<'_>) -> Result<Response, NetworkError> {
        self.check(request.host, 443)?;
        let path = request.path.iter().copied();
        let mut asked = match request.method {
            Method::Get => site::Request::get(request.host, path),
            Method::Post => site::Request::post(request.host, path),
            Method::Put => site::Request::put(request.host, path),
            Method::Delete => site::Request::delete(request.host, path),
        }
        .header("accept", "application/json");
        for (name, value) in request.headers {
            asked = asked.header(name, value.into_site());
        }
        if let Some(json) = &request.json {
            asked = asked.json(json);
        }
        came(asked.send()).map(Response)
    }

    pub async fn connect(&self, name: &str, port: u16) -> Result<Connection, NetworkError> {
        self.check(name, port)?;
        came(site::Connection::open(MAIL_SERVER, port)).map(Connection)
    }
}

#[derive(Debug)]
pub struct Connection(site::Connection);

#[allow(clippy::unused_async)]
impl Connection {
    /// In the site's own network, where whoever runs the server has allowed it.
    #[must_use]
    pub const fn is_local(&self) -> bool {
        self.0.is_inside()
    }

    pub async fn secure(mut self) -> Result<Self, NetworkError> {
        came(self.0.secure())?;
        Ok(self)
    }

    pub async fn read_line(&mut self) -> Result<String, NetworkError> {
        came(self.0.read_line())
    }

    pub async fn write(&mut self, bytes: &[u8]) -> Result<(), NetworkError> {
        let text = std::str::from_utf8(bytes).map_err(|_| NetworkError::NotAllowed)?;
        came(self.0.write(text))
    }

    pub async fn write_line(&mut self, line: impl Into<Words>) -> Result<(), NetworkError> {
        let mut line = line.into();
        if line.has_line_break() {
            return Err(NetworkError::NotAllowed);
        }
        line = line.and("\r\n");
        came(self.0.write(line.into_site()))
    }
}
