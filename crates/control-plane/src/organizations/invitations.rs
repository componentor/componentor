//! Invitation links (record 0003, Decision 14). An owner or an admin copies one, and sends it however they like.
//!
//! A link holds 256 random bits, and the database only their SHA-256 hash. They come after the `#`, which browsers keep
//! to themselves. So no log has them, here or in a proxy, and neither has the next site someone goes to. The page there
//! sends them on.
//!
//! - **Whoever has the link can use it**, once. That is what a link is, so it says nothing about for whom it was, and
//!   the organization sees who came.
//! - **Opening it uses nothing up**, because chat programs and mail scanners open links too. Joining does, in the same
//!   transaction.
//! - **It works only while whoever made it could make it now.** Someone who was removed, blocked or given another role
//!   leaves no way in behind.
//! - **It never changes a role.** Someone who belongs to the organization already gets nothing from it.
//! - A link that is used, cancelled, too old or made up all give the same answer.
//! - **Nobody can join an organization that is about to be deleted** (step 9). A link to it works again if it stays. The
//!   answer doesn't say why, because whoever has the link may be anyone.

use std::time::Duration;

use laravel::db::{self, Builder, col, values};
use laravel::str::{Uuid, random, uuid7};
use laravel::time::Timestamp;

use super::ownership::{self, Search};
use super::{Refused, lock_organization, lock_role, members, memberships, one, record_in, role_in};
use crate::audit::Action;
use crate::bans;
use crate::people::{self, Asker};
use crate::rate_limits::{self, ORGANIZE, TooMany, Who};
use crate::roles::Role;
use crate::session::{self, now};

/// How long a link works.
pub const LASTS: Duration = Duration::from_hours(7 * 24);

/// So many letters and digits hold 256 random bits.
const CODE_LENGTH: usize = 43;

/// An invitation that nobody has used yet, unless [`used_at`](Self::used_at) says so.
#[derive(Debug, Clone, db::FromRow)]
pub struct Invitation {
    pub id: Uuid,
    pub account_id: Uuid,
    pub role: String,
    pub invited_by: Uuid,
    pub created_at: Timestamp,
    pub expires_at: Timestamp,
    pub used_by: Option<Uuid>,
    pub used_at: Option<Timestamp>,
}

const INVITATION: [&str; 8] = [
    "id",
    "account_id",
    "role",
    "invited_by",
    "created_at",
    "expires_at",
    "used_by",
    "used_at",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Made {
    /// With the code for the link. It's known only now.
    Done {
        id: Uuid,
        code: String,
    },
    TooMany(TooMany),
    /// It's about to be deleted.
    Closed,
    Refused(Refused),
}

/// Make an invitation. Whoever calls this must have asked for a fresh check if it's for an owner (Decision 44).
pub async fn make(asker: Asker, organization: Uuid, role: Role) -> laravel::Result<Made> {
    let person = asker.by.person;
    db::transaction_with_attempts(people::TRIES, async |_| {
        match lock_role(asker, organization).await? {
            Ok(mine) if mine.may_invite_and_remove(role) => {}
            Ok(_) => return Ok(Made::Refused(Refused::NotAllowed)),
            Err(refused) => return Ok(Made::Refused(refused)),
        }
        if is_closed(ownership::lock(organization).await?.as_ref()) {
            return Ok(Made::Closed);
        }
        if let Err(too_many) = rate_limits::attempt(ORGANIZE, Who::Person(person)).await? {
            return Ok(Made::TooMany(too_many));
        }
        let (id, code) = (uuid7(), random(CODE_LENGTH));
        table()
            .insert(values! {
                id: id, account_id: organization, role: role.as_str(), code_hash: session::hash(&code),
                invited_by: person, created_at: now(), expires_at: now() + LASTS,
            })
            .await?;
        record_in(asker.by, Action::UserInvited, organization, id).await?;
        Ok(Made::Done { id, code })
    })
    .await
}

/// Cancel an invitation. Says whether there was one that could still be used.
pub async fn cancel(asker: Asker, organization: Uuid, id: Uuid) -> laravel::Result<Result<bool, Refused>> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        let mine = match lock_role(asker, organization).await? {
            Ok(role) if role.may_invite_and_remove(Role::Member) => role,
            Ok(_) => return Ok(Err(Refused::NotAllowed)),
            Err(refused) => return Ok(Err(refused)),
        };
        let this = || live().filter(col("id").eq(id) & col("account_id").eq(organization));
        let role: Option<String> = this().lock_for_update().value("role").await?;
        let Some(role) = role else { return Ok(Ok(false)) };
        if !may_invite(mine, &role) {
            return Ok(Err(Refused::NotAllowed));
        }
        this().delete().await?;
        record_in(asker.by, Action::InvitationCancelled, organization, id).await?;
        Ok(Ok(true))
    })
    .await
}

/// The invitations of an organization that nobody has used, and those that someone used in the last days. The newest
/// come first.
pub async fn list(organization: Uuid) -> laravel::Result<Vec<Invitation>> {
    table()
        .use_write_connection()
        .select(INVITATION)
        .filter(col("account_id").eq(organization) & col("expires_at").gt(now()))
        .order_by(col("id").desc())
        .get()
        .await
}

/// What someone sees before they join.
#[derive(Debug, Clone)]
pub struct Opened {
    pub organization: Uuid,
    pub name: String,
    pub role: Role,
    /// The organization demands two-factor sign-in.
    pub needs_two_factor: bool,
    pub expires_at: Timestamp,
}

/// What a link leads to.
#[derive(Debug, Clone)]
pub enum Leads<T> {
    To(T),
    /// The link works, but nobody can join the organization right now.
    Closed,
    /// It was used, cancelled, too old or made up, or whoever made it can't invite any more.
    Over,
}

/// The invitation with this code. Whoever calls this must have counted the try.
pub async fn open(code: &str) -> laravel::Result<Leads<Uuid>> {
    let invitation: Option<Invitation> = live()
        .select(INVITATION)
        .filter(col("code_hash").eq(session::hash(code)))
        .first()
        .await?;
    match invitation {
        Some(invitation) if works(&invitation).await? => Ok(match closes(invitation.account_id).await? {
            true => Leads::Closed,
            false => Leads::To(invitation.id),
        }),
        _ => Ok(Leads::Over),
    }
}

/// An invitation that someone has opened.
pub async fn opened(id: Uuid) -> laravel::Result<Leads<Opened>> {
    #[derive(db::FromRow)]
    struct Row {
        name: String,
        two_factor_since: Option<Timestamp>,
    }
    let Some(invitation) = find(id).await? else {
        return Ok(Leads::Over);
    };
    let organization: Option<Row> = one(invitation.account_id)
        .use_write_connection()
        .select(["name", "two_factor_since"])
        .first()
        .await?;
    let (Some(organization), Some(role), true) = (
        organization,
        Role::from_stored(&invitation.role),
        works(&invitation).await?,
    ) else {
        return Ok(Leads::Over);
    };
    if closes(invitation.account_id).await? {
        return Ok(Leads::Closed);
    }
    Ok(Leads::To(Opened {
        organization: invitation.account_id,
        name: organization.name,
        role,
        needs_two_factor: organization.two_factor_since.is_some(),
        expires_at: invitation.expires_at,
    }))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accepted {
    /// With the ID of the organization that they belong to now.
    Done(Uuid),
    /// They belonged to it before. Nothing has changed, and the link still works for someone else.
    Already(Uuid),
    /// As in [`Leads`].
    Closed,
    Over,
    /// As in [`Refused`].
    Nobody,
}

/// Join an organization.
pub async fn accept(asker: Asker, id: Uuid) -> laravel::Result<Accepted> {
    let person = asker.by.person;
    // Before the transaction, because it says whom to lock. It never changes.
    let Some(before) = find(id).await? else {
        return Ok(Accepted::Over);
    };
    let organization = before.account_id;
    db::transaction_with_attempts(people::TRIES, async |_| {
        // The inviter too: a block at this moment must be seen here, or wait for this.
        let may_ask = if before.invited_by == person {
            people::lock_for(asker).await?
        } else {
            people::lock_both(asker, before.invited_by).await?.0
        };
        if !may_ask {
            return Ok(Accepted::Nobody);
        }
        if !lock_organization(organization).await? || bans::is_blocked(person).await? {
            return Ok(Accepted::Over);
        }
        let now_it_is: Option<Invitation> = live()
            .select(INVITATION)
            .filter(col("id").eq(id))
            .lock_for_update()
            .first()
            .await?;
        let Some(invitation) = now_it_is else {
            return Ok(Accepted::Over);
        };
        let Some(role) = Role::from_stored(&invitation.role) else {
            return Ok(Accepted::Over);
        };
        if !works(&invitation).await? {
            return Ok(Accepted::Over);
        }
        let mine: Option<String> = memberships(organization)
            .filter(col("person_id").eq(person))
            .lock_for_update()
            .value("role")
            .await?;
        if mine.is_some() {
            return Ok(Accepted::Already(organization));
        }
        let search = ownership::lock(organization).await?;
        if is_closed(search.as_ref()) {
            return Ok(Accepted::Closed);
        }
        let used = live()
            .filter(col("id").eq(id))
            .update(values! { used_by: person, used_at: now() })
            .await?;
        if used == 0 {
            return Ok(Accepted::Over);
        }
        let since = search.map_or_else(now, |search| search.joins_at());
        members::add(organization, person, role, since).await?;
        record_in(asker.by, Action::InvitationAccepted, organization, id).await?;
        Ok(Accepted::Done(organization))
    })
    .await
}

/// Whether nobody can join, because the organization is about to be deleted.
fn is_closed(search: Option<&Search>) -> bool {
    search.is_some_and(|search| search.ends_at.is_some())
}

/// The same for a page.
async fn closes(organization: Uuid) -> laravel::Result<bool> {
    Ok(is_closed(ownership::find(organization).await?.as_ref()))
}

/// Whether whoever made an invitation could make it now.
pub async fn works(invitation: &Invitation) -> laravel::Result<bool> {
    let inviter = invitation.invited_by;
    let role = role_in(inviter, invitation.account_id).await?;
    let may = role
        .and_then(|role| Role::from_stored(&role))
        .is_some_and(|mine| may_invite(mine, &invitation.role));
    Ok(may && !bans::is_blocked(inviter).await?)
}

/// A role that this version doesn't know could be more than anyone may give.
fn may_invite(mine: Role, role: &str) -> bool {
    Role::from_stored(role).is_some_and(|role| mine.may_invite_and_remove(role))
}

/// Someone has another role now, or none. The links that they made and couldn't make any more are gone for good, also
/// if they get the old role back. Needs the lock on the organization.
pub(super) async fn may_no_longer(organization: Uuid, person: Uuid, role: Option<Role>) -> laravel::Result<()> {
    let still = Role::ALL
        .into_iter()
        .filter(|given| role.is_some_and(|mine| mine.may_invite_and_remove(*given)))
        .map(Role::as_str);
    let still: Vec<&str> = still.collect();
    table()
        .filter(col("account_id").eq(organization) & col("invited_by").eq(person) & col("used_at").is_null())
        .filter(col("role").is_not_in(still))
        .delete()
        .await?;
    Ok(())
}

pub(super) async fn organization_deleted(organization: Uuid) -> laravel::Result<()> {
    table().filter(col("account_id").eq(organization)).delete().await?;
    Ok(())
}

pub(super) async fn person_deleted(person: Uuid) -> laravel::Result<()> {
    table()
        .filter(col("invited_by").eq(person) | col("used_by").eq(person))
        .delete()
        .await?;
    Ok(())
}

/// The time is over from that moment, so this only saves space.
pub(super) async fn clean_up() -> laravel::Result<()> {
    table().filter(col("expires_at").le(now())).delete().await?;
    Ok(())
}

async fn find(id: Uuid) -> laravel::Result<Option<Invitation>> {
    live().select(INVITATION).filter(col("id").eq(id)).first().await
}

/// Those that nobody has used, and whose time isn't over.
fn live() -> Builder {
    table()
        .use_write_connection()
        .filter(col("used_at").is_null() & col("expires_at").gt(now()))
}

fn table() -> Builder {
    db::table("invitations")
}
