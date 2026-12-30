//! Emails that the site sends, such as invitations (record 0018, Decisions 8 and 46). It can't send any by itself: a plugin
//! does, the first one at `send_email` that has what it needs. The site keeps each email until the plugin says that it's sent,
//! and tries again for three days.
//!
//! An email is encrypted in the database, because a link in it can let somebody in, and it's deleted when it's sent or given
//! up. With no plugin for it, there are no emails, and nothing here asks the database for any.

use std::time::Duration;

use componentor_accounts::session::now;
use componentor_plugin_host::limits::Purpose;
use componentor_plugin_package::Hook;
use componentor_plugin_sdk::hooks::{Email, Sent};
use laravel::container::Registrar;
use laravel::crypt::{decrypt_string, encrypt_string};
use laravel::db::{self, Builder, FromRow, col, values};
use laravel::foundation::ServiceProvider;
use laravel::str::{Uuid, uuid7};
use laravel::time::{Timestamp, ToSpan as _};

use crate::plugins;
use crate::plugins::hooks::Handler;
use crate::site;

/// How long to wait after each try that didn't work, in minutes. The last one counts for all that follow.
const WAITS: [u64; 9] = [1, 5, 15, 30, 60, 120, 240, 360, 360];
/// Then it's given up.
const TRIED_FOR: Duration = Duration::from_hours(3 * 24);
/// That it was given up is shown for so long.
const SAID_FOR: Duration = Duration::from_hours(30 * 24);
/// Nobody else sends it meanwhile. More than the longest call takes.
const HELD_FOR: Duration = Duration::from_mins(12);
/// So many at once, by one copy of the site.
const A_ROUND: u64 = 50;
/// After so many in a row that didn't go, the others wait for the next round. It's most likely not about them.
const ENOUGH: usize = 3;

const WAITING: &str = "waiting";
/// The supplier or the mail server will never take it.
const REFUSED: &str = "refused";
/// It was tried for too long.
const LATE: &str = "late";

/// An email to send.
#[derive(Debug, Clone)]
pub struct New {
    /// Such as `invitation`.
    pub kind: &'static str,
    pub to: String,
    pub name: Option<String>,
    pub subject: String,
    pub text: String,
}

/// How it is with an email that isn't sent yet.
#[derive(Debug, Clone, FromRow, serde::Serialize)]
pub struct Unsent {
    pub id: Uuid,
    pub kind: String,
    pub state: String,
    pub tries: i32,
    pub first_at: Timestamp,
    pub next_at: Timestamp,
    pub why: Option<String>,
    pub needs_a_person: bool,
}

/// What came of a try.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Sent,
    /// It's tried again.
    NotYet(String),
    GivenUp(String),
    /// It isn't there any more, or somebody else is sending it.
    NotHere,
}

fn emails() -> Builder {
    db::table("outgoing_emails")
}

/// The plugin that sends emails, if one is on and has every setting that it needs.
async fn sender() -> laravel::Result<Option<Handler>> {
    let set = plugins::here().await?;
    for handler in set.at(Hook::SendEmail) {
        let Some(manifest) = handler.plugin.manifest() else {
            continue;
        };
        let kept = plugins::settings::read(&manifest.slug).await?;
        if kept.missing(manifest).is_none() {
            return Ok(Some(handler.clone()));
        }
    }
    Ok(None)
}

/// Whether the site can send emails now.
///
/// # Errors
///
/// Fails when the database does.
pub async fn are_sent() -> laravel::Result<bool> {
    Ok(sender().await?.is_some())
}

/// Keep an email, to be sent as soon as possible. In a transaction, it's only sent if that goes through.
///
/// # Errors
///
/// Fails when the database does.
pub async fn queue(email: New) -> laravel::Result<Uuid> {
    let id = uuid7();
    let whole = Email {
        id: id.to_string(),
        site: site::title().await?,
        to: email.to,
        name: email.name,
        subject: email.subject,
        text: email.text,
        html: None,
    };
    emails()
        .insert(values! {
            id: id, kind: email.kind, content: encrypt_string(&serde_json::to_string(&whole)?)?, state: WAITING, tries: 0,
            first_at: now(), next_at: now(), needs_a_person: false,
        })
        .await?;
    Ok(id)
}

/// Send it now, without anybody waiting for it.
pub fn send_soon(id: Uuid) {
    let work = async move { send(id).await.map(drop) };
    if let Err(error) = laravel::task::background(work) {
        // The next round takes it.
        tracing::warn!(%error, "an email isn't sent right away");
    }
}

/// Try to send one, if it's its time.
///
/// # Errors
///
/// Fails when the database does. The next round goes on from there.
pub async fn send(id: Uuid) -> laravel::Result<Outcome> {
    let Some(handler) = sender().await? else {
        return Ok(Outcome::NotYet("no plugin can send it now".to_owned()));
    };
    let one = || emails().filter(col("id").eq(id));
    let is_free = col("held_until").is_null() | col("held_until").lt(now());
    let mine = one()
        .filter(col("state").eq(WAITING) & col("next_at").le(now()))
        .filter(is_free)
        .update(values! { held_until: now() + HELD_FOR, tries: col("tries") + 1 })
        .await?;
    if mine == 0 {
        return Ok(Outcome::NotHere);
    }
    #[derive(FromRow)]
    struct Row {
        content: Option<String>,
        tries: i32,
        first_at: Timestamp,
    }
    let row: Option<Row> = one().use_write_connection().get().await?.pop();
    let Some(Row {
        content,
        tries,
        first_at,
    }) = row
    else {
        return Ok(Outcome::NotHere);
    };
    let email = content.and_then(|content| decrypt_string(&content).ok());
    let email = email.and_then(|email| serde_json::from_str::<Email>(&email).ok());
    let Some(email) = email else {
        // The site has another key than when it was kept.
        return give_up(id, LATE, "it can't be read any more".to_owned()).await;
    };
    let read = |answer| {
        let answers: Vec<Sent> = serde_json::from_value(answer).map_err(|error| error.to_string())?;
        <[Sent; 1]>::try_from(answers).map_err(|_| "it must answer for one email".to_owned())
    };
    let input = serde_json::to_value([&email])?;
    let plugin = &handler.plugin;
    let answer = plugin
        .call_and_read(None, Purpose::Background, &handler.function, &input, read)
        .await;
    let (after, why, needs_a_person) = match answer {
        Ok([Sent::Accepted]) => {
            one().delete().await?;
            return Ok(Outcome::Sent);
        }
        Ok([Sent::Refused(why)]) => return give_up(id, REFUSED, why).await,
        Ok(
            [
                Sent::Later {
                    after,
                    why,
                    needs_a_person,
                },
            ],
        ) => (after, why, needs_a_person),
        Err(failed) => (None, format!("the plugin failed: {failed}"), false),
    };
    let tried = usize::try_from(tries).unwrap_or(1).max(1);
    let wait = Duration::from_mins(WAITS[(tried - 1).min(WAITS.len() - 1)]);
    let wait = wait.max(Duration::from_secs(after.unwrap_or(0)).min(Duration::from_hours(24)));
    if now() + wait > first_at + TRIED_FOR {
        return give_up(id, LATE, why).await;
    }
    let why = short(&why);
    one()
        .update(values! {
            next_at: now() + wait, held_until: None::<Timestamp>, why: &why, needs_a_person: needs_a_person,
        })
        .await?;
    tracing::warn!(plugin = plugin.entry.slug, why, "an email couldn't be sent yet");
    Ok(Outcome::NotYet(why))
}

fn short(why: &str) -> String {
    why.chars().take(500).collect()
}

/// Nobody can read the email any more, and the page says why it wasn't sent.
async fn give_up(id: Uuid, state: &str, why: String) -> laravel::Result<Outcome> {
    let why = short(&why);
    emails()
        .filter(col("id").eq(id))
        .update(values! { state: state, content: None::<String>, held_until: None::<Timestamp>, why: &why })
        .await?;
    tracing::warn!(state, why, "an email is given up");
    Ok(Outcome::GivenUp(why))
}

/// Send what waits and has its time now.
///
/// # Errors
///
/// Fails when the database does. The next round goes on from there.
pub async fn send_all() -> laravel::Result<()> {
    if plugins::here().await?.at(Hook::SendEmail).is_empty() || sender().await?.is_none() {
        return Ok(());
    }
    let due: Vec<Uuid> = emails()
        .use_write_connection()
        .filter(col("state").eq(WAITING) & col("next_at").le(now()))
        .order_by("next_at")
        .limit(A_ROUND)
        .pluck("id")
        .await?;
    let mut in_a_row = 0;
    for id in due {
        match send(id).await? {
            Outcome::NotYet(_) => in_a_row += 1,
            _ => in_a_row = 0,
        }
        if in_a_row == ENOUGH {
            break;
        }
    }
    Ok(())
}

/// The ones that wait or were given up, the newest first.
///
/// # Errors
///
/// Fails when the database does.
pub async fn unsent() -> laravel::Result<Vec<Unsent>> {
    emails()
        .use_write_connection()
        .select([
            "id",
            "kind",
            "state",
            "tries",
            "first_at",
            "next_at",
            "why",
            "needs_a_person",
        ])
        .order_by(col("first_at").desc())
        .limit(20)
        .get()
        .await
}

/// Give up what waits for a plugin that never came, and forget what was given up long ago.
pub(crate) async fn clean_up() -> laravel::Result<()> {
    let too_late = emails().filter(col("state").eq(WAITING) & col("first_at").lt(now() - TRIED_FOR));
    too_late
        .update(values! { state: LATE, content: None::<String> })
        .await?;
    emails()
        .filter(col("first_at").lt(now() - TRIED_FOR - SAID_FOR))
        .delete()
        .await?;
    Ok(())
}

#[derive(Debug)]
pub struct EmailsServiceProvider;

impl ServiceProvider for EmailsServiceProvider {
    fn register(&self, app: &mut Registrar) {
        app.ticks()
            .every(1.minute(), send_all)
            .name("emails:send")
            .when(|host| host.is_server());
    }
}
