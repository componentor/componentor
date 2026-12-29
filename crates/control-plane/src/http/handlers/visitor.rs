//! What the sign-in and account pages share.

use laravel::prelude::*;
use laravel::resolve;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::view::minijinja::value::Value;
use laravel::view::minijinja::{self, ErrorKind};
use serde::{Deserialize, Serialize};

use super::assets::ASSETS;
use super::cases;
use super::places::{Me, places, word};
use crate::audit::By;
use crate::http::middleware::{is_staff, said, saying};
use crate::people::{self, Asker, Person};
use crate::rate_limits::TooMany;
use crate::session::{self, NOTICE, Proof};
use crate::sign_in::{Half, Providers, apple};
use crate::{bans, emails, leaving, notices, safety, second_step};

/// Where people get recovery codes.
pub const RECOVERY_CODES: &str = "/account/recovery-codes";

/// Where someone without a session is told what went wrong.
const SIGN_IN_PAGE: &str = "/sign-in";

/// One line at the top of the next page.
#[derive(Debug, Serialize, Deserialize)]
pub struct Notice {
    text: String,
    problem: bool,
    link: Option<Link>,
}

/// What to do about it.
#[derive(Debug, Serialize, Deserialize)]
struct Link {
    text: String,
    path: String,
}

fn notice(session: &Session, text: String, problem: bool, link: Option<Link>) {
    session.put(NOTICE, Notice { text, problem, link });
}

pub fn say(session: &Session, text: impl Into<String>) {
    notice(session, text.into(), false, None);
}

pub fn warn(session: &Session, text: impl Into<String>) {
    notice(session, text.into(), true, None);
}

/// [`say`], with a link after it.
pub fn say_with(session: &Session, text: &str, link: &str, path: &str) {
    let link = Link {
        text: link.to_owned(),
        path: path.to_owned(),
    };
    notice(session, text.to_owned(), false, Some(link));
}

/// What went wrong for someone who may have no session (see `componentor_accounts::http::said`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TooLate {
    Attempt,
    NewLogin,
    SecondStep,
    Passkey,
    Undo,
}

impl TooLate {
    const ALL: [Self; 5] = [
        Self::Attempt,
        Self::NewLogin,
        Self::SecondStep,
        Self::Passkey,
        Self::Undo,
    ];

    /// Its name in the address of the sign-in page.
    const fn name(self) -> &'static str {
        match self {
            Self::Attempt => "too-late-attempt",
            Self::NewLogin => "too-late-new-login",
            Self::SecondStep => "too-late-second-step",
            Self::Passkey => "too-late-passkey",
            Self::Undo => "too-late-undo",
        }
    }

    const fn text(self) -> &'static str {
        match self {
            Self::Attempt => "That sign-in was too old or came from another window. Please try again.",
            Self::NewLogin => "That took too long. Please sign in again.",
            Self::SecondStep => "That took too long, or how you sign in has just changed. Please sign in again.",
            Self::Passkey => "That took too long. Please try again.",
            Self::Undo => "That took too long. Nothing has changed. Please sign in again.",
        }
    }
}

/// Go to `path`, which says what went wrong. Someone without a session goes to the sign-in page, where every path
/// would lead them.
pub async fn go_too_late(session: &Session, path: &str, what: TooLate) -> laravel::Result<Response> {
    if session::is_stored().await {
        warn(session, what.text());
        return go(path);
    }
    go(&saying(SIGN_IN_PAGE, what.name()))
}

/// Show what the address of the sign-in page asks it to say. Nothing is stored: [`page`] takes it out again.
pub fn say_what_the_address_asks(session: &Session, request: &Request) {
    let asked = said(request, &TooLate::ALL.map(TooLate::name));
    if let Some(what) = TooLate::ALL.into_iter().find(|what| Some(what.name()) == asked) {
        warn(session, what.text());
    }
}

/// Someone used a recovery code. When few are left, this says how to get new ones.
pub async fn code_used(session: &Session, person: Uuid, before: &str) -> laravel::Result<()> {
    let left = second_step::codes_left(person).await?;
    let how_many = if left == 0 { "none".to_owned() } else { left.to_string() };
    let text = format!("{before}You used a recovery code, which works only once. You have {how_many} left.");
    let few = left <= second_step::FEW;
    let link = few.then(|| Link {
        text: "Get new recovery codes".to_owned(),
        path: RECOVERY_CODES.to_owned(),
    });
    notice(session, text, few, link);
    Ok(())
}

/// The person who is signed in. A session ends here if its person is gone, or if another browser has signed
/// it out.
pub async fn current(session: &Session) -> laravel::Result<Option<Person>> {
    let Some(id) = session::person(session) else {
        return Ok(None);
    };
    let person = people::find(id)
        .await?
        .filter(|person| session::round(session) == Some(person.session_round));
    if person.is_none() {
        session::sign_out(session)?;
    }
    Ok(person)
}

/// The person who is signed in, for a change in how they get in.
pub fn asker(person: &Person, request: &Request) -> Asker {
    Asker {
        by: by(person, request),
        round: person.session_round,
    }
}

/// Whether this person proved who they are within the last 10 minutes, with a passkey or a second step
/// if they have one (Decision 44).
pub async fn is_fresh(session: &Session, person: &Person) -> laravel::Result<bool> {
    Ok(match session::fresh_proof(session) {
        Some(Proof::Strong) => true,
        Some(Proof::Login) => !second_step::has_strong_proof(person.id).await?,
        None => false,
    })
}

pub fn by(person: &Person, request: &Request) -> By {
    By {
        person: person.id,
        ip: request.ip(),
    }
}

pub fn go(path: &str) -> laravel::Result<Response> {
    Ok(Redirect::to(path).status(StatusCode::SEE_OTHER).into_response())
}

/// Ask for a fresh check, and come back to `next` after it.
pub fn confirm_first(next: &str) -> laravel::Result<Response> {
    go(&format!("/account/confirm?next={next}"))
}

/// That the account waits to be deleted, for the top of every page.
#[derive(Debug, Serialize)]
struct Deletion {
    at: Timestamp,
    /// Someone who is still at the second step can't.
    can_keep: bool,
    is_blocked: bool,
}

async fn deletion(session: &Session) -> laravel::Result<Option<Deletion>> {
    let (person, round, can_keep) = match (session::person(session), Half::waiting(session)) {
        (Some(person), _) => (person, session::round(session), true),
        // The owner may be stuck here because of a thief, and must know how little time is left.
        (None, Some(half)) if safety::period(half.person).await?.is_some() => (half.person, Some(half.round), false),
        _ => return Ok(None),
    };
    let person = people::find(person).await?;
    let person = person.filter(|person| Some(person.session_round) == round);
    let Some(person) = person else { return Ok(None) };
    let Some(at) = leaving::waits(person.id).await? else {
        return Ok(None);
    };
    Ok(Some(Deletion {
        at,
        can_keep,
        is_blocked: bans::is_blocked(person.id).await?,
    }))
}

/// Render one of the pages in `resources/views/account`. It begins with the warnings that wait for the person.
pub async fn page(session: &Session, name: &str, data: impl Serialize) -> laravel::Result<Response> {
    let warnings = match current(session).await? {
        Some(person) => cases::warnings_for(person.id).await?,
        None => Vec::new(),
    };
    page_with(session, name, warnings, data).await
}

/// The same with other warnings, for a page that is about one.
pub(super) async fn page_with(
    session: &Session,
    name: &str,
    warnings: Vec<cases::Warning>,
    data: impl Serialize,
) -> laravel::Result<Response> {
    #[derive(Serialize)]
    struct Choice {
        key: &'static str,
        name: &'static str,
    }
    let on = resolve::<Providers>().await?;
    let has_apple = on.has(apple::KEY);
    let providers: Vec<_> = on
        .iter()
        .map(|provider| Choice {
            key: provider.key(),
            name: provider.name(),
        })
        .collect();
    let person = current(session).await?;
    let is_blocked = match &person {
        Some(person) => bans::is_blocked(person.id).await?,
        None => false,
    };
    // Someone who is blocked can use so little that a menu would only lead back to the page that says so.
    let me = person.as_ref().filter(|_| !is_blocked);
    let news = match &person {
        Some(person) => notices::open_for(person.id).await?,
        None => Vec::new(),
    };
    let unreachable = match me {
        Some(person) => emails::addresses::unreachable_contact(person.id).await?,
        None => None,
    };
    let places = match me {
        Some(_) => places(is_staff(session).await?),
        None => Vec::new(),
    };
    let notice: Option<Notice> = session.pull(NOTICE);
    let view = view(
        format!("site::account.{name}"),
        data! {
            assets => &*ASSETS, notice, news, unreachable, deletion => deletion(session).await?, warnings, providers, has_apple,
            me => me.map(Me::from), places, is_blocked, page => data,
        },
    )
    .with_value("t", Value::from_function(t));
    Ok(view.render()?.into_response())
}

/// `t` in the shared templates.
fn t(name: &str) -> Result<&'static str, minijinja::Error> {
    word(name).ok_or_else(|| minijinja::Error::new(ErrorKind::InvalidOperation, format!("no word for {name}")))
}

pub async fn slow_down(session: &Session, TooMany { wait }: TooMany) -> laravel::Result<Response> {
    let minutes = wait.as_secs().div_ceil(60);
    let page = page(session, "slow-down", data! { minutes }).await?;
    Ok(page
        .with_status(StatusCode::TOO_MANY_REQUESTS)
        .with_header("retry-after", wait.as_secs().to_string()))
}
