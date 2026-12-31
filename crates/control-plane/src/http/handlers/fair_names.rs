//! The staff pages about site names: the review list, warnings and what comes of them, and complaints (record 0003,
//! Decisions 27 and 50 to 52). Whoever gets here is staff, as in `staff.rs`. Nobody sees or decides anything about an
//! account that they belong to.

use std::collections::HashMap;

use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use super::pages::not_found;
use super::staff::{NEEDS_OWN_REASON, NOT_ALLOWED, STAFF, StandsAlone, decision};
use super::visitor::{asker, by, confirm_first, current, go, is_fresh, page, say, warn};
use crate::appeals::Decides;
use crate::fair_names::cases::{
    self, Case, CaseName, Decided, Decision, Email, MOST_NAMES, Noted, Outcome, Rejected, Undone, Warned, Which,
};
use crate::fair_names::complaints::{self, Added, Complaint, LONGEST_WHO};
use crate::fair_names::reviews::{self, Review};
use crate::fair_names::signs::{self, Kind};
use crate::fair_names::{is_member, members, owned_by};
use crate::people::Person;
use crate::session::now;
use crate::site_names::by_staff;
use crate::words::{LONGEST_APPEAL, LONGEST_REASON, Unusable, words};
use crate::{hosting, organizations};

const SIGN_IN_PAGE: &str = "/sign-in";

/// How many of an account's names the page about a review shows.
const NEWEST_NAMES: u64 = 100;

const OWN: &str = "That’s about an account of your own. Another member of staff must look at it.";
const FASTER: &str = "Someone was a moment faster, or the account is gone. Nothing has changed.";

fn review_page(id: Uuid) -> String {
    format!("{STAFF}/reviews/{id}")
}

fn case_page(id: Uuid) -> String {
    format!("{STAFF}/cases/{id}")
}

fn complaint_page(id: Uuid) -> String {
    format!("{STAFF}/complaints/{id}")
}

// What waits, for the first staff page.

/// A sign with its figures. The page has the words.
#[derive(Debug, Serialize)]
struct Sign {
    kind: &'static str,
    names: i64,
    accounts: Option<i64>,
    times: Option<i64>,
    at: Timestamp,
}

async fn signs_of(review: Uuid) -> laravel::Result<Vec<Sign>> {
    let seen = reviews::signs_of(review).await?;
    Ok(seen
        .into_iter()
        .map(|seen| Sign {
            kind: seen.sign.kind.as_str(),
            names: seen.sign.names,
            accounts: seen.sign.accounts,
            times: seen.sign.times,
            at: seen.at,
        })
        .collect())
}

#[derive(Debug, Serialize)]
pub struct Waiting {
    reviews: Vec<OpenReview>,
    reviews_count: u64,
    complaints: Vec<OpenComplaint>,
    complaints_count: u64,
    warnings: Vec<OpenCase>,
    warnings_count: u64,
    appeals: Vec<OpenAppeal>,
}

#[derive(Debug, Serialize)]
struct OpenReview {
    id: Uuid,
    account: Uuid,
    listed_at: Timestamp,
    signs: Vec<Sign>,
}

#[derive(Debug, Serialize)]
struct OpenComplaint {
    id: Uuid,
    name: String,
    added_at: Timestamp,
}

#[derive(Debug, Serialize)]
struct OpenCase {
    id: Uuid,
    account: Uuid,
    last_day: Option<Timestamp>,
    /// Nobody has said yet how the email went.
    needs_email: bool,
    can_decide: bool,
    is_answered: bool,
}

#[derive(Debug, Serialize)]
struct OpenAppeal {
    id: Uuid,
    account: Uuid,
    due: Option<Timestamp>,
    is_late: bool,
    /// Released names that nobody can have before the answer.
    waits: bool,
}

/// What waits for staff, without what is about the one who asks.
pub(super) async fn waiting(me: Uuid) -> laravel::Result<Waiting> {
    let (open, reviews_count) = reviews::waiting(me).await?;
    let mut reviews = Vec::new();
    for review in open {
        reviews.push(OpenReview {
            id: review.id,
            account: review.account_id,
            listed_at: review.listed_at,
            signs: signs_of(review.id).await?,
        });
    }
    let (open, complaints_count) = complaints::waiting(me).await?;
    let complaints = open
        .into_iter()
        .map(|complaint| OpenComplaint {
            id: complaint.id,
            name: complaint.name,
            added_at: complaint.added_at,
        })
        .collect();
    let (open, warnings_count) = cases::waiting(me).await?;
    let warnings = open
        .into_iter()
        .map(|case| OpenCase {
            id: case.id,
            account: case.account_id,
            last_day: case.last_day(),
            needs_email: needs_email(&case),
            can_decide: case.had_time(),
            is_answered: case.answered_at.is_some(),
        })
        .collect();
    let mut appeals = Vec::new();
    for case in cases::waiting_appeals(me).await? {
        let due = case.answer_due();
        appeals.push(OpenAppeal {
            id: case.id,
            account: case.account_id,
            due,
            is_late: due.is_some_and(|due| due < now()),
            waits: by_staff::released_in(case.account_id, case.id)
                .await?
                .is_some_and(|released| released.waits),
        });
    }
    Ok(Waiting {
        reviews,
        reviews_count,
        complaints,
        complaints_count,
        warnings,
        warnings_count,
        appeals,
    })
}

const fn needs_email(case: &Case) -> bool {
    case.email_sent_at.is_none() && case.email_failed_at.is_none()
}

/// Everything that we still keep about the names of some accounts, for the pages about a person, a review and a case.
#[derive(Debug, Serialize)]
pub struct History {
    reviews: Vec<PastReview>,
    cases: Vec<PastCase>,
    complaints: Vec<PastComplaint>,
}

#[derive(Debug, Serialize)]
struct PastReview {
    id: Uuid,
    listed_at: Timestamp,
    closed_at: Option<Timestamp>,
    reason: Option<String>,
}

#[derive(Debug, Serialize)]
struct PastCase {
    id: Uuid,
    warned_at: Option<Timestamp>,
    decided_at: Option<Timestamp>,
    reason: Option<String>,
    decision_reason: Option<String>,
    released: usize,
    frozen: usize,
    kept: usize,
}

#[derive(Debug, Serialize)]
struct PastComplaint {
    id: Uuid,
    name: String,
    added_at: Timestamp,
    outcome: Option<String>,
}

/// `without` is the review, case or complaint that the page is about.
pub(super) async fn history(accounts: &[Uuid], without: Option<Uuid>) -> laravel::Result<History> {
    let mut history = History {
        reviews: Vec::new(),
        cases: Vec::new(),
        complaints: Vec::new(),
    };
    let is_other = |id: Uuid| without != Some(id);
    for account in accounts {
        let reviews = reviews::of(*account).await?;
        history.reviews.extend(
            reviews
                .into_iter()
                .filter(|review| is_other(review.id))
                .map(|review| PastReview {
                    id: review.id,
                    listed_at: review.listed_at,
                    closed_at: review.closed_at,
                    reason: review.reason,
                }),
        );
        for case in cases::of(*account).await? {
            if !is_other(case.id) {
                continue;
            }
            let names = cases::names_of(case.id).await?;
            let how_many = |outcome| {
                let stands = |name: &&CaseName| name.is(outcome) && name.undone_at.is_none();
                names.iter().filter(stands).count()
            };
            history.cases.push(PastCase {
                id: case.id,
                warned_at: case.warned_at,
                decided_at: case.decided_at,
                reason: case.reason,
                decision_reason: case.decision_reason,
                released: how_many(Outcome::Released),
                frozen: how_many(Outcome::Frozen),
                kept: how_many(Outcome::Kept),
            });
        }
        let complaints = complaints::of(*account).await?;
        history.complaints.extend(
            complaints
                .into_iter()
                .filter(|complaint| is_other(complaint.id))
                .map(|complaint| PastComplaint {
                    id: complaint.id,
                    name: complaint.name,
                    added_at: complaint.added_at,
                    outcome: complaint.outcome,
                }),
        );
    }
    Ok(history)
}

/// The same for every account that a person owns, without those that the one who asks belongs to.
pub(super) async fn about_person(me: Uuid, person: Uuid) -> laravel::Result<History> {
    let mut accounts = Vec::new();
    for account in owned_by(person).await? {
        if !is_member(me, account).await? {
            accounts.push(account);
        }
    }
    history(&accounts, None).await
}

/// The people of an account, for a link and for the email that staff write by hand.
#[derive(Debug, Serialize)]
struct Member {
    id: Uuid,
    name: String,
    email: String,
    /// Nothing in a personal account, which has only one.
    role: Option<String>,
}

async fn people_of(account: Uuid) -> laravel::Result<Vec<Member>> {
    let is_organization = organization(account).await?.is_some();
    let members = organizations::members::list(account).await?;
    Ok(members
        .into_iter()
        .map(|member| Member {
            id: member.person_id,
            name: member.name,
            email: member.email,
            role: is_organization.then_some(member.role),
        })
        .collect())
}

/// The name of an account, if it's an organization's.
async fn organization(account: Uuid) -> laravel::Result<Option<String>> {
    let details = organizations::for_staff(account).await?;
    Ok(details.map(|details| details.name))
}

/// Who asks, if they may see something about this account. Otherwise where to send them.
async fn not_own(session: &Session, account: Option<Uuid>) -> laravel::Result<Result<Person, Response>> {
    let Some(me) = current(session).await? else {
        return Ok(Err(go(SIGN_IN_PAGE)?));
    };
    if let Some(account) = account
        && is_member(me.id, account).await?
    {
        warn(session, OWN);
        return Ok(Err(go(STAFF)?));
    }
    Ok(Ok(me))
}

fn back_to_the_start(session: &Session) -> laravel::Result<Response> {
    warn(session, NOT_ALLOWED);
    go(STAFF)
}

// Reviews.

pub async fn review(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    #[derive(Serialize)]
    struct Connected {
        account: Uuid,
        made_at: Timestamp,
        names: i64,
        people: Vec<Uuid>,
    }

    let Some(review) = reviews::find(id).await? else {
        return not_found().await;
    };
    let account = review.account_id;
    let me = match not_own(&session, Some(account)).await? {
        Ok(me) => me,
        Err(elsewhere) => return Ok(elsewhere),
    };
    reviews::opened(by(&me, &request), &review).await?;
    let warning = cases::open_of(account).await?;
    let signs = signs_of(id).await?;
    let shares_address = signs.iter().any(|sign| sign.kind == Kind::Connected.as_str());
    let mut connected = Vec::new();
    if shares_address {
        for made in signs::connected_to(account).await? {
            let people = members(made.id).await?;
            if !people.contains(&me.id) {
                connected.push(Connected {
                    account: made.id,
                    made_at: made.made_at,
                    names: made.names,
                    people,
                });
            }
        }
    }
    let data = data! {
        id, account,
        listed_at => review.listed_at,
        closed_at => review.closed_at,
        reason => review.reason,
        case => warning.as_ref().map(|case| case.id),
        // One about a complaint has nothing to do with the review.
        closes_with_it => warning.as_ref().is_some_and(|case| case.review_id == Some(id)),
        people => people_of(account).await?,
        organization => organization(account).await?,
        names => names_shown(account, NEWEST_NAMES).await?,
        names_count => by_staff::count(account).await?,
        names_of_the_owner => signs::count(account).await?,
        past => history(&[account], Some(id)).await?,
        fresh => is_fresh(&session, &me).await?,
        longest => LONGEST_REASON,
        signs, shares_address, connected,
    };
    page(&session, "staff-review", data).await
}

#[derive(Debug, Serialize)]
struct NameShown {
    id: Uuid,
    name: String,
    reserved_at: Timestamp,
    is_frozen: bool,
}

/// The newest names of an account.
async fn names_shown(account: Uuid, most: u64) -> laravel::Result<Vec<NameShown>> {
    let names = by_staff::held(account, most).await?;
    Ok(names
        .into_iter()
        .map(|name| NameShown {
            id: name.id,
            name: name.name,
            reserved_at: name.reserved_at,
            is_frozen: name.frozen_in.is_some(),
        })
        .collect())
}

/// What the page about a review had when it was opened.
#[derive(Debug)]
#[laravel::input]
pub struct Saw {
    #[serde(default)]
    signs: Vec<String>,
    #[serde(default)]
    names: u64,
}

pub async fn fine(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let Some(review) = reviews::find(id).await? else {
        return not_found().await;
    };
    let (me, reason) = match decision(&session, &request, &review_page(id)).await? {
        Ok(decided) => decided,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let form: Saw = request.parse()?;
    let saw = reviews::Saw {
        kinds: form.signs.iter().filter_map(|kind| Kind::from_stored(kind)).collect(),
        names: form.names,
    };
    match reviews::fine(asker(&me, &request), &review, &saw, &reason).await? {
        reviews::Closed::Done => say(&session, "The account is off the list."),
        reviews::Closed::NewSign => {
            warn(
                &session,
                "We saw something new since you opened this page. Read it first. Nothing has changed.",
            );
            return go(&review_page(id));
        }
        reviews::Closed::Over => {
            warn(&session, FASTER);
            return go(&review_page(id));
        }
        reviews::Closed::NotAllowed => return back_to_the_start(&session),
    }
    go(STAFF)
}

/// The form for a warning.
pub async fn about_warning(Params(id): Params<Uuid>, session: Session) -> laravel::Result<Response> {
    let Some(review) = reviews::find(id).await? else {
        return not_found().await;
    };
    let account = review.account_id;
    let me = match not_own(&session, Some(account)).await? {
        Ok(me) => me,
        Err(elsewhere) => return Ok(elsewhere),
    };
    if !is_fresh(&session, &me).await? {
        return confirm_first(&format!("{}/warn", review_page(id)));
    }
    if !is_open(&review).await? {
        // That page says how it is.
        return go(&review_page(id));
    }
    let names = names_shown(account, MOST_NAMES).await?;
    let names_count = by_staff::count(account).await?;
    let data = data! {
        id, names_count,
        // Only if they all fit in one warning.
        newest => names.first().filter(|_| names_count <= MOST_NAMES).map(|name| name.id),
        names,
        needs_own_reason => cases::rests_on_an_address(account, id).await?,
        most => MOST_NAMES,
        longest => LONGEST_REASON,
    };
    page(&session, "staff-warn", data).await
}

async fn is_open(review: &Review) -> laravel::Result<bool> {
    Ok(review.closed_at.is_none() && cases::open_of(review.account_id).await?.is_none())
}

#[derive(Debug)]
#[laravel::input]
pub struct Chosen {
    #[serde(default)]
    names: Vec<Uuid>,
    /// Every name, up to this one.
    all: Option<Uuid>,
}

pub async fn warn_owner(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let Some(review) = reviews::find(id).await? else {
        return not_found().await;
    };
    let back = format!("{}/warn", review_page(id));
    let (me, reason) = match decision(&session, &request, &back).await? {
        Ok(decided) => decided,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let form: Chosen = request.parse()?;
    let StandsAlone { stands_alone } = request.parse()?;
    let which = form.all.map_or(Which::These(form.names), Which::AllUpTo);
    match cases::warn(asker(&me, &request), &review, &which, &reason, stands_alone).await? {
        Warned::Done(case) => {
            say(
                &session,
                "The owner sees the warning on every page. Now write the email, and say here how it went.",
            );
            return go(&case_page(case));
        }
        Warned::NoNames => warn(
            &session,
            "Choose at least one name that the account still has. Nothing has changed.",
        ),
        Warned::TooManyNames => warn(
            &session,
            format!("A warning can have at most {MOST_NAMES} names. Nothing has changed."),
        ),
        Warned::NeedsOwnReason => warn(&session, NEEDS_OWN_REASON),
        Warned::Over => {
            warn(&session, FASTER);
            return go(&review_page(id));
        }
        Warned::NotAllowed => return back_to_the_start(&session),
    }
    go(&back)
}

// Warnings and decisions.

pub async fn case(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let Some(case) = cases::find(id).await? else {
        return not_found().await;
    };
    let account = case.account_id;
    let me = match not_own(&session, Some(account)).await? {
        Ok(me) => me,
        Err(elsewhere) => return Ok(elsewhere),
    };
    cases::opened(by(&me, &request), &case).await?;
    let names = cases::names_of(id).await?;
    let released = by_staff::released_in(account, id).await?;
    let taken: Vec<_> = names
        .iter()
        .filter(|name| name.is_taken() && (name.is(Outcome::Frozen) || released.is_some()))
        .collect();
    let by_you = case.decided_by == Some(me.id);
    let due = case.answer_due();
    // Names that the owner has released or that are gone since the warning.
    let still = by_staff::held_among(account, &names.iter().map(|name| name.site_name_id).collect::<Vec<_>>()).await?;
    let still: Vec<_> = still.into_iter().map(|name| name.id).collect();
    let data = data! {
        id, account, taken, by_you, due, still,
        free_from => released.map(|released| released.free_from),
        waits => released.is_some_and(|released| released.waits),
        is_free => released.is_none() && names.iter().any(|name| name.is(Outcome::Released) && name.is_taken()),
        review => case.review_id,
        signs => match case.review_id {
            Some(review) => signs_of(review).await?,
            None => Vec::new(),
        },
        complaint => case.complaint_id,
        reason => case.reason,
        warned_at => case.warned_at,
        email_sent_at => case.email_sent_at,
        email_failed_at => case.email_failed_at,
        needs_email => needs_email(&case),
        seen_at => case.seen_at,
        last_day => case.last_day(),
        had_time => case.had_time(),
        answer => case.answer,
        answered_at => case.answered_at,
        decision_reason => case.decision_reason,
        decided_at => case.decided_at,
        appeal => case.appeal,
        appealed_at => case.appealed_at,
        appeal_answer => case.appeal_answer,
        appeal_decided_at => case.appeal_decided_at,
        someone_else_decides => due.is_some() && by_you && cases::who_decides(&case).await? == Decides::SomeoneElse,
        needs_own_reason => case.decided_at.is_none() && cases::needs_own_reason(&case).await?,
        people => people_of(account).await?,
        organization => organization(account).await?,
        past => history(&[account], Some(id)).await?,
        fresh => is_fresh(&session, &me).await?,
        longest => LONGEST_REASON,
        names,
    };
    page(&session, "staff-case", data).await
}

#[derive(Debug)]
#[laravel::input]
pub struct HowItWent {
    email: Option<String>,
}

/// It starts the 14 days, or stops them, so it takes a fresh check.
pub async fn email(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let Some(me) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    if !is_fresh(&session, &me).await? {
        return confirm_first(&case_page(id));
    }
    let Some(case) = cases::find(id).await? else {
        return not_found().await;
    };
    let form: HowItWent = request.parse()?;
    let how = match form.email.as_deref() {
        Some("sent") => Email::Sent,
        Some("failed") => Email::Failed,
        _ => {
            warn(&session, "Please say how it went. Nothing has changed.");
            return go(&case_page(id));
        }
    };
    match cases::note_email(asker(&me, &request), &case, how).await? {
        Noted::Done if how == Email::Sent => say(&session, "Noted. The email was sent."),
        Noted::Done => say(
            &session,
            "Noted. The 14 days start when the owner sees the notice on their pages.",
        ),
        Noted::Already => warn(&session, "That was noted already. Nothing has changed."),
        Noted::Over => warn(&session, FASTER),
        Noted::NotAllowed => return back_to_the_start(&session),
    }
    go(&case_page(id))
}

#[derive(Debug)]
#[laravel::input]
pub struct Decisions {
    /// For the ID of each name: `keep` or `release`.
    #[serde(default)]
    outcome: HashMap<String, String>,
    /// The page had an answer from the owner.
    #[serde(default)]
    saw_answer: bool,
}

pub async fn decide(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let form: Decisions = request.parse()?;
    let which = |wanted: &str| {
        let ids = form.outcome.iter().filter(|(_, outcome)| *outcome == wanted);
        ids.filter_map(|(id, _)| id.parse().ok()).collect::<Vec<Uuid>>()
    };
    let each = Decision::Each {
        release: which("release"),
        keep: which("keep"),
    };
    decide_so(id, &session, &request, &each, form.saw_answer).await
}

/// End a warning, also before the 14 days are over.
pub async fn keep_all(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    // Whatever the owner wrote, they get no less than they asked for.
    decide_so(id, &session, &request, &Decision::KeepAll, true).await
}

async fn decide_so(
    id: Uuid,
    session: &Session,
    request: &Request,
    what: &Decision,
    saw_answer: bool,
) -> laravel::Result<Response> {
    let Some(case) = cases::find(id).await? else {
        return not_found().await;
    };
    let back = case_page(id);
    let (me, reason) = match decision(session, request, &back).await? {
        Ok(decided) => decided,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let StandsAlone { stands_alone } = request.parse()?;
    let staff = asker(&me, request);
    match cases::decide(staff, &case, what, saw_answer, &reason, stands_alone).await? {
        Decided::Done(0) => say(session, "Decided. No name was released, and the warning is over."),
        Decided::Done(released) => say(
            session,
            format!(
                "Decided. {released} {} released. You can undo that for 7 days.",
                if released == 1 { "name is" } else { "names are" }
            ),
        ),
        Decided::NotYet => warn(
            session,
            "The owner still has time to answer, so no name can be released. Nothing has changed.",
        ),
        Decided::NewAnswer => warn(
            session,
            "The owner has answered since you opened this page. Read it first. Nothing has changed.",
        ),
        Decided::NotEach => warn(session, "Decide about every name. Nothing has changed."),
        Decided::NeedsOwnReason => warn(session, NEEDS_OWN_REASON),
        Decided::Over => {
            // The case goes with its account.
            warn(session, FASTER);
            return go(if cases::find(id).await?.is_some() { &back } else { STAFF });
        }
        Decided::NotAllowed => return back_to_the_start(session),
    }
    go(&back)
}

#[derive(Debug)]
#[laravel::input]
pub struct Only {
    /// The ID of a name, or `all`.
    name: Option<String>,
}

pub async fn undo(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let Some(case) = cases::find(id).await? else {
        return not_found().await;
    };
    let back = case_page(id);
    let (me, reason) = match decision(&session, &request, &back).await? {
        Ok(decided) => decided,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let form: Only = request.parse()?;
    let only = match form.name.as_deref() {
        Some("all") => None,
        Some(name) if let Ok(name) = name.parse() => Some(name),
        _ => {
            warn(&session, "Choose a name, or all of them. Nothing has changed.");
            return go(&back);
        }
    };
    match cases::undo(asker(&me, &request), &case, only, &reason).await? {
        Undone::Done { back: _, free: 0 } => say(&session, "Undone. The owner sees why."),
        Undone::Done { back: some, free } => warn(
            &session,
            format!("{some} came back. {free} couldn’t, because the 7 days are over. The owner sees why."),
        ),
        Undone::Over => warn(&session, "There’s nothing to undo any more. Nothing has changed."),
        Undone::NotAllowed => return back_to_the_start(&session),
    }
    go(&back)
}

pub async fn reject(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let Some(case) = cases::find(id).await? else {
        return not_found().await;
    };
    let back = case_page(id);
    let (me, answer) = match decision(&session, &request, &back).await? {
        Ok(decided) => decided,
        Err(elsewhere) => return Ok(elsewhere),
    };
    match cases::reject(asker(&me, &request), &case, &answer).await? {
        Rejected::Done => say(
            &session,
            "The appeal is answered, and the decision stays. The owner sees your answer.",
        ),
        Rejected::NotByYou => warn(
            &session,
            "You made this decision, so another member of staff must answer. Nothing has changed.",
        ),
        Rejected::Over => warn(&session, "No appeal waits for an answer here. Nothing has changed."),
        Rejected::NotAllowed => return back_to_the_start(&session),
    }
    go(&back)
}

// Complaints.

/// The list of sites leads here with a name.
#[derive(Debug)]
#[laravel::query]
pub struct AboutName {
    name: Option<String>,
}

pub async fn new_complaint(session: Session, Query(AboutName { name }): Query<AboutName>) -> laravel::Result<Response> {
    let typed = NewComplaint {
        name,
        ..NewComplaint::default()
    };
    write_down(&session, &typed).await
}

#[derive(Debug, Default, Serialize)]
#[laravel::input]
pub struct NewComplaint {
    name: Option<String>,
    who: Option<String>,
    text: Option<String>,
}

async fn write_down(session: &Session, typed: &NewComplaint) -> laravel::Result<Response> {
    let data = data! { typed, longest_who => LONGEST_WHO, longest => LONGEST_APPEAL };
    page(session, "staff-new-complaint", data).await
}

/// It gives and takes nothing, so being signed in is enough.
pub async fn add_complaint(session: Session, request: Request) -> laravel::Result<Response> {
    let Some(me) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    let form: NewComplaint = request.parse()?;
    let who = words(form.who.as_deref().unwrap_or_default(), LONGEST_WHO);
    let text = words(form.text.as_deref().unwrap_or_default(), LONGEST_APPEAL);
    let (who, text) = match (who, text) {
        (Ok(who), Ok(text)) => (who, text),
        (Err(Unusable::Empty), _) | (_, Err(Unusable::Empty)) => {
            warn(&session, "Please say who complained, and why. Nothing was saved.");
            return write_down(&session, &form).await;
        }
        _ => {
            warn(&session, "One of the texts is too long. Nothing was saved.");
            return write_down(&session, &form).await;
        }
    };
    let name = form.name.as_deref().unwrap_or_default();
    match complaints::add(asker(&me, &request), name, &who, &text).await? {
        Added::Done(id) => {
            say(&session, "The complaint is saved.");
            go(&complaint_page(id))
        }
        Added::NobodyHasIt => {
            warn(&session, "No account has that name now. Nothing was saved.");
            write_down(&session, &form).await
        }
        Added::NotAllowed => {
            warn(&session, OWN);
            go(STAFF)
        }
    }
}

pub async fn complaint(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let Some(complaint) = complaints::find(id).await? else {
        return not_found().await;
    };
    let me = match not_own(&session, complaint.account_id).await? {
        Ok(me) => me,
        Err(elsewhere) => return Ok(elsewhere),
    };
    complaints::opened(by(&me, &request), &complaint).await?;
    let state = state_of(&complaint).await?;
    let accounts: Vec<_> = complaint.account_id.into_iter().collect();
    let people = match complaint.account_id {
        Some(account) => people_of(account).await?,
        None => Vec::new(),
    };
    let organization = match complaint.account_id {
        Some(account) => organization(account).await?,
        None => None,
    };
    let warned = match complaint.account_id {
        Some(account) => cases::open_of(account).await?.map(|case| case.id),
        None => None,
    };
    let data = data! {
        id, state, people, organization, warned,
        name => complaint.name,
        account => complaint.account_id,
        who => complaint.complained_by,
        text => complaint.complaint,
        added_at => complaint.added_at,
        is_from_the_form => complaint.added_by == complaints::A_VISITOR,
        has_site => has_site(&complaint).await?,
        closed_at => complaint.closed_at,
        outcome => complaint.outcome,
        note => complaint.note,
        case => complaint.case_id,
        past => history(&accounts, Some(id)).await?,
        fresh => is_fresh(&session, &me).await?,
        longest => LONGEST_REASON,
    };
    page(&session, "staff-complaint", data).await
}

/// Whether we run a site with the name, which stops when the name is frozen or released.
async fn has_site(complaint: &Complaint) -> laravel::Result<bool> {
    match complaint.site_name_id {
        Some(name) => hosting::uses(name).await,
        None => Ok(false),
    }
}

/// How the name is now: `held`, `frozen` or `gone`.
async fn state_of(complaint: &Complaint) -> laravel::Result<&'static str> {
    let Some((account, name)) = complaint.account_id.zip(complaint.site_name_id) else {
        return Ok("gone");
    };
    let held = by_staff::held_among(account, &[name]).await?;
    Ok(match held.first() {
        Some(name) if name.frozen_in.is_some() => "frozen",
        Some(_) => "held",
        None => "gone",
    })
}

#[derive(Debug)]
#[laravel::input]
pub struct HowItEnds {
    decision: Option<String>,
}

pub async fn close_complaint(
    Params(id): Params<Uuid>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let Some(complaint) = complaints::find(id).await? else {
        return not_found().await;
    };
    let back = complaint_page(id);
    let (me, reason) = match decision(&session, &request, &back).await? {
        Ok(decided) => decided,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let form: HowItEnds = request.parse()?;
    let what = match form.decision.as_deref() {
        Some("nothing") => complaints::Decision::Nothing,
        Some("warn") => complaints::Decision::Warn,
        Some("freeze") => complaints::Decision::Freeze,
        Some("release") => complaints::Decision::Release,
        _ => {
            warn(&session, "Choose what to do. Nothing has changed.");
            return go(&back);
        }
    };
    match complaints::close(asker(&me, &request), &complaint, what, &reason).await? {
        complaints::Closed::Done(None) => say(&session, "The complaint is closed, and nothing was done."),
        complaints::Closed::Done(Some(case)) => {
            say(
                &session,
                "The complaint is closed. The owner sees what you wrote on their pages.",
            );
            return go(&case_page(case));
        }
        complaints::Closed::Over => warn(&session, "The complaint was closed a moment ago. Nothing has changed."),
        complaints::Closed::NotTheirs => warn(
            &session,
            "The account doesn’t have the name any more, or it’s frozen already. Nothing has changed.",
        ),
        complaints::Closed::WarnedAlready => warn(
            &session,
            "The account has an open warning, which must be decided first. Nothing has changed.",
        ),
        complaints::Closed::NotAllowed => return back_to_the_start(&session),
    }
    go(&back)
}
