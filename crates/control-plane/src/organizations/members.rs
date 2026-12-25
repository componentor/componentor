//! Who belongs to an organization, and as what (record 0003, Decision 13).

use laravel::db::{self, col, values};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use super::{
    Refused, everyone_in, invitations, is_any_owner_left, memberships, ownership, record_in, role_behind_lock,
};
use crate::audit::{self, Action};
use crate::people::{self, Asker};
use crate::roles::Role;

#[derive(Debug, Clone, db::FromRow)]
pub struct Member {
    pub person_id: Uuid,
    pub name: String,
    pub email: String,
    pub role: String,
    pub created_at: Timestamp,
}

/// Every member of an account, in the order they joined.
pub async fn list(account: Uuid) -> laravel::Result<Vec<Member>> {
    db::table("memberships")
        .use_write_connection()
        .join("people", col("people.id").eq(col("memberships.person_id")))
        .filter(col("memberships.account_id").eq(account))
        .select([
            col("memberships.person_id").alias("person_id"),
            col("people.name").alias("name"),
            col("people.email").alias("email"),
            col("memberships.role").alias("role"),
            col("memberships.created_at").alias("created_at"),
        ])
        .order_by(col("memberships.created_at"))
        .order_by(col("memberships.person_id"))
        .get()
        .await
}

pub(super) async fn add(account: Uuid, person: Uuid, role: Role, since: Timestamp) -> laravel::Result<()> {
    db::table("memberships")
        .insert(values! { account_id: account, person_id: person, role: role.as_str(), created_at: since })
        .await?;
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Changed {
    Done,
    /// They have that role already.
    Same,
    /// It's about who the owners are, and the check of whoever asks isn't fresh (Decision 44).
    NeedsFreshCheck,
    /// No owner who can act would be left.
    LastOwner,
    /// That person isn't a member, or left a moment ago.
    NoSuchMember,
    Refused(Refused),
}

/// Give a member another role. Owners can change their own too, if there's another owner.
///
/// It takes a fresh check to make someone an owner, or to take that away (Decision 44). Who is an owner is known only
/// behind the lock, so the caller says whether the check `is_fresh`. The same goes for [`remove`] and [`leave`].
pub async fn set_role(
    asker: Asker,
    organization: Uuid,
    person: Uuid,
    role: Role,
    is_fresh: bool,
) -> laravel::Result<Changed> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        match lock_both_and_role(asker, person, organization).await? {
            Ok(mine) if mine.may_run_it() => {}
            Ok(_) => return Ok(Changed::Refused(Refused::NotAllowed)),
            Err(refused) => return Ok(Changed::Refused(refused)),
        }
        let everyone = everyone_in(organization).await?;
        let Some(member) = everyone.iter().find(|member| member.person_id == person) else {
            return Ok(Changed::NoSuchMember);
        };
        if member.role == role.as_str() {
            return Ok(Changed::Same);
        }
        if (role == Role::Owner || member.is_owner()) && !is_fresh {
            return Ok(Changed::NeedsFreshCheck);
        }
        if member.is_owner() && !is_any_owner_left(&everyone, person).await? {
            return Ok(Changed::LastOwner);
        }
        change_role(organization, person, role).await?;
        record_in(asker.by, Action::RoleChanged, organization, person).await?;
        Ok(Changed::Done)
    })
    .await
}

/// Write down a new role, and take away what the person could only do with the old one. Needs the locks.
pub(super) async fn change_role(organization: Uuid, person: Uuid, role: Role) -> laravel::Result<()> {
    memberships(organization)
        .filter(col("person_id").eq(person))
        .update(values! { role: role.as_str() })
        .await?;
    invitations::may_no_longer(organization, person, Some(role)).await?;
    ownership::forget_for(organization, person).await?;
    ownership::forget_if_over(organization).await?;
    Ok(())
}

/// Take someone out of an organization. What they reserved for it stays there.
pub async fn remove(asker: Asker, organization: Uuid, person: Uuid, is_fresh: bool) -> laravel::Result<Changed> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        let mine = match lock_both_and_role(asker, person, organization).await? {
            Ok(role) => role,
            Err(refused) => return Ok(Changed::Refused(refused)),
        };
        // They leave instead, which any role may.
        if person == asker.by.person {
            return Ok(Changed::Refused(Refused::NotAllowed));
        }
        let everyone = everyone_in(organization).await?;
        let Some(member) = everyone.iter().find(|member| member.person_id == person) else {
            // Only to those who could have removed someone.
            return Ok(match mine.may_invite_and_remove(Role::Member) {
                true => Changed::NoSuchMember,
                false => Changed::Refused(Refused::NotAllowed),
            });
        };
        // A role that this version doesn't know may be anything, so only an owner takes it away.
        let theirs = Role::from_stored(&member.role).unwrap_or(Role::Owner);
        if !mine.may_invite_and_remove(theirs) {
            return Ok(Changed::Refused(Refused::NotAllowed));
        }
        if member.is_owner() && !is_fresh {
            return Ok(Changed::NeedsFreshCheck);
        }
        if member.is_owner() && !is_any_owner_left(&everyone, person).await? {
            return Ok(Changed::LastOwner);
        }
        take_out(organization, person).await?;
        record_in(asker.by, Action::UserRemoved, organization, person).await?;
        Ok(Changed::Done)
    })
    .await
}

/// Leave an organization. Also for someone who can't open it, because they have no two-factor sign-in.
pub async fn leave(asker: Asker, organization: Uuid, is_fresh: bool) -> laravel::Result<Changed> {
    let person = asker.by.person;
    db::transaction_with_attempts(people::TRIES, async |_| {
        if !people::lock_for(asker).await? {
            return Ok(Changed::Refused(Refused::Nobody));
        }
        if !super::lock_organization(organization).await? {
            return Ok(Changed::Refused(Refused::NotTheirs));
        }
        let everyone = everyone_in(organization).await?;
        let Some(me) = everyone.iter().find(|member| member.person_id == person) else {
            return Ok(Changed::Refused(Refused::NotTheirs));
        };
        if me.is_owner() && !is_fresh {
            return Ok(Changed::NeedsFreshCheck);
        }
        if me.is_owner() && !is_any_owner_left(&everyone, person).await? {
            return Ok(Changed::LastOwner);
        }
        take_out(organization, person).await?;
        audit::record(asker.by, Action::OrganizationLeft, Some(organization), None).await?;
        Ok(Changed::Done)
    })
    .await
}

async fn take_out(organization: Uuid, person: Uuid) -> laravel::Result<()> {
    memberships(organization)
        .filter(col("person_id").eq(person))
        .delete()
        .await?;
    invitations::may_no_longer(organization, person, None).await?;
    ownership::forget_for(organization, person).await?;
    ownership::forget_if_over(organization).await?;
    Ok(())
}

/// Lock the person who asks, the other one, and the organization. Gives the role of the one who asks.
async fn lock_both_and_role(asker: Asker, other: Uuid, organization: Uuid) -> laravel::Result<Result<Role, Refused>> {
    let may_ask = if other == asker.by.person {
        people::lock_for(asker).await?
    } else {
        people::lock_both(asker, other).await?.0
    };
    if !may_ask {
        return Ok(Err(Refused::Nobody));
    }
    role_behind_lock(asker.by.person, organization).await
}
