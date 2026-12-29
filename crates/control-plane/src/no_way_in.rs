//! Accounts that nothing opens any more, because the provider of the only login says that it was deleted there (record
//! 0003, Decision 40). The addresses of the account are told at once. After [`WAIT`] it's deleted.
//!
//! Nobody asked for that. So a login counts as a way in even if its provider is turned off here right now, and an account
//! stays as long as others would miss it, or a site of it is used (as in `unused.rs`).

use std::time::Duration;

use laravel::db::{self, Builder, col, values};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::audit::{self, Action};
use crate::leaving::is_missed;
use crate::session::now;
use crate::{hosting, passkeys, people};

/// How long the account waits.
pub const WAIT: Duration = Duration::from_hours(30 * 24);

/// A login has just gone. Notes it if that was the last way in. Needs the person's lock, in the same transaction.
pub(crate) async fn begins_if_so(person: Uuid) -> laravel::Result<()> {
    if has_a_way_in(person).await? {
        return Ok(());
    }
    one(person).update(values! { no_way_in_since: now() }).await?;
    audit::record_by_app(person, Action::NoWayIn).await
}

/// When this account will be deleted, if nothing opens it.
pub async fn until(person: Uuid) -> laravel::Result<Option<Timestamp>> {
    let since: Option<Option<Timestamp>> = one(person).use_write_connection().value("no_way_in_since").await?;
    match since.flatten() {
        Some(since) if !has_a_way_in(person).await? => Ok(Some(since + WAIT)),
        _ => Ok(None),
    }
}

/// The same for the account that has this contact address.
pub async fn of_address(email: &str) -> laravel::Result<Option<Timestamp>> {
    let person: Option<Uuid> = db::table("people")
        .use_write_connection()
        .filter(col("email").eq(email) & col("no_way_in_since").is_not_null())
        .value("id")
        .await?;
    match person {
        Some(person) => until(person).await,
        None => Ok(None),
    }
}

/// Delete those whose time is up. Safe to run from several copies of the app at once.
pub async fn look() -> laravel::Result<()> {
    let due: Vec<Uuid> = db::table("people")
        .filter(col("no_way_in_since").le(now() - WAIT))
        .order_by(col("no_way_in_since"))
        .pluck("id")
        .await?;
    for person in due {
        // One that fails holds nobody else up, and is tried again the next time.
        if let Err(error) = delete_if_so(person).await {
            tracing::error!("an account that nothing opens couldn't be deleted: {error}");
        }
    }
    Ok(())
}

async fn delete_if_so(person: Uuid) -> laravel::Result<()> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        people::lock(person).await?;
        let since: Option<Option<Timestamp>> = one(person).value("no_way_in_since").await?;
        // Another copy may have been faster.
        if since.flatten().is_none_or(|since| now() < since + WAIT) {
            return Ok(());
        }
        // Someone who was still signed in got another way in.
        if has_a_way_in(person).await? {
            one(person)
                .update(values! { no_way_in_since: None::<Timestamp> })
                .await?;
            return Ok(());
        }
        if is_missed(person).await? || has_a_site(person).await? {
            return Ok(());
        }
        // First, because the email about it needs the addresses.
        audit::record_by_app(person, Action::AccountDeleted).await?;
        people::delete(person).await
    })
    .await
}

async fn has_a_way_in(person: Uuid) -> laravel::Result<bool> {
    let logins = db::table("identities")
        .use_write_connection()
        .filter(col("person_id").eq(person));
    Ok(logins.exists().await? || passkeys::has_any(person).await?)
}

async fn has_a_site(person: Uuid) -> laravel::Result<bool> {
    one(person).filter(hosting::is_used_by_people(now())).exists().await
}

fn one(person: Uuid) -> Builder {
    db::table("people").filter(col("id").eq(person))
}
