//! The staff pages (record 0003, Decisions 49 and 52). `http/middleware/staff.rs` hides them from everyone
//! else, so whoever gets here is staff and showed a passkey or a second step when they signed in.

use laravel::prelude::*;
use laravel::resolve;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use super::site_names::shown;
use super::visitor::{asker, by, confirm_first, current, go, is_fresh, page, say, warn};
use super::{fair_names, staff_organizations};
use crate::appeals::{ANSWER_WITHIN, Decides};
use crate::bans::{self, Ban, Blocked, Lifted, Rejected};
use crate::people::{self, Person};
use crate::session::now;
use crate::sign_in::Providers;
use crate::site_names::by_staff;
use crate::words::{LONGEST_REASON, Unusable, words};
use crate::{deleted, emails, organizations, second_step, staff};

pub const STAFF: &str = "/staff";
const SIGN_IN_PAGE: &str = "/sign-in";

pub(super) const NOT_ALLOWED: &str = "Nothing has changed.";

/// How many of a person's site names are shown.
const NEWEST_NAMES: u64 = 100;

pub(super) fn details_of(person: Uuid) -> String {
    format!("{STAFF}/people/{person}")
}

/// Appeals that wait for an answer, and a field to find a person.
pub async fn show(session: Session) -> laravel::Result<Response> {
    start(&session, &[]).await
}

/// `found` are people who share the address that was looked for.
async fn start(session: &Session, found: &[Uuid]) -> laravel::Result<Response> {
    let Some(me) = current(session).await? else {
        return go(SIGN_IN_PAGE);
    };
    #[derive(Serialize)]
    struct Appeal {
        person: Uuid,
        due: Timestamp,
        is_late: bool,
    }
    let appeals: Vec<_> = bans::waiting()
        .await?
        .into_iter()
        .map(|appeal| {
            let due = appeal.appealed_at + ANSWER_WITHIN;
            Appeal {
                person: appeal.person_id,
                due,
                is_late: due < now(),
            }
        })
        .collect();
    let names = fair_names::waiting(me.id).await?;
    let trouble = resolve::<deleted::Trouble>().await?.now();
    page(
        session,
        "staff",
        data! {
            appeals, found, names, organizations => staff_organizations::waiting(me.id).await?, trouble, name => me.name,
        },
    )
    .await
}

#[derive(Debug)]
#[laravel::input]
pub struct Find {
    who: Option<String>,
}

/// A `POST`, so that no address ends up in a log or in the browser's history.
pub async fn find(session: Session, request: Request) -> laravel::Result<Response> {
    let Some(me) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    let form: Find = request.parse()?;
    let found = staff::find(by(&me, &request), form.who.as_deref().unwrap_or_default()).await?;
    match found[..] {
        // An organization can be found by its ID too. Its page says who belongs to it, and that it was opened.
        [] => match form.who.as_deref().unwrap_or_default().trim().parse::<Uuid>() {
            Ok(id) if organizations::for_staff(id).await?.is_some() => go(&staff_organizations::page_of(id)),
            _ => {
                warn(&session, "No account has that ID or address.");
                go(STAFF)
            }
        },
        [person] => go(&details_of(person)),
        _ => start(&session, &found).await,
    }
}

pub async fn person(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    #[derive(Serialize)]
    struct Login {
        provider: String,
        email: Option<String>,
        connected_at: Timestamp,
    }
    /// A block, with what this member of staff can do about it.
    #[derive(Serialize)]
    struct Block {
        id: Uuid,
        reason: String,
        since: Timestamp,
        by_you: bool,
        appeal: Option<String>,
        appealed_at: Option<Timestamp>,
        due: Option<Timestamp>,
        answer: Option<String>,
        answered_at: Option<Timestamp>,
        lifted_at: Option<Timestamp>,
        lift_reason: Option<String>,
    }

    let Some(me) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    if me.id == id {
        warn(
            &session,
            "That’s your own account. Another member of staff must look at it.",
        );
        return go(STAFF);
    }
    let Some(who) = staff::open(by(&me, &request), id).await? else {
        warn(&session, "No account has that ID or address.");
        return go(STAFF);
    };
    let providers = resolve::<Providers>().await?;
    let logins: Vec<_> = people::logins(id)
        .await?
        .into_iter()
        .map(|login| Login {
            provider: providers.name(&login.provider),
            email: login.email,
            connected_at: login.connected_at,
        })
        .collect();
    let blocks = bans::all_of(id).await?;
    let now = blocks.iter().find(|ban| ban.lifted_at.is_none());
    let someone_else_decides = match now {
        Some(ban) => ban.banned_by == me.id && bans::who_decides(ban).await? == Decides::SomeoneElse,
        None => false,
    };
    let is_blocked = now.is_some();
    let blocks: Vec<_> = blocks
        .into_iter()
        .map(|ban| Block {
            id: ban.id,
            by_you: ban.banned_by == me.id,
            due: ban.answer_due(),
            reason: ban.reason,
            since: ban.banned_at,
            appeal: ban.appeal,
            appealed_at: ban.appealed_at,
            answer: ban.appeal_answer,
            answered_at: ban.appeal_decided_at,
            lifted_at: ban.lifted_at,
            lift_reason: ban.lift_reason,
        })
        .collect();
    let (names, names_count) = by_staff::of_person_for(me.id, id, NEWEST_NAMES).await?;
    let data = data! {
        unreachable => emails::addresses::unreachable_contact(id).await?,
        names => shown(names),
        names_count,
        fair => fair_names::about_person(me.id, id).await?,
        organizations => staff_organizations::of(me.id, id).await?,
        needs_own_reason => crate::fair_names::only_shares_an_address(id).await?,
        who, logins, blocks, is_blocked, someone_else_decides,
        has_strong_proof => second_step::has_strong_proof(id).await?,
        is_staff => staff::standing(id).await?.is_some(),
        fresh => is_fresh(&session, &me).await?,
        longest => LONGEST_REASON,
    };
    page(&session, "staff-person", data).await
}

#[derive(Debug)]
#[laravel::input]
pub struct Reason {
    reason: Option<String>,
}

/// Who asks, and the reason they wrote. Otherwise where to send them: every decision needs both a fresh check and a
/// reason.
pub(super) async fn decision(
    session: &Session,
    request: &Request,
    back: &str,
) -> laravel::Result<Result<(Person, String), Response>> {
    let Some(me) = current(session).await? else {
        return Ok(Err(go(SIGN_IN_PAGE)?));
    };
    if !is_fresh(session, &me).await? {
        return Ok(Err(confirm_first(back)?));
    }
    let form: Reason = request.parse()?;
    match words(form.reason.as_deref().unwrap_or_default(), LONGEST_REASON) {
        Ok(reason) => return Ok(Ok((me, reason))),
        Err(Unusable::Empty) => warn(session, "Please write a reason. Nothing has changed."),
        Err(Unusable::TooLong) => warn(
            session,
            format!("That’s too long. A reason can have at most {LONGEST_REASON} characters. Nothing has changed."),
        ),
    }
    Ok(Err(go(back)?))
}

#[derive(Debug)]
#[laravel::input]
pub(super) struct StandsAlone {
    /// They say that the reason doesn't rest on a shared IP address.
    #[serde(default)]
    pub stands_alone: bool,
}

pub(super) const NEEDS_OWN_REASON: &str = "All we have here is that accounts were made from the same IP address, and many people can share one. Your reason must stand without it. If it does, say so with the box. Nothing has changed.";

pub async fn block(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let back = details_of(id);
    let (me, reason) = match decision(&session, &request, &back).await? {
        Ok(decided) => decided,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let form: StandsAlone = request.parse()?;
    match bans::block(asker(&me, &request), id, &reason, form.stands_alone).await? {
        Blocked::Done => say(
            &session,
            "The account is blocked, and signed out everywhere. We send no email: write to the person yourself.",
        ),
        Blocked::Already => warn(&session, "The account was blocked already. Your reason wasn’t saved."),
        Blocked::IsStaff => warn(
            &session,
            "This person is on the list of staff. They must be taken off it on the server first. Nothing has changed.",
        ),
        Blocked::NeedsOwnReason => warn(&session, NEEDS_OWN_REASON),
        Blocked::Gone => {
            warn(&session, "That account is gone.");
            return go(STAFF);
        }
        Blocked::NotAllowed => {
            warn(&session, NOT_ALLOWED);
            return go(STAFF);
        }
    }
    go(&back)
}

/// The block that a decision is about, if it still goes on.
async fn block_with(id: Uuid, session: &Session) -> laravel::Result<Result<Ban, Response>> {
    if let Some(ban) = bans::find(id).await? {
        return Ok(Ok(ban));
    }
    warn(session, "That block is over already. Nothing has changed.");
    Ok(Err(go(STAFF)?))
}

pub async fn lift(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let ban = match block_with(id, &session).await? {
        Ok(ban) => ban,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let back = details_of(ban.person_id);
    let (me, reason) = match decision(&session, &request, &back).await? {
        Ok(decided) => decided,
        Err(elsewhere) => return Ok(elsewhere),
    };
    match bans::lift(asker(&me, &request), &ban, &reason).await? {
        Lifted::Done => say(
            &session,
            "The block is lifted, and the person can use the account again.",
        ),
        Lifted::Over => warn(&session, "That block is over already. Nothing has changed."),
        Lifted::NotAllowed => {
            warn(&session, NOT_ALLOWED);
            return go(STAFF);
        }
    }
    go(&back)
}

pub async fn reject(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let ban = match block_with(id, &session).await? {
        Ok(ban) => ban,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let back = details_of(ban.person_id);
    let (me, answer) = match decision(&session, &request, &back).await? {
        Ok(decided) => decided,
        Err(elsewhere) => return Ok(elsewhere),
    };
    match bans::reject(asker(&me, &request), &ban, &answer).await? {
        Rejected::Done => say(
            &session,
            "The appeal is answered, and the block stays. The person sees your answer when they sign in.",
        ),
        Rejected::NotByYou => warn(
            &session,
            "You blocked this account, so another member of staff must answer. Nothing has changed.",
        ),
        Rejected::Over => warn(&session, "No appeal waits for an answer here. Nothing has changed."),
        Rejected::NotAllowed => {
            warn(&session, NOT_ALLOWED);
            return go(STAFF);
        }
    }
    go(&back)
}
