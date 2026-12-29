//! Setting up a new site, in two steps.

use componentor_core::access::users::address;
use laravel::prelude::*;
use laravel::str::Uuid;

use super::passkey::{self, ask_newcomer, elsewhere, problem, too_many_questions};
use super::password::{Chosen, Way, choose};
use super::visit::{HOME, SIGN_IN, Visit, go};
use crate::languages::Language;
use crate::people::from_there;
use crate::people::links::{self, Purpose};
use crate::people::passwords::Typed;
use crate::people::setup::{self, Finished, Site};
use crate::people::{self, Newcomer, WayIn, is_encrypted, passkeys_work};
use crate::{changes, contact};

pub const FIRST: &str = "/dashboard/setup";
const SECOND: &str = "/dashboard/setup/site";

/// The link that opened the setup in this browser.
pub const OPENED: &str = "dashboard.setup";

/// The link that lets this browser set up the site, while it works.
async fn opened(visit: &Visit) -> laravel::Result<Option<Uuid>> {
    let Some(link) = visit.session.get::<Uuid>(OPENED) else {
        return Ok(None);
    };
    Ok(links::get(Purpose::Setup, link).await?.map(|link| link.id))
}

/// Everyone else only learns that the site isn't ready.
async fn closed(visit: &Visit) -> laravel::Result<Response> {
    if setup::is_done().await? {
        return go(SIGN_IN);
    }
    let from_there = from_there::there().is_some();
    visit.page("setup-closed", data! { from_there }).await
}

pub async fn languages(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    if opened(&visit).await?.is_none() {
        return closed(&visit).await;
    }
    let languages: Vec<_> = Language::ALL
        .iter()
        .map(|language| data! { tag => language.tag(), name => language.name() })
        .collect();
    visit.page("setup-language", data! { languages }).await
}

#[derive(Debug)]
#[laravel::input]
pub struct FirstLanguage {
    language: Option<String>,
}

pub async fn choose_language(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    if opened(&visit).await?.is_none() {
        return closed(&visit).await;
    }
    let form: FirstLanguage = visit.request.parse()?;
    match form.language.as_deref().and_then(Language::from_tag) {
        Some(language) => {
            visit.choose_language(language);
            go(SECOND)
        }
        None => go(FIRST),
    }
}

#[derive(Debug, Default)]
#[laravel::input]
pub struct Form {
    title: Option<String>,
    name: Option<String>,
    email: Option<String>,
    contact: Option<String>,
    password: Option<Typed>,
    /// `none` goes on without a way in, where passkeys can't work.
    way: Option<String>,
    reply: Option<String>,
}

/// What was typed, when all of it can be used.
struct Checked {
    title: String,
    name: String,
    email: String,
}

impl Form {
    /// Or the name of the text that says what is wrong.
    fn check(&self) -> Result<Checked, &'static str> {
        let typed = |field: &Option<String>| people::name(field.as_deref().unwrap_or_default());
        Ok(Checked {
            title: typed(&self.title).ok_or("setup-title-error")?,
            name: typed(&self.name).ok_or("name-error")?,
            email: address(self.email.as_deref().unwrap_or_default()).ok_or("email-error")?,
        })
    }
}

/// The page with what was typed, and what is wrong with it.
async fn form(visit: &Visit, form: &Form, way: Way, error: Option<&str>) -> laravel::Result<Response> {
    let error = error.map(|name| visit.text(name)).transpose()?;
    let failed = error.is_some();
    let page = visit
        .page(
            "setup-site",
            data! {
                title => form.title, name => form.name, email => form.email,
                error, way => way.as_str(), passkeys_work => passkeys_work(), is_encrypted => is_encrypted(),
                may_go_without => true, lost => super::home::lost().await?,
                offers_contact => contact::is_offered(), contact => form.contact.is_some(), version => contact::VERSION,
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
    if opened(&visit).await?.is_none() {
        return closed(&visit).await;
    }
    let new = Form {
        contact: Some("on".into()),
        ..Form::default()
    };
    form(&visit, &new, Way::Passkey, None).await
}

pub async fn ask(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    if opened(&visit).await?.is_none() {
        return elsewhere(FIRST);
    }
    if too_many_questions(&visit).await? {
        return problem(&visit, "passkey-wait");
    }
    let typed: Form = visit.request.parse()?;
    match typed.check() {
        Ok(typed) => ask_newcomer(&visit, &typed.name, &typed.email, Some(&typed.title)).await,
        Err(wrong) => problem(&visit, wrong),
    }
}

pub async fn finish(session: Session, request: Request) -> laravel::Result<Response> {
    let mut visit = Visit::begin(session, request).await?;
    let Some(link) = opened(&visit).await? else {
        return closed(&visit).await;
    };
    let typed: Form = visit.request.parse()?;
    let way = Way::of(typed.reply.as_deref());
    let Checked { title, name, email } = match typed.check() {
        Ok(typed) => typed,
        Err(wrong) => return form(&visit, &typed, way, Some(wrong)).await,
    };
    let made = passkey::newcomer(&visit, typed.reply.as_deref().unwrap_or_default());
    let passkey = visit.text("passkey")?;
    let hash;
    let way_in = match &made {
        Some((_, answer, question)) => WayIn::Passkey {
            name: &passkey,
            answer,
            question,
        },
        None if way == Way::Passkey => return form(&visit, &typed, way, Some("passkey-not-made")).await,
        None if typed.way.as_deref() == Some("none") && !passkeys_work() => WayIn::ServerLinks,
        None => match choose(&visit, typed.password.as_ref(), &name, &email, Some(&title)).await? {
            Chosen::Good(made) => {
                hash = made;
                WayIn::Password(&hash)
            }
            Chosen::No(wrong) => return form(&visit, &typed, way, Some(wrong)).await,
            Chosen::Refused(page) => return Ok(page),
        },
    };
    let id = match &made {
        Some((id, ..)) => *id,
        None => changes::uuid(changes::new_id()?),
    };
    let administrator = Newcomer {
        id,
        name: &name,
        email: &email,
        way_in,
    };
    let site = Site {
        language: visit.language,
        title: &title,
        // Nobody was asked when the server says no.
        contact: contact::is_offered() && typed.contact.is_some(),
        administrator,
    };
    match setup::finish(Some(link), site, visit.request.ip()).await? {
        Finished::Done => {}
        Finished::TooLate => {
            visit.warn("setup-too-late")?;
            return closed(&visit).await;
        }
        Finished::BadPasskey => return form(&visit, &typed, way, Some("passkey-not-made")).await,
    }
    visit.session.forget(OPENED);
    visit.signed_in(id, 0, "setup").await?;
    if !matches!(way_in, WayIn::ServerLinks) {
        visit.say("setup-done-codes")?;
        return go("/dashboard/profile/codes");
    }
    visit.say("setup-done")?;
    go(HOME)
}
