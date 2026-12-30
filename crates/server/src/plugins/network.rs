//! How plugins reach others (record 0018, Decisions 22 and 23): the site asks, only where an administrator lets it, and it
//! puts the secrets in. The plugin never sees them, also not when the other end sends them back.

use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use componentor_plugin_host::limits::LONGEST;
use componentor_plugin_package::{Manifest, Permission};
use componentor_plugin_sdk::network::{Came, Method, NoAnswer, Part, Request, Response, Step, Words};
use futures_util::StreamExt as _;
use laravel::http::client::PendingRequest;
use laravel::http::client::reqwest::Url;
use serde_json::Value;

use super::questions::Answers;
use super::settings::{Kept, place};
use crate::outside::{self, Failed, Mail, Outside};

const IN_TIME: Duration = Duration::from_secs(30);
/// The most of an answer that is read, in bytes.
const MOST: usize = 512 * 1024;
/// The site says these itself.
const NOT_ITS_OWN: [&str; 9] = [
    "host",
    "content-length",
    "transfer-encoding",
    "connection",
    "upgrade",
    "te",
    "trailer",
    "expect",
    "accept-encoding",
];

impl From<Failed> for NoAnswer {
    fn from(failed: Failed) -> Self {
        match failed {
            Failed::Unreachable | Failed::Invalid => Self::Unreachable,
            Failed::Inside => Self::Inside,
            Failed::NotSecure => Self::NotSecure,
            Failed::TimedOut => Self::TimedOut,
            Failed::Interrupted => Self::Interrupted,
            Failed::TooLong => Self::TooLong,
        }
    }
}

/// Puts secrets in for one place, and remembers what to take out again.
struct Filler<'a> {
    manifest: &'a Manifest,
    kept: &'a Kept,
    place: Option<&'a str>,
    used: Vec<String>,
}

impl Filler<'_> {
    fn fill(&mut self, words: &Words) -> Result<String, String> {
        let mut text = String::new();
        for part in &words.0 {
            match part {
                Part::Text(part) => text.push_str(part),
                Part::Secret { secret } => {
                    let Some(place) = self.place else {
                        return Err("a secret can only go through a secure connection".to_owned());
                    };
                    let secret = self.kept.secret(self.manifest, secret, Some(place))?;
                    text.push_str(&secret);
                    self.used.push(secret);
                }
                Part::Base64 { base64 } => {
                    let secrets = self.used.len();
                    let encoded = STANDARD.encode(self.fill(base64)?);
                    text.push_str(&encoded);
                    if self.used.len() > secrets {
                        self.used.push(encoded);
                    }
                }
            }
        }
        Ok(text)
    }

    /// Whoever gives back the address has the secrets as they are written there.
    fn remember_as_in_an_address(&mut self) {
        let written: Vec<String> = self
            .used
            .iter()
            .map(|used| form_urlencoded::byte_serialize(used.as_bytes()).collect())
            .collect();
        self.used.extend(written);
        self.used.sort_unstable();
        self.used.dedup();
    }

    /// Take out what was put in, the longest first: one can be a part of another.
    fn take_out(&mut self, mut text: String) -> String {
        self.used.sort_by_key(|used| std::cmp::Reverse(used.len()));
        for used in self.used.iter().filter(|used| !used.is_empty()) {
            if text.contains(used.as_str()) {
                text = text.replace(used.as_str(), "***");
            }
        }
        text
    }
}

fn to_json<T: serde::Serialize>(came: Came<T>) -> laravel::Result<Result<Value, String>> {
    Ok(Ok(serde_json::to_value(came)?))
}

fn address(request: &Request) -> Result<Url, String> {
    let wrong = || "the request has an address that can't be one".to_owned();
    let mut url = Url::parse(&format!("https://{}/", request.host)).map_err(|_| wrong())?;
    if request.path.iter().any(|part| part == "." || part == "..") {
        return Err(wrong());
    }
    url.path_segments_mut()
        .map_err(|()| wrong())?
        .clear()
        .extend(&request.path);
    outside::address(url.as_str(), 8_000)
        .filter(|url| url.domain() == Some(&request.host))
        .ok_or_else(wrong)
}

/// One request over HTTPS.
pub(super) async fn request(call: &Answers, request: Request) -> laravel::Result<Result<Value, String>> {
    let permission = Permission::Network(request.host.clone());
    if let Err(no) = call.check(&permission) {
        return Ok(Err(no));
    }
    let place = permission.to_string();
    let kept = call.settings().await?;
    let mut filler = Filler {
        manifest: &call.manifest,
        kept,
        place: Some(&place),
        used: Vec::new(),
    };
    let filled = (|| {
        let mut url = address(&request)?;
        for (name, value) in &request.query {
            let value = filler.fill(value)?;
            url.query_pairs_mut().append_pair(name, &value);
            filler.remember_as_in_an_address();
        }
        let mut headers = Vec::new();
        for (name, value) in &request.headers {
            let name = name.to_ascii_lowercase();
            if NOT_ITS_OWN.contains(&name.as_str()) || name.starts_with("proxy-") {
                return Err(format!("the site writes the header `{name}` itself"));
            }
            headers.push((name, filler.fill(value)?));
        }
        let body = request.body.as_ref().map(|body| filler.fill(body)).transpose()?;
        Ok::<_, String>((url, headers, body))
    })();
    let (url, headers, body) = match filled {
        Ok(filled) => filled,
        Err(no) => return Ok(Err(no)),
    };
    if call.is_a_try {
        return to_json(Came::<Response>::None(NoAnswer::Unreachable));
    }
    let with = |mut asked: PendingRequest| {
        if let Some(body) = body {
            asked = asked.body(body, "text/plain; charset=utf-8");
        }
        headers
            .into_iter()
            .fold(asked, |asked, (name, value)| asked.header(&name, value))
    };
    let method = match request.method {
        Method::Get => laravel::http::Method::GET,
        Method::Post => laravel::http::Method::POST,
        Method::Put => laravel::http::Method::PUT,
        Method::Patch => laravel::http::Method::PATCH,
        Method::Delete => laravel::http::Method::DELETE,
    };
    let outside = laravel::resolve::<Outside>().await?;
    let answer = match outside.send(method, &url, IN_TIME, with).await {
        Ok(answer) => answer,
        Err(Failed::Invalid) => return Ok(Err("the request can't be sent like this".to_owned())),
        Err(failed) => return to_json(Came::<Response>::None(failed.into())),
    };
    if answer.status().is_redirection() {
        return to_json(Came::<Response>::None(NoAnswer::Redirected));
    }
    let status = answer.status().as_u16();
    let headers: Vec<_> = answer
        .headers()
        .iter()
        .map(|(name, value)| (name.to_string(), String::from_utf8_lossy(value.as_bytes()).into_owned()))
        .map(|(name, value)| (name, filler.take_out(value)))
        .collect();
    let (mut body, mut pieces) = (Vec::new(), answer.chunks());
    while let Some(piece) = pieces.next().await {
        let Ok(piece) = piece else {
            return to_json(Came::<Response>::None(NoAnswer::Interrupted));
        };
        body.extend_from_slice(&piece);
        if body.len() > MOST {
            return to_json(Came::<Response>::None(NoAnswer::TooLong));
        }
    }
    let body = filler.take_out(String::from_utf8_lossy(&body).into_owned());
    let answer = serde_json::to_value(Came::Answer(Response { status, headers, body }))?;
    // Some letters are longer in JSON.
    if answer.to_string().len() > LONGEST - 1_000 {
        return to_json(Came::<Response>::None(NoAnswer::TooLong));
    }
    Ok(Ok(answer))
}

/// The connection that a call has to a mail server.
pub(super) struct Open {
    mail: Mail,
    /// What its secrets must be for.
    place: String,
    /// The secrets that have gone through it.
    used: Vec<String>,
}

/// One step with a mail server.
pub(super) async fn mail(call: &Answers, step: Step) -> laravel::Result<Result<Value, String>> {
    let mut open = call.mail.lock().await;
    if let Step::Open(setting, port) = step {
        let permission = Permission::MailServer(setting.clone());
        if let Err(no) = call.check(&permission) {
            return Ok(Err(no));
        }
        let now = call.settings().await?.now(&call.manifest);
        let (Some(host), Some(place)) = (now.get(&setting), place(&permission, &now)) else {
            return Ok(Err(format!("nobody has typed the setting `{setting}`")));
        };
        *open = None;
        if call.is_a_try {
            return to_json(Came::<bool>::None(NoAnswer::Unreachable));
        }
        let outside = laravel::resolve::<Outside>().await?;
        return match outside.mail(host, port).await {
            Ok(mail) => {
                let is_inside = mail.is_inside();
                *open = Some(Open {
                    mail,
                    place,
                    used: Vec::new(),
                });
                to_json(Came::Answer(is_inside))
            }
            Err(Failed::Invalid) => Ok(Err("a mail server can't be there".to_owned())),
            Err(failed) => to_json(Came::<bool>::None(failed.into())),
        };
    }
    let Some(Open { mail, place, used }) = &mut *open else {
        return Ok(Err("there is no connection".to_owned()));
    };
    let mut filler = Filler {
        manifest: &call.manifest,
        kept: call.settings().await?,
        place: mail.is_secure().then_some(place.as_str()),
        used: std::mem::take(used),
    };
    let done = match step {
        Step::Open(..) => Ok(Value::Null),
        Step::Secure => mail.secure().await.map(|()| Value::Null),
        Step::ReadLine => mail.read_line().await.map(|line| filler.take_out(line).into()),
        Step::Write(words) => match filler.fill(&words) {
            Ok(text) => mail.write(text.as_bytes()).await.map(|()| Value::Null),
            Err(no) => return Ok(Err(no)),
        },
    };
    *used = filler.used;
    to_json(done.map_or_else(|failed| Came::None(failed.into()), Came::Answer))
}
