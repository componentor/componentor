//! Undoing a passkey or a second step in the safety period (record 0003, Decision 44).
//!
//! Its owner may be stuck at the second step, so this works there too, without being signed in. No limit on
//! wrong codes stands in the way: nothing here is a code, and a thief can use those limits up.

use laravel::prelude::*;
use laravel::resolve;
use serde::Serialize;

use super::second_step::halfway;
use super::visitor::{TooLate, asker, current, go, go_too_late, page, say, warn};
use crate::audit::By;
use crate::people::{self, Asker};
use crate::session::{self, Proof};
use crate::sign_in::{Half, NewApp, NewCodes, ProvedLogin, Providers};
use crate::{leaving, passkeys, safety, second_step};

const ACCOUNT: &str = "/account";
const SIGN_IN_PAGE: &str = "/sign-in";
const SECOND_STEP: &str = "/sign-in/second-step";
const PAGE: &str = "/sign-in/undo";

const TOO_NEW: &str =
    "That login was connected after the account was protected, so it can’t undo that. Use an older one.";
const OVER: &str =
    "There’s nothing to undo. That’s only possible in the first 7 days after your first passkey or second step.";

/// Who asks, and the login that they proved within the last 10 minutes.
struct Visitor {
    asker: Asker,
    login: Option<ProvedLogin>,
    is_signed_in: bool,
}

async fn visitor(session: &Session, request: &Request) -> laravel::Result<Option<Visitor>> {
    if let Some(person) = current(session).await? {
        return Ok(Some(Visitor {
            asker: asker(&person, request),
            login: ProvedLogin::recent(session),
            is_signed_in: true,
        }));
    }
    let half = halfway(session).await?;
    Ok(half.map(|half| Visitor {
        asker: Asker {
            by: By {
                person: half.person,
                ip: request.ip(),
            },
            round: half.round,
        },
        login: Some(ProvedLogin {
            identity: half.identity,
            proved_at: half.proved_at,
        }),
        is_signed_in: false,
    }))
}

/// What will go, and a button. Whoever hasn't proved an earlier login lately does that first.
pub async fn show(session: Session, request: Request) -> laravel::Result<Response> {
    #[derive(Serialize)]
    struct Login {
        key: String,
        name: String,
    }

    let Some(Visitor {
        asker,
        login,
        is_signed_in,
    }) = visitor(&session, &request).await?
    else {
        return go(SIGN_IN_PAGE);
    };
    let person = asker.by.person;
    let back = if is_signed_in { ACCOUNT } else { SECOND_STEP };
    let Some(period) = safety::period(person).await? else {
        warn(&session, OVER);
        return go(back);
    };
    let can_undo = match &login {
        Some(login) => safety::can_undo(person, &login.identity).await?,
        None => false,
    };
    if !can_undo && !is_signed_in {
        warn(&session, TOO_NEW);
        return go(back);
    }

    let providers = resolve::<Providers>().await?;
    let mut logins: Vec<Login> = Vec::new();
    for login in safety::earlier_logins(person, period).await? {
        if providers.get(&login.provider).is_some() && logins.iter().all(|other| other.key != login.provider) {
            let name = providers.name(&login.provider);
            logins.push(Login {
                key: login.provider,
                name,
            });
        }
    }
    let data = data! {
        can_undo, logins, back,
        too_new => login.is_some() && !can_undo,
        until => period.until(),
        passkeys => passkeys::list(person).await?,
        second_step => second_step::of(person).await?,
        codes_left => second_step::codes_left(person).await?,
    };
    page(&session, "undo", data).await
}

pub async fn undo(session: Session, request: Request) -> laravel::Result<Response> {
    let Some(Visitor {
        asker,
        login,
        is_signed_in,
    }) = visitor(&session, &request).await?
    else {
        return go_too_late(&session, SIGN_IN_PAGE, TooLate::Undo).await;
    };
    let Some(login) = login else { return go(PAGE) };
    let kept = leaving::waits(asker.by.person).await?.is_some();
    if !safety::undo(asker, &login.identity).await? {
        // The page says why.
        return go(PAGE);
    }

    let (round, provider) = (asker.next_round(), &login.identity.provider);
    if !is_signed_in {
        session::signed_in(&session, asker.by.person, round, provider, Proof::Login).await?;
        people::signed_in(asker.by, &login.identity).await?;
    }
    session::only_this_one(&session, round).await?;
    session::login_proved(&session, login.proved_at);
    // Whatever was being set up here belongs to what is gone.
    Half::forget(&session);
    NewApp::forget(&session);
    NewCodes::forget(&session);
    let name = resolve::<Providers>().await?.name(provider);
    let kept = if kept { " Your account won’t be deleted." } else { "" };
    say(
        &session,
        format!(
            "It’s undone: every passkey, two-factor sign-in and the recovery codes are gone, and every other browser is signed out.{kept} If someone else had set them up, disconnect every login below that isn’t yours. Then change your password at {name}, sign out its other devices there, and protect this account again."
        ),
    );
    go(ACCOUNT)
}
