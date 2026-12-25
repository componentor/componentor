//! Accounts that nobody has used for 24 months (record 0007, Decision 12).
//!
//! 30 days before, the contact address gets an email. The 30 days start only when a supplier that delivers has
//! accepted it: `people.told_unused_at`. So no email means no deletion.
//!
//! One sign-in is enough to keep the account, and so is getting past the first of two steps. Everything here looks
//! again behind the lock that a sign-in takes too, so a sign-in at the last moment wins. An account with a site that runs, or
//! that was stopped less than 24 months ago, isn't unused (record 0011, Decision 16).

use std::time::Duration;

use laravel::db::{self, Builder, Condition, col, values};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::audit::{self, Action};
use crate::leaving::is_missed;
use crate::organizations::ending;
use crate::people;
use crate::session::{self, now};
use crate::{emails, hosting};

const DAY: Duration = Duration::from_hours(24);

/// How long nobody has signed in when an account is deleted: 24 months, which are at most 731 days. A browser can stay
/// signed in for some days without a new sign-in, so those come on top.
pub const UNUSED_FOR: Duration = DAY.saturating_mul(731).saturating_add(session::AT_MOST);

/// How long before the deletion the email goes out.
pub const TOLD_BEFORE: Duration = DAY.saturating_mul(30);

/// After a longer pause than this, sign-ins may be missing: the app was down, or a backup was restored that knows
/// nothing of the last hours. Then everyone is told again, and has another 30 days.
const LONGEST_PAUSE: Duration = Duration::from_mins(30);

/// The most emails in one round, so that a supplier with a daily limit has room for warnings.
const IN_A_ROUND: u64 = 200;

/// What counts days while the app runs. Each has a row of its own, because an older version of the app doesn't keep up what
/// it doesn't know: if it ran for some days, those don't count for what is newer.
#[derive(Clone, Copy)]
enum Run {
    UnusedAccounts,
    /// Organizations that nobody wants to own.
    Ends,
}

impl Run {
    const fn name(self) -> &'static str {
        match self {
            Self::UnusedAccounts => "unused",
            Self::Ends => "organization_ends",
        }
    }
}

/// Note that the app runs. Every minute, on every copy.
pub async fn note_that_it_runs() -> laravel::Result<()> {
    note(Run::UnusedAccounts).await?;
    note(Run::Ends).await
}

async fn note(run: Run) -> laravel::Result<()> {
    let known: Option<Timestamp> = runs()
        .use_write_connection()
        .filter(col("name").eq(run.name()))
        .value("ran_at")
        .await?;
    match known {
        None => {
            runs()
                .insert_or_ignore(values! { name: run.name(), ran_at: now() })
                .await?;
            Ok(())
        }
        Some(last) if last + LONGEST_PAUSE < now() => begin_again(run).await,
        Some(_) => {
            runs()
                .filter(col("name").eq(run.name()) & col("ran_at").lt(now()))
                .update(values! { ran_at: now() })
                .await?;
            Ok(())
        }
    }
}

/// Nobody's 30 days count any more.
async fn begin_again(run: Run) -> laravel::Result<()> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        let last: Option<Timestamp> = runs()
            .filter(col("name").eq(run.name()))
            .lock_for_update()
            .value("ran_at")
            .await?;
        // Another copy was faster.
        if last.is_some_and(|last| last + LONGEST_PAUSE >= now()) {
            return Ok(());
        }
        match run {
            Run::UnusedAccounts => {
                let told = people()
                    .filter(col("told_unused_at").is_not_null())
                    .update(values! { told_unused_at: None::<Timestamp> })
                    .await?;
                if told > 0 {
                    tracing::warn!(
                        "the app was away for a while, so {told} unused accounts get a new email and 30 more days"
                    );
                }
            }
            Run::Ends => {
                let ends = ending::begin_again().await?;
                if ends > 0 {
                    tracing::warn!(
                        "the app was away for a while, so {ends} organizations without an owner get 30 more days"
                    );
                }
            }
        }
        runs()
            .filter(col("name").eq(run.name()))
            .update(values! { ran_at: now() })
            .await?;
        Ok(())
    })
    .await
}

/// Delete the accounts whose 30 days are over, and tell the next ones. Safe to run from several copies of the app at
/// once.
pub async fn look() -> laravel::Result<()> {
    // First, because this may be the first thing that runs after a backup is restored.
    note_that_it_runs().await?;
    // Somebody else in an organization can have started its site since. If that is stopped one day, they're told again.
    people()
        .filter(col("told_unused_at").is_not_null() & has_a_site())
        .update(values! { told_unused_at: None::<Timestamp> })
        .await?;
    let due: Vec<Uuid> = unused_for(UNUSED_FOR)
        .filter(col("told_unused_at").le(now() - TOLD_BEFORE))
        .pluck("id")
        .await?;
    for person in due {
        // One that fails holds nobody else up, and is tried again the next time.
        if let Err(error) = delete_if_unused(person).await {
            tracing::error!("an unused account couldn't be deleted: {error}");
        }
    }

    if !emails::arrive().await? {
        return Ok(());
    }
    // One that couldn't be delivered is tried again when its row is gone, after a week.
    let told = db::table("emails")
        .filter(col("emails.person_id").eq(col("people.id")) & col("emails.kind").eq(emails::UNUSED));
    let unreachable = db::table("unreachable_addresses").filter(
        col("unreachable_addresses.person_id").eq(col("people.id"))
            & col("unreachable_addresses.address").eq(col("people.email")),
    );
    let next: Vec<Uuid> = unused_for(UNUSED_FOR.saturating_sub(TOLD_BEFORE))
        .filter(col("told_unused_at").is_null() & !db::exists(told) & !db::exists(unreachable))
        .order_by(col("last_signed_in_at"))
        .limit(IN_A_ROUND)
        .pluck("id")
        .await?;
    for person in next {
        if let Err(error) = tell(person).await {
            tracing::error!("someone couldn't be told that their account is unused: {error}");
        }
    }
    Ok(())
}

async fn delete_if_unused(person: Uuid) -> laravel::Result<()> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        people::lock(person).await?;
        let is_due = one(person, UNUSED_FOR)
            .filter(col("told_unused_at").le(now() - TOLD_BEFORE))
            .exists()
            .await?;
        if !is_due || !may_go(person).await? {
            return Ok(());
        }
        // First, because the email about it needs the addresses.
        audit::record_by_app(person, Action::UnusedAccountDeleted).await?;
        people::delete(person).await
    })
    .await
}

async fn tell(person: Uuid) -> laravel::Result<()> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        people::lock(person).await?;
        // Another copy may have told them a moment ago.
        if is_unused(person).await?.is_some() {
            emails::unused(person).await?;
        }
        Ok(())
    })
    .await
}

/// When this person last signed in, if that is so long ago that they must be told.
pub(crate) async fn is_unused(person: Uuid) -> laravel::Result<Option<Timestamp>> {
    let last: Option<Timestamp> = one(person, UNUSED_FOR.saturating_sub(TOLD_BEFORE))
        .value("last_signed_in_at")
        .await?;
    match last {
        Some(last) if may_go(person).await? => Ok(Some(last)),
        _ => Ok(None),
    }
}

/// Whether the account may be deleted without its owner asking. [`unused_for`] leaves out those with a site.
async fn may_go(person: Uuid) -> laravel::Result<bool> {
    Ok(!is_missed(person).await?)
}

/// The supplier has accepted the email, so the 30 days begin. Needs the person's lock, in the same transaction.
pub(crate) async fn told(person: Uuid) -> laravel::Result<()> {
    // Someone may have signed in while it was on its way.
    if is_unused(person).await?.is_some() {
        people()
            .filter(col("id").eq(person))
            .update(values! { told_unused_at: now() })
            .await?;
    }
    Ok(())
}

/// The email didn't arrive after all, or the person is back: whoever has a login of the account showed it.
pub(crate) async fn stop(person: Uuid) -> laravel::Result<()> {
    people()
        .filter(col("id").eq(person) & col("told_unused_at").is_not_null())
        .update(values! { told_unused_at: None::<Timestamp> })
        .await?;
    Ok(())
}

/// Whoever has a site can use that every day without ever coming here, so their account is used too. That holds for 24
/// months after the site was stopped.
fn has_a_site() -> Condition {
    hosting::is_used_by_people(now() - DAY * 731)
}

/// People who haven't signed in for this long and have no site, and whose account isn't waiting to be deleted anyway.
fn unused_for(long: Duration) -> Builder {
    people()
        .use_write_connection()
        .filter(col("last_signed_in_at").le(now() - long) & col("delete_at").is_null())
        .filter(!has_a_site())
}

fn one(person: Uuid, long: Duration) -> Builder {
    unused_for(long).filter(col("id").eq(person))
}

fn people() -> Builder {
    db::table("people")
}

fn runs() -> Builder {
    db::table("last_runs")
}
