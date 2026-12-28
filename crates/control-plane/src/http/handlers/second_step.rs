//! The second step of a sign-in, and turning it on and off (record 0003, Decisions 43 and 44).

use laravel::prelude::*;
use laravel::resolve;

use super::security::SECURITY;
use super::sign_in::onward;
use super::visitor::{
    RECOVERY_CODES, TooLate, asker, code_used, confirm_first, current, go, go_too_late, is_fresh, page, say, slow_down,
    warn,
};
use crate::audit::{self, Action, By};
use crate::people::{self, Person, Removed};
use crate::rate_limits::{self, CODE, TooMany};
use crate::safety::{self, Period};
use crate::second_step::{self, ProvedApp, SIGNING_IN, Tried, Used};
use crate::session::{self, Proof};
use crate::sign_in::{Half, NewApp, NewCodes, Providers};
use crate::{organizations, passkeys};

const SIGN_IN_PAGE: &str = "/sign-in";
const PAGE: &str = "/sign-in/second-step";
const APP: &str = "/account/two-factor/app";
const CODES: &str = "/account/two-factor/codes";

const NOTHING_CHANGED: &str = "That took too long. Nothing has changed. Please start again.";

pub const WRONG_CODE: &str = "That code isn’t right, or it was used before. Please try the next one.";

/// The page says what still works.
pub const PAUSED: &str = "Codes from your app are paused, so we didn’t check that one.";

/// For how many hours codes from the app are paused, if they are.
pub fn hours(paused: Option<TooMany>) -> Option<u64> {
    paused.map(|TooMany { wait }| wait.as_secs().div_ceil(60 * 60))
}

#[derive(Debug)]
#[laravel::input]
pub struct CodeForm {
    code: Option<String>,
    pub next: Option<String>,
}

impl CodeForm {
    /// Nothing typed is a wrong code like any other.
    pub fn code(&self) -> &str {
        self.code.as_deref().unwrap_or_default()
    }
}

/// The sign-in that waits here for its second step. It's over once every other browser has been signed out,
/// like any session from before that.
pub async fn halfway(session: &Session) -> laravel::Result<Option<Half>> {
    let Some(half) = Half::waiting(session) else {
        return Ok(None);
    };
    let person = people::find(half.person).await?;
    if person.is_none_or(|person| person.session_round != half.round) {
        Half::forget(session);
        return Ok(None);
    }
    Ok(Some(half))
}

/// "One more step", for someone who proved a login.
pub async fn show(session: Session) -> laravel::Result<Response> {
    let Some(half) = halfway(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    let has_passkey = passkeys::has_any(half.person).await?;
    let second_step = second_step::of(half.person).await?;
    let login = resolve::<Providers>().await?.name(&half.identity.provider);
    let paused = hours(second_step::paused(half.person, SIGNING_IN).await?);
    let codes_left = second_step::codes_left(half.person).await?;
    let undo_until = match safety::can_undo(half.person, &half.identity).await? {
        true => safety::period(half.person).await?.map(Period::until),
        false => None,
    };
    let data = data! {
        has_passkey, second_step, codes_left, paused, undo_until, login, email => half.identity.email,
    };
    page(&session, "second-step", data).await
}

/// Finish a sign-in with a code from the app or a recovery code.
pub async fn try_code(session: Session, request: Request) -> laravel::Result<Response> {
    let Some(half) = halfway(&session).await? else {
        return too_late(&session).await;
    };
    let form: CodeForm = request.parse()?;
    let by = By {
        person: half.person,
        ip: request.ip(),
    };
    let used = match second_step::try_code(by, form.code(), SIGNING_IN).await? {
        Tried::Right(used) => used,
        Tried::Wrong => {
            audit::record_failure(by, Action::SecondStepFailed, Some(&half.identity.provider)).await?;
            warn(&session, WRONG_CODE);
            return go(PAGE);
        }
        Tried::Paused => {
            warn(&session, PAUSED);
            return go(PAGE);
        }
        Tried::TooMany(too_many) => return slow_down(&session, too_many).await,
    };
    if used == Used::RecoveryCode {
        code_used(&session, half.person, "").await?;
    }
    complete(&session, by, half, used.key()).await
}

/// Both steps are done. `with` says what the second one was.
pub async fn complete(session: &Session, by: By, half: Half, with: &str) -> laravel::Result<Response> {
    Half::forget(session);
    // The login may have been disconnected a moment ago, perhaps because someone else had it.
    if people::owner(&half.identity).await? != Some(half.person) {
        return too_late(session).await;
    }
    // In the round of the first step: if it has just ended, so has this session.
    session::signed_in(session, half.person, half.round, &half.identity.provider, Proof::Strong).await?;
    people::signed_in(by, &half.identity).await?;
    audit::record(by, Action::SecondStepPassed, None, Some(with)).await?;
    onward(session, half.join, half.next.as_deref()).await
}

pub async fn too_late(session: &Session) -> laravel::Result<Response> {
    go_too_late(session, SIGN_IN_PAGE, TooLate::SecondStep).await
}

/// "Cancel".
pub async fn forget(session: Session) -> laravel::Result<Response> {
    Half::forget(&session);
    go(SIGN_IN_PAGE)
}

/// The person who is signed in and passed a fresh check, or where to send them.
pub async fn trusted(session: &Session, next: &str) -> laravel::Result<Result<Person, Response>> {
    let Some(person) = current(session).await? else {
        return Ok(Err(go(SIGN_IN_PAGE)?));
    };
    if !is_fresh(session, &person).await? {
        return Ok(Err(confirm_first(next)?));
    }
    Ok(Ok(person))
}

/// Set up an authenticator app: the QR code, and a first code to show that it worked.
pub async fn new_app(session: Session) -> laravel::Result<Response> {
    let person = match trusted(&session, APP).await? {
        Ok(person) => person,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let setup = second_step::setup(&NewApp::current(&session).secret, &person.email)?;
    let is_on = second_step::is_on(person.id).await?;
    let begins = !second_step::has_strong_proof(person.id).await?;
    page(&session, "app", data! { setup, is_on, begins }).await
}

pub async fn save_app(session: Session, request: Request) -> laravel::Result<Response> {
    let person = match trusted(&session, APP).await? {
        Ok(person) => person,
        Err(elsewhere) => return Ok(elsewhere),
    };
    if let Err(too_many) = rate_limits::attempt(CODE, request.ip()).await? {
        return slow_down(&session, too_many).await;
    }
    let form: CodeForm = request.parse()?;
    let Some(app) = NewApp::waiting(&session) else {
        warn(
            &session,
            "That took too long, so here is a new QR code. Please scan it again.",
        );
        return go(APP);
    };
    let Some(last_code) = second_step::check_app(&app.secret, form.code())? else {
        warn(
            &session,
            "That code isn’t right. Check that your phone’s clock is, and try the next one.",
        );
        return go(APP);
    };
    if !second_step::is_on(person.id).await? {
        app.proved(&session, last_code);
        return go(CODES);
    }

    let secret = app.secret;
    let added = second_step::add_app(asker(&person, &request), ProvedApp { secret, last_code }).await?;
    NewApp::forget(&session);
    if !added {
        warn(&session, NOTHING_CHANGED);
        return go(SECURITY);
    }
    changed(&session)?;
    say(&session, "Your authenticator app is ready.");
    go(SECURITY)
}

/// The last page before two-factor sign-in turns on: the recovery codes.
pub async fn codes_to_turn_on(session: Session) -> laravel::Result<Response> {
    let person = match trusted(&session, CODES).await? {
        Ok(person) => person,
        Err(elsewhere) => return Ok(elsewhere),
    };
    if second_step::is_on(person.id).await? || !can_turn_on(&session, &person).await? {
        return go(SECURITY);
    }
    show_codes(&session, &person, CODES).await
}

/// They typed one of the codes, so they have them.
pub async fn turn_on(session: Session, request: Request) -> laravel::Result<Response> {
    let person = match trusted(&session, CODES).await? {
        Ok(person) => person,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let codes = match typed_back(&session, &request, CODES)? {
        Ok(codes) => codes,
        Err(again) => return Ok(again),
    };
    let app = NewApp::waiting(&session).and_then(|app| {
        let last_code = app.proved?;
        Some(ProvedApp {
            secret: app.secret,
            last_code,
        })
    });
    let asker = asker(&person, &request);
    let done = second_step::turn_on(asker, app, &codes).await?;
    NewCodes::forget(&session);
    NewApp::forget(&session);
    if !done {
        warn(&session, NOTHING_CHANGED);
        return go(SECURITY);
    }
    session::only_this_one(&session, asker.next_round()).await?;
    session::proved_again(&session, Proof::Strong)?;
    say(
        &session,
        "Two-factor sign-in is on. From now on we ask for a second step when you sign in. Every other browser is signed out.",
    );
    go(SECURITY)
}

/// Recovery codes for someone with a passkey or two-factor sign-in on. This never turns it on.
pub async fn recovery_codes(session: Session) -> laravel::Result<Response> {
    let person = match trusted(&session, RECOVERY_CODES).await? {
        Ok(person) => person,
        Err(elsewhere) => return Ok(elsewhere),
    };
    if !second_step::has_strong_proof(person.id).await? {
        return go(SECURITY);
    }
    show_codes(&session, &person, RECOVERY_CODES).await
}

pub async fn save_recovery_codes(session: Session, request: Request) -> laravel::Result<Response> {
    let person = match trusted(&session, RECOVERY_CODES).await? {
        Ok(person) => person,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let codes = match typed_back(&session, &request, RECOVERY_CODES)? {
        Ok(codes) => codes,
        Err(again) => return Ok(again),
    };
    let saved = second_step::save_codes(asker(&person, &request), &codes).await?;
    NewCodes::forget(&session);
    if !saved {
        warn(&session, NOTHING_CHANGED);
        return go(SECURITY);
    }
    changed(&session)?;
    say(
        &session,
        "Your recovery codes are ready. If you had others, those don’t work any more.",
    );
    go(SECURITY)
}

/// The page with new codes, for one of the two addresses above.
async fn show_codes(session: &Session, person: &Person, address: &str) -> laravel::Result<Response> {
    let is_on = second_step::is_on(person.id).await?;
    let has_old = second_step::codes_left(person.id).await? > 0;
    let codes = NewCodes::current(session).codes;
    let data = data! { codes, address, turns_on => address == CODES, is_on, has_old };
    page(session, "codes", data).await
}

/// The codes that were shown here, if one of them was typed. Otherwise back to the page.
fn typed_back(session: &Session, request: &Request, address: &str) -> laravel::Result<Result<Vec<String>, Response>> {
    let form: CodeForm = request.parse()?;
    let Some(NewCodes { codes, .. }) = NewCodes::waiting(session) else {
        warn(
            session,
            "That took too long, so here are new codes. The ones you saw before don’t work.",
        );
        return Ok(Err(go(address)?));
    };
    let typed = second_step::plain(form.code());
    if !codes.iter().any(|code| second_step::plain(code) == typed) {
        warn(
            session,
            "That isn’t one of these codes. Save them first, and then type one of them.",
        );
        return Ok(Err(go(address)?));
    }
    Ok(Ok(codes))
}

async fn can_turn_on(session: &Session, person: &Person) -> laravel::Result<bool> {
    let has_app = NewApp::waiting(session).is_some_and(|app| app.proved.is_some());
    Ok(has_app || passkeys::has_any(person.id).await?)
}

pub async fn turn_off(session: Session, request: Request) -> laravel::Result<Response> {
    let person = match trusted(&session, SECURITY).await? {
        Ok(person) => person,
        Err(elsewhere) => return Ok(elsewhere),
    };
    if second_step::turn_off(asker(&person, &request)).await? {
        session::sign_in_methods_changed(&session)?;
        let mut done = if passkeys::has_any(person.id).await? {
            "Two-factor sign-in is off. Codes from an app don’t work any more. Recovery codes now only help you change how you sign in."
        } else {
            "Two-factor sign-in is off. Your authenticator app and recovery codes don’t work any more."
        }
        .to_owned();
        let organizations = organizations::of(person.id).await?;
        if organizations.iter().any(|organization| !organization.is_open) {
            done += " Some of your organizations need two-factor sign-in, so you can’t open those until you turn it on again.";
        }
        say(&session, done);
    }
    go(SECURITY)
}

pub async fn remove_app(session: Session, request: Request) -> laravel::Result<Response> {
    let person = match trusted(&session, SECURITY).await? {
        Ok(person) => person,
        Err(elsewhere) => return Ok(elsewhere),
    };
    match second_step::remove_app(asker(&person, &request)).await? {
        Removed::Done(_) => {
            session::sign_in_methods_changed(&session)?;
            say(
                &session,
                "Your authenticator app is removed. Its codes don’t work any more.",
            );
        }
        Removed::LastSecondStep | Removed::LastOne => warn(
            &session,
            "Without the app you’d have no second step. Add a passkey first, or turn two-factor sign-in off.",
        ),
        Removed::NotTheirs | Removed::NotYet { .. } => {}
    }
    go(SECURITY)
}

/// This browser gets a new token, and has just proved itself with the new thing.
fn changed(session: &Session) -> laravel::Result<()> {
    session::sign_in_methods_changed(session)?;
    session::proved_again(session, Proof::Strong)
}
