//! What staff see of an organization, and what they decide about it (record 0003, Decision 52): that it can't reserve
//! names, the search for an owner when every owner is blocked, and its end if nobody wants to be one. Whoever gets here is
//! staff, as in `staff.rs`. Nobody sees or decides anything about an organization that they belong to.

use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use super::fair_names::{History, history};
use super::pages::not_found;
use super::site_names::shown;
use super::staff::{NEEDS_OWN_REASON, NOT_ALLOWED, STAFF, StandsAlone, decision};
use super::visitor::{asker, by, confirm_first, current, go, is_fresh, page, say, warn};
use crate::appeals::Decides;
use crate::fair_names::{account_only_shares_an_address, is_member};
use crate::organizations::ending::{self, End, Started};
use crate::organizations::ownership::{self, Asked};
use crate::organizations::stops::{self, Decided, Stop, Stopped};
use crate::organizations::{self, members};
use crate::people::Person;
use crate::roles::Role;
use crate::session::now;
use crate::site_names::by_staff;
use crate::words::LONGEST_REASON;
use crate::{audit, bans, emails};

const SIGN_IN_PAGE: &str = "/sign-in";

/// How many names the page shows.
const NEWEST_NAMES: u64 = 100;

const OWN: &str = "That’s an organization of your own. Another member of staff must look at it.";
const NOT_NEEDED: &str = "An owner can act for this organization, or nobody else belongs to it. Nothing has changed.";
const OVER: &str = "That was over already. Nothing has changed.";

pub fn page_of(id: Uuid) -> String {
    format!("{STAFF}/organizations/{id}")
}

/// An organization for a list, with a link.
#[derive(Debug, Serialize)]
pub struct Listed {
    id: Uuid,
    name: String,
    role: Option<&'static str>,
    /// Its members have until then to say whether they want to be its owner.
    asked_until: Option<Timestamp>,
    /// Nobody does, so staff can start its end.
    is_nobody_left: bool,
    end: Option<End>,
}

/// The organizations of a person, without those of the one who asks.
pub(super) async fn of(me: Uuid, person: Uuid) -> laravel::Result<Vec<Listed>> {
    let mut listed = Vec::new();
    for organization in organizations::of(person).await? {
        if !is_member(me, organization.id).await? {
            listed.push(Listed {
                id: organization.id,
                name: organization.name,
                role: organization.role.map(Role::as_str),
                asked_until: None,
                is_nobody_left: false,
                end: None,
            });
        }
    }
    Ok(listed)
}

/// What waits for staff, without what is about the one who asks.
#[derive(Debug, Serialize)]
pub struct Waiting {
    appeals: Vec<OpenAppeal>,
    without_owner: Vec<Listed>,
}

#[derive(Debug, Serialize)]
struct OpenAppeal {
    account: Uuid,
    due: Option<Timestamp>,
    is_late: bool,
}

pub(super) async fn waiting(me: Uuid) -> laravel::Result<Waiting> {
    let appeals = stops::waiting(me).await?;
    let mut without_owner = Vec::new();
    for one in ownership::without_owner(me).await? {
        let standing = ownership::standing(one.id).await?.unwrap_or_default();
        let progress = standing.progress.as_ref();
        without_owner.push(Listed {
            asked_until: progress.map(|progress| progress.search.until),
            is_nobody_left: progress.is_some_and(|progress| progress.is_nobody_left),
            end: standing.end,
            id: one.id,
            name: one.name,
            role: None,
        });
    }
    Ok(Waiting {
        appeals: appeals
            .iter()
            .map(|stop| OpenAppeal {
                account: stop.account_id,
                due: stop.answer_due(),
                is_late: stop.answer_due().is_some_and(|due| due < now()),
            })
            .collect(),
        without_owner,
    })
}

pub async fn show(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    #[derive(Serialize)]
    struct Member {
        id: Uuid,
        name: String,
        email: String,
        role: String,
        is_blocked: bool,
        /// They are asked, and haven't answered.
        is_asked: bool,
        said_no: bool,
    }
    /// A stop, with what this member of staff can do about it.
    #[derive(Serialize)]
    struct Stopped {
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
        someone_else_decides: bool,
    }

    let Some(me) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    if is_member(me.id, id).await? {
        warn(&session, OWN);
        return go(STAFF);
    }
    let Some(organization) = organizations::for_staff(id).await? else {
        return not_found().await;
    };
    audit::record(by(&me, &request), audit::Action::OrganizationOpened, Some(id), None).await?;
    let standing = ownership::standing(id).await?;
    let without_owner = standing.is_some();
    let standing = standing.unwrap_or_default();
    let progress = standing.progress.as_ref();
    let mut people = Vec::new();
    for member in members::list(id).await? {
        people.push(Member {
            is_blocked: bans::is_blocked(member.person_id).await?,
            is_asked: progress.is_some_and(|progress| progress.waits_for.contains(&member.person_id)),
            said_no: progress.is_some_and(|progress| progress.said_no.contains(&member.person_id)),
            id: member.person_id,
            name: member.name,
            email: member.email,
            role: member.role,
        });
    }
    let mut all = Vec::new();
    for stop in stops::of(id).await? {
        let by_you = stop.stopped_by == me.id;
        all.push(Stopped {
            id: stop.id,
            someone_else_decides: by_you && stops::who_decides(&stop).await? == Decides::SomeoneElse,
            due: stop.answer_due().filter(|_| stop.lifted_at.is_none()),
            reason: stop.reason,
            since: stop.stopped_at,
            by_you,
            appeal: stop.appeal,
            appealed_at: stop.appealed_at,
            answer: stop.appeal_answer,
            answered_at: stop.appeal_decided_at,
            lifted_at: stop.lifted_at,
            lift_reason: stop.lift_reason,
        });
    }
    let past: History = history(&[id], None).await?;
    let data = data! {
        id, name => organization.name, created_at => organization.created_at,
        needs_two_factor => organization.two_factor_since.is_some(),
        is_stopped => all.iter().any(|stop| stop.lifted_at.is_none()), stops => all,
        without_owner, end => standing.end, is_held => standing.is_held, has_asked => progress.is_some(),
        asks_admins => progress.is_some_and(|progress| progress.search.asks_admins),
        asked_until => progress.map(|progress| progress.search.until),
        waits_for => progress.map(|progress| progress.waits_for.len()),
        is_nobody_left => progress.is_some_and(|progress| progress.is_nobody_left),
        emails_arrive => emails::arrive().await?,
        names => shown(by_staff::newest_of(id, NEWEST_NAMES).await?), names_count => by_staff::count(id).await?,
        needs_own_reason => account_only_shares_an_address(id).await?,
        past, people, fresh => is_fresh(&session, &me).await?, longest => LONGEST_REASON,
    };
    page(&session, "staff-organization", data).await
}

pub async fn stop(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let back = page_of(id);
    let (me, reason) = match decision(&session, &request, &back).await? {
        Ok(decided) => decided,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let form: StandsAlone = request.parse()?;
    match stops::stop(asker(&me, &request), id, &reason, form.stands_alone).await? {
        Stopped::Done => say(
            &session,
            "The organization can’t reserve more names. We send no email: write to its owners yourself.",
        ),
        Stopped::Already => warn(&session, "It was stopped already. Your reason wasn’t saved."),
        Stopped::NeedsOwnReason => warn(&session, NEEDS_OWN_REASON),
        Stopped::Gone => {
            warn(&session, "That organization is gone.");
            return go(STAFF);
        }
        Stopped::NotAllowed => {
            warn(&session, NOT_ALLOWED);
            return go(STAFF);
        }
    }
    go(&back)
}

/// The stop that a decision is about, if it still goes on.
async fn stop_with(id: Uuid, session: &Session) -> laravel::Result<Result<Stop, Response>> {
    if let Some(stop) = stops::find(id).await? {
        return Ok(Ok(stop));
    }
    warn(session, OVER);
    Ok(Err(go(STAFF)?))
}

pub async fn lift(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let stop = match stop_with(id, &session).await? {
        Ok(stop) => stop,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let back = page_of(stop.account_id);
    let (me, reason) = match decision(&session, &request, &back).await? {
        Ok(decided) => decided,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let decided = stops::lift(asker(&me, &request), &stop, &reason).await?;
    after(&session, &back, decided, "The organization can reserve names again.")
}

pub async fn reject(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let stop = match stop_with(id, &session).await? {
        Ok(stop) => stop,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let back = page_of(stop.account_id);
    let (me, answer) = match decision(&session, &request, &back).await? {
        Ok(decided) => decided,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let decided = stops::reject(asker(&me, &request), &stop, &answer).await?;
    after(
        &session,
        &back,
        decided,
        "The appeal is answered, and the organization still can’t reserve names. Its owners see your answer.",
    )
}

fn after(session: &Session, back: &str, decided: Decided, done: &str) -> laravel::Result<Response> {
    match decided {
        Decided::Done => say(session, done),
        Decided::NotByYou => warn(
            session,
            "You stopped this organization, so another member of staff must answer. Nothing has changed.",
        ),
        Decided::Over => warn(session, OVER),
        Decided::NotAllowed => {
            warn(session, NOT_ALLOWED);
            return go(STAFF);
        }
    }
    go(back)
}

/// Who decides about the search for an owner, after a fresh check. Otherwise what they get instead.
async fn searcher(session: &Session, back: &str) -> laravel::Result<Result<Person, Response>> {
    let Some(me) = current(session).await? else {
        return Ok(Err(go(SIGN_IN_PAGE)?));
    };
    Ok(match is_fresh(session, &me).await? {
        true => Ok(me),
        false => Err(confirm_first(back)?),
    })
}

/// Pages promise an email only if it arrives.
async fn with_or_without_email(done: &str) -> laravel::Result<String> {
    Ok(match emails::arrive().await? {
        true => format!("{done} We email them too."),
        false => format!("{done} We send no email, so write to them yourself."),
    })
}

#[laravel::input]
struct Looked {
    /// They say that they looked for an appeal by email from the blocked owners.
    #[serde(default)]
    has_looked: bool,
}

const MUST_LOOK: &str = "A blocked owner can also appeal by email, and we can’t see that here. Look for such an appeal first, and say so with the box. Nothing has changed.";

/// Ask the members who wants to be the owner.
pub async fn ask(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let back = page_of(id);
    let me = match searcher(&session, &back).await? {
        Ok(me) => me,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let Looked { has_looked } = request.parse()?;
    match ownership::ask(asker(&me, &request), id, has_looked).await? {
        Asked::Done => say(
            &session,
            with_or_without_email("We’ve begun to ask. Those who are asked see it on the account page.").await?,
        ),
        Asked::Already => warn(&session, "The members have been asked already. Nothing has changed."),
        Asked::NotNeeded => warn(&session, NOT_NEEDED),
        Asked::MustLook => warn(&session, MUST_LOOK),
        Asked::NotAllowed => {
            warn(&session, NOT_ALLOWED);
            return go(STAFF);
        }
    }
    go(&back)
}

/// Nobody wants to be the owner, so the members are told that it will be deleted.
pub async fn start_end(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let back = page_of(id);
    let me = match searcher(&session, &back).await? {
        Ok(me) => me,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let Looked { has_looked } = request.parse()?;
    match ending::start(asker(&me, &request), id, has_looked).await? {
        Started::Done => say(
            &session,
            with_or_without_email("It will be deleted in 30 days. Everyone in it sees that on the account page.")
                .await?,
        ),
        Started::Already => warn(
            &session,
            "Its 30 days had started already. The day is the same as before.",
        ),
        Started::NotNeeded => warn(&session, NOT_NEEDED),
        Started::MustLook => warn(&session, MUST_LOOK),
        Started::SomeoneIsLeft => warn(
            &session,
            "The members haven’t been asked, or some of them still have time to answer. Nothing has changed.",
        ),
        Started::AppealWaits => warn(
            &session,
            "An owner has appealed against the block, and waits for our answer. The appeal must be answered first. Nothing has changed.",
        ),
        Started::NotAllowed => {
            warn(&session, NOT_ALLOWED);
            return go(STAFF);
        }
    }
    go(&back)
}

/// Stop asking, and let the organization stay.
pub async fn stop_asking(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let back = page_of(id);
    let me = match searcher(&session, &back).await? {
        Ok(me) => me,
        Err(elsewhere) => return Ok(elsewhere),
    };
    match ownership::stop(asker(&me, &request), id).await? {
        Some(true) => say(
            &session,
            "The organization stays, and nobody is asked any more. It still has no owner who can act.",
        ),
        Some(false) => warn(&session, OVER),
        None => {
            warn(&session, NOT_ALLOWED);
            return go(STAFF);
        }
    }
    go(&back)
}
