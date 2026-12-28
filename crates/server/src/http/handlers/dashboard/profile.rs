//! What someone decides about themselves: their name, how the dashboard looks, and how they get in.

use componentor_accounts::passkeys::{self, Added, Owner, Question};
use componentor_accounts::people::Removed;
use componentor_accounts::rate_limits::{self, PASSKEY};
use componentor_accounts::session::{self, Proof};
use componentor_accounts::{NewCodes, second_step};
use laravel::prelude::*;
use laravel::str::Uuid;
use serde::Serialize;

use super::passkey::{answer, elsewhere, problem, too_many_questions};
use super::password::{Chosen, choose};
use super::sign_in::end_others as sign_out_others;
use super::visit::{HOME, SIGN_IN, Visit, confirm_first, go};
use crate::languages::Language;
use crate::people::passwords::{self, Kept, Typed};
use crate::people::{self, is_encrypted, passkeys_work};
use crate::site;

pub const PAGE: &str = "/dashboard/profile";
pub const PASSWORD: &str = "/dashboard/profile/password";
const NEW_PASSKEY: &str = "/dashboard/profile/passkeys/new";
const CODES: &str = "/dashboard/profile/codes";

pub async fn show(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    #[derive(Serialize)]
    struct Browser {
        id: Uuid,
        name: String,
        last_used_at: laravel::time::Timestamp,
        is_this_one: bool,
    }
    let mut browsers = Vec::new();
    for one in session::active(&visit.session).await? {
        let args = fluent_bundle::FluentArgs::from_iter([
            ("browser", known(&visit, &one.browser)?),
            ("system", known(&visit, &one.system)?),
        ]);
        browsers.push(Browser {
            id: one.id,
            name: visit.text_with("browser-on-system", &args)?,
            last_used_at: one.last_used_at,
            is_this_one: one.is_this_one,
        });
    }
    let languages: Vec<_> = Language::ALL
        .iter()
        .map(|language| data! { tag => language.tag(), name => language.name() })
        .collect();
    let data = data! {
        name => person.name, email => person.email, languages, browsers,
        passkeys => passkeys::list(person.id).await?,
        codes_left => second_step::codes_left(person.id).await?,
        passkeys_work => passkeys_work(),
        password => passwords::info(person.id).await?, may_remove_password => passwords::can_go(person.id).await?,
    };
    visit.page("profile", data).await
}

/// The name of a browser or a system from `componentor_accounts::session::Active`.
fn known(visit: &Visit, key: &str) -> laravel::Result<String> {
    Ok(match key {
        "edge" => "Edge",
        "opera" => "Opera",
        "samsung" => "Samsung Internet",
        "firefox" => "Firefox",
        "chrome" => "Chrome",
        "safari" => "Safari",
        "ios" => "iOS",
        "android" => "Android",
        "windows" => "Windows",
        "macos" => "macOS",
        "chromeos" => "ChromeOS",
        "linux" => "Linux",
        _ => return visit.text("unknown"),
    }
    .to_owned())
}

#[derive(Debug)]
#[laravel::input]
pub struct Name {
    name: Option<String>,
}

pub async fn rename(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let form: Name = visit.request.parse()?;
    match people::name(form.name.as_deref().unwrap_or_default()) {
        Some(name) => {
            if name != person.name {
                people::rename(visit.by(person.id), &name).await?;
            }
            visit.say("saved")?;
        }
        None => visit.warn("name-error")?,
    }
    go(PAGE)
}

#[derive(Debug)]
#[laravel::input]
pub struct Look {
    language: Option<String>,
    theme: Option<String>,
}

pub async fn choose_look(session: Session, request: Request) -> laravel::Result<Response> {
    let mut visit = Visit::begin(session, request).await?;
    let Some(person) = visit.person.as_ref().map(|person| person.id) else {
        return visit.sign_in_first();
    };
    let form: Look = visit.request.parse()?;
    let language = form.language.as_deref().and_then(Language::from_tag);
    let theme = form.theme.as_deref().filter(|theme| ["light", "dark"].contains(theme));
    people::choose_look(person, language.map(Language::tag), theme).await?;
    // The answer is in the language they just chose.
    visit.language = language.unwrap_or(visit.language);
    visit.say("saved")?;
    go(PAGE)
}

pub async fn new_passkey(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if !passkeys_work() {
        return go(PAGE);
    }
    if !visit.is_fresh().await? {
        return confirm_first(NEW_PASSKEY);
    }
    visit
        .page(
            "new-passkey",
            data! { has_password => passwords::has(person.id).await? },
        )
        .await
}

pub async fn ask(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return elsewhere(SIGN_IN);
    };
    if too_many_questions(&visit).await? {
        return problem(&visit, "passkey-wait");
    }
    if !visit.is_fresh().await? {
        return elsewhere(&format!("/dashboard/confirm?next={NEW_PASSKEY}"));
    }
    let owner = Owner {
        id: person.id,
        name: &person.name,
        email: &person.email,
        site: &site::title().await?,
    };
    answer(passkeys::ask_for_new(&visit.session, owner).await?)
}

#[derive(Debug)]
#[laravel::input]
pub struct New {
    name: Option<String>,
    reply: Option<String>,
}

pub async fn add_passkey(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if !visit.is_fresh().await? {
        return confirm_first(NEW_PASSKEY);
    }
    if let Err(too_many) = rate_limits::attempt(PASSKEY, visit.request.ip()).await? {
        return visit.slow_down(too_many).await;
    }
    let form: New = visit.request.parse()?;
    let name = match people::name(form.name.as_deref().unwrap_or_default()) {
        Some(name) => name.chars().take(60).collect(),
        None => visit.text("passkey")?,
    };
    let question = Question::take(&visit.session);
    let reply = serde_json::from_str(form.reply.as_deref().unwrap_or_default());
    let added = match (question, reply) {
        (Some(question), Ok(reply)) => passkeys::add(visit.asker(person), &name, &reply, &question).await?,
        _ => Added::No,
    };
    match added {
        Added::Done => {}
        Added::Full => {
            visit.warn("passkeys-full")?;
            return go(PAGE);
        }
        Added::No => {
            visit.warn("passkey-not-made")?;
            return go(NEW_PASSKEY);
        }
    }
    session::sign_in_methods_changed(&visit.session)?;
    session::proved_again(&visit.session, Proof::Strong)?;
    if second_step::codes_left(person.id).await? == 0 {
        visit.say("passkey-added-codes")?;
        return go(CODES);
    }
    visit.say("passkey-added")?;
    go(PAGE)
}

pub async fn remove_passkey(
    Params(passkey): Params<Uuid>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if !visit.is_fresh().await? {
        return confirm_first(PAGE);
    }
    // The last one stays, unless a password is left.
    let id = person.id;
    match passkeys::remove(visit.asker(person), passkey, || passwords::has(id)).await? {
        Removed::Done(_) => {
            session::sign_in_methods_changed(&visit.session)?;
            visit.say("passkey-removed")?;
        }
        Removed::LastOne | Removed::LastSecondStep => visit.warn("passkey-last")?,
        Removed::NotTheirs | Removed::NotYet { .. } => visit.warn("passkey-not-there")?,
    }
    go(PAGE)
}

/// Choose a password, or another one.
pub async fn password(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if !visit.is_fresh().await? {
        return confirm_first(PASSWORD);
    }
    password_page(&visit, person, None).await
}

async fn password_page(visit: &Visit, person: &people::Person, error: Option<&str>) -> laravel::Result<Response> {
    let error = error.map(|name| visit.text(name)).transpose()?;
    let failed = error.is_some();
    let has_one = passwords::has(person.id).await?;
    let page = visit
        .page(
            "password",
            data! { has_one, email => person.email, error, is_encrypted => is_encrypted() },
        )
        .await?;
    Ok(if failed {
        page.with_status(StatusCode::UNPROCESSABLE_ENTITY)
    } else {
        page
    })
}

#[derive(Debug)]
#[laravel::input]
pub struct NewPassword {
    password: Option<Typed>,
}

pub async fn set_password(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if !visit.is_fresh().await? {
        return confirm_first(PASSWORD);
    }
    let form: NewPassword = visit.request.parse()?;
    let hash = match choose(&visit, form.password.as_ref(), &person.name, &person.email, None).await? {
        Chosen::Good(hash) => hash,
        Chosen::No(wrong) => return password_page(&visit, person, Some(wrong)).await,
        Chosen::Refused(page) => return Ok(page),
    };
    let asker = visit.asker(person);
    match passwords::set(asker, &hash).await? {
        Kept::SignedOut => return go(SIGN_IN),
        Kept::Changed => {
            session::only_this_one(&visit.session, asker.next_round()).await?;
            session::proved_again(&visit.session, Proof::Strong)?;
            visit.say("password-changed")?;
        }
        Kept::Added => {
            session::sign_in_methods_changed(&visit.session)?;
            session::proved_again(&visit.session, Proof::Strong)?;
            if second_step::codes_left(person.id).await? == 0 {
                visit.say("password-added-codes")?;
                return go(CODES);
            }
            visit.say("password-added")?;
        }
    }
    go(PAGE)
}

pub async fn remove_password(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if !visit.is_fresh().await? {
        return confirm_first(PAGE);
    }
    let asker = visit.asker(person);
    match passwords::remove(asker).await? {
        Removed::Done(_) => {
            session::only_this_one(&visit.session, asker.next_round()).await?;
            visit.say("password-removed")?;
        }
        Removed::LastOne | Removed::LastSecondStep => visit.warn("password-last")?,
        Removed::NotTheirs | Removed::NotYet { .. } => visit.warn("password-not-there")?,
    }
    go(PAGE)
}

/// Recovery codes work only once their owner has shown that they have them.
pub async fn codes(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if !second_step::has_strong_proof(person.id).await? {
        return go(PAGE);
    }
    if !visit.is_fresh().await? {
        return confirm_first(CODES);
    }
    let codes = NewCodes::current(&visit.session).codes;
    let has_old = second_step::codes_left(person.id).await? > 0;
    visit.page("codes", data! { codes, has_old }).await
}

#[derive(Debug)]
#[laravel::input]
pub struct TypedCode {
    code: Option<String>,
}

pub async fn save_codes(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if !visit.is_fresh().await? {
        return confirm_first(CODES);
    }
    let form: TypedCode = visit.request.parse()?;
    let Some(new) = NewCodes::waiting(&visit.session) else {
        visit.warn("codes-too-late")?;
        return go(CODES);
    };
    let typed = second_step::plain(form.code.as_deref().unwrap_or_default());
    if !new.codes.iter().any(|code| second_step::plain(code) == typed) {
        visit.warn("codes-not-one")?;
        return go(CODES);
    }
    if !second_step::save_codes(visit.asker(person), &new.codes).await? {
        return go(PAGE);
    }
    NewCodes::forget(&visit.session);
    session::sign_in_methods_changed(&visit.session)?;
    visit.say("codes-saved")?;
    go(HOME)
}

pub async fn end_one(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    session::end(person.id, id).await?;
    visit.say("browser-signed-out")?;
    go(PAGE)
}

pub async fn end_others(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if sign_out_others(&visit, person).await? {
        visit.say("others-signed-out")?;
    }
    go(PAGE)
}
