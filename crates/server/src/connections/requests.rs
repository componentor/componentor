//! What a tool asks for when it sends someone here (`/oauth/authorize`).
//!
//! It waits in the session of that browser while the person signs in and decides, so a request that another site
//! makes up is never in someone's address bar again, and what the page showed is what they agree to.

use std::collections::BTreeMap;

use componentor_accounts::session::now;
use laravel::session::Session;
use laravel::str::{Uuid, uuid};
use serde::{Deserialize, Serialize};

use super::addresses::{Door, Site};
use super::clients::Client;
use super::{redirects, tokens};

pub const NO_DOOR: &str = "`resource` must be the address of this site's MCP server or of its API";

/// Where the waiting requests are.
const WAITING: &str = "dashboard.connect";
/// How many can wait in one browser. A new one takes the place of the oldest.
const MOST_WAITING: usize = 5;
/// How long one waits, in seconds.
const WAITS: i64 = 60 * 60;
/// The longest request, in bytes. ChatGPT and Claude send less than 1,000.
///
/// It's small because strangers can store one. Whether a request is right depends on the tool it names, and that tool's
/// own document is fetched only for someone who is signed in, so it can't be checked before. It's gone a day later, with
/// the session.
pub const LONGEST: usize = 2_000;

/// A request as it came, before anything is made of it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Asked {
    id: Uuid,
    at: i64,
    said: BTreeMap<String, String>,
    /// Something was there twice. Then programs could read it in different ways (RFC 6749, section 3.1).
    twice: bool,
}

/// Put a request aside, and give its name. `None` when it's too long.
pub fn put(session: &Session, query: &str) -> Option<Uuid> {
    if query.len() > LONGEST {
        return None;
    }
    let mut said = BTreeMap::new();
    let mut twice = false;
    for (name, value) in form_urlencoded::parse(query.as_bytes()) {
        // Others mean nothing to us.
        if KNOWN.contains(&&*name) {
            twice |= said.insert(name.into_owned(), value.into_owned()).is_some();
        }
    }
    let id = uuid();
    let mut waiting = waiting(session);
    waiting.push(Asked {
        id,
        at: now().as_second(),
        said,
        twice,
    });
    let over = waiting.len().saturating_sub(MOST_WAITING);
    waiting.drain(..over);
    session.put(WAITING, waiting);
    Some(id)
}

/// The request with this name, if this browser brought it.
#[must_use]
pub fn get(session: &Session, id: Uuid) -> Option<Asked> {
    waiting(session).into_iter().find(|asked| asked.id == id)
}

/// The person has decided.
pub fn forget(session: &Session, id: Uuid) {
    let mut waiting = waiting(session);
    waiting.retain(|asked| asked.id != id);
    session.put(WAITING, waiting);
}

fn waiting(session: &Session) -> Vec<Asked> {
    let mut waiting: Vec<Asked> = session.get(WAITING).unwrap_or_default();
    waiting.retain(|asked| now().as_second() - asked.at < WAITS);
    waiting
}

const KNOWN: [&str; 8] = [
    "response_type",
    "client_id",
    "redirect_uri",
    "code_challenge",
    "code_challenge_method",
    "resource",
    "scope",
    "state",
];

/// A request that is right.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub redirect_uri: String,
    pub code_challenge: String,
    pub door: Door,
}

/// Why a request is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wrong {
    /// We don't know where to send the person back to, so nobody is sent anywhere.
    NoWayBack,
    /// The tool made a mistake, and can be told: the code of the error, and what is wrong.
    Tell(&'static str, &'static str),
}

impl Asked {
    fn get(&self, name: &str) -> &str {
        self.said.get(name).map_or("", String::as_str)
    }

    #[must_use]
    pub fn client_id(&self) -> &str {
        self.get("client_id")
    }

    #[must_use]
    pub fn redirect_uri(&self) -> &str {
        self.get("redirect_uri")
    }

    /// Check it against the program that it names.
    pub fn check(&self, site: &Site, client: &Client) -> Result<Checked, Wrong> {
        if !redirects::is_known(self.redirect_uri(), &client.redirect_uris) {
            return Err(Wrong::NoWayBack);
        }
        if self.twice {
            return Err(Wrong::Tell("invalid_request", "something is there twice"));
        }
        if self.get("response_type") != "code" {
            return Err(Wrong::Tell(
                "unsupported_response_type",
                "`response_type` must be `code`",
            ));
        }
        if self.get("code_challenge_method") != "S256" || !tokens::is_challenge(self.get("code_challenge")) {
            let says = "`code_challenge` with the `code_challenge_method` `S256` must be there";
            return Err(Wrong::Tell("invalid_request", says));
        }
        let Some(door) = site.door(self.get("resource")) else {
            return Err(Wrong::Tell("invalid_target", NO_DOOR));
        };
        Ok(Checked {
            redirect_uri: self.redirect_uri().to_owned(),
            code_challenge: self.get("code_challenge").to_owned(),
            door,
        })
    }

    /// Where the person goes with an answer for the tool. It says which site it's from (RFC 9207), so that a tool
    /// with several can't take it for another one's.
    #[must_use]
    pub fn answer(&self, site: &Site, answer: &[(&str, &str)]) -> Option<String> {
        let mut all = answer.to_vec();
        if let Some(state) = self.said.get("state") {
            all.push(("state", state));
        }
        all.push(("iss", site.name()));
        redirects::with_answer(self.redirect_uri(), &all)
    }
}
