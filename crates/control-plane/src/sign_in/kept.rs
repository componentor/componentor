//! What the session remembers while someone signs in. The browser never sees it: the session's content
//! is in the database, encrypted.

use laravel::prelude::*;
use laravel::str::{Uuid, random};
use serde::{Deserialize, Serialize};

use componentor_accounts::in_time;

use super::{Identity, Secrets};
use crate::people::Entry;
use crate::session::now;

const ATTEMPT: &str = "sign_in.attempt";
const NEW_LOGIN: &str = "sign_in.new_login";
const PROVED_LOGIN: &str = "sign_in.proved_login";
const HALF: &str = "sign_in.half";

/// Why someone goes to a provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "kebab-case")]
pub enum Purpose {
    SignIn,
    /// Sign in to the account they already have, and then connect the login that is waiting.
    Join,
    /// Connect one more login to the account they're signed in to.
    Connect,
    /// Sign in again, to confirm who they are (Decision 44).
    Confirm,
    /// Sign in again, to undo a passkey or a second step in the safety period (Decision 44).
    Undo,
    /// Disconnect this very login, and give the provider its permission back (Decision 40).
    Disconnect,
    /// The same with the whole account: on its day, or at once.
    Delete,
    DeleteAtOnce,
}

/// One trip to a provider. It works once, in the browser that started it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Attempt {
    provider: String,
    pub purpose: Purpose,
    pub secrets: Secrets,
    /// Where to go afterwards: one of our own paths.
    pub next: Option<String>,
    /// Who was signed in when it started.
    pub person: Option<Uuid>,
    /// The login that they want to disconnect.
    pub login: Option<Uuid>,
    started_at: i64,
}

impl Attempt {
    /// Starts one, in place of any other in this browser.
    pub fn start(
        session: &Session,
        provider: &str,
        purpose: Purpose,
        next: Option<String>,
        person: Option<Uuid>,
        login: Option<Uuid>,
    ) -> Self {
        let attempt = Self {
            provider: provider.to_owned(),
            purpose,
            secrets: Secrets {
                nonce: random(43),
                state: random(43),
            },
            next,
            person,
            login,
            started_at: now().as_second(),
        };
        session.put(ATTEMPT, &attempt);
        attempt
    }

    /// The attempt that this browser started with this provider. It's gone afterwards, whatever happens.
    pub fn take(session: &Session, provider: &str) -> Option<Self> {
        session
            .pull(ATTEMPT)
            .filter(|attempt: &Self| attempt.provider == provider && in_time(attempt.started_at))
    }
}

/// A login that just proved to be real, but doesn't open the account that is wanted.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewLogin {
    pub identity: Identity,
    proved_at: i64,
}

impl NewLogin {
    pub fn keep(session: &Session, identity: Identity) {
        let proved_at = now().as_second();
        session.put(NEW_LOGIN, Self { identity, proved_at });
    }

    #[must_use]
    pub fn waiting(session: &Session) -> Option<Identity> {
        session
            .get(NEW_LOGIN)
            .filter(|login: &Self| in_time(login.proved_at))
            .map(|login| login.identity)
    }

    pub fn forget(session: &Session) {
        session.forget(NEW_LOGIN);
    }
}

/// The login that someone proved last in this browser. The session itself only knows that there was one, and
/// undoing a passkey or a second step takes one of the earlier ones.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProvedLogin {
    pub identity: Identity,
    pub proved_at: i64,
}

impl ProvedLogin {
    pub fn keep(session: &Session, identity: Identity) {
        let proved_at = now().as_second();
        session.put(PROVED_LOGIN, Self { identity, proved_at });
    }

    #[must_use]
    pub fn recent(session: &Session) -> Option<Self> {
        session
            .get(PROVED_LOGIN)
            .filter(|login: &Self| in_time(login.proved_at))
    }
}

/// Someone who proved a login, but still has to pass the second step. They aren't signed in: only the
/// pages of the second step know about this.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Half {
    pub person: Uuid,
    /// The round of their sessions when they proved the login. If it changes, this is over too.
    pub round: i64,
    pub identity: Identity,
    /// Whether a login is waiting to be connected afterwards.
    pub join: bool,
    /// Where to go afterwards: one of our own paths.
    pub next: Option<String>,
    pub proved_at: i64,
}

impl Half {
    pub fn keep(session: &Session, entry: Entry, identity: Identity, join: bool, next: Option<String>) {
        let proved_at = now().as_second();
        session.put(
            HALF,
            Self {
                person: entry.person,
                round: entry.round,
                identity,
                join,
                next,
                proved_at,
            },
        );
    }

    #[must_use]
    pub fn waiting(session: &Session) -> Option<Self> {
        session.get(HALF).filter(|half: &Self| in_time(half.proved_at))
    }

    pub fn forget(session: &Session) {
        session.forget(HALF);
    }
}
