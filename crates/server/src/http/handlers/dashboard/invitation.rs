//! Accepting an invitation.

use componentor_core::access::roles::Role;
use laravel::prelude::*;
use laravel::str::Uuid;

use super::passkey::{self, ask_newcomer, problem, too_many_questions};
use super::password::{Chosen, Way, choose};
use super::visit::{Visit, go};
use crate::changes;
use crate::people::invitations::{self, Accepted};
use crate::people::links::{self, Link, Purpose};
use crate::people::passwords::Typed;
use crate::people::{self, Newcomer, WayIn, is_encrypted, passkeys_work};

pub const PAGE: &str = "/dashboard/invitation";

/// The invitation that this browser opened.
pub const OPENED: &str = "dashboard.invitation";

/// The invitation, and the role it still gives.
async fn opened(visit: &Visit) -> laravel::Result<Option<(Link, Role)>> {
    let Some(id) = visit.session.get::<Uuid>(OPENED) else {
        return Ok(None);
    };
    let Some(link) = links::get(Purpose::Invitation, id).await? else {
        return Ok(None);
    };
    Ok(invitations::role(&link).await?.map(|role| (link, role)))
}

/// It says nothing about why, or who sent it.
async fn over(visit: &Visit) -> laravel::Result<Response> {
    let page = visit.page("invitation-over", data! {}).await?;
    Ok(page.with_status(StatusCode::GONE))
}

async fn page(visit: &Visit, name: Option<&str>, way: Way, error: Option<&str>) -> laravel::Result<Response> {
    let Some((link, role)) = opened(visit).await? else {
        return over(visit).await;
    };
    let error = error.map(|name| visit.text(name)).transpose()?;
    let failed = error.is_some();
    let about = visit.text(&format!("role-{}-more", role.name)).ok();
    let page = visit
        .page(
            "invitation",
            data! {
                role => visit.role(&role), about, email => link.email, name, error,
                way => way.as_str(), passkeys_work => passkeys_work(), is_encrypted => is_encrypted(),
            },
        )
        .await?;
    Ok(if failed {
        page.with_status(StatusCode::UNPROCESSABLE_ENTITY)
    } else {
        page
    })
}

pub async fn show(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    page(&visit, None, Way::Passkey, None).await
}

#[derive(Debug)]
#[laravel::input]
pub struct Form {
    name: Option<String>,
    password: Option<Typed>,
    reply: Option<String>,
}

pub async fn ask(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some((link, _)) = opened(&visit).await? else {
        // Said right there, because the page would only be shown again, without what was typed.
        return problem(&visit, "invitation-over-text");
    };
    if too_many_questions(&visit).await? {
        return problem(&visit, "passkey-wait");
    }
    let form: Form = visit.request.parse()?;
    match people::name(form.name.as_deref().unwrap_or_default()) {
        Some(name) => ask_newcomer(&visit, &name, link.email.as_deref().unwrap_or_default(), None).await,
        None => problem(&visit, "name-error"),
    }
}

pub async fn accept(session: Session, request: Request) -> laravel::Result<Response> {
    let mut visit = Visit::begin(session, request).await?;
    let Some((link, _)) = opened(&visit).await? else {
        return over(&visit).await;
    };
    let form: Form = visit.request.parse()?;
    let typed = form.name.as_deref();
    let way = Way::of(form.reply.as_deref());
    let Some(name) = people::name(typed.unwrap_or_default()) else {
        return page(&visit, typed, way, Some("name-error")).await;
    };
    let email = link.email.as_deref().unwrap_or_default();
    // Without a passkey or a password they could never sign in again.
    let made = passkey::newcomer(&visit, form.reply.as_deref().unwrap_or_default());
    let passkey = visit.text("passkey")?;
    let hash;
    let (id, way_in) = match &made {
        Some((id, answer, question)) => (
            *id,
            WayIn::Passkey {
                name: &passkey,
                answer,
                question,
            },
        ),
        None if way == Way::Passkey => return page(&visit, typed, way, Some("passkey-not-made")).await,
        None => match choose(&visit, form.password.as_ref(), &name, email, None).await? {
            Chosen::Good(made) => {
                hash = made;
                (changes::uuid(changes::new_id()?), WayIn::Password(&hash))
            }
            Chosen::No(wrong) => return page(&visit, typed, way, Some(wrong)).await,
            Chosen::Refused(page) => return Ok(page),
        },
    };
    let new = Newcomer {
        id,
        name: &name,
        email,
        way_in,
    };
    match invitations::accept(link.id, new, visit.request.ip()).await? {
        Accepted::Done => {}
        Accepted::Gone => return over(&visit).await,
        Accepted::BadPasskey => return page(&visit, typed, way, Some("passkey-not-made")).await,
    }
    visit.session.forget(OPENED);
    people::choose_look(id, Some(visit.language.tag()), None).await?;
    visit.signed_in(id, 0, "invitation").await?;
    visit.say("welcome-codes")?;
    go("/dashboard/profile/codes")
}
