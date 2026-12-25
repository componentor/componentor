//! SMTP, which almost every supplier and mail server speaks (RFC 5321, and RFC 3207, 4616, 4954 and 8314).

use std::net::IpAddr;
use std::time::{Duration, SystemTime};

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use mail_builder::MessageBuilder;
use mail_builder::headers::date::Date;
use mail_builder::headers::message_id::MessageId;
use zeroize::Zeroizing;

use crate::message::domain_in_ascii;
use crate::{
    Abilities, Address, Checked, Connection, Context, Host, Kind, NetworkError, Outcome, Problem, Reason, Setting,
    Settings, SettingsError, Supplier, Wrong,
};

/// The ports that mail servers take email on. With any port, this setting would be a way to knock on other doors.
const PORTS: [u16; 4] = [465, 587, 2525, 25];
/// The lines of one answer. A server that lists all it can do needs a few dozen.
const MOST_LINES: usize = 200;

#[derive(Debug, Clone, Copy)]
pub struct Smtp;

#[async_trait]
impl Supplier for Smtp {
    fn slug(&self) -> &'static str {
        "smtp"
    }

    fn name(&self) -> &'static str {
        "SMTP"
    }

    fn settings(&self) -> &'static [Setting] {
        const {
            &[
                Setting {
                    key: "host",
                    label: "Server",
                    kind: Kind::Text,
                    required: true,
                },
                Setting {
                    key: "port",
                    label: "Port",
                    kind: Kind::Text,
                    required: true,
                },
                Setting {
                    key: "security",
                    label: "Security",
                    kind: Kind::Choice(&["starttls", "tls", "none"]),
                    required: true,
                },
                Setting {
                    key: "username",
                    label: "Username",
                    kind: Kind::Text,
                    required: false,
                },
                Setting {
                    key: "password",
                    label: "Password",
                    kind: Kind::Secret,
                    required: false,
                },
            ]
        }
    }

    fn check(&self, settings: &Settings, development: bool) -> Result<(), SettingsError> {
        let wrong = |setting, wrong| Err(SettingsError::new(setting, wrong));
        let Some(host) = host(settings) else {
            return wrong("host", Wrong::NotValid);
        };
        let local = development && is_local(&host.name);
        if host.port == 0 || !(local || PORTS.contains(&host.port)) {
            return wrong("port", Wrong::NotValid);
        }
        if settings.get("security") == Some("none") && !local {
            return wrong("security", Wrong::NotSecure);
        }
        match (settings.get("username"), settings.secret("password")) {
            (Some(_), None) => wrong("password", Wrong::Missing),
            (None, Some(_)) => wrong("username", Wrong::Missing),
            _ => Ok(()),
        }
    }

    fn hosts(&self, settings: &Settings) -> Vec<Host> {
        host(settings).into_iter().collect()
    }

    fn abilities(&self, _: &Settings) -> Abilities {
        Abilities {
            delivers: true,
            // A server that takes an email and can't deliver it writes to the sender, which nobody reads here.
            reports_failures: false,
            forgets: false,
            skips_repeats: false,
        }
    }

    async fn send(&self, context: &Context<'_>, message: &Checked) -> Outcome {
        match deliver(context, message).await {
            Ok(()) => Outcome::Accepted {
                id: Some(message.id.clone()),
            },
            Err(outcome) => outcome.0,
        }
    }
}

/// The outcome when it stops halfway.
struct Stopped(Outcome);

impl<R: Into<Reason>> From<R> for Stopped {
    fn from(reason: R) -> Self {
        Self(Outcome::TryAgain {
            after: None,
            maybe_sent: false,
            reason: reason.into(),
        })
    }
}

fn host(settings: &Settings) -> Option<Host> {
    let name = settings.get("host")?;
    Some(Host {
        name: match name.parse::<IpAddr>() {
            Ok(ip) => ip.to_string(),
            Err(_) => domain_in_ascii(name)?,
        },
        port: settings.get("port")?.parse().ok()?,
    })
}

fn is_local(name: &str) -> bool {
    name == "localhost" || name.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

async fn deliver(context: &Context<'_>, message: &Checked) -> Result<(), Stopped> {
    let settings = context.settings;
    let host = host(settings).ok_or(Problem::NotSet)?;
    let ours = message
        .from
        .email
        .rsplit_once('@')
        .map_or("localhost", |(_, domain)| domain);
    let hello = format!("EHLO {ours}");

    let mut connection = context.network.connect(&host.name, host.port).await?;
    let security = settings.get("security").unwrap_or("starttls");
    match security {
        "tls" => connection = connection.secure().await?,
        // Checked with the settings too, but `localhost` can mean another computer.
        "none" if !(context.development && connection.is_local()) => return Err(NetworkError::NotSecure.into()),
        _ => {}
    }
    let greeting = read(&mut connection).await?;
    greeting.expect(220)?;
    let mut offers = say(&mut connection, &hello).await?;
    offers.expect(250)?;
    if security == "starttls" {
        // Without it, someone in between may have taken it away. So never go on in plain text.
        if offers.offer("STARTTLS").is_none() {
            return Err(NetworkError::NotSecure.into());
        }
        let ready = say(&mut connection, "STARTTLS").await?;
        ready.expect(220)?;
        connection = connection.secure().await?;
        // What it said before could be from anyone.
        offers = say(&mut connection, &hello).await?;
        offers.expect(250)?;
    }
    if let (Some(username), Some(password)) = (settings.get("username"), settings.secret("password")) {
        sign_in(&mut connection, &offers, username, password.expose()).await?;
    }

    let answer = say(&mut connection, &format!("MAIL FROM:<{}>", message.from.email)).await?;
    match answer.code {
        530 => return Err(answer.because(Problem::Key).into()),
        // It's about us or the sender, not about this email.
        500..=599 => return Err(answer.because(Problem::NotAllowed).into()),
        _ => answer.expect(250)?,
    }
    let answer = say(&mut connection, &format!("RCPT TO:<{}>", message.to.email)).await?;
    match answer.code {
        // 251: it will forward it.
        250 | 251 => {}
        // 5.7.x is about what we may do, such as "relaying denied".
        500..=599 if answer.is_about_rights() => return Err(answer.because(Problem::NotAllowed).into()),
        500..=599 => return Err(answer.refused(Problem::Address)),
        _ => answer.expect(250)?,
    }
    let answer = say(&mut connection, "DATA").await?;
    match answer.code {
        500..=599 => return Err(answer.refused(Problem::Rejected)),
        _ => answer.expect(354)?,
    }
    connection.write(&content(message, ours)?).await?;

    // From here on, the server may have it even if we never hear so.
    let maybe_sent = |error: NetworkError| {
        Stopped(Outcome::TryAgain {
            after: None,
            maybe_sent: true,
            reason: error.into(),
        })
    };
    connection.write_line(".").await.map_err(maybe_sent)?;
    let answer = read(&mut connection).await.map_err(|unread| match unread {
        Unread::Lost(error) => maybe_sent(error),
        Unread::Nonsense => Stopped(Outcome::TryAgain {
            after: None,
            maybe_sent: true,
            reason: Problem::Unexpected.into(),
        }),
    })?;
    match answer.code {
        552 => return Err(answer.refused(Problem::TooLarge)),
        500..=599 => return Err(answer.refused(Problem::Rejected)),
        _ => answer.expect(250)?,
    }
    // It's sent, whatever comes now.
    let _ = connection.write_line("QUIT").await;
    Ok(())
}

async fn sign_in(connection: &mut Connection, offers: &Answer, username: &str, password: &str) -> Result<(), Stopped> {
    let ways = offers.offer("AUTH").unwrap_or_default().to_ascii_uppercase();
    let offered = |way: &str| ways.split_ascii_whitespace().any(|other| other == way);
    let encoded = |text: &str| Zeroizing::new(STANDARD.encode(text));
    let answer = if offered("PLAIN") {
        let both = Zeroizing::new(format!("\0{username}\0{password}"));
        let line = Zeroizing::new(format!("AUTH PLAIN {}", *encoded(&both)));
        say(connection, &line).await?
    } else if offered("LOGIN") {
        for line in ["AUTH LOGIN", &encoded(username)] {
            let answer = say(connection, line).await?;
            match answer.code {
                500..=599 => return Err(answer.because(Problem::Key).into()),
                _ => answer.expect(334)?,
            }
        }
        say(connection, &encoded(password)).await?
    } else {
        return Err(Problem::Key.into());
    };
    match answer.code {
        500..=599 => Err(answer.because(Problem::Key).into()),
        _ => answer.expect(235),
    }
}

/// The email as a mail server gets it, except for the line that ends it.
fn content(message: &Checked, domain: &str) -> Result<Vec<u8>, Stopped> {
    let address = |address: &Address| {
        mail_builder::headers::address::Address::new_address(address.name.clone(), address.email.clone())
    };
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or(Duration::ZERO);
    let mut builder = MessageBuilder::new()
        // The same at each try, so that a program that reads email can see that it's the same one.
        .message_id(MessageId::new(format!("{}@{domain}", message.id)))
        .date(Date::new(now.as_secs().try_into().unwrap_or_default()))
        .from(address(&message.from))
        .to(address(&message.to))
        .subject(message.subject.as_str())
        .text_body(message.text.as_str());
    if let Some(reply_to) = &message.reply_to {
        builder = builder.reply_to(address(reply_to));
    }
    if let Some(html) = &message.html {
        builder = builder.html_body(html.as_str());
    }
    let written = builder.write_to_vec().map_err(|_| Problem::Unexpected)?;
    Ok(for_the_wire(&written))
}

/// Give every line the end that SMTP knows, and a second dot to each that begins with one. A lone line break or dot
/// could otherwise end the email early, and what follows would be read as commands.
fn for_the_wire(written: &[u8]) -> Vec<u8> {
    let mut wire = Vec::with_capacity(written.len() + written.len() / 50 + 2);
    let mut bytes = written.iter().copied().peekable();
    let mut starts = true;
    while let Some(byte) = bytes.next() {
        match byte {
            b'\r' | b'\n' => {
                if byte == b'\r' {
                    bytes.next_if_eq(&b'\n');
                }
                wire.extend_from_slice(b"\r\n");
                starts = true;
            }
            _ => {
                if starts && byte == b'.' {
                    wire.push(b'.');
                }
                wire.push(byte);
                starts = false;
            }
        }
    }
    if !starts {
        wire.extend_from_slice(b"\r\n");
    }
    wire
}

/// What the server said.
struct Answer {
    code: u16,
    /// Its lines, without the code.
    lines: Vec<String>,
}

enum Unread {
    Lost(NetworkError),
    Nonsense,
}

impl From<Unread> for Stopped {
    fn from(unread: Unread) -> Self {
        match unread {
            Unread::Lost(error) => error.into(),
            Unread::Nonsense => Problem::Unexpected.into(),
        }
    }
}

async fn say(connection: &mut Connection, line: &str) -> Result<Answer, Stopped> {
    connection.write_line(line).await?;
    Ok(read(connection).await?)
}

async fn read(connection: &mut Connection) -> Result<Answer, Unread> {
    let mut lines = Vec::new();
    loop {
        let line = connection.read_line().await.map_err(Unread::Lost)?;
        let (code, rest) = line.split_at_checked(3).ok_or(Unread::Nonsense)?;
        let code = match code.parse() {
            Ok(code @ 200..=599) => code,
            _ => return Err(Unread::Nonsense),
        };
        let more = rest.starts_with('-');
        if !(more || rest.is_empty() || rest.starts_with(' ')) {
            return Err(Unread::Nonsense);
        }
        lines.push(rest.get(1..).unwrap_or_default().to_owned());
        if !more {
            return Ok(Answer { code, lines });
        }
        if lines.len() == MOST_LINES {
            return Err(Unread::Lost(NetworkError::TooLong));
        }
    }
}

impl Answer {
    /// What the server says about something it can do, or `None` when it can't.
    fn offer(&self, name: &str) -> Option<&str> {
        self.lines.iter().skip(1).find_map(|line| {
            let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
            word.eq_ignore_ascii_case(name).then_some(rest)
        })
    }

    fn is_about_rights(&self) -> bool {
        self.lines[0].starts_with("5.7.")
    }

    const fn because(&self, problem: Problem) -> Reason {
        Reason {
            problem,
            code: Some(self.code),
        }
    }

    const fn refused(&self, problem: Problem) -> Stopped {
        Stopped(Outcome::Refused {
            reason: self.because(problem),
        })
    }

    fn expect(&self, code: u16) -> Result<(), Stopped> {
        if self.code == code {
            return Ok(());
        }
        let problem = match self.code {
            421 | 450..=452 => Problem::Busy,
            400..=599 => Problem::Supplier,
            _ => Problem::Unexpected,
        };
        Err(self.because(problem).into())
    }
}

#[cfg(test)]
mod tests {
    use super::for_the_wire;

    #[test]
    fn nothing_in_an_email_can_end_it() {
        for (written, wire) in [
            ("a\r\n.\r\nb\r\n", "a\r\n..\r\nb\r\n"),
            ("a\n.\nb", "a\r\n..\r\nb\r\n"),
            ("a\r.\rb", "a\r\n..\r\nb\r\n"),
            ("a\n.\r\nb", "a\r\n..\r\nb\r\n"),
            ("a\r\n.\nb", "a\r\n..\r\nb\r\n"),
            (".a.\n..b", "..a.\r\n...b\r\n"),
            ("a\r\r\nb", "a\r\n\r\nb\r\n"),
            ("", ""),
        ] {
            assert_eq!(for_the_wire(written.as_bytes()), wire.as_bytes(), "{written:?}");
        }
    }
}
