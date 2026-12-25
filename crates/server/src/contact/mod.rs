//! Once a day, a site tells componentor.com that it's there, so that installations can be counted (record 0008,
//! Decision 17).
//!
//! It sends a random number that was made for this only, and its version. Nothing else: not its address, its name, its
//! content, who uses it, or how it's set up. It hears which version is the newest, and tells the administrators.
//!
//! | Nothing is sent | Because |
//! |---|---|
//! | before the site is set up, or after someone turned it off | the row in `contact` is made by the setup, and says what was chosen |
//! | by a site from before there was a choice | it has no such row |
//! | when `COMPONENTOR_CONTACT` is `off` | [`Contact`] |
//! | by `cargo dev`, by tests, or anywhere but in production | [`may_call`] |
//! | by a command, such as the one that restores a backup | only a server has ticks |
//!
//! **The number belongs to this place, and not to the content.** `restore` never takes over the one from the backup. It
//! keeps the number and the choice of the site that was here, so a site that goes back to a backup is still counted
//! once. A backup that is restored where there was no site gets a number of its own, because the site it's from may go
//! on elsewhere. See [`keep_to_place`].

mod office;

use std::time::Duration;

use componentor_accounts::audit::{self, Action, By};
use componentor_accounts::people::TRIES;
use componentor_accounts::session::{hex, now};
use componentor_core::Error;
use componentor_core::access::roles::MANAGE_OPTIONS;
use componentor_core::access::users::Standing;
use componentor_migrations::Release;
use componentor_store_laravel::LaravelStore;
use laravel::config::config;
use laravel::container::Inject;
use laravel::db::{self, Builder, Connection, FromRow, col, values};
use laravel::time::Timestamp;

pub use office::{ADDRESS, Office, Report, Web};

use crate::changes::id;
use crate::config::contact::Contact;

const TABLE: &str = "contact";
/// The only row.
const ONE: i32 = 1;
const DAY: i64 = 24 * 60 * 60;
/// The first call comes at some moment in this time after the choice, and the next ones a day apart. So each site has
/// its own time of day, and whoever changes their mind at once has sent nothing.
const FIRST_WITHIN: u64 = 60 * 60;

/// The version of this program.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, FromRow)]
struct Row {
    allowed: bool,
    number: Option<String>,
    next_at: Timestamp,
    newest: Option<String>,
}

/// What the settings show.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct State {
    /// Whether the site may, whatever the server says.
    pub allowed: bool,
    /// Once it has been made.
    pub number: Option<String>,
}

/// Whether `COMPONENTOR_CONTACT` leaves the choice to the site.
#[must_use]
pub fn is_offered() -> bool {
    config().section::<Contact>().allowed
}

/// Whether this program may call at all. One that was built to work on Componentor never does, whatever its settings
/// say.
fn may_call() -> bool {
    is_real(cfg!(debug_assertions), config().app.env.is_production(), is_offered())
}

const fn is_real(is_for_developers: bool, is_production: bool, is_offered: bool) -> bool {
    !is_for_developers && is_production && is_offered
}

fn row() -> Builder {
    db::table(TABLE).filter(col("id").eq(ONE))
}

async fn read() -> laravel::Result<Option<Row>> {
    row().use_write_connection().first().await
}

pub async fn state() -> laravel::Result<State> {
    let row = read().await?;
    Ok(State {
        allowed: row.as_ref().is_some_and(|row| row.allowed),
        number: row.and_then(|row| row.number),
    })
}

/// The newest version, if it's newer than this one. Only for administrators.
pub async fn newer() -> laravel::Result<Option<Release>> {
    if !is_offered() {
        return Ok(None);
    }
    let newest = read().await?.filter(|row| row.allowed).and_then(|row| row.newest);
    let newest = newest.and_then(|newest| newest.parse::<Release>().ok());
    let this: Release = VERSION.parse()?;
    Ok(newest.filter(|newest| *newest > this))
}

/// What was chosen during setup, in its transaction.
pub async fn choose_first(allowed: bool) -> laravel::Result<()> {
    db::table(TABLE)
        .insert(values! { id: ONE, allowed: allowed, next_at: first_time()? })
        .await?;
    Ok(())
}

/// Turn it on or off. Fails with [`Error::NotAllowed`] for someone who may not change the site's settings.
pub async fn choose(by: By, allowed: bool) -> laravel::Result<()> {
    db::transaction_with_attempts(TRIES, async |_| {
        if !Standing::of(&LaravelStore::new(), id(by.person))
            .await?
            .has(MANAGE_OPTIONS)
        {
            return Err(Error::NotAllowed("this takes the right to change the site's settings".into()).into());
        }
        let first = first_time()?;
        db::table(TABLE)
            .insert_or_ignore(values! { id: ONE, allowed: false, next_at: first })
            .await?;
        // The number stays, so that a site that is turned off and on again isn't counted twice.
        let changed = row()
            .filter(col("allowed").ne(allowed))
            .update(values! { allowed: allowed, next_at: first, newest: None::<String> })
            .await?;
        if changed == 0 {
            return Ok(());
        }
        let action = if allowed { Action::ContactOn } else { Action::ContactOff };
        audit::record(by, action, None, None).await
    })
    .await
}

fn first_time() -> laravel::Result<Timestamp> {
    let mut random = [0; 8];
    getrandom::fill(&mut random).map_err(std::io::Error::from)?;
    Ok(now() + Duration::from_secs(u64::from_ne_bytes(random) % FIRST_WITHIN))
}

/// Call if it's time. Nobody waits for this, and nobody hears about it when it fails: it's tried again the next day.
pub async fn call_if_due(office: Inject<dyn Office>) -> laravel::Result<()> {
    if may_call() { call(&*office).await } else { Ok(()) }
}

/// Call if it's time, whatever this program is. For tests.
pub async fn call(office: &dyn Office) -> laravel::Result<()> {
    let Some(number) = take_turn().await? else {
        return Ok(());
    };
    let report = Report {
        number: number.clone(),
        version: VERSION.to_owned(),
    };
    let Some(newest) = office.call(&report).await else {
        return Ok(());
    };
    // Someone may have turned it off meanwhile.
    row()
        .filter(col("number").eq(number) & col("allowed").eq(true))
        .update(values! { newest: newest.to_string() })
        .await?;
    Ok(())
}

/// The number to call with, if it's time. Of several copies of the server, only one gets it.
async fn take_turn() -> laravel::Result<Option<String>> {
    let Some(row) = read().await?.filter(|row| row.allowed && row.next_at <= now()) else {
        return Ok(None);
    };
    // A computer that was off for days calls once, and then again at its own time.
    let days = (now().as_second() - row.next_at.as_second()) / DAY + 1;
    let next = Timestamp::from_second(row.next_at.as_second() + days * DAY)?;
    let number = match row.number {
        Some(number) => number,
        None => new_number()?,
    };
    let taken = self::row()
        .filter(col("allowed").eq(true) & col("next_at").eq(row.next_at))
        .update(values! { next_at: next, number: number.clone() })
        .await?;
    Ok((taken == 1).then_some(number))
}

/// 128 random bits. Nothing else can be worked out from it, and nothing else uses it.
fn new_number() -> laravel::Result<String> {
    let mut random = [0; 16];
    getrandom::fill(&mut random).map_err(std::io::Error::from)?;
    Ok(hex(&random))
}

/// The place that a backup is restored to.
#[derive(Debug, Clone, Copy)]
pub enum Here<'a> {
    /// No site, or a new one that nobody has set up.
    Nothing,
    Site(&'a Connection),
    /// A site that can't be read any more.
    Unreadable,
}

/// Give a restored database, which is up to date, what belongs to its place: the number and the choice of the site
/// that is here now. Where there was none, the choice from the backup stays, and the number goes.
///
/// A site that was never asked, or that can't tell any more, isn't counted, whatever the backup says. Somebody can turn
/// it on there.
pub async fn keep_to_place(restored: &Connection, here: Here<'_>) -> laravel::Result<()> {
    let table = || restored.table(TABLE);
    let nobodys = values! { number: None::<String>, newest: None::<String>, next_at: first_time()? };
    let old = match here {
        Here::Nothing => {
            table().update(nobodys).await?;
            return Ok(());
        }
        Here::Unreadable => None,
        Here::Site(db) => row_of(db).await.unwrap_or_else(|error| {
            tracing::debug!(%error, "the site that is replaced doesn't say whether it's counted");
            None
        }),
    };
    if let Some(old) = old {
        table().delete().await?;
        let row = values! { id: ONE, allowed: old.allowed, number: old.number, next_at: old.next_at };
        table().insert(row).await?;
    } else {
        table().update(nobodys.set("allowed", false)).await?;
    }
    Ok(())
}

async fn row_of(db: &Connection) -> laravel::Result<Option<Row>> {
    if !db.schema().has_table(TABLE).await? {
        return Ok(None);
    }
    db.table(TABLE).first().await
}

#[cfg(test)]
mod tests {
    use super::is_real;

    #[test]
    fn only_a_released_program_in_production_calls() {
        for (is_for_developers, is_production, is_offered) in [
            (true, true, true),
            (false, false, true),
            (false, true, false),
            (true, false, false),
        ] {
            assert!(!is_real(is_for_developers, is_production, is_offered));
        }
        assert!(is_real(false, true, true));
    }
}
