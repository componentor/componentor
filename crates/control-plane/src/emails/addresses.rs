//! Where emails about an account go.
//!
//! The first login of an account can be a thief's, and so can the last. So nobody can stop the emails to an address by
//! taking it off the account: it hears for another [`FORMER_FOR`] what happens. Whoever is told too much then is only
//! someone who could sign in to that account until now.

use std::time::Duration;

use laravel::db::{self, Builder, col, values};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use super::outbox;
use crate::details;
use crate::session::now;

/// How long an address that left an account still hears what happens to it.
pub const FORMER_FOR: Duration = Duration::from_hours(30 * 24);

/// Every address of an account: the contact address, those of the logins, and those that left it lately. Only
/// addresses that a provider has verified.
pub(super) async fn every(person: Uuid) -> laravel::Result<Vec<String>> {
    let mut all: Vec<String> = contact(person).await?.into_iter().collect();
    let former: Vec<String> = former_of(person)
        .filter(col("until").gt(now()))
        .order_by(col("address"))
        .pluck("address")
        .await?;
    for address in details::addresses(person).await?.into_iter().chain(former) {
        if !all.contains(&address) {
            all.push(address);
        }
    }
    Ok(all)
}

/// Those of them that take our emails, without repeats.
pub(super) async fn reachable(person: Uuid, addresses: Vec<String>) -> laravel::Result<Vec<String>> {
    let not: Vec<String> = unreachable()
        .use_write_connection()
        .filter(col("person_id").eq(person))
        .pluck("address")
        .await?;
    let mut all = Vec::new();
    for address in addresses {
        if !not.contains(&address) && !all.contains(&address) {
            all.push(address);
        }
    }
    Ok(all)
}

/// An address may just have left the account. If it has, it still hears about it for a while. Call it in the
/// transaction with the change, after the change and before the entry in the log.
pub(crate) async fn may_have_left(person: Uuid, address: &str) -> laravel::Result<()> {
    if contact(person).await?.as_deref() == Some(address)
        || details::addresses(person).await?.iter().any(|theirs| theirs == address)
    {
        return Ok(());
    }
    let until = now() + FORMER_FOR;
    // Not `upsert`: MariaDB doesn't understand what it writes for MySQL.
    former()
        .insert_or_ignore(values! { person_id: person, address: address, until: until })
        .await?;
    former_of(person)
        .filter(col("address").eq(address))
        .update(values! { until: until })
        .await?;
    Ok(())
}

/// Until when an address that has left the account hears about it. `None` for one that belongs to it.
pub(super) async fn former_until(person: Uuid, address: &str) -> laravel::Result<Option<Timestamp>> {
    let is_theirs = contact(person).await?.as_deref() == Some(address)
        || details::addresses(person).await?.iter().any(|theirs| theirs == address);
    if is_theirs {
        return Ok(None);
    }
    former_of(person)
        .filter(col("address").eq(address))
        .value("until")
        .await
}

/// Whether any account has this address in any way.
pub(super) async fn is_used(address: &str) -> laravel::Result<bool> {
    let people = db::table("people").filter(col("email").eq(address));
    let logins = db::table("identities").filter(col("email").eq(address));
    let former = former().filter(col("address").eq(address));
    for rows in [people, logins, former] {
        if rows.use_write_connection().exists().await? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// An email to this address didn't arrive and never will, or whoever forwards it says so. Needs the person's lock.
pub(crate) async fn cannot_be_reached(person: Uuid, address: &str) -> laravel::Result<()> {
    unreachable()
        .insert_or_ignore(values! { person_id: person, address: address, since: now() })
        .await?;
    Ok(())
}

/// The contact address of this person, if our emails don't get there.
pub async fn unreachable_contact(person: Uuid) -> laravel::Result<Option<String>> {
    let Some(contact) = contact(person).await? else {
        return Ok(None);
    };
    let is_marked = unreachable()
        .use_write_connection()
        .filter(col("person_id").eq(person) & col("address").eq(&contact))
        .exists()
        .await?;
    Ok(is_marked.then_some(contact))
}

/// The person says that their contact address works now. The supplier has to forget that it didn't, too.
pub async fn works_again(person: Uuid) -> laravel::Result<()> {
    db::transaction_with_attempts(crate::people::TRIES, async |_| {
        crate::people::lock(person).await?;
        let Some(address) = unreachable_contact(person).await? else {
            return Ok(());
        };
        can_be_reached(person, &address).await
    })
    .await
}

/// Write to this address again, if we had stopped. Needs the person's lock.
pub(crate) async fn can_be_reached(person: Uuid, address: &str) -> laravel::Result<()> {
    let was_marked = unreachable()
        .filter(col("person_id").eq(person) & col("address").eq(address))
        .delete()
        .await?
        > 0;
    if was_marked {
        outbox::unblock(person, address).await?;
    }
    Ok(())
}

pub(super) async fn delete(person: Uuid) -> laravel::Result<()> {
    former_of(person).delete().await?;
    unreachable().filter(col("person_id").eq(person)).delete().await?;
    Ok(())
}

pub(super) async fn clean_up() -> laravel::Result<()> {
    former().filter(col("until").le(now())).delete().await?;
    Ok(())
}

pub(super) async fn contact(person: Uuid) -> laravel::Result<Option<String>> {
    db::table("people")
        .use_write_connection()
        .filter(col("id").eq(person))
        .value("email")
        .await
}

fn former_of(person: Uuid) -> Builder {
    former().use_write_connection().filter(col("person_id").eq(person))
}

fn former() -> Builder {
    super::table("former_addresses")
}

fn unreachable() -> Builder {
    super::table("unreachable_addresses")
}
