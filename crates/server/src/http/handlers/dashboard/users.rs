//! The site's users, their roles, and inviting more of them.

use componentor_core::Error;
use componentor_core::access::roles::{
    self, CREATE_USERS, DELETE_USERS, LIST_USERS, MANAGE_OPTIONS, PROMOTE_USERS, Role,
};
use componentor_core::access::users::{Standing, address};
use componentor_store_laravel::LaravelStore;
use fluent_bundle::FluentArgs;
use laravel::prelude::*;
use laravel::str::Uuid;
use serde::Serialize;

use super::visit::{Visit, confirm_first, go};
use crate::changes::id;
use crate::people::invitations::{self, Invited};
use crate::people::{self, Listed};
use crate::refusals::Place;

const LIST: &str = "/dashboard/users";
const INVITE: &str = "/dashboard/users/invite";

/// The name of a user who was just deleted, and the plugins that have something about them.
const LEFT: &str = "dashboard.left_in_plugins";

/// How many users one page of the list has.
const A_PAGE: usize = 50;

/// The link that was just made, for the next page only. Nobody can see it again.
const NEW_LINK: &str = "dashboard.new_invitation";
/// Where it was sent, if it was.
const SENT_TO: &str = "dashboard.new_invitation_sent_to";

#[derive(Debug)]
#[laravel::query]
pub struct Which {
    page: Option<usize>,
}

pub async fn list(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if !person.access.has(LIST_USERS) {
        return visit.refused().await;
    }
    #[derive(Serialize)]
    struct Row {
        #[serde(flatten)]
        user: Listed,
        role_name: String,
        is_you: bool,
    }
    #[derive(Serialize)]
    struct Invitation {
        id: Uuid,
        email: Option<String>,
        role_name: String,
        until: laravel::time::Timestamp,
        may_cancel: bool,
    }
    let roles = roles::list(&LaravelStore::new()).await?;
    let role_name = |name: Option<&str>| {
        roles
            .iter()
            .find(|role| Some(role.name.as_str()) == name)
            .map_or_else(String::new, |role| visit.role(role))
    };
    let users = people::list().await?;
    let form: Which = visit.request.query().await?;
    let last = users.len().div_ceil(A_PAGE).max(1);
    let page = form.page.unwrap_or(1).clamp(1, last);
    let rows: Vec<Row> = users
        .into_iter()
        .skip((page - 1) * A_PAGE)
        .take(A_PAGE)
        .map(|user| Row {
            role_name: role_name(user.role.as_deref()),
            is_you: user.id == person.id,
            user,
        })
        .collect();
    let may_invite = person.access.has(CREATE_USERS);
    let mut waiting = Vec::new();
    if may_invite {
        for one in invitations::list(&person.access).await? {
            waiting.push(Invitation {
                id: one.link.id,
                role_name: role_name(one.link.role.as_deref()),
                email: one.link.email,
                until: one.link.expires_at,
                may_cancel: one.may_cancel,
            });
        }
    }
    let new_link: Option<String> = visit.session.pull(NEW_LINK);
    let sent_to: Option<String> = visit.session.pull(SENT_TO);
    let left: Option<(String, String)> = visit.session.pull(LEFT);
    let left = left.map(|(name, plugins)| data! { name, plugins, may_open => person.access.has(MANAGE_OPTIONS) });
    let data = data! {
        left, rows, waiting, new_link, sent_to, may_invite, number => page, last, numbers => numbers(page, last),
    };
    visit.page("users", data).await
}

/// The page numbers to show, with 0 for a gap.
fn numbers(page: usize, last: usize) -> Vec<usize> {
    let mut numbers = Vec::new();
    for number in (1..=last).filter(|number| *number == 1 || *number == last || number.abs_diff(page) <= 1) {
        if numbers.last().is_some_and(|before| before + 1 < number) {
            numbers.push(0);
        }
        numbers.push(number);
    }
    numbers
}

/// The roles that someone may give, as choices.
async fn choices(visit: &Visit, access: &Standing) -> laravel::Result<Vec<impl Serialize + use<>>> {
    let roles: Vec<Role> = roles::list(&LaravelStore::new()).await?;
    Ok(roles
        .iter()
        .filter(|role| access.covers(role, &roles))
        .map(|role| {
            data! {
                key => role.name, name => visit.role(role),
                about => visit.text(&format!("role-{}-more", role.name)).ok(),
            }
        })
        .collect())
}

async fn invite_page(visit: &Visit, typed: &Invite, error: Option<&str>) -> laravel::Result<Response> {
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let error = error.map(|name| visit.text(name)).transpose()?;
    let failed = error.is_some();
    let roles = choices(visit, &person.access).await?;
    let data = data! {
        roles, email => typed.email, role => typed.role, error, can_send => can_send().await?,
        sends => !failed || typed.by_email.is_some(),
    };
    let page = visit.page("users-invite", data).await?;
    Ok(if failed {
        page.with_status(StatusCode::UNPROCESSABLE_ENTITY)
    } else {
        page
    })
}

pub async fn new(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if !person.access.has(CREATE_USERS) {
        return visit.refused().await;
    }
    if !visit.is_fresh().await? {
        return confirm_first(INVITE);
    }
    invite_page(&visit, &Invite::default(), None).await
}

#[derive(Debug, Default)]
#[laravel::input]
pub struct Invite {
    email: Option<String>,
    role: Option<String>,
    by_email: Option<String>,
}

/// Whether a plugin can send the invitation.
async fn can_send() -> laravel::Result<bool> {
    #[cfg(unix)]
    return crate::emails::are_sent().await;
    #[cfg(not(unix))]
    Ok(false)
}

#[cfg(unix)]
async fn send(visit: &Visit, by: &str, email: &str, link: &str) -> laravel::Result<()> {
    let text = |name, args: [(&str, String); 3]| visit.text_with(name, &FluentArgs::from_iter(args));
    let site = crate::site::title().await?;
    let args = || {
        [
            ("name", by.to_owned()),
            ("site", site.clone()),
            ("link", link.to_owned()),
        ]
    };
    let id = crate::emails::queue(crate::emails::New {
        kind: "invitation",
        to: email.to_owned(),
        name: None,
        subject: text("invitation-email-subject", args())?,
        text: text("invitation-email-text", args())?,
    })
    .await?;
    crate::emails::send_soon(id);
    Ok(())
}

pub async fn invite(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if !visit.is_fresh().await? {
        return confirm_first(INVITE);
    }
    let form: Invite = visit.request.parse()?;
    let Some(email) = address(form.email.as_deref().unwrap_or_default()) else {
        return invite_page(&visit, &form, Some("email-error")).await;
    };
    let role = form.role.as_deref().unwrap_or_default();
    match invitations::invite(visit.by(person.id), &email, role).await {
        Ok(Invited::Done(link)) => {
            #[cfg(unix)]
            if form.by_email.is_some() && can_send().await? {
                send(&visit, &person.name, &email, &link).await?;
                visit.session.put(SENT_TO, email);
            }
            visit.session.put(NEW_LINK, link);
            go(LIST)
        }
        Ok(Invited::AlreadyAUser) => invite_page(&visit, &form, Some("already-a-user")).await,
        Ok(Invited::TooMany(too_many)) => visit.slow_down(too_many).await,
        Err(error) if matches!(error.downcast_ref(), Some(Error::NotFound)) => {
            invite_page(&visit, &form, Some("choose-a-role")).await
        }
        Err(error) => no(&visit, error).await,
    }
}

pub async fn cancel(Params(invitation): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    // Taking an invitation back needs no fresh check: it only closes a door.
    if invitations::cancel(visit.by(person.id), invitation).await? {
        visit.say("invitation-cancelled")?;
    } else {
        visit.warn("invitation-not-there")?;
    }
    go(LIST)
}

pub async fn show(Params(user): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if !person.access.has(LIST_USERS) {
        return visit.refused().await;
    }
    let Some(them) = people::find(user).await? else {
        return visit.missing().await;
    };
    let roles = roles::list(&LaravelStore::new()).await?;
    let theirs = Standing::of(&LaravelStore::new(), id(user)).await?;
    let covered = roles
        .iter()
        .filter(|role| theirs.roles.contains(&role.name))
        .all(|role| person.access.covers(role, &roles));
    let may_change = covered && person.access.has(PROMOTE_USERS);
    let may_remove = covered && person.access.has(DELETE_USERS) && user != person.id;
    if (may_change || may_remove) && !visit.is_fresh().await? {
        return confirm_first(&format!("{LIST}/{user}"));
    }
    let role = roles.iter().find(|role| theirs.roles.contains(&role.name));
    let data = data! {
        id => user, name => them.name, email => them.email, is_you => user == person.id,
        role => role.map(|role| role.name.clone()), role_name => role.map(|role| visit.role(role)),
        roles => choices(&visit, &person.access).await?, may_change, may_remove,
    };
    visit.page("user", data).await
}

#[derive(Debug)]
#[laravel::input]
pub struct NewRole {
    role: Option<String>,
}

pub async fn change_role(Params(user): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let page = format!("{LIST}/{user}");
    if !visit.is_fresh().await? {
        return confirm_first(&page);
    }
    let form: NewRole = visit.request.parse()?;
    let role = form.role.as_deref().unwrap_or_default();
    match people::change_role(visit.by(person.id), user, role).await {
        Ok(()) => {
            visit.say("role-changed")?;
            go(if user == person.id { "/dashboard" } else { LIST })
        }
        Err(error) if matches!(error.downcast_ref(), Some(Error::LastAdministrator)) => {
            visit.warn("last-administrator")?;
            go(&page)
        }
        Err(error) => no(&visit, error).await,
    }
}

pub async fn remove(Params(user): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let page = format!("{LIST}/{user}");
    if !visit.is_fresh().await? {
        return confirm_first(&page);
    }
    let them = people::find(user).await?;
    let (name, email) = them.map(|them| (them.name, them.email)).unwrap_or_default();
    match people::remove(visit.by(person.id), user).await {
        Ok(()) => {
            #[cfg(unix)]
            if let Some(plugins) = super::personal_data::left_behind(&visit, &email, user).await? {
                visit.session.put(LEFT, (&name, plugins));
            }
            visit.say_with("user-removed", &FluentArgs::from_iter([("name", name)]))?;
            go(LIST)
        }
        Err(error) if matches!(error.downcast_ref(), Some(Error::LastAdministrator)) => {
            visit.warn("last-administrator")?;
            go(&page)
        }
        Err(error) => no(&visit, error).await,
    }
}

/// What the core refused, as a page.
async fn no(visit: &Visit, error: laravel::Error) -> laravel::Result<Response> {
    match error.downcast_ref() {
        Some(Error::NotAllowed(_)) => visit.refused_to(Place::Users).await,
        Some(Error::NotFound) => visit.missing().await,
        Some(Error::Conflict { .. }) => {
            visit.warn("changed-meanwhile")?;
            go(LIST)
        }
        _ => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::numbers;

    #[test]
    fn long_lists_show_the_pages_around_this_one() {
        assert_eq!(numbers(1, 1), [1]);
        assert_eq!(numbers(2, 3), [1, 2, 3]);
        assert_eq!(numbers(1, 9), [1, 2, 0, 9]);
        assert_eq!(numbers(5, 9), [1, 0, 4, 5, 6, 0, 9]);
    }
}
