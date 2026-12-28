//! Amounts that are counted in the database, in short periods: a row for each period and not for each call.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use componentor_accounts::notes;
use componentor_accounts::rate_limits::TooMany;
use componentor_accounts::session::now;
use laravel::db::{self, Builder, Row, col, values};
use laravel::str::Uuid;

/// Into how many periods a limit's time is divided.
const PERIODS: u64 = 20;
const ATTEMPTS: u32 = 5;
/// The longest time of any limit, after which an amount says nothing.
const LONGEST: Duration = Duration::from_hours(24);

/// At most `most` within any time of the length `within`, and up to a twentieth of that longer.
#[derive(Debug, Clone, Copy)]
pub(super) struct Amount {
    /// Its name in the database. It differs from every other one's.
    name: &'static str,
    most: u64,
    within: Duration,
}

impl Amount {
    pub const fn new(name: &'static str, most: u64, within: Duration) -> Self {
        assert!(within.as_secs() <= LONGEST.as_secs(), "amounts are kept only for a day");
        assert!(
            within.as_secs().is_multiple_of(PERIODS),
            "its periods are whole seconds"
        );
        Self { name, most, within }
    }

    const fn period(self) -> i64 {
        (self.within.as_secs() / PERIODS).cast_signed()
    }
}

/// What was counted, and can be taken back when nothing came of it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Spent {
    amount: Amount,
    person: Uuid,
    /// When its period began, in seconds.
    since: i64,
    by: i64,
}

impl Spent {
    /// Count it. How many rows that changed: none when there is no row for its period yet.
    async fn add(self) -> laravel::Result<u64> {
        self.row().update(values! { amount: col("amount") + self.by }).await
    }

    pub async fn take_back(self) -> laravel::Result<()> {
        self.row().update(values! { amount: col("amount") - self.by }).await?;
        Ok(())
    }

    fn row(self) -> Builder {
        let its = col("person_id").eq(self.person) & col("what").eq(self.amount.name) & col("since").eq(self.since);
        amounts().filter(its)
    }
}

/// Count `by` more for a person, whatever comes of it.
pub(super) async fn note(amount: Amount, person: Uuid, by: u64) -> laravel::Result<Spent> {
    let now = now().as_second();
    let period = amount.period();
    let spent = Spent {
        amount,
        person,
        since: now - now.rem_euclid(period),
        by: i64::try_from(by)?,
    };
    if spent.add().await? == 0 {
        // It's the first in its period. MySQL sometimes cancels one of several that make a row in the same place at once.
        db::transaction_with_attempts(ATTEMPTS, async |_| {
            amounts()
                .insert_or_ignore(values! { person_id: person, what: amount.name, since: spent.since, amount: 0 })
                .await
        })
        .await?;
        spent.add().await?;
    }
    Ok(spent)
}

/// Count `by` more for a person. What is refused doesn't count, so waiting always helps.
///
/// It's written before all is added up. So of several at the same moment, no more than the limit get through.
pub(super) async fn spend(amount: Amount, person: Uuid, by: u64) -> laravel::Result<Result<Spent, TooMany>> {
    let spent = note(amount, person, by).await?;
    if let Err(too_many) = room_for(amount, person, 0).await? {
        spent.take_back().await?;
        return Ok(Err(too_many));
    }
    Ok(Ok(spent))
}

/// What is allowed already and isn't in the database yet.
static NOT_WRITTEN: LazyLock<Mutex<HashMap<(&'static str, Uuid), u64>>> = LazyLock::new(Mutex::default);

fn not_written() -> MutexGuard<'static, HashMap<(&'static str, Uuid), u64>> {
    NOT_WRITTEN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn is_written(key: (&'static str, Uuid), many: u64) {
    let mut all = not_written();
    if let Some(left) = all.get_mut(&key) {
        *left = left.saturating_sub(many);
        if *left == 0 {
            all.remove(&key);
        }
    }
}

/// Count one more for a person who only reads. It's written down after the answer, so that nobody who reads waits for
/// those who write (record 0012, Decision 30). Until then this server counts it by itself, and if it can't be written,
/// the next one tries again. Another server hears of it a moment later.
pub(super) async fn spend_afterwards(amount: Amount, person: Uuid) -> laravel::Result<Result<(), TooMany>> {
    let key = (amount.name, person);
    let more = {
        let mut all = not_written();
        let more = all.entry(key).or_default();
        *more += 1;
        *more
    };
    if let Err(too_many) = room_for(amount, person, more).await? {
        is_written(key, 1);
        return Ok(Err(too_many));
    }
    notes::note(format!("amount {} {person}", amount.name), async move {
        loop {
            let many = not_written().get(&key).copied().unwrap_or_default();
            if many == 0 {
                return Ok(());
            }
            note(amount, person, many).await?;
            is_written(key, many);
        }
    });
    Ok(Ok(()))
}

/// Whether `more` still fits into what a person may.
pub(super) async fn room_for(amount: Amount, person: Uuid, more: u64) -> laravel::Result<Result<(), TooMany>> {
    let now = now().as_second();
    let period = amount.period();
    // A period counts until all of it is over.
    let first = now - amount.within.as_secs().cast_signed() - period;
    let rows = amounts()
        .use_write_connection()
        .filter(col("person_id").eq(person) & col("what").eq(amount.name) & col("since").gt(first))
        .order_by(col("since"))
        .into_query()
        .select()
        .await?;
    let read = |row: &Row| Ok((row.try_get::<i64>("since")?, row.try_get::<i64>("amount")?));
    let rows = rows.iter().map(read).collect::<laravel::Result<Vec<_>>>()?;
    let most = i64::try_from(amount.most.saturating_sub(more))?;
    let mut over = rows.iter().map(|(_, amount)| amount).sum::<i64>() - most;
    if over <= 0 {
        return Ok(Ok(()));
    }
    // The first moment when enough of it is so long ago that it doesn't count any more.
    let end = rows.iter().find_map(|(since, amount)| {
        over -= amount;
        (over <= 0).then_some(*since)
    });
    let wait = end.unwrap_or(now) + period + amount.within.as_secs().cast_signed() - now;
    Ok(Err(TooMany {
        wait: Duration::from_secs(wait.max(1).cast_unsigned()),
    }))
}

/// Safe to run from several copies of the server at once.
pub async fn clean_up() -> laravel::Result<()> {
    let last = now().as_second() - 2 * LONGEST.as_secs().cast_signed();
    amounts().filter(col("since").lt(last)).delete().await?;
    Ok(())
}

fn amounts() -> Builder {
    db::table("amounts")
}
