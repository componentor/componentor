//! Appeals against a decision of staff (record 0003, Decisions 51 and 52). One for each decision, in writing.
//!
//! What can be appealed is a row in a table of its own: a block, or a decision about site names. Both tables have the
//! same columns for it: `appeal`, `appealed_at`, `appeal_answer`, `appeal_decided_by` and `appeal_decided_at`.
//! Whoever calls this holds the lock on what the row is about.

use std::time::Duration;

use laravel::db::{Builder, values};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::session::now;
use crate::staff;

/// How soon we answer.
pub const ANSWER_WITHIN: Duration = Duration::from_hours(14 * 24);

/// The last day for an answer, if an appeal waits for one.
#[must_use]
pub fn answer_due(appealed_at: Option<Timestamp>, decided_at: Option<Timestamp>) -> Option<Timestamp> {
    if decided_at.is_some() {
        return None;
    }
    appealed_at.map(|at| at + ANSWER_WITHIN)
}

/// Who can say no to an appeal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decides {
    /// Anyone on the staff but the one who made the decision.
    SomeoneElse,
    /// There's nobody else, so whoever made the decision looks again.
    TheSamePerson,
}

/// `concerned` are people the decision is about. If they are staff too, they can't decide either.
pub async fn who_decides(decided_by: Uuid, concerned: &[Uuid]) -> laravel::Result<Decides> {
    let not_these = [&[decided_by], concerned].concat();
    Ok(match staff::is_there_another_than(&not_these).await? {
        true => Decides::SomeoneElse,
        false => Decides::TheSamePerson,
    })
}

/// Save what someone wrote. `text` is what [`words`](crate::words::words) made of it.
pub(crate) async fn write(row: Builder, text: &str) -> laravel::Result<()> {
    row.update(values! { appeal: text, appealed_at: now() }).await?;
    Ok(())
}

/// Say no, with a reason.
pub(crate) async fn reject(row: Builder, by: Uuid, answer: &str) -> laravel::Result<()> {
    row.update(values! { appeal_answer: answer, appeal_decided_by: by, appeal_decided_at: now() })
        .await?;
    Ok(())
}

/// Say yes. The reason is with what was undone, so the answer stays empty.
pub(crate) async fn grant(row: Builder, by: Uuid) -> laravel::Result<()> {
    row.update(values! { appeal_decided_by: by, appeal_decided_at: now() })
        .await?;
    Ok(())
}
