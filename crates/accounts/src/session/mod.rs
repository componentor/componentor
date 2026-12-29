//! Signed-in browsers (record 0003, Decisions 18 to 20).
//!
//! A browser holds one random token. The database holds only its SHA-256 hash, and the session's
//! content encrypted. A session ends after 24 hours without use, and after 14 days no matter what.
//! Nothing is kept in memory between requests, so a session that ends through one copy of the app
//! is refused by every copy from its next request.
//!
//! **A new token goes only to the browser in which someone has just proved who they are, changed how they sign in, or
//! signed the others out, and in the answer to that.** The old one is worth nothing from then on, so a browser that
//! never gets the answer is signed out. Pages ask much on their own, several requests can be under way at once, and a
//! browser drops the answers when someone goes to another page. So no other request may bring a new token, and nothing
//! that happens elsewhere, such as a new role, asks for one. It would protect nothing either: what someone may do isn't
//! kept in the session but read from the database at every request.
//!
//! These functions know a person only as a UUID and a sign-in method only as text. Who they are is up
//! to `people` and `sign_in`.

mod browser;
mod store;

use std::time::Duration;

use laravel::config::config;
use laravel::cookie::decrypt_value;
use laravel::db::{self, Builder, col};
use laravel::http::Request;
use laravel::session::Session;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

pub(crate) use store::{DRIVER, Outcome, Store, outcome};
use store::{PERSON, SIGNED_IN_WITH};
pub use store::{by_itself, hash, hex};

/// How long a session lasts without use.
pub const UNUSED_FOR: Duration = Duration::from_hours(24);

/// How long a session lasts in total, however much it's used and however often its token changes.
pub const AT_MOST: Duration = Duration::from_hours(14 * 24);

/// How long a fresh check counts: proof of who you are, which sensitive changes need (Decision 44).
pub const FRESH_FOR: Duration = Duration::from_mins(10);

/// Where an app keeps one message for the next page. It never starts a session: see [`crate::http::said`].
pub const NOTICE: &str = "_notice";

const PROOF: &str = "_proof";
const BEGAN_WITH: &str = "_began_with";
const ROUND: &str = "_round";

/// How someone proved who they are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Proof {
    /// With a login at a provider.
    Login,
    /// With a passkey or a second step.
    Strong,
}

/// Someone has proved who they are. Starts their 14 days, and gives the browser a new token so
/// that nobody who knew the old one gets in with them. Nothing else can start the 14 days again.
///
/// Whoever has two-factor sign-in on must have passed the second step before this.
///
/// `round` is the person's round from before anything was checked, so that a change at the same moment
/// ends this session too (see [`round`]). `with` is the key of the sign-in method, such as `google`, of
/// at most 32 characters.
pub async fn signed_in(session: &Session, person: Uuid, round: i64, with: &str, proof: Proof) -> laravel::Result<()> {
    // What a visitor did before signing in is kept, but never what another person did.
    if self::person(session).is_some_and(|before| before != person) {
        session.invalidate()?;
    } else {
        session.regenerate()?;
    }
    session.put(PERSON, person);
    session.put(ROUND, round);
    session.put(SIGNED_IN_WITH, with);
    session.put(BEGAN_WITH, proof);
    proved(session, proof);
    store::start_again().await;
    Ok(())
}

/// The first step of a sign-in succeeded, and the second is still to come. Nobody is signed in here:
/// whoever was isn't any more, and the browser gets a new token.
pub fn half_signed_in(session: &Session) -> laravel::Result<()> {
    if person(session).is_some() {
        session.invalidate()
    } else {
        session.regenerate()
    }
}

/// The person in this session proved once more who they are, for a fresh check. Gives a new token, but
/// doesn't start the 14 days again. Does nothing when nobody is signed in, such as when the session ended
/// a moment ago.
pub fn proved_again(session: &Session, proof: Proof) -> laravel::Result<()> {
    if person(session).is_none() {
        return Ok(());
    }
    session.regenerate()?;
    proved(session, proof);
    Ok(())
}

/// The person in this session proved a login at `at`, which may be some minutes ago.
pub fn login_proved(session: &Session, at: i64) {
    session.put(PROOF, (at, Proof::Login));
}

fn proved(session: &Session, proof: Proof) {
    session.put(PROOF, (now().as_second(), proof));
}

/// How the person in this session proved who they are within the last 10 minutes, if they did.
#[must_use]
pub fn fresh_proof(session: &Session) -> Option<Proof> {
    person(session)?;
    let (at, proof): (i64, Proof) = session.get(PROOF)?;
    let age = u64::try_from(now().as_second() - at).ok()?;
    (age < FRESH_FOR.as_secs()).then_some(proof)
}

/// When that was, in seconds, for another app that this person goes on to and that calls [`login_proved`].
#[must_use]
pub fn fresh_since(session: &Session) -> Option<i64> {
    fresh_proof(session)?;
    let (at, _): (i64, Proof) = session.get(PROOF)?;
    Some(at)
}

/// How the person in this session proved who they are when they signed in. A fresh check later doesn't change it.
#[must_use]
pub fn began_with(session: &Session) -> Option<Proof> {
    person(session)?;
    session.get(BEGAN_WITH)
}

/// The person in this session added or removed a way to sign in, and this browser gets a new token. Their other
/// browsers go on as they were. A change that must end those uses [`only_this_one`].
pub fn sign_in_methods_changed(session: &Session) -> laravel::Result<()> {
    session.regenerate()
}

/// Sign the person in this session out of every other browser. This one gets a new token, and goes on in
/// the new `round`.
///
/// The change that is the reason must have started that round, together with itself. From then on every
/// other session is over, also one that a sign-in at the same moment has yet to save. Here their rows go.
pub async fn only_this_one(session: &Session, round: i64) -> laravel::Result<()> {
    if let Some(person) = person(session) {
        let this_one = store::row().await.unwrap_or_default();
        store::insist(|| {
            sessions()
                .filter(col("person_id").eq(person) & col("token_hash").ne(&this_one))
                .delete()
        })
        .await?;
        session.put(ROUND, round);
    }
    session.regenerate()
}

/// The round in which this session began. It's over when the person is in a later one, which `people`
/// knows.
#[must_use]
pub fn round(session: &Session) -> Option<i64> {
    session.get(ROUND)
}

/// Sign out this browser.
pub fn sign_out(session: &Session) -> laravel::Result<()> {
    session.invalidate()
}

/// Sign the person in this session out of every browser, this one included.
pub async fn sign_out_everywhere(session: &Session) -> laravel::Result<()> {
    if let Some(person) = person(session) {
        store::insist(|| end_all(person)).await?;
    }
    session.invalidate()
}

/// End the sessions of a person that began no later than this with one way of signing in.
pub async fn end_started_with(person: Uuid, with: &str, until: Timestamp) -> laravel::Result<()> {
    sessions()
        .filter(col("person_id").eq(person) & col("signed_in_with").eq(with) & col("started_at").le(until))
        .delete()
        .await?;
    Ok(())
}

/// End every session a person has, such as when an admin bans them. Every copy of the app refuses
/// them from its next request.
pub async fn end_all(person: Uuid) -> laravel::Result<()> {
    sessions().filter(col("person_id").eq(person)).delete().await?;
    Ok(())
}

/// End one of a person's sessions, named by its ID in [`active`]. Does nothing when the session
/// belongs to someone else.
pub async fn end(person: Uuid, id: Uuid) -> laravel::Result<()> {
    sessions()
        .filter(col("id").eq(id) & col("person_id").eq(person))
        .delete()
        .await?;
    Ok(())
}

/// The person who is signed in, if anyone is. The session may be of an earlier [`round`].
#[must_use]
pub fn person(session: &Session) -> Option<Uuid> {
    session.get(PERSON)
}

/// Who is signed in with the session that a request names, and the [`round`] in which it began, for a route without
/// [`with_session`](crate::http::with_session). It only looks: the session isn't used by it, and the browser gets no cookie.
/// Whether that round is over is for `people` to say.
pub async fn look(request: &Request) -> laravel::Result<Option<(Uuid, i64)>> {
    let name = &config().session.cookie;
    let Some(cookie) = request.cookie(name) else {
        return Ok(None);
    };
    let encrypter = request.encrypter()?;
    match decrypt_value(name, &cookie, encrypter) {
        Some(token) => Store::new(encrypter.clone()).look(&token).await,
        None => Ok(None),
    }
}

/// Whether this request came with a session, so that a message for the next page can wait in it.
pub async fn is_stored() -> bool {
    store::row().await.is_some()
}

/// The session of a request, for what goes on after the request is answered, such as a live stream.
#[derive(Debug, Clone, Copy)]
pub struct Ongoing {
    id: Uuid,
    person: Uuid,
}

impl Ongoing {
    /// The session that this request came with. `None` when nobody is signed in with it, or not any more.
    pub async fn of(session: &Session) -> laravel::Result<Option<Self>> {
        let (Some(person), Some(row)) = (person(session), store::row().await) else {
            return Ok(None);
        };
        let row = store::live_in(&row).filter(col("person_id").eq(person));
        Ok(row.value("id").await?.map(|id| Self { id, person }))
    }

    /// Whether it has ended. Asking doesn't count as using it, so a page that is only left open is signed out like
    /// any other.
    pub async fn is_over(&self) -> laravel::Result<bool> {
        let row = store::live().filter(col("id").eq(self.id) & col("person_id").eq(self.person));
        Ok(!row.exists().await?)
    }
}

/// A browser where a person is signed in.
#[derive(Debug, Clone)]
pub struct Active {
    /// Names the session, for [`end`]. It gives no access.
    pub id: Uuid,
    /// `firefox`, `safari` and so on, or `other`. A page translates it.
    pub browser: String,
    /// `windows`, `ios` and so on, or `other`. A page translates it.
    pub system: String,
    pub signed_in_with: Option<String>,
    pub started_at: Timestamp,
    pub last_used_at: Timestamp,
    /// Whether it's the browser that asks.
    pub is_this_one: bool,
}

/// Where the person in this session is signed in, most recently used first.
pub async fn active(session: &Session) -> laravel::Result<Vec<Active>> {
    #[derive(db::FromRow)]
    struct Row {
        id: Uuid,
        token_hash: String,
        browser: String,
        system: String,
        signed_in_with: Option<String>,
        started_at: Timestamp,
        last_used_at: Timestamp,
    }

    let Some(person) = person(session) else {
        return Ok(Vec::new());
    };
    // The token may be about to change, and the row not yet.
    let this_one = store::row().await.unwrap_or_else(|| hash(&session.id()));
    let rows: Vec<Row> = store::live()
        .filter(col("person_id").eq(person))
        .order_by(col("last_used_at").desc())
        .order_by(col("id").desc())
        .get()
        .await?;

    Ok(rows
        .into_iter()
        .map(|row| Active {
            id: row.id,
            browser: row.browser,
            system: row.system,
            signed_in_with: row.signed_in_with,
            started_at: row.started_at,
            last_used_at: row.last_used_at,
            is_this_one: row.token_hash == this_one,
        })
        .collect())
}

/// Delete the sessions that have ended by themselves. They are refused from the moment they end,
/// so this only saves space. Safe to run from several copies of the app at once.
pub async fn clean_up() -> laravel::Result<()> {
    store::ended().delete().await?;
    Ok(())
}

fn sessions() -> Builder {
    db::table("sessions")
}

/// The time to the second, which is what every database stores.
#[must_use]
pub fn now() -> Timestamp {
    Timestamp::from_second(laravel::now().timestamp().as_second()).expect("the time is in range")
}
