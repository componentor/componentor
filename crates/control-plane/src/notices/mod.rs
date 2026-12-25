//! Notices to everyone who has an account (record 0007, Decisions 10 and 11).
//!
//! A notice stands at the top of every account page until the person closes it, and stays in a list afterwards. Only
//! a command on the server makes one (`commands.rs`).

mod commands;

use std::time::Duration;

use laravel::db::{self, Builder, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::http::return_path;
use crate::session::now;
use crate::sign_in::one_line;
use crate::words::{Unusable, words};
use crate::{emails, people};

/// How long before new terms start to apply everyone is told.
pub const AHEAD: Duration = Duration::from_hours(30 * 24);

const LONGEST_TITLE: usize = 200;
const LONGEST_TEXT: usize = 5000;
const LONGEST_LINK: usize = 500;
const LONGEST_KEY: usize = 60;

/// A notice that is ready to go out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct New {
    title: String,
    text: String,
    link: Option<String>,
    terms: Option<NewTerms>,
}

/// What a notice about new terms has too. Its link goes to the new text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewTerms {
    /// Where it says what has changed.
    pub changes_link: String,
    pub applies_at: Timestamp,
}

/// Why a notice can't go out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Title(Unusable),
    Text(Unusable),
    /// It's neither a path on this site nor an address with `https://`, or it's too long.
    Link,
    /// New terms need a link to their text.
    NoLink,
    /// The day on which new terms start to apply is less than [`AHEAD`] away.
    TooSoon,
    /// The key isn't a short name.
    Key,
    /// Another notice went out with this key.
    KeyIsTaken,
}

/// What came of adding a notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Added {
    /// It went out, and this many emails wait to be sent.
    Now(u64),
    /// The same command had done it, at this time.
    Before(Timestamp),
}

/// The ID of the notice with this key. The same key always gives the same one, and the ID is unique in the database, so
/// a second notice with it can't be saved.
fn id_for(key: &str) -> Result<Uuid, Problem> {
    let is_short = (1..=LONGEST_KEY).contains(&key.len());
    let is_plain = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-';
    if !is_short || !key.bytes().all(is_plain) {
        return Err(Problem::Key);
    }
    let hash = Sha256::digest(format!("notice:add --once {key}"));
    let mut id = [0; 16];
    id.copy_from_slice(&hash[..16]);
    // Version 8, for IDs that are made in a way of one's own (RFC 9562).
    id[6] = id[6] & 0x0f | 0x80;
    id[8] = id[8] & 0x3f | 0x80;
    Ok(Uuid::from_bytes(id))
}

impl New {
    /// # Errors
    ///
    /// Fails with the first thing that is wrong.
    pub fn check(title: &str, text: &str, link: Option<&str>, terms: Option<NewTerms>) -> Result<Self, Problem> {
        let title = one_line(title);
        if title.is_empty() {
            return Err(Problem::Title(Unusable::Empty));
        }
        if title.chars().count() > LONGEST_TITLE {
            return Err(Problem::Title(Unusable::TooLong));
        }
        let text = words(text, LONGEST_TEXT).map_err(Problem::Text)?;
        let link = link.map(check_link).transpose()?;
        if let Some(terms) = &terms {
            check_link(&terms.changes_link)?;
            if link.is_none() {
                return Err(Problem::NoLink);
            }
            if terms.applies_at < now() + AHEAD {
                return Err(Problem::TooSoon);
            }
        }
        Ok(Self {
            title,
            text,
            link,
            terms,
        })
    }
}

fn check_link(link: &str) -> Result<String, Problem> {
    let is_https = link
        .strip_prefix("https://")
        .is_some_and(|rest| rest.starts_with(|first: char| first.is_ascii_alphanumeric()));
    let is_plain = link.bytes().all(|byte| byte.is_ascii_graphic()) && link.len() <= LONGEST_LINK;
    if is_plain && (is_https || return_path(link).is_some()) {
        Ok(link.to_owned())
    } else {
        Err(Problem::Link)
    }
}

/// A notice that went out.
#[derive(Debug, Clone, Serialize, db::FromRow)]
pub struct Notice {
    pub id: Uuid,
    pub title: String,
    pub text: String,
    pub link: Option<String>,
    pub changes_link: Option<String>,
    /// When new terms start to apply. Nothing for any other notice.
    pub applies_at: Option<Timestamp>,
    pub made_at: Timestamp,
}

const NOTICE: [&str; 7] = ["id", "title", "text", "link", "changes_link", "applies_at", "made_at"];

/// How many people it would reach now.
async fn readers() -> laravel::Result<u64> {
    db::table("people").use_write_connection().count().await
}

/// Whether this notice went out before with this ID, and when.
async fn went_out(new: &New, id: Uuid) -> laravel::Result<Result<Option<Timestamp>, Problem>> {
    let Some(there) = find(id).await? else {
        return Ok(Ok(None));
    };
    let terms = new.terms.as_ref();
    let is_the_same = there.title == new.title
        && there.text == new.text
        && there.link == new.link
        && there.changes_link.as_ref() == terms.map(|terms| &terms.changes_link)
        && there.applies_at == terms.map(|terms| terms.applies_at);
    Ok(if is_the_same {
        Ok(Some(there.made_at))
    } else {
        Err(Problem::KeyIsTaken)
    })
}

/// Show a notice to everyone from now on. Only a command on the server may call this.
///
/// The time to say yes to it can be long, so the day is looked at again.
///
/// If our emails reach people, everyone gets one too, saved in the same transaction. With an ID from [`id_for`], it goes
/// out once, however often and from wherever this is called.
async fn add(new: &New, once: Option<Uuid>, by: &str) -> laravel::Result<Result<Added, Problem>> {
    let terms = new.terms.as_ref();
    if terms.is_some_and(|terms| terms.applies_at < now() + AHEAD) {
        return Ok(Err(Problem::TooSoon));
    }
    let id = once.unwrap_or_else(uuid7);
    let row = || {
        notices().insert(values! {
            id: id,
            title: &new.title,
            text: &new.text,
            link: new.link.clone(),
            changes_link: terms.map(|terms| terms.changes_link.clone()),
            applies_at: terms.map(|terms| terms.applies_at),
            made_by: by,
            made_at: now(),
        })
    };
    let added = db::transaction_with_attempts(people::TRIES, async |_| {
        row().await?;
        emails::notice(id).await
    })
    .await;
    match added {
        Ok(waiting) => Ok(Ok(Added::Now(waiting))),
        // Somebody was faster, and has finished: the database lets the second one wait for the first.
        Err(error) if once.is_some() && db::is_unique_violation(&error) => match went_out(new, id).await? {
            Ok(Some(at)) => Ok(Ok(Added::Before(at))),
            Ok(None) => Err(error),
            Err(problem) => Ok(Err(problem)),
        },
        Err(error) => Err(error),
    }
}

/// Every notice, newest first.
pub async fn all() -> laravel::Result<Vec<Notice>> {
    newest_first(notices()).await
}

pub async fn are_any() -> laravel::Result<bool> {
    notices().exists().await
}

pub async fn find(id: Uuid) -> laravel::Result<Option<Notice>> {
    let one = notices().use_write_connection().filter(col("id").eq(id));
    one.select(NOTICE).first().await
}

/// What this person hasn't closed yet, newest first. Notices from before they had an account don't count: they
/// began with what applied by then.
pub async fn open_for(person: Uuid) -> laravel::Result<Vec<Notice>> {
    let since: Option<Timestamp> = db::table("people")
        .use_write_connection()
        .filter(col("id").eq(person))
        .value("created_at")
        .await?;
    let Some(since) = since else { return Ok(Vec::new()) };
    let closed = closed()
        .use_write_connection()
        .filter(col("person_id").eq(person) & col("closed_notices.notice_id").eq(col("notices.id")));
    newest_first(notices().filter(col("made_at").ge(since) & !db::exists(closed))).await
}

async fn newest_first(notices: Builder) -> laravel::Result<Vec<Notice>> {
    notices
        .use_write_connection()
        .select(NOTICE)
        .order_by(col("made_at").desc())
        .order_by(col("id").desc())
        .get()
        .await
}

/// Take a notice off the top of this person's pages. Says whether there is such a notice. Closing it again changes
/// nothing.
pub async fn close(person: Uuid, notice: Uuid) -> laravel::Result<bool> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        // Nothing may be added to an account that is being deleted.
        if people::lock(person).await?.is_none() || !notices().filter(col("id").eq(notice)).exists().await? {
            return Ok(false);
        }
        closed()
            .insert_or_ignore(values! { notice_id: notice, person_id: person, closed_at: now() })
            .await?;
        Ok(true)
    })
    .await
}

/// Everything here of a person whose account is being deleted.
pub async fn delete(person: Uuid) -> laravel::Result<()> {
    closed().filter(col("person_id").eq(person)).delete().await?;
    Ok(())
}

fn notices() -> Builder {
    db::table("notices")
}

fn closed() -> Builder {
    db::table("closed_notices")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_always_gives_the_same_id() {
        // Never change this one: a notice that went out would go out again.
        let id = id_for("counting-2026-12").unwrap();
        assert_eq!(id.to_string(), "82855eb0-abda-8d12-9b6d-6d2d1c57193a");
        assert_ne!(id_for("counting-2026-1"), Ok(id));
        for bad in ["", " ", "Counting", "a b", "a_b", "æ", &"a".repeat(61)] {
            assert_eq!(id_for(bad), Err(Problem::Key), "{bad:?}");
        }
    }

    #[test]
    fn a_link_leads_to_this_site_or_somewhere_safe() {
        for good in ["/terms", "/terms#changes", "https://example.com/a?b=c"] {
            assert_eq!(check_link(good).as_deref(), Ok(good));
        }
        let long = format!("https://example.com/{}", "a".repeat(500));
        for bad in [
            "",
            "terms",
            "//example.com",
            "http://example.com",
            "javascript:alert(1)",
            "https://",
            "https:///x",
            "https://example.com/a b",
            "/terms\n",
            &long,
        ] {
            assert_eq!(check_link(bad), Err(Problem::Link), "{bad:?}");
        }
    }
}
