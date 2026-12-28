//! Passwords, for people whose devices have no passkeys (record 0001, Decision 66).
//!
//! | Module | What it does |
//! |---|---|
//! | `rules` | says which passwords we refuse |
//! | `hashing` | makes and compares the hashes, a few at a time |
//!
//! A password counts as much as a passkey: it signs in, it's a fresh check, and recovery codes stand in for it. Like
//! `componentor_accounts::passkeys`, whatever changes one locks the person first.
//!
//! **What a stranger can learn:** nothing about who is a user here. An address that nobody has takes the same way as one
//! that somebody has: the same limits, the same work and as many rows written, and then the same answer.
//!
//! The hash is only in the table `passwords`, and only this module reads it.

mod hashing;
mod rules;

use std::net::IpAddr;

use componentor_accounts::audit::{self, Action, By};
use componentor_accounts::people::{self, Asker, Entry, Removed, TRIES};
use componentor_accounts::rate_limits::{self, TooMany, Try, Who};
use componentor_accounts::session::now;
use componentor_accounts::{passkeys, second_step};
use componentor_core::access::users::address;
use laravel::db::{self, Builder, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use unicode_normalization::UnicodeNormalization as _;

pub use hashing::{Hash, make};
pub use rules::{About, LONGEST, SHORTEST, refusal};

use super::{from_there, limits, passkeys_work, with_email};

/// The key of a password in the audit log and in sessions.
pub const KEY: &str = "password";

/// A password as someone typed it. It can't be written into a log, or sent anywhere, by accident.
///
/// The same letter can be typed as one character or as two, depending on the device. Here it's always the same.
#[derive(Clone, PartialEq, Eq, laravel::Newtype)]
pub struct Typed(String);

impl Typed {
    #[must_use]
    pub fn new(text: &str) -> Self {
        Self(text.nfc().collect())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl std::fmt::Debug for Typed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Typed([redacted])")
    }
}

impl<'de> Deserialize<'de> for Typed {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(|text| Self::new(&text))
    }
}

/// What its owner sees of it.
#[derive(Debug, Clone, Serialize, db::FromRow)]
pub struct Info {
    pub changed_at: Timestamp,
    pub last_used_at: Option<Timestamp>,
}

pub async fn info(person: Uuid) -> laravel::Result<Option<Info>> {
    of(person).select(["changed_at", "last_used_at"]).first().await
}

pub async fn has(person: Uuid) -> laravel::Result<bool> {
    Ok(of(person).count().await? > 0)
}

/// What came of a password that someone typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tried {
    /// Whose it is, and the round of their sessions from before it was compared. Whatever changes the password at the
    /// same moment ends the session that begins with this.
    Right(Entry),
    Wrong,
    TooMany(TooMany),
}

/// Try to sign in with an address and a password.
pub async fn sign_in(email: &str, typed: &Typed, ip: IpAddr) -> laravel::Result<Tried> {
    let limits = [
        (limits::PASSWORD, Who::Address(ip)),
        (limits::PASSWORD_FOR_ONE, Who::Person(line_of(email))),
    ];
    let counted = match rate_limits::attempt_all(&limits).await? {
        Ok(counted) => counted,
        Err(too_many) => return Ok(Tried::TooMany(too_many)),
    };
    let person = match address(email) {
        Some(email) => with_email(&email).await?,
        None => None,
    };
    // Nobody has this ID, so an unknown address takes the same way as a known one.
    let by = By {
        person: person.unwrap_or_else(Uuid::nil),
        ip,
    };
    let tried = check(by.person, typed, counted).await?;
    if tried == Tried::Wrong {
        note_failure(by).await?;
    }
    Ok(tried)
}

/// Try the password of someone who is signed in, to confirm who it is.
pub async fn confirm(by: By, typed: &Typed) -> laravel::Result<Tried> {
    let limits = [
        (limits::PASSWORD, Who::Address(by.ip)),
        (limits::PASSWORD_TO_CONFIRM, Who::Person(by.person)),
    ];
    let counted = match rate_limits::attempt_all(&limits).await? {
        Ok(counted) => counted,
        Err(too_many) => return Ok(Tried::TooMany(too_many)),
    };
    let tried = check(by.person, typed, counted).await?;
    if tried == Tried::Wrong {
        audit::record_failure(by, Action::ConfirmFailed, Some(KEY)).await?;
    }
    Ok(tried)
}

/// Compare a password with this person's. Only a wrong one stays counted.
async fn check(person: Uuid, typed: &Typed, counted: Vec<Try>) -> laravel::Result<Tried> {
    #[derive(db::FromRow)]
    struct Row {
        id: Uuid,
        hash: String,
    }
    // Before the hash, so that a change of it at the same moment ends this session too.
    let round = people::round(person).await?;
    let row: Option<Row> = of(person).select(["id", "hash"]).first().await?;
    let (id, hash) = row.map_or_else(
        || (None, Hash::of_nobody()),
        |row| (Some(row.id), Hash::stored(row.hash)),
    );
    // Nobody could choose a longer one.
    let right = if typed.0.chars().count() > LONGEST {
        false
    } else {
        match hashing::matches(typed, &hash).await? {
            Ok(right) => right,
            Err(too_many) => {
                // It was no guess, because nothing was compared.
                rate_limits::take_back(counted).await?;
                return Ok(Tried::TooMany(too_many));
            }
        }
    };
    let (true, Some(id), Some(round)) = (right, id, round) else {
        return Ok(Tried::Wrong);
    };
    rate_limits::take_back(counted).await?;
    // If there's no turn for it now, the next sign-in does it.
    let renewed = match hash.is_outdated() {
        true => make(typed).await?.ok(),
        false => None,
    };
    // Another password at the same moment has another ID, and stays as it is.
    let this = passwords().filter(col("id").eq(id));
    match renewed {
        Some(hash) => {
            this.update(values! { hash: hash.as_str(), last_used_at: now() })
                .await?
        }
        None => this.update(values! { last_used_at: now() }).await?,
    };
    Ok(Tried::Right(Entry { person, round }))
}

/// Write down that someone couldn't sign in, as often as other failures. Whatever isn't written is counted instead, so
/// that each failure writes one row, and takes as long.
async fn note_failure(by: By) -> laravel::Result<()> {
    let room = audit::may_record_failure(by.person, Action::SignInFailed, Some(KEY)).await?;
    if room && !by.person.is_nil() {
        return audit::record(by, Action::SignInFailed, None, Some(KEY)).await;
    }
    // It never refuses anyone.
    let _ = rate_limits::attempt(limits::NOT_WRITTEN_DOWN, by.ip).await?;
    Ok(())
}

/// Where the tries for this address are counted, whether or not anyone has it.
fn line_of(email: &str) -> Uuid {
    let email = email.trim().to_lowercase();
    let hash = Sha256::digest(email.as_bytes());
    let mut bytes = [0; 16];
    bytes.copy_from_slice(&hash[..16]);
    Uuid::from_bytes(bytes)
}

/// What came of a new password.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    Added,
    /// It took the place of another one, and every other browser is signed out. This one needs
    /// [`only_this_one`](componentor_accounts::session::only_this_one) after it.
    Changed,
    /// Another browser signed this one out a moment ago.
    SignedOut,
}

/// Keep a new password.
pub async fn set(asker: Asker, hash: &Hash) -> laravel::Result<Kept> {
    let by = asker.by;
    db::transaction_with_attempts(TRIES, async |_| {
        if !people::lock_for(asker).await? {
            return Ok(Kept::SignedOut);
        }
        if !second_step::has_strong_proof(by.person).await? {
            people::protection_begins(by).await?;
        }
        let had_one = of(by.person).delete().await? > 0;
        passwords()
            .insert(values! { id: uuid7(), person_id: by.person, hash: hash.as_str(), changed_at: now() })
            .await?;
        if had_one {
            people::start_new_round(asker).await?;
            audit::record(by, Action::PasswordChanged, None, None).await?;
            return Ok(Kept::Changed);
        }
        audit::record(by, Action::PasswordAdded, None, None).await?;
        Ok(Kept::Added)
    })
    .await
}

/// Whether someone can sign in by themselves without their password.
pub async fn can_go(person: Uuid) -> laravel::Result<bool> {
    // Where passkeys can't work, having one is no way in.
    Ok((passkeys_work() && passkeys::has_any(person).await?) || from_there::has_account(person).await?)
}

/// Take away someone's password, if there is another way in. Every other browser is signed out. This one needs
/// [`only_this_one`](componentor_accounts::session::only_this_one) after it.
pub async fn remove(asker: Asker) -> laravel::Result<Removed> {
    let by = asker.by;
    db::transaction_with_attempts(TRIES, async |_| {
        if !people::lock_for(asker).await? || !has(by.person).await? {
            return Ok(Removed::NotTheirs);
        }
        if !can_go(by.person).await? {
            return Ok(Removed::LastOne);
        }
        of(by.person).delete().await?;
        people::end_if_unprotected(by.person).await?;
        people::start_new_round(asker).await?;
        audit::record(by, Action::PasswordRemoved, None, None).await?;
        Ok(Removed::Done(KEY.to_owned()))
    })
    .await
}

/// Everything here of a person.
pub async fn delete(person: Uuid) -> laravel::Result<()> {
    of(person).delete().await?;
    Ok(())
}

fn of(person: Uuid) -> Builder {
    passwords().use_write_connection().filter(col("person_id").eq(person))
}

fn passwords() -> Builder {
    db::table("passwords")
}

#[cfg(test)]
mod tests {
    use super::{Typed, line_of};

    #[test]
    fn the_same_letters_are_the_same_password_on_every_device() {
        assert_eq!(
            Typed::new("p\u{e5} tunet i kveld"),
            Typed::new("pa\u{30a} tunet i kveld")
        );
        assert_eq!(format!("{:?}", Typed::new("a few quiet words")), "Typed([redacted])");
    }

    #[test]
    fn an_address_has_one_line_however_it_is_typed() {
        assert_eq!(line_of(" Ann@Bakery.example "), line_of("ann@bakery.example"));
        assert_ne!(line_of("ann@bakery.example"), line_of("bo@bakery.example"));
    }
}
