//! Signing in with an account at componentor.com, for a site that has one there (record 0011, Decision 2).
//!
//! 1. This site makes a secret, keeps it in the browser's session, and sends the browser there with its hash.
//! 2. There, somebody is signed in or signs in, and comes back with a code that works once, for a minute.
//! 3. This server asks there who came with the code, and shows the secret.
//!
//! What it hears is the ID of an account and nothing that lasts. The answer is read as if a stranger had written it.

use std::net::IpAddr;
use std::time::Duration;

use componentor_accounts::session;
use componentor_core::access::identities;
use componentor_core::access::users::address;
use componentor_store_laravel::LaravelStore;
use futures_util::StreamExt as _;
use laravel::config::config;
use laravel::http::client::reqwest::redirect;
use laravel::http::{StatusCode, client};
use laravel::str::{Uuid, random};
use serde::{Deserialize, Serialize};

use super::setup::{self, Finished, Site};
use super::{Newcomer, WayIn, is_user, name};
use crate::changes;
use crate::config::sign_in::SignIn;
use crate::languages::Language;

/// What the log and `user_identities.provider` call it.
pub const KEY: &str = "componentor";

const IN_TIME: Duration = Duration::from_secs(10);
/// The answer has a handful of short texts.
const MOST_BYTES: usize = 5000;

/// Where to go, and what this site is called there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct There {
    from: String,
    asks: String,
    site: Uuid,
}

/// Nothing when this site has no account there to sign in with.
#[must_use]
pub fn there() -> Option<There> {
    There::of(config().section::<SignIn>())
}

/// Whether this person signs in with an account there.
pub async fn has_account(person: Uuid) -> laravel::Result<bool> {
    Ok(there().is_some() && identities::has(&LaravelStore::new(), changes::id(person), KEY).await?)
}

/// What the browser's session keeps until it comes back.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Left {
    /// The same browser comes back with this.
    pub state: String,
    secret: String,
    /// Where to go after it.
    pub next: Option<String>,
    /// It's to prove once more who they are.
    pub is_check: bool,
}

impl Left {
    #[must_use]
    pub fn now(next: Option<String>, is_check: bool) -> Self {
        // 43 of 62 letters and digits have more than 256 random bits.
        let (state, secret) = (random(43), random(43));
        Self {
            state,
            secret,
            next,
            is_check,
        }
    }
}

impl There {
    /// Where somebody's account and sites are.
    #[must_use]
    pub fn account(&self) -> String {
        format!("{}/account", self.from)
    }

    fn of(settings: &SignIn) -> Option<Self> {
        let web = |address: &Option<String>| {
            let address = address.as_deref()?.trim().trim_end_matches('/');
            let is_web = address.starts_with("https://") || address.starts_with("http://");
            is_web.then(|| address.to_owned())
        };
        let from = web(&settings.from)?;
        Some(Self {
            asks: web(&settings.asks).unwrap_or_else(|| from.clone()),
            from,
            site: settings.site?,
        })
    }

    /// Where the browser goes.
    #[must_use]
    pub fn page(&self, left: &Left) -> String {
        let challenge = session::hash(&left.secret);
        let fresh = if left.is_check { "&fresh=true" } else { "" };
        format!(
            "{}/account/sites/{}/sign-in?challenge={challenge}&state={}{fresh}",
            self.from, self.site, left.state
        )
    }
}

/// Who came with a code, when all of it can be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Visitor {
    account: Uuid,
    name: String,
    email: String,
    title: String,
    pub language: Language,
    /// When they proved there who they are, in seconds, if that was a short time ago.
    pub proved_at: Option<i64>,
}

/// Who came back with a code. Nothing when the code isn't good, or when nobody answers.
pub async fn who_came(there: &There, left: &Left, code: &str) -> Option<Visitor> {
    match tokio::time::timeout(IN_TIME, ask(there, left, code)).await {
        Ok(Ok(visitor)) => visitor,
        Ok(Err(error)) => {
            tracing::warn!(%error, "couldn't ask who came to sign in");
            None
        }
        Err(_) => {
            tracing::warn!("nobody answered in time who came to sign in");
            None
        }
    }
}

/// Use up a code that somebody brought and that this site refuses, so that nobody can use it anywhere. Without the right
/// secret, nobody comes in with it.
pub async fn use_up(there: &There, code: &str) {
    if is_code(code) {
        who_came(there, &Left::now(None, false), code).await;
    }
}

/// Whether it looks like a code, so that nobody can make this site ask about just anything.
fn is_code(code: &str) -> bool {
    (20..=100).contains(&code.len()) && code.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

async fn ask(there: &There, left: &Left, code: &str) -> laravel::Result<Option<Visitor>> {
    #[derive(Serialize)]
    struct Question<'a> {
        site: Uuid,
        code: &'a str,
        secret: &'a str,
    }
    let question = Question {
        site: there.site,
        code,
        secret: &left.secret,
    };
    // Without HTTPS only when whoever runs the server wrote such an address, as for a network of its own.
    let is_secure = there.asks.starts_with("https://");
    let response = client::post(format!("{}/hosting/sign-ins", there.asks))
        .accept_json()
        .user_agent("Componentor")
        .total_timeout(IN_TIME)
        .configure_transport(move |transport| transport.https_only(is_secure).redirect(redirect::Policy::none()))
        .json(&question)
        .stream()
        .await?;
    if response.status() != StatusCode::OK {
        tracing::warn!(status = %response.status(), "a sign-in was refused");
        return Ok(None);
    }
    let mut body = Vec::new();
    let mut pieces = response.chunks();
    while let Some(piece) = pieces.next().await {
        body.extend_from_slice(&piece?);
        if body.len() > MOST_BYTES {
            return Ok(None);
        }
    }
    Ok(read(&body))
}

/// The answer, with the same rules as for what somebody types here.
fn read(body: &[u8]) -> Option<Visitor> {
    #[derive(Deserialize)]
    struct Answer {
        person: Uuid,
        name: String,
        email: String,
        title: String,
        language: String,
        proved_at: Option<i64>,
    }
    let answer: Answer = serde_json::from_slice(body).ok()?;
    let email = address(&answer.email)?;
    Some(Visitor {
        account: answer.person,
        // A name can be missing there. The address says enough until they write one here.
        name: name(&answer.name).or_else(|| name(email.split('@').next()?))?,
        title: name(&answer.title)?,
        language: Language::from_tag(&answer.language)?,
        proved_at: answer.proved_at,
        email,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Came {
    User(Uuid),
    /// They're the first, so the site is set up now, and theirs.
    First(Uuid),
    /// Their account signs in nobody here.
    Stranger,
}

/// Whom this account signs in. The first who comes to a site that isn't set up becomes its administrator: over there,
/// only whoever made the site gets a code for it.
pub async fn arrives(visitor: &Visitor, ip: IpAddr) -> laravel::Result<Came> {
    if !setup::is_done().await? {
        let id = changes::uuid(changes::new_id()?);
        let administrator = Newcomer {
            id,
            name: &visitor.name,
            email: &visitor.email,
            way_in: WayIn::There(visitor.account),
        };
        let site = Site {
            language: visitor.language,
            title: &visitor.title,
            contact: false,
            administrator,
        };
        if setup::finish(None, site, ip).await? == Finished::Done {
            return Ok(Came::First(id));
        }
        // They pressed twice, perhaps.
    }
    let user = identities::user_of(&LaravelStore::new(), KEY, &visitor.account.to_string()).await?;
    Ok(match user.map(changes::uuid) {
        Some(user) if is_user(user).await? => Came::User(user),
        _ => Came::Stranger,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SITE: Uuid = Uuid::from_u128(7);

    fn settings(from: &str, asks: &str, site: Option<Uuid>) -> SignIn {
        let text = |text: &str| (!text.is_empty()).then(|| text.to_owned());
        SignIn {
            from: text(from),
            asks: text(asks),
            site,
        }
    }

    #[test]
    fn it_takes_an_address_and_the_id_of_the_site() {
        let there = There::of(&settings("https://a.example/", "", Some(SITE))).unwrap();
        assert_eq!(
            (there.from.as_str(), there.asks.as_str()),
            ("https://a.example", "https://a.example")
        );
        let there = There::of(&settings("https://a.example", "http://inside:80", Some(SITE))).unwrap();
        assert_eq!(there.asks, "http://inside:80");
        for (from, site) in [("", Some(SITE)), ("https://a.example", None), ("a.example", Some(SITE))] {
            assert_eq!(There::of(&settings(from, "", site)), None, "{from}");
        }
    }

    #[test]
    fn the_browser_takes_the_hash_and_never_the_secret() {
        let there = There::of(&settings("https://a.example", "", Some(SITE))).unwrap();
        let left = Left::now(None, false);
        let page = there.page(&left);
        assert!(!page.contains(&left.secret) && page.contains(&left.state) && !page.contains("fresh"));
        let challenge = page.split("challenge=").nth(1).unwrap().split('&').next().unwrap();
        assert!(challenge.len() == 64 && challenge == challenge.to_lowercase());
        assert!(there.page(&Left::now(None, true)).ends_with("&fresh=true"));
    }

    #[test]
    fn an_answer_follows_the_same_rules_as_what_somebody_types() {
        let answer = |name: &str, email: &str, title: &str, language: &str| {
            let answer = serde_json::json!({
                "person": SITE, "name": name, "email": email, "title": title, "language": language, "proved_at": null,
            });
            read(answer.to_string().as_bytes())
        };
        let ann = answer(" Ann \u{7} Berg", "Ann@Example.com", "The Shop", "nb").unwrap();
        assert_eq!((ann.name.as_str(), ann.email.as_str()), ("Ann Berg", "ann@example.com"));
        assert_eq!(answer("", "ann@example.com", "The Shop", "en").unwrap().name, "ann");
        assert_eq!(answer("Ann", "nobody", "The Shop", "en"), None);
        assert_eq!(answer("Ann", "ann@example.com", "", "en"), None);
        assert_eq!(answer("Ann", "ann@example.com", &"a".repeat(101), "en"), None);
        assert_eq!(answer("Ann", "ann@example.com", "The Shop", "xx"), None);
        assert_eq!(read(b"[]"), None);
    }
}
