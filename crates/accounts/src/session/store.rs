use std::fmt::Write as _;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use laravel::crypt::Encrypter;
use laravel::db::{self, Builder, col, values};
use laravel::session::{Identity, SessionStore, Write};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::notes::{self, NOTED_WITHIN};

use super::{AT_MOST, NOTICE, ROUND, UNUSED_FOR, browser, now, sessions};

pub const DRIVER: &str = "hashed";

pub(super) const PERSON: &str = "_person";
pub(super) const SIGNED_IN_WITH: &str = "_signed_in_with";

/// What Laravel adds to every session. A session with nothing else is empty.
const HOUSEKEEPING: [&str; 3] = ["_token", LAST_PAGE, "_flash"];

/// Whether this is all a visitor would lose if it isn't saved: a message for the next page, or what Laravel keeps for
/// it, such as a form that was filled in wrong.
fn is_only_for_the_next_page(values: &Map<String, Value>) -> bool {
    let flashed = |key: &str| {
        let lists = values.get("_flash").and_then(Value::as_object);
        let mut keys = lists
            .into_iter()
            .flat_map(Map::values)
            .filter_map(Value::as_array)
            .flatten();
        keys.any(|flashed| flashed == key)
    };
    let mut keys = values.keys().map(String::as_str);
    keys.all(|key| HOUSEKEEPING.contains(&key) || key == NOTICE || flashed(key))
}

/// The page that was last looked at, with everything in its address. Nothing here goes back to it, so it isn't kept:
/// strangers can make an address as long as they like.
const LAST_PAGE: &str = "_previous";

/// How the content is encrypted and laid out, in front of it, so that either can change later
/// (record 0001, Decision 51). The app's key can already change, with `APP_PREVIOUS_KEYS`.
const FORMAT: &str = "aes-256-gcm.1:";

/// Keeps sessions in the `sessions` table (record 0003, Decision 19). Unlike Laravel's own store:
///
/// - It saves the SHA-256 hash of the token, never the token.
/// - It encrypts the content together with the token's hash and the start time. Someone who can
///   write to the database can neither move content to a session of their own nor extend one.
/// - It gives a session a new token by updating its row in one statement. A sign-out at the same
///   moment therefore ends the session, whichever comes first, and of two requests that both ask
///   for a new token only one gets it.
/// - It saves nothing for a visitor whose session is empty, or holds only a message for the next page. Otherwise
///   strangers could fill the table with requests that lead to one. See `http::messages`.
pub struct Store {
    encrypter: Encrypter,
}

/// The content of a session as it's encrypted.
#[derive(Serialize, Deserialize)]
struct Content {
    token_hash: String,
    started_at: i64,
    values: Map<String, Value>,
}

/// What happened to the session in this request, which decides what the browser is told.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Outcome {
    /// It isn't in the database: it was empty, or another request ended or renewed it meanwhile.
    #[default]
    NotSaved,
    Saved,
    /// This request ended it.
    Ended,
}

#[derive(laravel::db::FromRow)]
struct Sealed {
    content: String,
    last_used_at: Timestamp,
}

/// The session a request came with.
#[derive(Clone)]
struct Found {
    token_hash: String,
    started_at: i64,
    last_used_at: Timestamp,
    values: Map<String, Value>,
}

/// What the store knows during one request. The start is here and not among the session's values,
/// where other code could change it.
#[derive(Default)]
struct InRequest {
    found: Option<Found>,
    /// Whether someone signed in, which starts the 14 days.
    start_again: bool,
    /// Whether the session has a new token, so that the row of the old one must change.
    replaced: bool,
    /// Whether a page asks on its own, with nobody using it.
    by_itself: bool,
    outcome: Outcome,
}

/// The same value for the whole request, and only for that request.
#[laravel::once]
async fn in_request() -> Arc<Mutex<InRequest>> {
    Arc::default()
}

async fn with_request<T>(run: impl FnOnce(&mut InRequest) -> T) -> T {
    run(&mut in_request().await.lock().unwrap_or_else(PoisonError::into_inner))
}

pub async fn outcome() -> Outcome {
    with_request(|request| request.outcome).await
}

/// The hash in the row of the session that this request came with, whatever its token is by now.
pub(super) async fn row() -> Option<String> {
    with_request(|request| request.found.as_ref().map(|found| found.token_hash.clone())).await
}

/// A page asks this on its own, such as for what others did. That is no use of the session, so a page that is left
/// open is signed out like any other. A page says it with the header `x-by-itself`.
pub async fn by_itself() {
    with_request(|request| request.by_itself = true).await;
}

pub(super) async fn start_again() {
    with_request(|request| request.start_again = true).await;
}

pub fn hash(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .fold(String::with_capacity(2 * bytes.len()), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

/// The latest moments at which a session that has now ended was last used, and was started.
fn limits() -> (Timestamp, Timestamp) {
    let now = now();
    (now - UNUSED_FOR, now - AT_MOST)
}

/// The sessions that haven't ended. Always from the primary database: a replica may not know yet
/// that a session was ended.
pub(super) fn live() -> Builder {
    // In this order, as in `ended`.
    let (last_used, started) = limits();
    let in_use = col("last_used_at").gt(last_used) | col("token_hash").is_in(used_after(last_used));
    sessions()
        .use_write_connection()
        .filter(in_use & col("started_at").gt(started))
}

/// The sessions that were used after `then` and whose note about that isn't written yet.
fn used_after(then: Timestamp) -> Vec<String> {
    let notes = notes::waiting_from_after(then);
    let sessions = notes.iter().filter_map(|about| about.strip_prefix(USE_OF));
    sessions.map(str::to_owned).collect()
}

/// What the note is about that says when this session was last used.
fn use_of(token_hash: &str) -> String {
    format!("{USE_OF}{token_hash}")
}

const USE_OF: &str = "session ";

/// The session in this row, if it hasn't ended. When it was last used is written down after the answer, which can take a
/// while. Until then the note itself says it, or whoever clicks twice around the end of the 24 hours would be signed out.
pub(super) fn live_in(token_hash: &str) -> Builder {
    let (last_used, started) = limits();
    let is_in_use = notes::waits_since(&use_of(token_hash)).is_some_and(|at| at > last_used);
    let row = sessions()
        .use_write_connection()
        .filter(col("token_hash").eq(token_hash) & col("started_at").gt(started));
    if is_in_use {
        row
    } else {
        row.filter(col("last_used_at").gt(last_used))
    }
}

/// The sessions that have ended, for deleting them.
pub(super) fn ended() -> Builder {
    // In this order: what is used after the limits were chosen hasn't ended by them.
    let (last_used, started) = limits();
    let unused = col("last_used_at").le(last_used) & col("token_hash").is_not_in(used_after(last_used));
    sessions().filter(unused | col("started_at").le(started))
}

/// Run one statement on sessions, and again if it fails.
///
/// A browser may use its session at the moment in which another one ends it, and then the database sometimes
/// stops one of the two statements. Whatever they belong to, such as a login that was disconnected, has
/// happened by then. So nobody may get an error for it, or stay behind signed out.
pub(super) async fn insist<T: Send, F: Future<Output = laravel::Result<T>> + Send>(
    run: impl Fn() -> F + Send + Sync,
) -> laravel::Result<T> {
    match run().await {
        Err(_) => {
            let run = &run;
            db::transaction_with_attempts(5, async move |_| run().await).await
        }
        done => done,
    }
}

impl Store {
    pub fn new(encrypter: Encrypter) -> Self {
        Self { encrypter }
    }

    fn open(&self, sealed: &str, token_hash: &str) -> Option<Content> {
        let content: Content = {
            let opened = self.encrypter.decrypt_string(sealed.strip_prefix(FORMAT)?).ok()?;
            serde_json::from_str(&opened).ok()?
        };
        let (_, started) = limits();

        (content.token_hash == token_hash && content.started_at > started.as_second()).then_some(content)
    }

    /// The session with this token, if it hasn't ended.
    async fn find(&self, token: &str) -> laravel::Result<Option<Found>> {
        let token_hash = hash(token);
        let row: Option<Sealed> = live_in(&token_hash).select(["content", "last_used_at"]).first().await?;
        let Some(Sealed { content, last_used_at }) = row else {
            return Ok(None);
        };
        // Laravel would treat unreadable content as an empty session and keep its token.
        let Some(content) = self.open(&content, &token_hash) else {
            return Ok(None);
        };
        // From before it was left out.
        let mut values = content.values;
        values.remove(LAST_PAGE);
        Ok(Some(Found {
            token_hash,
            started_at: content.started_at,
            last_used_at,
            values,
        }))
    }

    /// Who is signed in with this token, and since which round. It only looks: the session isn't used by it.
    pub(super) async fn look(&self, token: &str) -> laravel::Result<Option<(Uuid, i64)>> {
        let found = self.find(token).await?;
        Ok(found.and_then(|found| {
            let person = Uuid::deserialize(found.values.get(PERSON)?).ok()?;
            Some((person, found.values.get(ROUND)?.as_i64()?))
        }))
    }
}

impl SessionStore for Store {
    async fn read(&self, token: &str, _lifetime: Duration) -> laravel::Result<Option<String>> {
        let Some(found) = self.find(token).await? else {
            return Ok(None);
        };
        let values = serde_json::to_string(&found.values)?;
        with_request(|request| request.found = Some(found)).await;

        Ok(Some(values))
    }

    async fn write(
        &self,
        token: &str,
        payload: String,
        _lifetime: Duration,
        identity: &Identity,
        _write: Write,
    ) -> laravel::Result<()> {
        let mut values: Map<String, Value> = serde_json::from_str(&payload)?;
        values.remove(LAST_PAGE);
        let (found, replaced, start_again, by_itself) = with_request(|request| {
            (
                request.found.clone(),
                request.replaced,
                request.start_again,
                request.by_itself,
            )
        })
        .await;
        let empty = values.keys().all(|key| HOUSEKEEPING.contains(&key.as_str()));

        let outcome = match &found {
            Some(old) if replaced && empty => {
                insist(|| sessions().filter(col("token_hash").eq(&old.token_hash)).delete()).await?;
                Outcome::Ended
            }
            None if is_only_for_the_next_page(&values) => Outcome::NotSaved,
            // Another request may have changed the session meanwhile, such as with a fresh proof. A request that has
            // nothing to add doesn't put back what it read.
            Some(old) if !replaced && !start_again && old.values == values => {
                if by_itself || !live_in(&old.token_hash).exists().await? {
                    Outcome::NotSaved
                } else {
                    if old.last_used_at + NOTED_WITHIN <= now() {
                        let token_hash = old.token_hash.clone();
                        notes::note_time(use_of(&token_hash), move |at| {
                            // Another server may have written a later use meanwhile.
                            let row = sessions().filter(col("token_hash").eq(&token_hash) & col("last_used_at").lt(at));
                            async move {
                                let used = || row.clone().update(values! { last_used_at: at });
                                insist(used).await.map(drop)
                            }
                        });
                    }
                    Outcome::Saved
                }
            }
            _ => {
                let now = now();
                // A new token doesn't make a session younger. Only signing in does.
                let started_at = match &found {
                    Some(old) if !start_again => Timestamp::from_second(old.started_at)?,
                    _ => now,
                };
                let person = values.get(PERSON).map(Uuid::deserialize).transpose()?;
                let signed_in_with = values.get(SIGNED_IN_WITH).and_then(Value::as_str).map(str::to_owned);
                let (browser, system) = browser::describe(identity.user_agent().unwrap_or_default());
                let token_hash = hash(token);
                let content = serde_json::to_string(&Content {
                    token_hash: token_hash.clone(),
                    started_at: started_at.as_second(),
                    values,
                })?;
                let content = format!("{FORMAT}{}", self.encrypter.encrypt_string(&content)?);
                let row = values! {
                    token_hash: token_hash,
                    person_id: person,
                    signed_in_with: signed_in_with,
                    content: content,
                    browser: browser,
                    system: system,
                    started_at: started_at,
                    last_used_at: now,
                };

                let saved = match &found {
                    // Only a row that is still there, so that a request in flight can't bring back
                    // a session that was ended, or a token that was replaced.
                    Some(old) => {
                        let update = || {
                            sessions()
                                .filter(col("token_hash").eq(&old.token_hash))
                                .update(row.clone())
                        };
                        insist(update).await? > 0
                    }
                    None => {
                        // Nothing reads `needs_new_token` any more. The version before this one still does, and may
                        // run on the same database (docs/migrations.md), so the column goes in a later release.
                        let row = row.set("id", uuid7()).set("needs_new_token", false);
                        insist(|| sessions().insert(row.clone())).await?;
                        true
                    }
                };
                if saved { Outcome::Saved } else { Outcome::NotSaved }
            }
        };
        with_request(|request| request.outcome = outcome).await;

        Ok(())
    }

    /// Laravel destroys the old token right before it writes under the new one. Between two
    /// statements a sign-out could be missed, so `write` does both in one.
    async fn destroy(&self, token: &str) -> laravel::Result<()> {
        let token_hash = hash(token);
        with_request(|request| {
            if request
                .found
                .as_ref()
                .is_some_and(|found| found.token_hash == token_hash)
            {
                request.replaced = true;
            }
        })
        .await;
        Ok(())
    }

    /// Only Laravel's password sign-in calls this, and there are no passwords.
    async fn destroy_others(&self, _user_id: &Value, _except: &str) -> laravel::Result<()> {
        Err(laravel::Error::msg("use session::sign_out_everywhere"))
    }

    async fn collect_garbage(&self, _lifetime: Duration) -> laravel::Result<()> {
        super::clean_up().await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    /// An app with a database, and no tables.
    fn create() -> laravel::Application {
        let folder = env!("CARGO_MANIFEST_DIR");
        crate::testing::prepare(laravel::Application::configure(), folder, "accounts_alone").create()
    }

    /// The tests with two copies of the app meet a real deadlock only now and then.
    #[laravel::test(app = create)]
    async fn a_statement_that_fails_once_runs_again(_app: laravel::Application) {
        let runs = AtomicU32::new(0);
        let run = || async {
            if runs.fetch_add(1, Ordering::Relaxed) == 0 {
                return Err(laravel::Error::msg("the database stopped it"));
            }
            Ok(1)
        };
        assert_eq!(insist(run).await.unwrap(), 1);
        assert_eq!(runs.load(Ordering::Relaxed), 2);
        let never = || async { Err::<(), _>(laravel::Error::msg("it never works")) };
        assert!(insist(never).await.is_err());
    }
}
