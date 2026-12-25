//! The list of accounts to look at (record 0003, Decision 50).
//!
//! Being on it changes nothing for an account, and its owner isn't told. An account has at most one open review. It's
//! closed when staff say that all is well, or with the decision that ends a warning.

use laravel::db::{self, Builder, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;

use super::signs::{self, Kind, Sign};
use super::{AT_ONCE, KEPT_FOR, cases, lock_as_staff};
use crate::audit::{self, Action, By};
use crate::people::{self, Asker};
use crate::session::now;

/// How many the staff page shows, the oldest first.
pub const SHOWN: u64 = 100;

#[derive(Debug, Clone, db::FromRow)]
pub struct Review {
    pub id: Uuid,
    pub account_id: Uuid,
    pub listed_at: Timestamp,
    pub closed_at: Option<Timestamp>,
    pub closed_by: Option<Uuid>,
    /// Why the account is fine. Empty when it was warned.
    pub reason: Option<String>,
    /// How many names it had when it was closed.
    pub names_then: Option<i64>,
}

const REVIEW: [&str; 7] = [
    "id",
    "account_id",
    "listed_at",
    "closed_at",
    "closed_by",
    "reason",
    "names_then",
];

/// The daily job: put every account on the list that shows a sign, and bring the figures of those that are on it up to
/// date. It changes nothing else. Safe to run from several copies of the app at once.
pub async fn look() -> laravel::Result<()> {
    for (account, signs) in signs::find().await? {
        // One that fails holds no other up, and is tried again the next time.
        if let Err(error) = list(account, &signs).await {
            tracing::error!("an account couldn't be put on the review list: {error}");
        }
    }
    Ok(())
}

async fn list(account: Uuid, signs: &[Sign]) -> laravel::Result<()> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        // Another copy of the app may be doing the same, staff may be closing the review, or the account may be gone.
        if !people::lock_account(account).await? {
            return Ok(());
        }
        let earlier = of(account).await?;
        if let Some(open) = earlier.iter().find(|review| review.closed_at.is_none()) {
            return save(open.id, signs).await;
        }
        // Someone is looking at it already, because of a complaint.
        if cases::open_of(account).await?.is_some() || !comes_back(account, &earlier, signs).await? {
            return Ok(());
        }
        let id = uuid7();
        reviews()
            .insert(values! { id: id, account_id: account, listed_at: now() })
            .await?;
        save(id, signs).await
    })
    .await
}

/// Whether an account that was looked at before is worth another look: it has twice the names, or shows a sign that
/// it didn't show then. A complaint is on the staff page by itself.
async fn comes_back(account: Uuid, earlier: &[Review], signs: &[Sign]) -> laravel::Result<bool> {
    let Some(last) = earlier.first() else {
        return Ok(true);
    };
    let known = kinds_of(&[account]).await?;
    if signs.iter().any(|sign| !known.contains(&sign.kind)) {
        return Ok(true);
    }
    let then = u64::try_from(last.names_then.unwrap_or_default())?;
    let has = signs::count(account).await?;
    Ok(has > then && has >= 2 * then)
}

/// Needs the lock on the account. A sign that isn't there any more keeps the figures it had when it was last seen.
async fn save(review: Uuid, signs: &[Sign]) -> laravel::Result<()> {
    let known: Vec<_> = signs_of(review).await?.iter().map(|seen| seen.sign.kind).collect();
    for sign in signs {
        let kind = sign.kind.as_str();
        if known.contains(&sign.kind) {
            table_of_signs()
                .filter(col("review_id").eq(review) & col("sign").eq(kind))
                .update(values! { names: sign.names, accounts: sign.accounts, times: sign.times, seen_at: now() })
                .await?;
        } else {
            table_of_signs()
                .insert(values! {
                    review_id: review, sign: kind, names: sign.names, accounts: sign.accounts, times: sign.times,
                    seen_at: now(),
                })
                .await?;
        }
    }
    Ok(())
}

/// The oldest open reviews that nobody has warned about yet, and how many there are. Whoever asks doesn't see their
/// own account.
pub async fn waiting(staff: Uuid) -> laravel::Result<(Vec<Review>, u64)> {
    let own = db::table("memberships")
        .select(["account_id"])
        .filter(col("person_id").eq(staff));
    let warned = db::table("name_cases").filter(col("name_cases.review_id").eq(col("name_reviews.id")));
    let open = || {
        from_all()
            .filter(col("closed_at").is_null() & col("account_id").is_not_in(own.clone()))
            .filter(!db::exists(warned.clone()))
    };
    let reviews = open()
        .select(REVIEW)
        .order_by(col("listed_at"))
        .order_by(col("id"))
        .limit(SHOWN)
        .get()
        .await?;
    Ok((reviews, open().count().await?))
}

pub async fn find(id: Uuid) -> laravel::Result<Option<Review>> {
    from_all().select(REVIEW).filter(col("id").eq(id)).first().await
}

/// Every review of an account that we still keep: an open one first, and then the last that was closed.
pub async fn of(account: Uuid) -> laravel::Result<Vec<Review>> {
    let mut reviews: Vec<Review> = from_all()
        .select(REVIEW)
        .filter(col("account_id").eq(account))
        .get()
        .await?;
    reviews.sort_by_key(|review| std::cmp::Reverse((review.closed_at.is_none(), review.closed_at, review.id)));
    Ok(reviews)
}

/// A sign as a review has it.
#[derive(Debug, Clone, Copy)]
pub struct Seen {
    pub sign: Sign,
    /// When the job last saw it.
    pub at: Timestamp,
}

pub async fn signs_of(review: Uuid) -> laravel::Result<Vec<Seen>> {
    #[derive(db::FromRow)]
    struct Row {
        sign: String,
        names: i64,
        accounts: Option<i64>,
        times: Option<i64>,
        seen_at: Timestamp,
    }
    let rows: Vec<Row> = table_of_signs()
        .use_write_connection()
        .select(["sign", "names", "accounts", "times", "seen_at"])
        .filter(col("review_id").eq(review))
        .get()
        .await?;
    let mut signs: Vec<_> = rows
        .into_iter()
        .filter_map(|row| {
            let sign = Sign {
                kind: Kind::from_stored(&row.sign)?,
                names: row.names,
                accounts: row.accounts,
                times: row.times,
            };
            Some(Seen { sign, at: row.seen_at })
        })
        .collect();
    signs.sort_by_key(|seen| seen.sign.kind);
    Ok(signs)
}

/// The kinds of signs in every review of these accounts that we still keep.
pub async fn kinds_of(accounts: &[Uuid]) -> laravel::Result<Vec<Kind>> {
    kinds_in(reviews().filter(col("account_id").is_in(accounts.to_vec()))).await
}

/// The kinds of signs that say something about these accounts now. What staff found to be fine is nothing to go by. If
/// that is all there is, the last review says what they came to look at.
pub(super) async fn kinds_to_go_by(accounts: &[Uuid]) -> laravel::Result<Vec<Kind>> {
    let mut reviews = Vec::new();
    for account in accounts {
        let (fine, other): (Vec<_>, Vec<_>) = of(*account).await?.into_iter().partition(|one| one.reason.is_some());
        if other.is_empty() {
            reviews.extend(fine.into_iter().take(1));
        } else {
            reviews.extend(other);
        }
    }
    let ids: Vec<Uuid> = reviews.iter().map(|review| review.id).collect();
    kinds_in(self::reviews().filter(col("id").is_in(ids))).await
}

async fn kinds_in(reviews: Builder) -> laravel::Result<Vec<Kind>> {
    let kinds: Vec<String> = table_of_signs()
        .use_write_connection()
        .filter(col("review_id").is_in(reviews.select(["id"])))
        .distinct()
        .pluck("sign")
        .await?;
    Ok(kinds.iter().filter_map(|kind| Kind::from_stored(kind)).collect())
}

/// Note that a member of staff looks at a review.
pub async fn opened(by: By, review: &Review) -> laravel::Result<()> {
    audit::record(by, Action::ReviewOpened, Some(review.account_id), None).await
}

/// What a member of staff saw of a review before they decided.
#[derive(Debug, Clone)]
pub struct Saw {
    pub kinds: Vec<Kind>,
    /// How many names there were, as [`signs::count`] counts them.
    pub names: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closed {
    Done,
    /// The job has found a kind of sign that they haven't seen.
    NewSign,
    /// It was closed a moment ago, or the account was warned. Then the decision about that closes it.
    Over,
    /// The one who asks isn't staff any more, was signed out, or belongs to the account.
    NotAllowed,
}

/// Take an account off the list, because all is well. `reason` is what [`words`](crate::words::words) made of it.
/// More names than they saw don't count as looked at, so the account can come back for those.
pub async fn fine(staff: Asker, review: &Review, saw: &Saw, reason: &str) -> laravel::Result<Closed> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        if lock_as_staff(staff, review.account_id).await?.is_none() {
            return Ok(Closed::NotAllowed);
        }
        if !is_open(review.id).await? || cases::open_of(review.account_id).await?.is_some() {
            return Ok(Closed::Over);
        }
        let signs = signs_of(review.id).await?;
        if signs.iter().any(|seen| !saw.kinds.contains(&seen.sign.kind)) {
            return Ok(Closed::NewSign);
        }
        let names = signs::count(review.account_id).await?.min(saw.names);
        close(review.id, staff.by, Some(reason), names).await?;
        audit::record(staff.by, Action::ReviewClosed, Some(review.account_id), None).await?;
        Ok(Closed::Done)
    })
    .await
}

pub(super) async fn is_open(id: Uuid) -> laravel::Result<bool> {
    from_all()
        .filter(col("id").eq(id) & col("closed_at").is_null())
        .exists()
        .await
}

/// Needs the lock on the account. `names` is how many it had.
pub(super) async fn close(id: Uuid, by: By, reason: Option<&str>, names: u64) -> laravel::Result<()> {
    let names = i64::try_from(names)?;
    reviews()
        .filter(col("id").eq(id) & col("closed_at").is_null())
        .update(
            values! { closed_at: now(), closed_by: by.person, reason: reason.map(str::to_owned), names_then: names },
        )
        .await?;
    Ok(())
}

pub(super) async fn led_to_block(accounts: &[Uuid], ban: Uuid) -> laravel::Result<()> {
    let open: Vec<Uuid> = from_all()
        .filter(col("account_id").is_in(accounts.to_vec()) & col("closed_at").is_null())
        .pluck("id")
        .await?;
    if !open.is_empty() {
        let these = reviews().filter(col("id").is_in(open));
        these.update(values! { ban_id: ban }).await?;
    }
    Ok(())
}

pub(super) async fn account_deleted(account: Uuid) -> laravel::Result<()> {
    // Locked for the same reason as in `cases.rs`.
    let theirs = reviews().filter(col("account_id").eq(account)).lock_for_update();
    let theirs: Vec<Uuid> = theirs.pluck("id").await?;
    delete(theirs).await
}

pub(super) async fn clean_up() -> laravel::Result<()> {
    let old: Vec<Uuid> = reviews()
        .use_write_connection()
        .filter(col("closed_at").le(now() - KEPT_FOR))
        .pluck("id")
        .await?;
    delete(old).await
}

async fn delete(ids: Vec<Uuid>) -> laravel::Result<()> {
    for ids in ids.chunks(AT_ONCE) {
        table_of_signs()
            .filter(col("review_id").is_in(ids.to_vec()))
            .delete()
            .await?;
        reviews().filter(col("id").is_in(ids.to_vec())).delete().await?;
    }
    Ok(())
}

fn from_all() -> Builder {
    reviews().use_write_connection()
}

fn reviews() -> Builder {
    db::table("name_reviews")
}

fn table_of_signs() -> Builder {
    db::table("name_review_signs")
}
