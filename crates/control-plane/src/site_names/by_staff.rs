//! What staff do with somebody's site names (record 0003, Decisions 27 and 51). Only `fair_names` calls this: it holds
//! the lock on the account, and knows who decided and why.
//!
//! - **Released:** like a name that its account released, but the account can't take it back. For [`KEPT_FOR`], staff
//!   can undo it. After that it's free for everyone. If the account appeals before that, the name waits for the
//!   answer, however long it takes.
//! - **Frozen:** the account keeps the name, and nobody else can have it. The account can't release it either, or
//!   somebody could give it on to a friend while we look at it. That lasts until staff undo it, or the account is
//!   deleted.

use laravel::db::{self, Builder, Condition, col, values};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use super::{SiteName, is_kept, newest_first, of_every_account, table};
use crate::session::now;

/// A name that an account has now.
#[derive(Debug, Clone, db::FromRow)]
pub struct Held {
    pub id: Uuid,
    pub name: String,
    pub reserved_at: Timestamp,
    pub frozen_in: Option<Uuid>,
}

/// Reserved, and not released.
pub fn is_held() -> Condition {
    col("site_names.released_at").is_null()
}

/// The newest names that an account has.
pub async fn held(account: Uuid, most: u64) -> laravel::Result<Vec<Held>> {
    held_up_to(account, Uuid::max(), most).await
}

/// The newest names that an account has, without those that are newer than this one.
pub async fn held_up_to(account: Uuid, newest: Uuid, most: u64) -> laravel::Result<Vec<Held>> {
    held_by(account)
        .filter(col("id").le(newest))
        .select(["id", "name", "reserved_at", "frozen_in"])
        .order_by(col("id").desc())
        .limit(most)
        .get()
        .await
}

/// Those of `ids` that the account has now.
pub async fn held_among(account: Uuid, ids: &[Uuid]) -> laravel::Result<Vec<Held>> {
    held_by(account)
        .select(["id", "name", "reserved_at", "frozen_in"])
        .filter(col("id").is_in(ids.to_vec()))
        .order_by(col("name"))
        .get()
        .await
}

/// The newest names of the accounts that a person belongs to, and how many there are. Without those of accounts that
/// the member of staff who asks belongs to as well.
pub async fn of_person_for(staff: Uuid, person: Uuid, most: u64) -> laravel::Result<(Vec<SiteName>, u64)> {
    let own = db::table("memberships")
        .select(["account_id"])
        .filter(col("person_id").eq(staff));
    let theirs = || of_every_account(person).filter(col("site_names.account_id").is_not_in(own.clone()));
    Ok((newest_first(theirs(), most).await?, theirs().count().await?))
}

/// The newest names that an account has or can take back, as its members see them.
pub async fn newest_of(account: Uuid, most: u64) -> laravel::Result<Vec<SiteName>> {
    // Every member has a row of their own, and one is enough.
    let member = db::table("memberships")
        .use_write_connection()
        .filter(col("account_id").eq(account))
        .order_by(col("person_id"))
        .value("person_id")
        .await?;
    match member {
        Some(member) => {
            let names = of_every_account(member).filter(col("site_names.account_id").eq(account));
            newest_first(names, most).await
        }
        None => Ok(Vec::new()),
    }
}

/// How many names an account has.
pub async fn count(account: Uuid) -> laravel::Result<u64> {
    held_by(account).count().await
}

/// The reservation of a name that an account has or can take back, with the account.
pub async fn reservation(name: &str) -> laravel::Result<Option<(Uuid, Uuid)>> {
    #[derive(db::FromRow)]
    struct Row {
        id: Uuid,
        account_id: Uuid,
    }
    let row: Option<Row> = table()
        .use_write_connection()
        .select(["id", "account_id"])
        .filter(col("name").eq(name) & col("account_id").is_not_null() & is_kept() & col("released_in").is_null())
        .first()
        .await?;
    Ok(row.map(|row| (row.id, row.account_id)))
}

/// Release a name for an account. If the account released it a moment ago, its 7 days start again, and it can't take
/// the name back any more. Says whether the account had it.
pub async fn release(account: Uuid, id: Uuid, case: Uuid) -> laravel::Result<bool> {
    let changed = one(account, id)
        .filter(is_kept() & col("released_in").is_null())
        .update(values! { released_at: now(), released_in: case })
        .await?;
    Ok(changed > 0)
}

/// Undo [`release`], unless the name is free by now.
pub async fn give_back(account: Uuid, id: Uuid, case: Uuid) -> laravel::Result<bool> {
    let changed = one(account, id)
        .filter(is_kept() & col("released_in").eq(case))
        .update(values! { released_at: None::<Timestamp>, released_in: None::<Uuid>, appealed_in: None::<Uuid> })
        .await?;
    Ok(changed > 0)
}

/// The account appeals: what was released in this case, and isn't free yet, is nobody else's before the answer.
pub async fn wait_for_answer(account: Uuid, case: Uuid) -> laravel::Result<()> {
    table()
        .filter(col("account_id").eq(account) & col("released_in").eq(case) & is_kept())
        .update(values! { appealed_in: case })
        .await?;
    Ok(())
}

/// The answer is no. What waited for it is free when its 7 days are over, which can be at once.
pub async fn answered(account: Uuid, case: Uuid) -> laravel::Result<()> {
    table()
        .filter(col("account_id").eq(account) & col("appealed_in").eq(case))
        .update(values! { appealed_in: None::<Uuid> })
        .await?;
    Ok(())
}

/// Freeze a name that an account has.
pub async fn freeze(account: Uuid, id: Uuid, case: Uuid) -> laravel::Result<bool> {
    let changed = one(account, id)
        .filter(is_held() & col("frozen_in").is_null())
        .update(values! { frozen_in: case })
        .await?;
    Ok(changed > 0)
}

/// Undo [`freeze`].
pub async fn unfreeze(account: Uuid, id: Uuid, case: Uuid) -> laravel::Result<bool> {
    let changed = one(account, id)
        .filter(col("frozen_in").eq(case))
        .update(values! { frozen_in: None::<Uuid> })
        .await?;
    Ok(changed > 0)
}

/// Whether the account has the name or can take it back.
pub async fn is_theirs(account: Uuid, id: Uuid) -> laravel::Result<bool> {
    one(account, id)
        .use_write_connection()
        .filter(is_kept() & col("released_in").is_null())
        .exists()
        .await
}

/// The cases in which a name was frozen that is still frozen.
pub fn frozen_in() -> Builder {
    table().select(["frozen_in"]).filter(col("frozen_in").is_not_null())
}

/// Names that were released in a case and can still come back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Released {
    /// The end of the first one's 7 days, or of its year if it has had a site.
    pub free_from: Timestamp,
    /// They aren't free before an appeal is answered either.
    pub waits: bool,
}

/// What was released in this case, if any of it can still come back.
pub async fn released_in(account: Uuid, case: Uuid) -> laravel::Result<Option<Released>> {
    #[derive(db::FromRow)]
    struct Row {
        released_at: Timestamp,
        appealed_in: Option<Uuid>,
        had_site: bool,
    }
    let rows: Vec<Row> = table()
        .use_write_connection()
        .select(["released_at", "appealed_in", "had_site"])
        .filter(col("account_id").eq(account) & col("released_in").eq(case) & is_kept())
        .get()
        .await?;
    let until = |row: Row| Released {
        free_from: row.released_at + super::kept_for(row.had_site),
        waits: row.appealed_in.is_some(),
    };
    Ok(rows.into_iter().map(until).min_by_key(|one| one.free_from))
}

fn held_by(account: Uuid) -> Builder {
    table()
        .use_write_connection()
        .filter(col("account_id").eq(account) & is_held())
}

fn one(account: Uuid, id: Uuid) -> Builder {
    table().filter(col("id").eq(id) & col("account_id").eq(account))
}
