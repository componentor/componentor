//! Accepting an invitation.

use componentor_core::access::roles::Role;
use laravel::prelude::*;
use laravel::str::Uuid;

use super::passkey::{self, ask_newcomer, elsewhere, problem, too_many_questions};
use super::visit::{Visit, go};
use crate::people::invitations::{self, Accepted};
use crate::people::links::{self, Link, Purpose};
use crate::people::{self, Newcomer, passkeys_work};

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

async fn page(visit: &Visit, name: Option<&str>, error: Option<&str>) -> laravel::Result<Response> {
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
                passkeys_work => passkeys_work(),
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
    page(&visit, None, None).await
}

#[derive(Debug)]
#[laravel::input]
pub struct Form {
    name: Option<String>,
    reply: Option<String>,
}

pub async fn ask(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some((link, _)) = opened(&visit).await? else {
        return elsewhere(PAGE);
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
    let visit = Visit::begin(session, request).await?;
    let Some((link, _)) = opened(&visit).await? else {
        return over(&visit).await;
    };
    let form: Form = visit.request.parse()?;
    let typed = form.name.as_deref();
    let Some(name) = people::name(typed.unwrap_or_default()) else {
        return page(&visit, typed, Some("name-error")).await;
    };
    // Without a passkey they could never sign in again.
    let Some((id, answer, question)) = passkey::newcomer(&visit, form.reply.as_deref().unwrap_or_default()) else {
        let wrong = if form.reply.is_some() {
            "passkey-not-made"
        } else {
            "passkey-needed"
        };
        return page(&visit, typed, Some(wrong)).await;
    };
    let new = Newcomer {
        id,
        name: &name,
        email: link.email.as_deref().unwrap_or_default(),
        passkey: &visit.text("passkey")?,
        answer: Some((&answer, &question)),
        there: None,
    };
    match invitations::accept(link.id, new, visit.request.ip()).await? {
        Accepted::Done => {}
        Accepted::Gone => return over(&visit).await,
        Accepted::BadPasskey => return page(&visit, typed, Some("passkey-not-made")).await,
    }
    visit.session.forget(OPENED);
    people::choose_look(id, Some(visit.language.tag()), None).await?;
    visit.signed_in(id, 0, "invitation").await?;
    visit.say("welcome-codes")?;
    go("/dashboard/profile/codes")
}
