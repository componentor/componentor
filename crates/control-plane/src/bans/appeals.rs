//! Appeals against a block (record 0003, Decision 52): one for each, written on the page about it.

use laravel::db::{self, col};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use super::{BAN, Ban, bans, ending, going_on, lock_as_staff};
use crate::appeals::{self, Decides};
use crate::audit::{self, Action};
use crate::people::{self, Asker};

impl Ban {
    /// The last day for an answer, if an appeal waits for one.
    #[must_use]
    pub fn answer_due(&self) -> Option<Timestamp> {
        appeals::answer_due(self.appealed_at, self.appeal_decided_at)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Appealed {
    Done,
    /// They wrote one before.
    Already,
    /// The block was lifted a moment ago.
    NotBlocked,
    /// This browser was signed out a moment ago.
    Nobody,
}

/// Someone who is blocked says why they shouldn't be. `text` is what [`words`](crate::words::words) made of it.
pub async fn appeal(asker: Asker, text: &str) -> laravel::Result<Appealed> {
    let person = asker.by.person;
    db::transaction_with_attempts(people::TRIES, async |_| {
        if !people::lock_for(asker).await? {
            return Ok(Appealed::Nobody);
        }
        let Some(ban) = super::of(person).await? else {
            return Ok(Appealed::NotBlocked);
        };
        if ban.appealed_at.is_some() {
            return Ok(Appealed::Already);
        }
        appeals::write(bans().filter(col("id").eq(ban.id)), text).await?;
        audit::record(asker.by, Action::AppealWritten, None, None).await?;
        ending::leave_time_after_an_appeal(person).await?;
        Ok(Appealed::Done)
    })
    .await
}

/// An appeal that waits for an answer.
#[derive(Debug, Clone, db::FromRow)]
pub struct Waiting {
    pub person_id: Uuid,
    pub appealed_at: Timestamp,
}

/// Every appeal that waits, with the oldest first.
pub async fn waiting() -> laravel::Result<Vec<Waiting>> {
    going_on()
        .select(["person_id", "appealed_at"])
        .filter(col("appealed_at").is_not_null() & col("appeal_decided_at").is_null())
        .order_by(col("appealed_at"))
        .order_by(col("id"))
        .get()
        .await
}

pub async fn who_decides(ban: &Ban) -> laravel::Result<Decides> {
    // A blocked person is never staff, so there's no need to leave them out.
    appeals::who_decides(ban.banned_by, &[]).await
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejected {
    Done,
    /// Another member of staff must decide.
    NotByYou,
    /// It's decided, the block was lifted, or the account is gone.
    Over,
    /// As in [`super::Blocked`].
    NotAllowed,
}

/// Say no to an appeal, with a reason: the block stays. Saying yes is [`super::lift`].
pub async fn reject(staff: Asker, ban: &Ban, answer: &str) -> laravel::Result<Rejected> {
    let by = staff.by;
    db::transaction_with_attempts(people::TRIES, async |_| {
        if lock_as_staff(staff, ban.person_id).await?.is_none() {
            return Ok(Rejected::NotAllowed);
        }
        let this = || going_on().filter(col("id").eq(ban.id));
        let now_it_is: Option<Ban> = this().select(BAN).first().await?;
        let Some(ban) = now_it_is.filter(|ban| ban.answer_due().is_some()) else {
            return Ok(Rejected::Over);
        };
        if ban.banned_by == by.person && who_decides(&ban).await? == Decides::SomeoneElse {
            return Ok(Rejected::NotByYou);
        }
        appeals::reject(this(), by.person, answer).await?;
        audit::record(by, Action::AppealRejected, Some(ban.person_id), None).await?;
        ending::leave_time_after_an_appeal(ban.person_id).await?;
        Ok(Rejected::Done)
    })
    .await
}
