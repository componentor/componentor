//! Warnings and decisions about an account's site names (record 0003, Decisions 27 and 51).
//!
//! A case begins with a warning, and the owner has [`TO_ANSWER`] to explain. After that, staff decide name by name. If
//! waiting would cause harm, a decision after a complaint comes without a warning. The owner can appeal both.
//!
//! **When the 14 days start.** The notice is on the owner's pages from the first moment. Staff write the email by hand
//! and say here how it went:
//! - It was sent: they start then.
//! - It couldn't be sent, or it came back: they start when the owner sees the notice. If the owner has seen it, and
//!   they were running already, they started at the later of the two.
//!
//! So nobody loses a name who can't know about the warning. An account has at most one open case at a time.

use std::time::Duration;

use laravel::db::{self, Builder, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;

use super::{AT_ONCE, KEPT_FOR, answers_for, complaints, lock_as_owner, lock_as_staff, members, reviews, signs};
use crate::appeals::{self, Decides};
use crate::audit::{self, Action, By};
use crate::hosting;
use crate::people::{self, Asker};
use crate::session::now;
use crate::site_names::by_staff::{self, Held};

/// How long the owner has to explain, before a name is released.
pub const TO_ANSWER: Duration = Duration::from_hours(14 * 24);

/// The most names in one warning.
pub const MOST_NAMES: u64 = 500;

/// How many cases the staff page shows, the oldest first.
pub const SHOWN: u64 = 100;

#[derive(Debug, Clone, db::FromRow)]
pub struct Case {
    pub id: Uuid,
    pub account_id: Uuid,
    pub review_id: Option<Uuid>,
    pub complaint_id: Option<Uuid>,
    /// Empty when there was no warning.
    pub reason: Option<String>,
    pub warned_by: Option<Uuid>,
    pub warned_at: Option<Timestamp>,
    pub email_sent_at: Option<Timestamp>,
    pub email_failed_at: Option<Timestamp>,
    pub seen_at: Option<Timestamp>,
    pub starts_at: Option<Timestamp>,
    pub answer: Option<String>,
    pub answered_at: Option<Timestamp>,
    pub decision_reason: Option<String>,
    pub decided_by: Option<Uuid>,
    pub decided_at: Option<Timestamp>,
    pub appeal: Option<String>,
    pub appealed_at: Option<Timestamp>,
    /// Empty when we agreed instead.
    pub appeal_answer: Option<String>,
    pub appeal_decided_by: Option<Uuid>,
    pub appeal_decided_at: Option<Timestamp>,
}

const CASE: [&str; 21] = [
    "id",
    "account_id",
    "review_id",
    "complaint_id",
    "reason",
    "warned_by",
    "warned_at",
    "email_sent_at",
    "email_failed_at",
    "seen_at",
    "starts_at",
    "answer",
    "answered_at",
    "decision_reason",
    "decided_by",
    "decided_at",
    "appeal",
    "appealed_at",
    "appeal_answer",
    "appeal_decided_by",
    "appeal_decided_at",
];

impl Case {
    /// The end of the 14 days, once they have started.
    #[must_use]
    pub fn last_day(&self) -> Option<Timestamp> {
        self.starts_at.map(|at| at + TO_ANSWER)
    }

    /// The same, while they are running.
    #[must_use]
    pub fn runs_until(&self) -> Option<Timestamp> {
        self.last_day()
            .filter(|until| self.decided_at.is_none() && now() < *until)
    }

    /// Whether the owner has had the 14 days, so names can be released.
    #[must_use]
    pub fn had_time(&self) -> bool {
        self.last_day().is_some_and(|until| until <= now())
    }

    /// The last day for an answer, if an appeal waits for one.
    #[must_use]
    pub fn answer_due(&self) -> Option<Timestamp> {
        appeals::answer_due(self.appealed_at, self.appeal_decided_at)
    }
}

/// What was decided about a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Kept,
    Released,
    Frozen,
    /// The account didn't have it any more, so there was nothing to decide.
    Gone,
}

impl Outcome {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Kept => "kept",
            Self::Released => "released",
            Self::Frozen => "frozen",
            Self::Gone => "gone",
        }
    }
}

/// A name in a case.
#[derive(Debug, Clone, serde::Serialize, db::FromRow)]
pub struct CaseName {
    pub case_id: Uuid,
    /// The ID of the reservation.
    pub site_name_id: Uuid,
    pub name: String,
    /// The name of an [`Outcome`]. Empty before the decision.
    pub outcome: Option<String>,
    pub undo_reason: Option<String>,
    pub undone_at: Option<Timestamp>,
}

const NAME: [&str; 6] = ["case_id", "site_name_id", "name", "outcome", "undo_reason", "undone_at"];

impl CaseName {
    #[must_use]
    pub fn is(&self, outcome: Outcome) -> bool {
        self.outcome.as_deref() == Some(outcome.as_str())
    }

    /// Whether staff released or froze it, and haven't undone that.
    #[must_use]
    pub fn is_taken(&self) -> bool {
        self.undone_at.is_none() && (self.is(Outcome::Released) || self.is(Outcome::Frozen))
    }
}

// The warning.

/// Which names a warning is about.
#[derive(Debug, Clone)]
pub enum Which {
    These(Vec<Uuid>),
    /// Every name that the account had when this one was its newest. So names that came later, and that the member of
    /// staff hasn't seen, aren't in it.
    AllUpTo(Uuid),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Warned {
    /// With the ID of the case.
    Done(Uuid),
    /// The account has none of these names any more, or none were chosen.
    NoNames,
    /// More than [`MOST_NAMES`].
    TooManyNames,
    /// All that we have against them is a shared IP address, and nobody has said that the reason stands without it.
    NeedsOwnReason,
    /// The account has an open warning, or the review was closed a moment ago.
    Over,
    /// The one who asks isn't staff any more, was signed out, or belongs to the account.
    NotAllowed,
}

/// Warn the owner of an account on the review list. `reason` is what [`words`](crate::words::words) made of it, and
/// `stands_alone` says that it doesn't rest on a shared IP address (Decision 50). Whoever calls this must have asked
/// for a fresh check.
pub async fn warn(
    staff: Asker,
    review: &reviews::Review,
    which: &Which,
    reason: &str,
    stands_alone: bool,
) -> laravel::Result<Warned> {
    let account = review.account_id;
    db::transaction_with_attempts(people::TRIES, async |_| {
        if lock_as_staff(staff, account).await?.is_none() {
            return Ok(Warned::NotAllowed);
        }
        if !reviews::is_open(review.id).await? || open_of(account).await?.is_some() {
            return Ok(Warned::Over);
        }
        if !stands_alone && rests_on_an_address(account, review.id).await? {
            return Ok(Warned::NeedsOwnReason);
        }
        let names = match which {
            Which::These(ids) if ids.len() as u64 > MOST_NAMES => return Ok(Warned::TooManyNames),
            Which::These(ids) => by_staff::held_among(account, ids).await?,
            Which::AllUpTo(newest) => by_staff::held_up_to(account, *newest, MOST_NAMES + 1).await?,
        };
        if names.len() as u64 > MOST_NAMES {
            return Ok(Warned::TooManyNames);
        }
        if names.is_empty() {
            return Ok(Warned::NoNames);
        }
        let origin = Origin::Review(review.id);
        Ok(Warned::Done(open(staff.by, account, origin, &names, reason).await?))
    })
    .await
}

/// What led to a case.
#[derive(Debug, Clone, Copy)]
pub(super) enum Origin {
    Review(Uuid),
    Complaint(Uuid),
}

impl Origin {
    const fn ids(self) -> (Option<Uuid>, Option<Uuid>) {
        match self {
            Self::Review(id) => (Some(id), None),
            Self::Complaint(id) => (None, Some(id)),
        }
    }
}

/// Needs the lock on the account, which has no open case.
pub(super) async fn open(by: By, account: Uuid, origin: Origin, names: &[Held], reason: &str) -> laravel::Result<Uuid> {
    let id = uuid7();
    let (review, complaint) = origin.ids();
    cases()
        .insert(values! {
            id: id, account_id: account, review_id: review, complaint_id: complaint, reason: reason,
            warned_by: by.person, warned_at: now(),
        })
        .await?;
    let rows: Vec<_> = names
        .iter()
        .map(|name| values! { case_id: id, site_name_id: name.id, name: &name.name })
        .collect();
    table_of_names().insert(rows).await?;
    audit::record(by, Action::NamesWarned, Some(account), None).await?;
    Ok(id)
}

/// Whether the review of a case has no sign but a shared IP address, and nobody has complained either.
pub async fn rests_on_an_address(account: Uuid, review: Uuid) -> laravel::Result<bool> {
    let kinds: Vec<_> = reviews::signs_of(review)
        .await?
        .iter()
        .map(|seen| seen.sign.kind)
        .collect();
    Ok(signs::are_only_an_address(&kinds) && !complaints::is_any_worth_something(&[account]).await?)
}

/// Whether a decision to release names in this case needs a reason that stands without a shared IP address.
pub async fn needs_own_reason(case: &Case) -> laravel::Result<bool> {
    match case.review_id {
        Some(review) => rests_on_an_address(case.account_id, review).await,
        None => Ok(false),
    }
}

/// What staff say about the email that they wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Email {
    Sent,
    /// It couldn't be sent, or it came back.
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Noted {
    Done,
    /// It was so already.
    Already,
    /// The case is decided, or gone.
    Over,
    /// As in [`Warned`].
    NotAllowed,
}

/// Note how the email went. The start of the 14 days depends on it.
pub async fn note_email(staff: Asker, case: &Case, email: Email) -> laravel::Result<Noted> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        if lock_as_staff(staff, case.account_id).await?.is_none() {
            return Ok(Noted::NotAllowed);
        }
        let Some(case) = undecided(case.id).await? else {
            return Ok(Noted::Over);
        };
        let is_so = match email {
            Email::Sent => case.email_sent_at,
            Email::Failed => case.email_failed_at,
        };
        if is_so.is_some() {
            return Ok(Noted::Already);
        }
        let this = cases().filter(col("id").eq(case.id));
        let action = match email {
            Email::Sent => {
                let starts_at = case.starts_at.unwrap_or_else(now);
                this.update(values! { email_sent_at: now(), email_failed_at: None::<Timestamp>, starts_at: starts_at })
                    .await?;
                Action::WarningEmailSent
            }
            Email::Failed => {
                // The owner may have read a last day already, so it never moves to an earlier one.
                let starts_at = case.seen_at.zip(case.starts_at).map(|(seen, starts)| seen.max(starts));
                this.update(values! { email_sent_at: None::<Timestamp>, email_failed_at: now(), starts_at: starts_at })
                    .await?;
                Action::WarningEmailFailed
            }
        };
        audit::record(staff.by, action, Some(case.account_id), None).await?;
        Ok(Noted::Done)
    })
    .await
}

// The owner's side.

/// The open warnings of someone's accounts, for a page that they are getting right now.
pub async fn show_to(person: Uuid) -> laravel::Result<Vec<Case>> {
    let accounts = answers_for(person).await?;
    let open = || for_owner(&accounts).filter(col("name_cases.decided_at").is_null());
    let cases: Vec<Case> = open().get().await?;
    let is_new = |case: &Case| case.seen_at.is_none() || case.starts_at.is_none() && case.email_failed_at.is_some();
    if !cases.iter().any(is_new) {
        return Ok(cases);
    }
    for case in &cases {
        let this = || cases_open().filter(col("id").eq(case.id));
        this()
            .filter(col("seen_at").is_null())
            .update(values! { seen_at: now() })
            .await?;
        this()
            .filter(col("starts_at").is_null() & col("email_failed_at").is_not_null())
            .update(values! { starts_at: now() })
            .await?;
    }
    open().get().await
}

/// Every case of someone's accounts that was decided and that we still keep, the last one first.
pub async fn decided_for(person: Uuid) -> laravel::Result<Vec<Case>> {
    for_owner(&answers_for(person).await?)
        .filter(col("name_cases.decided_at").is_not_null())
        .order_by(col("name_cases.decided_at").desc())
        .order_by(col("name_cases.id").desc())
        .get()
        .await
}

/// A case of one of someone's accounts, if they can answer for it.
pub async fn find_for(person: Uuid, id: Uuid) -> laravel::Result<Option<Case>> {
    for_owner(&answers_for(person).await?)
        .filter(col("name_cases.id").eq(id))
        .first()
        .await
}

/// The cases of the accounts that someone [`answers_for`].
fn for_owner(accounts: &[Uuid]) -> Builder {
    from_all()
        .select(CASE)
        .filter(col("account_id").is_in(accounts.to_vec()))
}

/// What came of an answer to a warning, or of an appeal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Written {
    Done,
    /// They wrote one before.
    Already,
    /// It's too late for an answer, because it's decided, or there's nothing to appeal.
    Over,
    /// None of their accounts has this case, or their role doesn't allow it.
    NotTheirs,
    /// This browser was signed out a moment ago.
    Nobody,
}

/// The owner explains. It also counts after the 14 days, for as long as nobody has decided.
pub async fn answer(asker: Asker, id: Uuid, text: &str) -> laravel::Result<Written> {
    let Some(case) = find(id).await? else {
        return Ok(Written::NotTheirs);
    };
    db::transaction_with_attempts(people::TRIES, async |_| {
        let case = match lock_for_writing(asker, &case).await? {
            Ok(case) => case,
            Err(refused) => return Ok(refused),
        };
        if case.decided_at.is_some() {
            return Ok(Written::Over);
        }
        if case.answered_at.is_some() {
            return Ok(Written::Already);
        }
        cases()
            .filter(col("id").eq(case.id))
            .update(values! { answer: text, answered_at: now() })
            .await?;
        audit::record(asker.by, Action::WarningAnswered, Some(case.account_id), None).await?;
        Ok(Written::Done)
    })
    .await
}

/// The owner appeals against what was decided: once, and at any time while something of it stands. Released names that
/// aren't free yet wait for the answer. Those that are can't come back.
pub async fn appeal(asker: Asker, id: Uuid, text: &str) -> laravel::Result<Written> {
    let Some(case) = find(id).await? else {
        return Ok(Written::NotTheirs);
    };
    db::transaction_with_attempts(people::TRIES, async |_| {
        let case = match lock_for_writing(asker, &case).await? {
            Ok(case) => case,
            Err(refused) => return Ok(refused),
        };
        if case.appealed_at.is_some() {
            return Ok(Written::Already);
        }
        if !names_of(case.id).await?.iter().any(CaseName::is_taken) {
            return Ok(Written::Over);
        }
        by_staff::wait_for_answer(case.account_id, case.id).await?;
        appeals::write(cases().filter(col("id").eq(case.id)), text).await?;
        audit::record(asker.by, Action::AppealWritten, Some(case.account_id), None).await?;
        Ok(Written::Done)
    })
    .await
}

/// Lock the one who writes, and the account. Gives the case as it is then, or why they can't write.
async fn lock_for_writing(asker: Asker, case: &Case) -> laravel::Result<Result<Case, Written>> {
    Ok(match lock_as_owner(asker, case.account_id).await? {
        None => Err(Written::Nobody),
        Some(false) => Err(Written::NotTheirs),
        Some(true) => find(case.id).await?.ok_or(Written::NotTheirs),
    })
}

// The decision.

/// What staff decide about the names of a warning.
#[derive(Debug, Clone)]
pub enum Decision {
    /// Every name stays. That needs no waiting, so a warning that was wrong can end at once.
    KeepAll,
    /// These are released, and the others that are named stay. Together they must be all.
    Each { release: Vec<Uuid>, keep: Vec<Uuid> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decided {
    /// With how many names were released.
    Done(usize),
    /// The 14 days aren't over, or haven't started.
    NotYet,
    /// The owner has answered, and the one who decides hasn't seen it.
    NewAnswer,
    /// Some name has no decision.
    NotEach,
    /// As in [`Warned`].
    NeedsOwnReason,
    /// Another member of staff was a moment faster, or the account is gone.
    Over,
    /// As in [`Warned`].
    NotAllowed,
}

/// Decide about the names of a warning. `saw_answer` says that the page showed what the owner wrote. The rest is as in
/// [`warn`].
pub async fn decide(
    staff: Asker,
    case: &Case,
    decision: &Decision,
    saw_answer: bool,
    reason: &str,
    stands_alone: bool,
) -> laravel::Result<Decided> {
    let by = staff.by;
    db::transaction_with_attempts(people::TRIES, async |_| {
        if lock_as_staff(staff, case.account_id).await?.is_none() {
            return Ok(Decided::NotAllowed);
        }
        let Some(case) = undecided(case.id).await? else {
            return Ok(Decided::Over);
        };
        if case.answered_at.is_some() && !saw_answer {
            return Ok(Decided::NewAnswer);
        }
        let names = names_of(case.id).await?;
        let release: &[Uuid] = match decision {
            Decision::KeepAll => &[],
            Decision::Each { release, keep } => {
                let is_decided = |name: &CaseName| {
                    let id = &name.site_name_id;
                    release.contains(id) != keep.contains(id)
                };
                if !names.iter().all(is_decided) {
                    return Ok(Decided::NotEach);
                }
                release
            }
        };
        let releases = names.iter().any(|name| release.contains(&name.site_name_id));
        if releases && !case.had_time() {
            return Ok(Decided::NotYet);
        }
        if releases && !stands_alone && needs_own_reason(&case).await? {
            return Ok(Decided::NeedsOwnReason);
        }
        let mut released = 0;
        for name in &names {
            let id = name.site_name_id;
            let outcome = if release.contains(&id) {
                match take(by, &case, id, Outcome::Released).await? {
                    true => Outcome::Released,
                    false => Outcome::Gone,
                }
            } else if by_staff::is_theirs(case.account_id, id).await? {
                Outcome::Kept
            } else {
                Outcome::Gone
            };
            released += usize::from(outcome == Outcome::Released);
            one_name(case.id, id)
                .update(values! { outcome: outcome.as_str() })
                .await?;
        }
        cases()
            .filter(col("id").eq(case.id))
            .update(values! { decision_reason: reason, decided_by: by.person, decided_at: now() })
            .await?;
        if let Some(review) = case.review_id {
            reviews::close(review, by, None, signs::count(case.account_id).await?).await?;
        }
        audit::record(by, Action::NamesDecided, Some(case.account_id), None).await?;
        Ok(Decided::Done(released))
    })
    .await
}

/// Release or freeze a name at once, after a complaint. Says whether the account had it. Needs the lock on the
/// account.
pub(super) async fn decide_at_once(
    by: By,
    account: Uuid,
    complaint: Uuid,
    name: &Held,
    outcome: Outcome,
    reason: &str,
) -> laravel::Result<Option<Uuid>> {
    let id = uuid7();
    cases()
        .insert(values! {
            id: id, account_id: account, complaint_id: complaint, decision_reason: reason, decided_by: by.person,
            decided_at: now(),
        })
        .await?;
    let case = find(id).await?.expect("it was just made");
    if !take(by, &case, name.id, outcome).await? {
        cases().filter(col("id").eq(id)).delete().await?;
        return Ok(None);
    }
    table_of_names()
        .insert(values! { case_id: id, site_name_id: name.id, name: &name.name, outcome: outcome.as_str() })
        .await?;
    audit::record(by, Action::NamesDecided, Some(account), None).await?;
    Ok(Some(id))
}

/// Release or freeze a name. Says whether that happened.
async fn take(by: By, case: &Case, name: Uuid, outcome: Outcome) -> laravel::Result<bool> {
    let (is_done, action) = match outcome {
        Outcome::Released => (
            by_staff::release(case.account_id, name, case.id).await?,
            Action::SiteNameReleasedByStaff,
        ),
        Outcome::Frozen => (
            by_staff::freeze(case.account_id, name, case.id).await?,
            Action::SiteNameFrozen,
        ),
        Outcome::Kept | Outcome::Gone => return Ok(false),
    };
    if is_done {
        audit::record(by, action, Some(name), None).await?;
        hosting::name_taken(case.account_id, name).await?;
    }
    Ok(is_done)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Undone {
    /// With how many names are as they were, and how many aren't, because they were free by then.
    Done { back: usize, free: usize },
    /// There's nothing to undo any more.
    Over,
    /// As in [`Warned`].
    NotAllowed,
}

/// Undo what was decided: about one name, or about all of them. All of them also says yes to an appeal that waits. A
/// released name comes back unless it's free for others by now.
pub async fn undo(staff: Asker, case: &Case, only: Option<Uuid>, reason: &str) -> laravel::Result<Undone> {
    let by = staff.by;
    db::transaction_with_attempts(people::TRIES, async |_| {
        if lock_as_staff(staff, case.account_id).await?.is_none() {
            return Ok(Undone::NotAllowed);
        }
        let Some(case) = find(case.id).await? else {
            return Ok(Undone::Over);
        };
        let (mut back, mut free) = (0, 0);
        for name in names_of(case.id).await? {
            let id = name.site_name_id;
            if !name.is_taken() || only.is_some_and(|only| only != id) {
                continue;
            }
            let (is_back, action) = if name.is(Outcome::Frozen) {
                (
                    by_staff::unfreeze(case.account_id, id, case.id).await?,
                    Action::SiteNameUnfrozen,
                )
            } else {
                (
                    by_staff::give_back(case.account_id, id, case.id).await?,
                    Action::SiteNameGivenBack,
                )
            };
            if is_back {
                one_name(case.id, id)
                    .update(values! { undone_at: now(), undo_reason: reason })
                    .await?;
                audit::record(by, action, Some(id), None).await?;
                back += 1;
            } else {
                free += 1;
            }
        }
        let is_answer = only.is_none() && case.answer_due().is_some();
        if back == 0 && !is_answer {
            return Ok(Undone::Over);
        }
        if is_answer {
            // The owner reads why with each name, also with those that can't come back.
            table_of_names()
                .filter(col("case_id").eq(case.id) & col("outcome").eq(Outcome::Released.as_str()))
                .filter(col("undo_reason").is_null())
                .update(values! { undo_reason: reason })
                .await?;
            appeals::grant(cases().filter(col("id").eq(case.id)), by.person).await?;
            audit::record(by, Action::AppealGranted, Some(case.account_id), None).await?;
        }
        Ok(Undone::Done { back, free })
    })
    .await
}

/// Who can say no to an appeal in this case.
pub async fn who_decides(case: &Case) -> laravel::Result<Decides> {
    let concerned = members(case.account_id).await?;
    let decided_by = case.decided_by.unwrap_or_default();
    appeals::who_decides(decided_by, &concerned).await
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejected {
    Done,
    /// Another member of staff must decide.
    NotByYou,
    /// No appeal waits for an answer here.
    Over,
    /// As in [`Warned`].
    NotAllowed,
}

/// Say no to an appeal, with a reason. Saying yes is [`undo`].
pub async fn reject(staff: Asker, case: &Case, answer: &str) -> laravel::Result<Rejected> {
    let by = staff.by;
    db::transaction_with_attempts(people::TRIES, async |_| {
        if lock_as_staff(staff, case.account_id).await?.is_none() {
            return Ok(Rejected::NotAllowed);
        }
        let Some(case) = find(case.id).await?.filter(|case| case.answer_due().is_some()) else {
            return Ok(Rejected::Over);
        };
        if case.decided_by == Some(by.person) && who_decides(&case).await? == Decides::SomeoneElse {
            return Ok(Rejected::NotByYou);
        }
        by_staff::answered(case.account_id, case.id).await?;
        appeals::reject(cases().filter(col("id").eq(case.id)), by.person, answer).await?;
        audit::record(by, Action::AppealRejected, Some(case.account_id), None).await?;
        Ok(Rejected::Done)
    })
    .await
}

// Finding them.

pub async fn find(id: Uuid) -> laravel::Result<Option<Case>> {
    from_all().select(CASE).filter(col("id").eq(id)).first().await
}

async fn undecided(id: Uuid) -> laravel::Result<Option<Case>> {
    Ok(find(id).await?.filter(|case| case.decided_at.is_none()))
}

/// The warning of an account that isn't decided yet.
pub async fn open_of(account: Uuid) -> laravel::Result<Option<Case>> {
    cases_open()
        .select(CASE)
        .filter(col("account_id").eq(account))
        .first()
        .await
}

/// Every case of an account that we still keep, the newest first.
pub async fn of(account: Uuid) -> laravel::Result<Vec<Case>> {
    from_all()
        .select(CASE)
        .filter(col("account_id").eq(account))
        .order_by(col("id").desc())
        .get()
        .await
}

/// The names in a case, in alphabetical order.
pub async fn names_of(case: Uuid) -> laravel::Result<Vec<CaseName>> {
    table_of_names()
        .use_write_connection()
        .select(NAME)
        .filter(col("case_id").eq(case))
        .order_by(col("name"))
        .get()
        .await
}

pub(super) async fn has_appeal(account: Uuid) -> laravel::Result<bool> {
    appealed().filter(col("account_id").eq(account)).exists().await
}

/// The oldest open warnings, without those of the one who asks, and how many there are.
pub async fn waiting(staff: Uuid) -> laravel::Result<(Vec<Case>, u64)> {
    let open = || cases_open().filter(not_of(staff));
    let cases = open()
        .select(CASE)
        .order_by(col("warned_at"))
        .order_by(col("id"))
        .limit(SHOWN)
        .get()
        .await?;
    Ok((cases, open().count().await?))
}

/// Every appeal that waits, with the oldest first, without those of the one who asks.
pub async fn waiting_appeals(staff: Uuid) -> laravel::Result<Vec<Case>> {
    appealed()
        .select(CASE)
        .filter(not_of(staff))
        .order_by(col("appealed_at"))
        .order_by(col("id"))
        .get()
        .await
}

/// Note that a member of staff looks at a case.
pub async fn opened(by: By, case: &Case) -> laravel::Result<()> {
    audit::record(by, Action::CaseOpened, Some(case.account_id), None).await
}

pub(crate) fn not_of(staff: Uuid) -> laravel::db::Condition {
    let own = db::table("memberships")
        .select(["account_id"])
        .filter(col("person_id").eq(staff));
    col("account_id").is_not_in(own)
}

// Forgetting them.

pub(super) async fn account_deleted(account: Uuid) -> laravel::Result<()> {
    // Locked, because it must see what staff did a moment ago. On MySQL and MariaDB, a transaction that has read
    // something doesn't see anything newer without that.
    let theirs = cases().filter(col("account_id").eq(account)).lock_for_update();
    let theirs: Vec<Uuid> = theirs.pluck("id").await?;
    delete(theirs).await
}

/// A case stays for as long as a name in it is frozen or an appeal waits, like a block that lasts. If something was
/// undone or an appeal was answered, that was the last decision.
pub(super) async fn clean_up() -> laravel::Result<()> {
    let long_ago = now() - KEPT_FOR;
    let undone_since = table_of_names()
        .select(["case_id"])
        .filter(col("undone_at").gt(long_ago));
    let old: Vec<Uuid> = from_all()
        .filter(col("decided_at").le(long_ago))
        .filter(col("appealed_at").is_null() | col("appeal_decided_at").le(long_ago))
        .filter(col("id").is_not_in(by_staff::frozen_in()) & col("id").is_not_in(undone_since))
        .pluck("id")
        .await?;
    delete(old).await
}

async fn delete(ids: Vec<Uuid>) -> laravel::Result<()> {
    for ids in ids.chunks(AT_ONCE) {
        table_of_names()
            .filter(col("case_id").is_in(ids.to_vec()))
            .delete()
            .await?;
        cases().filter(col("id").is_in(ids.to_vec())).delete().await?;
    }
    Ok(())
}

fn cases_open() -> Builder {
    from_all().filter(col("decided_at").is_null())
}

fn appealed() -> Builder {
    from_all().filter(col("appealed_at").is_not_null() & col("appeal_decided_at").is_null())
}

fn one_name(case: Uuid, name: Uuid) -> Builder {
    table_of_names().filter(col("case_id").eq(case) & col("site_name_id").eq(name))
}

fn from_all() -> Builder {
    cases().use_write_connection()
}

fn cases() -> Builder {
    db::table("name_cases")
}

fn table_of_names() -> Builder {
    db::table("name_case_names")
}
