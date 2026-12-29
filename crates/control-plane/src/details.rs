//! A person's name and contact address, which they can correct (record 0003, Decision 30).
//!
//! Nobody can type an address here, because we write only to addresses that somebody has verified (record 0007,
//! Decision 4). They choose among the addresses that Google, GitHub and others have verified for their connected logins.

use std::net::IpAddr;

use laravel::db::{self, Builder, col, values};
use laravel::str::Uuid;

use crate::audit::{self, Action, By};
use crate::emails;
use crate::people::{self, Asker};
use crate::rate_limits::{self, CONTACT, RENAME, TooMany, Who};
use crate::sign_in::{LONGEST_NAME, one_line};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Renamed {
    Done,
    /// There's nothing in it that can be seen.
    Empty,
    TooLong,
    /// It's their name already.
    Same,
    TooMany(TooMany),
    /// The account is gone, or this browser was signed out a moment ago.
    Nobody,
}

/// Give a person another name. Their personal account has the same one.
pub async fn rename(asker: Asker, name: &str) -> laravel::Result<Renamed> {
    let name = one_line(name);
    if name.is_empty() {
        return Ok(Renamed::Empty);
    }
    if name.chars().count() > LONGEST_NAME {
        return Ok(Renamed::TooLong);
    }

    let person = asker.by.person;
    db::transaction_with_attempts(people::TRIES, async |_| {
        if !people::lock_for(asker).await? {
            return Ok(Renamed::Nobody);
        }
        let before: Option<String> = people_row(person).value("name").await?;
        if before.as_ref() == Some(&name) {
            return Ok(Renamed::Same);
        }
        // In the transaction and behind the lock: only a change counts, and never one too many.
        if let Err(too_many) = rate_limits::attempt(RENAME, Who::Person(person)).await? {
            return Ok(Renamed::TooMany(too_many));
        }
        people_row(person).update(values! { name: &name }).await?;
        people::personal_account(person)
            .await?
            .update(values! { name: &name })
            .await?;
        audit::record(asker.by, Action::NameChanged, None, None).await?;
        Ok(Renamed::Done)
    })
    .await
}

/// The verified addresses of a person's logins, without repeats. That of the oldest login comes first.
pub async fn addresses(person: Uuid) -> laravel::Result<Vec<String>> {
    let verified: Vec<Option<String>> = db::table("identities")
        .use_write_connection()
        .filter(col("person_id").eq(person) & col("email_verified").eq(true) & col("email").is_not_null())
        .order_by(col("connected_at"))
        .order_by(col("id"))
        .pluck("email")
        .await?;
    let mut all: Vec<String> = Vec::new();
    for address in verified.into_iter().flatten() {
        if !all.contains(&address) {
            all.push(address);
        }
    }
    Ok(all)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chosen {
    Done,
    /// None of their logins has this address, or it isn't verified.
    NotTheirs,
    /// It's the contact address of another account.
    Taken,
    TooMany(TooMany),
    Nobody,
}

/// Choose where we reach a person.
pub async fn choose_contact(asker: Asker, address: &str) -> laravel::Result<Chosen> {
    let by = asker.by;
    let done = db::transaction_with_attempts(people::TRIES, async |_| {
        if !people::lock_for(asker).await? {
            return Ok(Chosen::Nobody);
        }
        if contact(by.person).await?.as_deref() == Some(address) {
            return Ok(Chosen::Done);
        }
        if !addresses(by.person).await?.iter().any(|theirs| theirs == address) {
            return Ok(Chosen::NotTheirs);
        }
        if let Err(too_many) = rate_limits::attempt(CONTACT, Who::Person(by.person)).await? {
            return Ok(Chosen::TooMany(too_many));
        }
        change_contact(by.person, Some(by.ip), address).await?;
        Ok(Chosen::Done)
    })
    .await;
    match done {
        // The database keeps each address to one account.
        Err(error) if db::is_unique_violation(&error) => Ok(Chosen::Taken),
        done => done,
    }
}

/// After a login is disconnected: if no login that is left has the contact address, take the oldest
/// verified one that is left. Otherwise we'd go on writing to someone who had connected a login of their
/// own, or to an address that the person has lost. If no other can be used, the old one stays, because
/// there must be one.
///
/// Without an address, the app did it by itself. Needs the person's lock, in the same transaction.
pub(crate) async fn keep_reachable(person: Uuid, ip: Option<IpAddr>) -> laravel::Result<()> {
    let left = addresses(person).await?;
    if contact(person).await?.is_some_and(|contact| left.contains(&contact)) {
        return Ok(());
    }
    for address in left {
        let taken = db::table("people").filter(col("email").eq(&address)).count().await? > 0;
        if !taken {
            return change_contact(person, ip, &address).await;
        }
    }
    Ok(())
}

async fn change_contact(person: Uuid, ip: Option<IpAddr>, address: &str) -> laravel::Result<()> {
    let before = contact(person).await?.unwrap_or_default();
    people_row(person).update(values! { email: address }).await?;
    emails::addresses::may_have_left(person, &before).await?;
    emails::contact_changed(person, &before, address).await?;
    match ip {
        Some(ip) => audit::record(By { person, ip }, Action::ContactChanged, None, None).await,
        None => audit::record_by_app(person, Action::ContactChanged).await,
    }
}

async fn contact(person: Uuid) -> laravel::Result<Option<String>> {
    people_row(person).value("email").await
}

fn people_row(person: Uuid) -> Builder {
    db::table("people").filter(col("id").eq(person))
}
