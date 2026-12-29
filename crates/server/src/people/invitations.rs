//! Inviting people with a link that the inviter sends themselves (record 0003, Decision 14).

use std::net::IpAddr;

use componentor_accounts::audit::{self, Action, By};
use componentor_accounts::people::TRIES;
use componentor_accounts::rate_limits::{self, TooMany, Who};
use componentor_core::access::roles::{self, CREATE_USERS, Role};
use componentor_core::access::users::{self, Standing};
use componentor_core::{Actor, Error};
use componentor_store_laravel::LaravelStore;
use laravel::db;
use laravel::str::Uuid;

use super::links::{self, About, Link, Purpose};
use super::{BadPasskey, Newcomer, arrive, limits, with_email};
use crate::changes::{self, id, retry};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invited {
    /// The link to send. Nobody can see it again.
    Done(String),
    AlreadyAUser,
    TooMany(TooMany),
}

/// Invite someone. Another invitation for the same address stops working.
///
/// Fails with [`Error::NotAllowed`] when `by` may not give this role.
pub async fn invite(by: By, email: &str, role: &str) -> laravel::Result<Invited> {
    let storage = LaravelStore::new();
    let access = Standing::of(&storage, id(by.person)).await?;
    let role = users::may_give(&storage, &access, role).await?;
    if with_email(email).await?.is_some() {
        return Ok(Invited::AlreadyAUser);
    }
    if let Some(before) = list(&access)
        .await?
        .iter()
        .find(|one| one.link.email.as_deref() == Some(email))
        && !before.may_cancel
    {
        return Err(Error::NotAllowed("someone else's invitation gives more than you may".into()).into());
    }
    if let Err(too_many) = rate_limits::attempt(limits::INVITE, Who::Person(by.person)).await? {
        return Ok(Invited::TooMany(too_many));
    }
    let write = async || {
        db::transaction_with_attempts(TRIES, async |_| {
            links::forget_invitation_for(email).await?;
            let about = About {
                person: Some(by.person),
                email: Some(email),
                role: Some(&role.name),
                ..About::default()
            };
            let (id, link) = links::make(Purpose::Invitation, about).await?;
            audit::record(by, Action::UserInvited, Some(id), None).await?;
            Ok(link)
        })
        .await
    };
    let link = match write().await {
        // Someone else invited the same address at this moment. This invitation replaces theirs.
        Err(error) if db::is_unique_violation(&error) => write().await?,
        link => link?,
    };
    Ok(Invited::Done(link))
}

/// An invitation that nobody has accepted yet.
#[derive(Debug, Clone)]
pub struct Waiting {
    pub link: Link,
    /// Nobody cancels an invitation to a role that grants more than their own.
    pub may_cancel: bool,
}

pub async fn list(access: &Standing) -> laravel::Result<Vec<Waiting>> {
    let roles = roles::list(&LaravelStore::new()).await?;
    let covers = |link: &Link| {
        let role = roles.iter().find(|role| Some(&role.name) == link.role.as_ref());
        role.is_none_or(|role| access.covers(role, &roles))
    };
    Ok(links::list(Purpose::Invitation)
        .await?
        .into_iter()
        .map(|link| Waiting {
            may_cancel: access.has(CREATE_USERS) && covers(&link),
            link,
        })
        .collect())
}

/// Says whether there was such an invitation that `by` may cancel.
pub async fn cancel(by: By, invitation: Uuid) -> laravel::Result<bool> {
    let access = Standing::of(&LaravelStore::new(), id(by.person)).await?;
    let theirs = list(&access).await?;
    if !theirs.iter().any(|one| one.link.id == invitation && one.may_cancel) {
        return Ok(false);
    }
    db::transaction_with_attempts(TRIES, async |_| {
        let was_there = links::use_up(Purpose::Invitation, invitation).await?;
        if was_there {
            audit::record(by, Action::InvitationCancelled, Some(invitation), None).await?;
        }
        Ok(was_there)
    })
    .await
}

/// The role that an invitation gives, if whoever sent it may still give it.
pub async fn role(link: &Link) -> laravel::Result<Option<Role>> {
    let (Some(sender), Some(role)) = (link.person_id, &link.role) else {
        return Ok(None);
    };
    let storage = LaravelStore::new();
    let access = Standing::of(&storage, id(sender)).await?;
    match users::may_give(&storage, &access, role).await {
        Ok(role) => Ok(Some(role)),
        Err(Error::NotAllowed(_) | Error::NotFound) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accepted {
    Done,
    /// It was used, cancelled or has expired, or whoever sent it may not give the role any more.
    Gone,
    BadPasskey,
}

/// Become a user, with the invitation used up in the same transaction.
pub async fn accept(invitation: Uuid, new: Newcomer<'_>, ip: IpAddr) -> laravel::Result<Accepted> {
    let Some(link) = links::get(Purpose::Invitation, invitation).await? else {
        return Ok(Accepted::Gone);
    };
    let done = retry(|| async {
        db::transaction_with_attempts(TRIES, async |_| {
            if !links::use_up(Purpose::Invitation, invitation).await? {
                return Ok(Accepted::Gone);
            }
            let (Some(role), Some(sender)) = (role(&link).await?, link.person_id) else {
                return Ok(Accepted::Gone);
            };
            let mut changes = changes::by(Actor::user(id(new.id)))?;
            // If the sender loses their role at this moment, one of the two waits for the other.
            let access = Standing::of(&LaravelStore::new(), id(sender)).await?;
            access.hold(&mut changes)?;
            arrive(changes, new, role.id, ip).await?;
            let by = By { person: new.id, ip };
            audit::record(by, Action::InvitationAccepted, Some(invitation), None).await?;
            Ok(Accepted::Done)
        })
        .await
    })
    .await;
    match done {
        Err(error) if error.is::<BadPasskey>() => Ok(Accepted::BadPasskey),
        // Someone with this address became a user in another way.
        Err(error) if matches!(error.downcast_ref(), Some(Error::Duplicate { kind: "user", .. })) => Ok(Accepted::Gone),
        done => done,
    }
}
