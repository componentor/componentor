//! Componentor's own staff (record 0003, Decision 49).
//!
//! They are ordinary people on a separate list, and it gives no right in any account. Only a command on the
//! server adds or removes someone (`commands.rs`). Being on the list isn't enough: see [`Standing`].

mod commands;

use std::time::Duration;

use laravel::db::{self, Builder, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;
use serde::Serialize;

pub(crate) use commands::who_runs_it;

use crate::audit::{self, Action, By};
use crate::people;
use crate::session::now;
use crate::{bans, safety, second_step};

/// How long we keep the note that someone was staff.
pub const KEPT_FOR: Duration = Duration::from_hours(365 * 24);

/// The most people that a search gives. There can only be more than one if they share an address.
const FOUND: u64 = 20;

/// Someone who is on the list now.
#[derive(Debug, Clone, db::FromRow)]
pub struct Member {
    pub person_id: Uuid,
    pub added_by: String,
    pub added_at: Timestamp,
}

const MEMBER: [&str; 3] = ["person_id", "added_by", "added_at"];

/// What it's worth that someone is on the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// They are staff.
    Staff,
    /// They have no passkey and no second step any more.
    Unprotected,
    /// All of it was taken away and then set up again. Whoever has one of their logins could have done that,
    /// so someone with access to the server must add them again.
    ProtectedAnew,
}

/// Whether this person is on the list, and what it's worth.
pub async fn standing(person: Uuid) -> laravel::Result<Option<Standing>> {
    let member: Option<Member> = members()
        .select(MEMBER)
        .filter(col("person_id").eq(person))
        .first()
        .await?;
    let Some(member) = member else { return Ok(None) };
    if !second_step::has_strong_proof(person).await? {
        return Ok(Some(Standing::Unprotected));
    }
    let since = safety::protected_since(person).await?;
    if since.is_some_and(|since| since > member.added_at) {
        return Ok(Some(Standing::ProtectedAnew));
    }
    Ok(Some(Standing::Staff))
}

/// Whether this person is staff right now. Nobody who is blocked is.
pub async fn is_staff(person: Uuid) -> laravel::Result<bool> {
    Ok(standing(person).await? == Some(Standing::Staff) && !bans::is_blocked(person).await?)
}

/// Whether there's a member of staff who is none of `these`.
pub async fn is_there_another_than(these: &[Uuid]) -> laravel::Result<bool> {
    for member in list().await? {
        if !these.contains(&member.person_id) && is_staff(member.person_id).await? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Everyone on the list, in the order they were added.
pub async fn list() -> laravel::Result<Vec<Member>> {
    members()
        .select(MEMBER)
        .order_by(col("added_at"))
        .order_by(col("id"))
        .get()
        .await
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Added {
    Done,
    /// They are staff already.
    Already,
    /// There's no such person.
    Nobody,
    Blocked,
    /// They have no passkey and no second step.
    Unprotected,
    /// A login can still undo their passkey or second step, until this moment.
    TooNew(Timestamp),
}

/// Make a person staff. Only a command on the server may call this.
///
/// It signs them out everywhere. Whoever was in their account before, on a computer they forgot or with a stolen
/// session, must not be there when it can do more.
async fn add(person: Uuid, by: &str) -> laravel::Result<Added> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        if people::lock(person).await?.is_none() {
            return Ok(Added::Nobody);
        }
        if bans::is_blocked(person).await? {
            return Ok(Added::Blocked);
        }
        if !second_step::has_strong_proof(person).await? {
            return Ok(Added::Unprotected);
        }
        if let Some(period) = safety::period(person).await? {
            return Ok(Added::TooNew(period.until()));
        }
        match standing(person).await? {
            Some(Standing::Staff) => return Ok(Added::Already),
            // What it was worth is over.
            Some(_) => end(person, by).await?,
            None => {}
        }
        table()
            .insert(values! { id: uuid7(), person_id: person, added_by: by, added_at: now() })
            .await?;
        people::end_every_session(person).await?;
        audit::record_by_app(person, Action::StaffAdded).await?;
        Ok(Added::Done)
    })
    .await
}

/// Take a person off the list. Says whether they were on it. Only a command on the server may call this.
async fn remove(person: Uuid, by: &str) -> laravel::Result<bool> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        people::lock(person).await?;
        if standing(person).await?.is_none() {
            return Ok(false);
        }
        end(person, by).await?;
        audit::record_by_app(person, Action::StaffRemoved).await?;
        Ok(true)
    })
    .await
}

async fn end(person: Uuid, by: &str) -> laravel::Result<()> {
    members()
        .filter(col("person_id").eq(person))
        .update(values! { removed_at: now(), removed_by: by })
        .await?;
    Ok(())
}

/// The people with this account ID, or with exactly this address as their contact address or at one of their
/// logins. The search itself is logged, without what was looked for.
pub async fn find(by: By, wanted: &str) -> laravel::Result<Vec<Uuid>> {
    audit::record(by, Action::PersonSearched, None, None).await?;
    let wanted = wanted.trim();
    if let Ok(id) = wanted.parse::<Uuid>() {
        return Ok(people::find(id).await?.map(|person| person.id).into_iter().collect());
    }
    let email = wanted.to_lowercase();
    let mut found: Vec<Uuid> = from("people")
        .filter(col("email").eq(&email))
        .limit(FOUND)
        .pluck("id")
        .await?;
    let with_login: Vec<Uuid> = from("identities")
        .filter(col("email").eq(&email))
        .order_by(col("person_id"))
        .limit(FOUND)
        .pluck("person_id")
        .await?;
    for person in with_login {
        if !found.contains(&person) {
            found.push(person);
        }
    }
    Ok(found)
}

/// What staff see of a person. No address of a computer, and nothing about what a passkey is called.
#[derive(Debug, Clone, Serialize, db::FromRow)]
pub struct Details {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    pub created_at: Timestamp,
    pub last_signed_in_at: Timestamp,
    /// When the account will be deleted, if someone asked for it.
    pub delete_at: Option<Timestamp>,
    pub told_unused_at: Option<Timestamp>,
}

/// Open a person's details, which is logged.
pub async fn open(by: By, person: Uuid) -> laravel::Result<Option<Details>> {
    let details: Option<Details> = from("people")
        .select([
            "id",
            "name",
            "email",
            "created_at",
            "last_signed_in_at",
            "delete_at",
            "told_unused_at",
        ])
        .filter(col("id").eq(person))
        .first()
        .await?;
    if details.is_some() {
        audit::record(by, Action::PersonOpened, Some(person), None).await?;
    }
    Ok(details)
}

/// Everything here of a person whose account is being deleted.
pub async fn delete(person: Uuid) -> laravel::Result<()> {
    table().filter(col("person_id").eq(person)).delete().await?;
    Ok(())
}

/// Forget who was staff long ago. Safe to run from several copies of the app at once.
pub async fn clean_up() -> laravel::Result<()> {
    table().filter(col("removed_at").le(now() - KEPT_FOR)).delete().await?;
    Ok(())
}

/// Those on the list now.
fn members() -> Builder {
    from("staff").filter(col("removed_at").is_null())
}

fn table() -> Builder {
    db::table("staff")
}

fn from(table: &str) -> Builder {
    db::table(table).use_write_connection()
}
