//! What people can do with what we store about them: correct it, download it, and delete it with the
//! account (record 0003, Decision 30).

use laravel::prelude::*;
use laravel::resolve;

use super::leaving_a_provider::Goodbye;
use super::second_step::trusted;
use super::security::SECURITY;
use super::visitor::{asker, by, confirm_first, current, go, page, say, say_with, slow_down, warn};
use crate::audit::{self, Action};
use crate::bans;
use crate::data;
use crate::details::{self, Chosen, Renamed};
use crate::emails;
use crate::hosting;
use crate::leaving::{self, Kept, Left, WAIT};
use crate::organizations::{self, ownership};
use crate::people::{self, Asker};
use crate::rate_limits::{self, DOWNLOAD};
use crate::session::{self, Proof};
use crate::sign_in::{LONGEST_NAME, Permission, Provider, Providers};
use crate::{notices, terms};

const ACCOUNT: &str = "/account";
const SIGN_IN_PAGE: &str = "/sign-in";
pub const DETAILS: &str = "/account/details";
const DATA: &str = "/account/data";
pub const DELETE: &str = "/account/delete";

pub async fn details(session: Session) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    let addresses = details::addresses(person.id).await?;
    // The provider may have another address for that login by now.
    let is_listed = addresses.contains(&person.email);
    let (for_hosting, terms): (Vec<_>, Vec<_>) =
        (terms::accepted(person.id).await?.into_iter()).partition(terms::Accepted::is_for_hosting);
    let (terms, for_hosting) = (terms.into_iter().next(), for_hosting.into_iter().next());
    let terms_are_current = terms.as_ref().is_some_and(terms::Accepted::is_current);
    let data = data! {
        id => person.id, name => person.name, email => person.email, addresses, is_listed, longest => LONGEST_NAME,
        terms, terms_are_current, for_hosting, has_notices => notices::are_any().await?,
    };
    page(&session, "details", data).await
}

#[derive(Debug)]
#[laravel::input]
pub struct Name {
    name: Option<String>,
}

pub async fn rename(session: Session, request: Request) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    let form: Name = request.parse()?;
    match details::rename(asker(&person, &request), form.name.as_deref().unwrap_or_default()).await? {
        Renamed::Done => say(&session, "Your name is changed."),
        Renamed::Same => say(&session, "That’s your name already, so nothing has changed."),
        Renamed::TooMany(too_many) => return slow_down(&session, too_many).await,
        Renamed::Empty => warn(&session, "Please write a name. Nothing has changed."),
        Renamed::TooLong => warn(
            &session,
            format!("That name is too long. It can have at most {LONGEST_NAME} characters."),
        ),
        Renamed::Nobody => return go(SIGN_IN_PAGE),
    }
    go(DETAILS)
}

#[derive(Debug)]
#[laravel::input]
pub struct Contact {
    email: Option<String>,
}

/// It decides who gets our messages, so it needs a fresh check.
pub async fn choose_contact(session: Session, request: Request) -> laravel::Result<Response> {
    let person = match trusted(&session, DETAILS).await? {
        Ok(person) => person,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let form: Contact = request.parse()?;
    let email = form.email.unwrap_or_default();
    match details::choose_contact(asker(&person, &request), &email).await? {
        Chosen::Done => say(&session, format!("We reach you at {email} from now on.")),
        Chosen::NotTheirs => warn(
            &session,
            "Choose one of the addresses here. To use another one, connect a login that has it.",
        ),
        Chosen::Taken => warn(
            &session,
            "Another account already uses that address, so nothing has changed.",
        ),
        Chosen::TooMany(too_many) => return slow_down(&session, too_many).await,
        Chosen::Nobody => return go(SIGN_IN_PAGE),
    }
    go(DETAILS)
}

pub async fn about_download(session: Session) -> laravel::Result<Response> {
    match trusted(&session, DATA).await? {
        Ok(_) => page(&session, "data", data! {}).await,
        Err(elsewhere) => Ok(elsewhere),
    }
}

/// A `POST`, so that no other site can start it.
pub async fn download(session: Session, request: Request) -> laravel::Result<Response> {
    let person = match trusted(&session, DATA).await? {
        Ok(person) => person,
        Err(elsewhere) => return Ok(elsewhere),
    };
    if let Err(too_many) = rate_limits::attempt(DOWNLOAD, rate_limits::Who::Person(person.id)).await? {
        return slow_down(&session, too_many).await;
    }
    // First, so that the file has this entry too.
    audit::record(by(&person, &request), Action::DataDownloaded, None, None).await?;
    let providers = resolve::<Providers>().await?;
    let Some(everything) = data::everything(person.id, &providers).await? else {
        return go(SIGN_IN_PAGE);
    };
    Ok(serde_json::to_string_pretty(&everything)?
        .with_headers([
            ("content-type", "application/json"),
            ("content-disposition", "attachment; filename=\"componentor-data.json\""),
            ("x-content-type-options", "nosniff"),
        ])
        .into_response())
}

/// It says before the button whether that happens at once, or on which day.
pub async fn about_deleting(session: Session) -> laravel::Result<Response> {
    let person = match trusted(&session, DELETE).await? {
        Ok(person) => person,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let Some(proof) = session::fresh_proof(&session) else {
        return confirm_first(DELETE);
    };
    let mine = organizations::of(person.id).await?;
    let they_need = organizations::that_need(person.id).await?;
    let held_back_by = leaving::holds_back(person.id).await?;
    let searches = ownership::of_member(person.id).await?;
    let name_of = |id| mine.iter().find(|one| one.id == id).map(|one| one.name.clone());
    // Those of theirs that want their permission back.
    let providers = resolve::<Providers>().await?;
    let logins = people::logins(person.id).await?;
    let wants_back = providers
        .iter()
        .find(|provider| {
            provider.wants_permission_back().is_some() && logins.iter().any(|login| login.provider == provider.key())
        })
        .map(Provider::key);
    let data = data! {
        wants_back,
        at_once => leaving::can_at_once(person.id, proof).await?,
        waits => leaving::waits(person.id).await?,
        on => session::now() + WAIT,
        is_blocked => bans::is_blocked(person.id).await?,
        emails_arrive => emails::arrive().await?,
        belongs_to_any => !mine.is_empty(),
        goes_along => they_need.iter().filter(|one| one.is_alone).filter_map(|one| name_of(one.id)).collect::<Vec<_>>(),
        sites => hosting::go_with(person.id).await?,
        // With these, there's no button.
        held_back_by => mine.iter().filter(|one| held_back_by.contains(&one.id)).map(|one| {
            let search = searches.iter().find(|search| search.account_id == one.id);
            data! { id => one.id, name => one.name, end => search.and_then(|search| search.end) }
        }).collect::<Vec<_>>(),
    };
    page(&session, "delete", data).await
}

#[derive(Debug)]
#[laravel::input]
pub struct Delete {
    /// The page said that it happens at once.
    #[serde(default)]
    at_once: bool,
}

pub async fn delete(session: Session, request: Request) -> laravel::Result<Response> {
    let person = match trusted(&session, DELETE).await? {
        Ok(person) => person,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let Some(proof) = session::fresh_proof(&session) else {
        return confirm_first(DELETE);
    };
    let form: Delete = request.parse()?;
    leave(&session, asker(&person, &request), proof, form.at_once, None).await
}

/// Delete the account, and give a provider its permission back if they went there for that. If the account waits, that is
/// done now all the same: whoever keeps it is asked again the next time they sign in there.
pub async fn leave(
    session: &Session,
    asker: Asker,
    proof: Proof,
    at_once: bool,
    goodbye: Option<(&dyn Provider, Permission)>,
) -> laravel::Result<Response> {
    let person = asker.by.person;
    let was_blocked = bans::is_blocked(person).await?;
    let providers = resolve::<Providers>().await?;
    let logins = people::logins(person).await?;
    let without = (logins.iter()).find_map(|login| Goodbye::without(providers.get(&login.provider)?));
    match leaving::ask(asker, proof, at_once).await? {
        Left::Done => {
            session::sign_out(session)?;
            let goodbye = match goodbye {
                Some((provider, permission)) => Goodbye::say(provider, permission).await,
                None => without,
            };
            // Shown right here: the session that could carry a message to another page is gone.
            page(session, "deleted", data! { was_blocked, goodbye }).await
        }
        Left::Waits(_) => {
            session::only_this_one(session, asker.next_round()).await?;
            let goodbye = match goodbye {
                Some((provider, permission)) => Goodbye::say(provider, permission).await,
                None => without,
            };
            let (more, link) = goodbye.map(|goodbye| goodbye.words()).unwrap_or_default();
            let text =
                format!("Every other browser is signed out. If you change your mind, press “Keep my account”.{more}");
            match link {
                Some((link, page)) => say_with(session, &text, &link, page),
                None => say(session, text),
            }
            go(ACCOUNT)
        }
        // The page says when.
        Left::WaitsAlready(_) => go(DELETE),
        Left::OnlyOwner => {
            warn(session, "An organization needs you as its owner. Nothing was deleted.");
            go(DELETE)
        }
        Left::Nobody => go(SIGN_IN_PAGE),
    }
}

/// "Keep my account", which is on every page while it waits to be deleted.
pub async fn keep(session: Session, request: Request) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    let asker = asker(&person, &request);
    match leaving::keep(asker).await? {
        Kept::Done => {
            session::only_this_one(&session, asker.next_round()).await?;
            say(
                &session,
                "Your account stays, and every other browser is signed out. If you didn’t ask to delete it, someone else can use one of your logins. Change your password there and sign out its other devices, disconnect every login below that isn’t yours, and add a passkey.",
            );
        }
        Kept::WasSafe => say(&session, "Your account stays. Nobody has asked to delete it."),
        Kept::Nobody => return go(SIGN_IN_PAGE),
    }
    go(SECURITY)
}
