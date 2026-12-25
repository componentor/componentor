//! Your account: only what signing in needs. The full page comes in build step 8 of record 0003.

use laravel::prelude::*;
use laravel::resolve;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use super::second_step::{CodeForm, PAUSED, WRONG_CODE, hours};
use super::sign_in::{Afterwards, connect, connected, no_room};
use super::site_names::shown;
use super::visitor::{asker, by, code_used, confirm_first, current, go, is_fresh, page, say, slow_down, warn};
use super::{cases, organizations};
use crate::audit::{self, Action, By};
use crate::changes::describe;
use crate::http::middleware::is_staff;
use crate::http::return_path;
use crate::people::{self, Connected, Removed};
use crate::safety::{self, Period};
use crate::second_step::{CONFIRMING, FEW, Tried, Used};
use crate::session::{self, Proof};
use crate::sign_in::{NewLogin, Providers};
use crate::{bans, notices, passkeys, second_step, site_names, terms};

const ACCOUNT: &str = "/account";
const SIGN_IN_PAGE: &str = "/sign-in";
const NEW_LOGIN: &str = "/sign-in/new-login";

/// How many site names the page shows. The rest have a page of their own.
const NEWEST_NAMES: u64 = 10;

pub async fn show(session: Session) -> laravel::Result<Response> {
    #[derive(Serialize)]
    struct Login {
        id: Uuid,
        provider: String,
        email: Option<String>,
    }
    #[derive(Serialize)]
    struct Change {
        text: String,
        times: i64,
        at: Timestamp,
    }

    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    let providers = resolve::<Providers>().await?;
    let logins: Vec<_> = people::logins(person.id)
        .await?
        .into_iter()
        .map(|login| Login {
            id: login.id,
            provider: providers.name(&login.provider),
            email: login.email,
        })
        .collect();
    let changes: Vec<_> = audit::changes(person.id)
        .await?
        .into_iter()
        .map(|change| Change {
            text: describe(
                &change.action,
                &change.provider.map(|key| providers.name(&key)).unwrap_or_default(),
            ),
            times: change.times,
            at: change.last_at,
        })
        .collect();
    let failures: Vec<_> = audit::failures(person.id)
        .await?
        .into_iter()
        .map(|failures| {
            let login = failures.provider.map(|key| providers.name(&key));
            data! { login, days => failures.days, at => failures.last_at }
        })
        .collect();
    let (passkeys, second_step) = (passkeys::list(person.id).await?, second_step::of(person.id).await?);
    let codes_left = second_step::codes_left(person.id).await?;
    let few_codes = codes_left <= FEW;
    let terms = terms::accepted(person.id).await?.into_iter().next();
    let terms_are_current = terms.as_ref().is_some_and(terms::Accepted::is_current);
    let undo_until = safety::period(person.id).await?.map(Period::until);
    let lifted = bans::lifted_lately(person.id).await?;
    let is_staff = is_staff(&session).await?;
    let names = shown(site_names::newest(person.id, NEWEST_NAMES).await?);
    let names_count = site_names::count(person.id).await?;
    let data = data! {
        id => person.id, is_staff, organizations => organizations::of(person.id).await?, names, names_count,
        decisions => cases::decisions_for(person.id).await?,
        lifted => lifted.map(|ban| data! {
            since => ban.banned_at, until => ban.lifted_at, why => ban.reason, lift_reason => ban.lift_reason,
        }),
        has_notices => notices::are_any().await?, terms, terms_are_current, undo_until,
        name => person.name, email => person.email, logins, changes, failures, passkeys, second_step, codes_left, few_codes,
    };
    page(&session, "account", data).await
}

/// The fresh check (Decision 44): a passkey or a second step for whoever has one, and signing in again
/// for everyone else.
pub async fn confirm(session: Session, Query(afterwards): Query<Afterwards>) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    let has_passkey = passkeys::has_any(person.id).await?;
    let second_step = second_step::of(person.id).await?;
    let theirs: Vec<_> = people::logins(person.id)
        .await?
        .into_iter()
        .map(|login| login.provider)
        .collect();
    let paused = hours(second_step::paused(person.id, CONFIRMING).await?);
    let codes_left = second_step::codes_left(person.id).await?;
    let undo_until = safety::period(person.id).await?.map(Period::until);
    let data = data! { theirs, has_passkey, second_step, codes_left, paused, undo_until, next => afterwards.next() };
    page(&session, "confirm", data).await
}

/// Confirm with a code from the app or a recovery code.
pub async fn confirm_with_code(session: Session, request: Request) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    let form: CodeForm = request.parse()?;
    let next = form.next.as_deref().and_then(return_path).unwrap_or(ACCOUNT);
    let by = by(&person, &request);
    let used = match second_step::try_code(by, form.code(), CONFIRMING).await? {
        Tried::Right(used) => used,
        Tried::Wrong => {
            audit::record_failure(by, Action::ConfirmFailed, None).await?;
            warn(&session, WRONG_CODE);
            return confirm_first(next);
        }
        Tried::Paused => {
            warn(&session, PAUSED);
            return confirm_first(next);
        }
        Tried::TooMany(too_many) => return slow_down(&session, too_many).await,
    };
    let answer = confirmed(&session, by, used.key(), next).await?;
    if used == Used::RecoveryCode {
        code_used(&session, person.id, &format!("{CONFIRMED} ")).await?;
    }
    Ok(answer)
}

/// Every fresh check says this.
pub const CONFIRMED: &str = "Thank you. We won’t ask again for the next 10 minutes.";

/// They proved with more than a login who they are.
pub async fn confirmed(session: &Session, by: By, with: &str, next: &str) -> laravel::Result<Response> {
    session::proved_again(session, Proof::Strong)?;
    audit::record(by, Action::Confirmed, None, Some(with)).await?;
    say(session, CONFIRMED);
    go(next)
}

#[derive(Debug)]
#[laravel::input]
pub struct ConnectWaiting {
    /// They agreed to delete the empty account that the login opens.
    #[serde(default)]
    delete_empty: bool,
}

/// Connect the login that is waiting, after a question that said what will happen.
pub async fn connect_waiting(session: Session, request: Request) -> laravel::Result<Response> {
    let form: ConnectWaiting = request.parse()?;
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    let Some(identity) = NewLogin::waiting(&session) else {
        warn(&session, "That took too long. Nothing was connected. Please try again.");
        return go(ACCOUNT);
    };
    if !is_fresh(&session, &person).await? {
        return confirm_first(NEW_LOGIN);
    }

    let name = resolve::<Providers>().await?.name(&identity.provider);
    let asker = asker(&person, &request);
    if form.delete_empty {
        return match people::connect_from_empty(asker, &identity).await? {
            Connected::Done => connected(&session, &name).await,
            Connected::Full => no_room(&session),
            _ => go(NEW_LOGIN),
        };
    }
    connect(&session, asker, identity, &name).await
}

pub async fn remove_login(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    if !is_fresh(&session, &person).await? {
        return confirm_first(ACCOUNT);
    }
    let Some(proof) = session::fresh_proof(&session) else {
        return confirm_first(ACCOUNT);
    };

    let providers = resolve::<Providers>().await?;
    let asker = asker(&person, &request);
    match people::remove_login(asker, id, &providers.keys(), proof).await? {
        Removed::Done(provider) => {
            session::only_this_one(&session, asker.next_round()).await?;
            let name = providers.name(&provider);
            let contact = people::find(person.id).await?.map(|person| person.email);
            let moved = contact.filter(|contact| *contact != person.email);
            let moved = moved.map_or_else(String::new, |contact| {
                format!(" From now on we reach you at {contact}.")
            });
            say(
                &session,
                format!(
                    "{name} is disconnected. It no longer opens your account, and every other browser is signed out.{moved}"
                ),
            );
        }
        Removed::LastOne => warn(
            &session,
            "That’s your only login, so it can’t be disconnected. Connect another one first.",
        ),
        Removed::NotYet { provider, from } => {
            let name = providers.name(&provider);
            let from = from.strftime("%B %-d, %Y at %H:%M");
            warn(
                &session,
                format!(
                    "{name} can’t be disconnected yet, because none of your other logins has been connected for 7 days. That way, nobody who gets into your account can swap your logins and lock you out. You can disconnect it from {from} UTC. If someone else can use it, change your password at {name} now, and sign out its other devices there."
                ),
            );
        }
        Removed::NotTheirs | Removed::LastSecondStep => {
            warn(&session, "That login isn’t connected to your account.");
        }
    }
    go(ACCOUNT)
}

pub async fn sign_out(session: Session) -> laravel::Result<Response> {
    session::sign_out(&session)?;
    go(SIGN_IN_PAGE)
}

pub async fn sign_out_everywhere(session: Session, request: Request) -> laravel::Result<Response> {
    if let Some(person) = current(&session).await? {
        audit::record(by(&person, &request), Action::SignedOutEverywhere, None, None).await?;
    }
    session::sign_out_everywhere(&session).await?;
    go(SIGN_IN_PAGE)
}
