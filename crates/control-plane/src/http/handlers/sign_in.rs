//! Signing in, and what to do with a login we haven't seen before (record 0003, Decisions 16, 17, 28
//! and 41).

use std::net::IpAddr;

use laravel::config::config;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::{resolve, task};

use super::account::CONFIRMED;
use super::security::SECURITY;
use super::visitor::{
    TooLate, asker, by, confirm_first, current, go, go_too_late, is_fresh, page, say, say_what_the_address_asks,
    slow_down, warn,
};
use super::your_data::DELETE;
use super::{blocked, invitations, leaving_a_provider};
use crate::audit::{self, Action, By};
use crate::bans::{self, blocked_logins};
use crate::http::return_path;
use crate::legal::Edition;
use crate::people::{self, Asker, Connected, Created, Entry, MOST_LOGINS};
use crate::rate_limits::{self, SIGN_IN};
use crate::session::{self, Proof};
use crate::sign_in::{Attempt, Half, Identity, NewLogin, Proved, ProvedLogin, Providers, Purpose, Refused};
use crate::{leaving, no_way_in, second_step, unused};

const ACCOUNT: &str = "/account";
const SIGN_IN_PAGE: &str = "/sign-in";
const NEW_LOGIN: &str = "/sign-in/new-login";
const SECOND_STEP: &str = "/sign-in/second-step";
const UNDO: &str = "/sign-in/undo";

/// How long a provider may take to answer, all its replies together.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(10);

#[derive(Debug)]
#[laravel::input]
pub struct Start {
    #[serde(rename = "for")]
    purpose: Purpose,
    next: Option<String>,
    /// The login to disconnect.
    login: Option<Uuid>,
}

/// Where to go afterwards.
#[derive(Debug)]
#[laravel::query]
pub struct Afterwards {
    next: Option<String>,
}

impl Afterwards {
    /// Only one of our own paths.
    pub fn next(&self) -> Option<&str> {
        self.next.as_deref().and_then(return_path)
    }
}

pub async fn show(
    session: Session,
    Query(afterwards): Query<Afterwards>,
    request: Request,
) -> laravel::Result<Response> {
    if current(&session).await?.is_some() {
        return go(ACCOUNT);
    }
    say_what_the_address_asks(&session, &request);
    page(&session, "sign-in", data! { next => afterwards.next() }).await
}

/// Send the browser to a provider.
pub async fn start(key: &'static str, session: Session, request: Request) -> laravel::Result<Response> {
    if let Err(too_many) = rate_limits::attempt(SIGN_IN, request.ip()).await? {
        return slow_down(&session, too_many).await;
    }
    let form: Start = request.parse()?;
    let person = current(&session).await?;
    let next = form.next.as_deref().and_then(return_path);
    if let Some(person) = &person
        && !matches!(
            form.purpose,
            Purpose::Confirm | Purpose::Undo | Purpose::Delete | Purpose::DeleteAtOnce
        )
        && bans::is_blocked(person.id).await?
    {
        return go(blocked::PAGE);
    }
    Half::forget(&session);
    match form.purpose {
        // A login that someone left waiting here has nothing to do with this.
        Purpose::SignIn => NewLogin::forget(&session),
        Purpose::Join => {}
        _ if person.is_none() => return go(SIGN_IN_PAGE),
        Purpose::Undo => {}
        Purpose::Connect | Purpose::Confirm => {
            let person = person.as_ref().expect("checked just above");
            if form.purpose == Purpose::Connect && !is_fresh(&session, person).await? {
                return confirm_first(SECURITY);
            }
            // A login proves too little for someone with a passkey or a second step.
            if form.purpose == Purpose::Confirm && second_step::has_strong_proof(person.id).await? {
                return confirm_first(next.unwrap_or(ACCOUNT));
            }
        }
        Purpose::Disconnect | Purpose::Delete | Purpose::DeleteAtOnce => {
            let person = person.as_ref().expect("checked just above");
            if !is_fresh(&session, person).await? {
                let back = match form.purpose {
                    Purpose::Disconnect => SECURITY,
                    _ => DELETE,
                };
                return confirm_first(back);
            }
        }
    }

    let person = person.map(|person| person.id);
    let attempt = Attempt::start(&session, key, form.purpose, next.map(str::to_owned), person, form.login);
    let providers = resolve::<Providers>().await?;
    let provider = providers.get(key).or_abort(404)?;
    Ok(provider
        .start(&attempt.secrets)
        .await?
        .status(StatusCode::SEE_OTHER)
        .into_response())
}

/// The browser is back from a provider. It always goes on to another page, so the code doesn't stay in
/// the address bar.
pub async fn finish(key: &'static str, session: Session, request: Request) -> laravel::Result<Response> {
    if let Err(too_many) = rate_limits::attempt(SIGN_IN, request.ip()).await? {
        return slow_down(&session, too_many).await;
    }
    let Some(attempt) = Attempt::take(&session, key) else {
        return refused(&session, None, "", &Refused::Expired).await;
    };
    let providers = resolve::<Providers>().await?;
    let provider = providers.get(key).or_abort(404)?;
    let answer = task::timeout(PATIENCE, provider.finish(&attempt.secrets)).await;
    let Proved { identity, permission } =
        match answer.unwrap_or_else(|_| Err(Refused::Failed("it took too long".to_owned()))) {
            Ok(proved) if proved.identity.provider == key => proved,
            Ok(_) => return Err(laravel::abort(500)),
            Err(why) => return refused(&session, Some(attempt.purpose), provider.name(), &why).await,
        };

    match attempt.purpose {
        Purpose::SignIn | Purpose::Join => match people::entry(&identity).await? {
            Some(entry) => {
                let join = attempt.purpose == Purpose::Join;
                enter(&session, entry, request.ip(), identity, join, attempt.next).await
            }
            None => {
                NewLogin::keep(&session, identity);
                go(NEW_LOGIN)
            }
        },
        _ => {
            // Someone else may have signed in here in the meantime.
            let person = current(&session)
                .await?
                .filter(|person| Some(person.id) == attempt.person);
            let Some(person) = person else {
                return refused(&session, None, "", &Refused::Expired).await;
            };
            if matches!(
                attempt.purpose,
                Purpose::Disconnect | Purpose::Delete | Purpose::DeleteAtOnce
            ) {
                return leaving_a_provider::finish(
                    &session, &request, person, &attempt, &identity, provider, permission,
                )
                .await;
            }
            let by = by(&person, &request);
            if attempt.purpose == Purpose::Connect {
                // The fresh check was at the start, and may have ended while they were away.
                if !is_fresh(&session, &person).await? {
                    NewLogin::keep(&session, identity);
                    return confirm_first(NEW_LOGIN);
                }
                return connect(&session, asker(&person, &request), identity, provider.name()).await;
            }
            if people::owner(&identity).await? != Some(person.id) {
                warn(
                    &session,
                    format!(
                        "That {} login doesn’t open this account, so nothing was confirmed.",
                        provider.name()
                    ),
                );
                return go(ACCOUNT);
            }
            ProvedLogin::keep(&session, identity);
            if attempt.purpose == Purpose::Undo {
                return go(UNDO);
            }
            if second_step::has_strong_proof(person.id).await? {
                return confirm_first(attempt.next.as_deref().unwrap_or(ACCOUNT));
            }
            session::proved_again(&session, Proof::Login)?;
            audit::record(by, Action::Confirmed, None, Some(key)).await?;
            say(&session, CONFIRMED);
            go(attempt.next.as_deref().unwrap_or(ACCOUNT))
        }
    }
}

/// Someone proved a login that opens this person's account. With two-factor sign-in on, that is only the
/// first step, and nobody is signed in yet.
///
/// The round in `entry` is from before the question whether it's on. If someone turns it on, or disconnects
/// this login, at the same moment, the session that starts here is over before its first page.
async fn enter(
    session: &Session,
    entry: Entry,
    ip: IpAddr,
    identity: Identity,
    join: bool,
    next: Option<String>,
) -> laravel::Result<Response> {
    let Entry { person, round } = entry;
    if second_step::is_on(person).await? {
        // It shows that the account is still in use.
        unused::stop(person).await?;
        session::half_signed_in(session)?;
        Half::keep(session, entry, identity, join, next);
        return go(SECOND_STEP);
    }
    session::signed_in(session, person, round, &identity.provider, Proof::Login).await?;
    people::signed_in(By { person, ip }, &identity).await?;
    ProvedLogin::keep(session, identity);
    onward(session, join, next.as_deref()).await
}

/// Where someone goes who has just signed in.
pub async fn onward(session: &Session, join: bool, next: Option<&str>) -> laravel::Result<Response> {
    if let Some(person) = session::person(session)
        && bans::is_blocked(person).await?
    {
        return go(blocked::PAGE);
    }
    if join && NewLogin::waiting(session).is_some() {
        return go(NEW_LOGIN);
    }
    // The first page must say so, and `next` can be one without a session.
    if let Some(person) = session::person(session)
        && leaving::waits(person).await?.is_some()
    {
        return go(ACCOUNT);
    }
    go(next.unwrap_or(home(session)))
}

/// Where someone goes when nothing else says where. They may be here because of an invitation, which the browser still
/// knows, also after a detour like connecting a login.
fn home(session: &Session) -> &'static str {
    invitations::waiting(session).unwrap_or(ACCOUNT)
}

/// The same after a change in how they sign in, which is on a page of its own.
fn after_connecting(session: &Session) -> &'static str {
    invitations::waiting(session).unwrap_or(SECURITY)
}

/// Connect a login that has just been proved, or let [`new_login`] explain why not.
pub async fn connect(session: &Session, asker: Asker, identity: Identity, name: &str) -> laravel::Result<Response> {
    match people::connect(asker, &identity).await? {
        Connected::Done => connected(session, name).await,
        Connected::Already => {
            NewLogin::forget(session);
            say(session, format!("That {name} login was already connected."));
            go(after_connecting(session))
        }
        // The page says until when.
        Connected::Elsewhere { .. } | Connected::Blocked => {
            NewLogin::keep(session, identity);
            go(NEW_LOGIN)
        }
        Connected::Full => no_room(session),
        Connected::Nobody => go(SIGN_IN_PAGE),
    }
}

pub fn no_room(session: &Session) -> laravel::Result<Response> {
    NewLogin::forget(session);
    warn(
        session,
        format!("An account can have at most {MOST_LOGINS} logins. Disconnect one that you no longer use first."),
    );
    go(SECURITY)
}

pub async fn connected(session: &Session, name: &str) -> laravel::Result<Response> {
    NewLogin::forget(session);
    session::sign_in_methods_changed(session)?;
    say(
        session,
        format!("{name} is connected. You can sign in with it from now on."),
    );
    go(after_connecting(session))
}

async fn refused(session: &Session, purpose: Option<Purpose>, name: &str, why: &Refused) -> laravel::Result<Response> {
    let next = if purpose == Some(Purpose::Join) && NewLogin::waiting(session).is_some() {
        NEW_LOGIN
    } else if matches!(purpose, Some(Purpose::Connect | Purpose::Disconnect)) {
        SECURITY
    } else if matches!(purpose, Some(Purpose::Delete | Purpose::DeleteAtOnce)) {
        DELETE
    } else {
        // The account page sends anyone who isn't signed in to the sign-in page, and the notice stays.
        ACCOUNT
    };
    match why {
        Refused::Cancelled => say(session, format!("You cancelled at {name}. Nothing has changed.")),
        Refused::Expired => return go_too_late(session, next, TooLate::Attempt).await,
        Refused::Failed(what) => {
            tracing::warn!(provider = name, "a sign-in failed: {what}");
            warn(
                session,
                format!("{name} didn’t answer as it should. Please try again in a moment."),
            );
        }
    }
    go(next)
}

/// A login that opens no account, or not the one that is wanted.
pub async fn new_login(session: Session) -> laravel::Result<Response> {
    let person = current(&session).await?;
    let Some(identity) = NewLogin::waiting(&session) else {
        return go(ACCOUNT);
    };
    let providers = resolve::<Providers>().await?;
    let owner = people::owner(&identity).await?;
    let blocked_until = blocked_logins::until(&identity).await?;

    // Its owner lost the last way in, so nobody can sign in the way they usually do.
    let gone_at = match identity.verified_email() {
        Some(email) => no_way_in::of_address(email).await?,
        None => None,
    };

    let (situation, known) = match (&person, owner) {
        (Some(person), Some(owner)) if person.id == owner => return go(ACCOUNT),
        (Some(_), Some(owner)) if people::is_empty(owner).await? => ("empty", vec![]),
        (Some(_), Some(_)) => ("taken", vec![]),
        (_, None) if blocked_until.is_some() => ("blocked", vec![]),
        (Some(_), None) => ("connect", vec![]),
        // It got an account a moment ago, in another window.
        (None, Some(_)) => return go(SIGN_IN_PAGE),
        (None, None) => match identity.verified_email() {
            None => ("unverified", vec![]),
            Some(email) => match people::providers_for(email).await? {
                Some(_) if gone_at.is_some() => ("nothing-opens-it", vec![]),
                Some(known) => ("known", known),
                None => ("new", vec![]),
            },
        },
    };
    let known: Vec<_> = known.iter().map(|key| providers.name(key)).collect();
    let login = providers.name(&identity.provider);
    let data = data! {
        situation, known, login, person => person.map(|person| person.name), name => identity.name, email => identity.email,
        terms => Edition::now(&config()).version(), blocked_until, gone_at,
    };
    page(&session, "new-login", data).await
}

#[derive(Debug)]
#[laravel::input]
pub struct Create {
    /// The version of the terms that the page linked to.
    terms: Option<String>,
}

/// "Create an account". The line above the button says that this accepts the terms.
pub async fn create(session: Session, request: Request) -> laravel::Result<Response> {
    if current(&session).await?.is_some() {
        return go(ACCOUNT);
    }
    let Some(identity) = NewLogin::waiting(&session) else {
        return go_too_late(&session, SIGN_IN_PAGE, TooLate::NewLogin).await;
    };
    let form: Create = request.parse()?;
    if form.terms.as_deref() != Some(Edition::now(&config()).version().as_str()) {
        warn(
            &session,
            "The terms of service have just changed. Please read them again before you create an account.",
        );
        return go(NEW_LOGIN);
    }
    let ip = request.ip();
    if let Created::New(_) = people::create(&identity, ip).await? {
        say(&session, "Welcome to Componentor. Your account is ready.");
    }
    // It may also have got its account a moment ago, in another window.
    let Some(entry) = people::entry(&identity).await? else {
        return go(NEW_LOGIN);
    };
    NewLogin::forget(&session);
    enter(&session, entry, ip, identity, false, None).await
}

/// "Not now".
pub async fn forget(session: Session) -> laravel::Result<Response> {
    NewLogin::forget(&session);
    go(home(&session))
}
