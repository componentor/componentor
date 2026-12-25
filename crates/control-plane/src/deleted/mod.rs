//! Deleting people again after a restored backup (record 0007, Decision 13).
//!
//! A backup brings back whoever was deleted after it was made. So the IDs of deleted accounts are also kept in a
//! folder outside the database (`files.rs`). [`look`] reads it at every start and once an hour, and deletes whoever is
//! back.
//!
//! - An account gets on the list only after its deletion is final. The other way round, a deletion that failed could
//!   later delete someone who still has an account.
//! - The table `deleted_accounts` holds the same, written together with the deletion. So [`look`] can add what is
//!   missing on the list: after a crash, on a full disk, or when the folder is lost.
//! - Each entry is signed with the app's key. A file that anything else wrote, or that was changed, deletes nobody.
//! - Copies of the app can share a folder or have one each: what one of them reads, the others get through the table.

mod files;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use laravel::config::{Section, config};
use laravel::db::{self, Builder, col, values};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;
use laravel::{foundation, task};

use crate::audit::{self, Action};
use crate::leaving::is_missed;
use crate::people;
use crate::session::now;

const DAY: Duration = Duration::from_hours(24);

/// How long an account stays on the list: a month longer than the oldest backup.
pub const LISTED_FOR: Duration = DAY.saturating_mul(396);

#[derive(Section)]
struct Settings {
    /// Where the list is. Empty means `storage/app/deleted-accounts`.
    #[env("DELETED_ACCOUNTS_DIR", default = "")]
    folder: String,
}

/// Where the list is.
pub fn folder() -> PathBuf {
    let config = config();
    match config.section::<Settings>().folder.trim() {
        "" => config.app.storage_path("app/deleted-accounts"),
        folder => PathBuf::from(folder),
    }
}

/// What was wrong when this copy of the app looked the last time, for the staff page.
#[derive(Debug, Default)]
pub struct Trouble(Mutex<Vec<String>>);

impl Trouble {
    pub fn now(&self) -> Vec<String> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn is(&self, problems: Vec<String>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = problems;
    }
}

/// Note that this account is deleted. Call it in the transaction that deletes it.
pub(crate) async fn remember(person: Uuid) -> laravel::Result<()> {
    let today = day_of(now())?;
    keep_in_table(person, today).await?;
    db::after_commit(async move || {
        // A test or a command on the server leaves it to the next look.
        if foundation::host().is_some_and(|host| host.is_server())
            && let Err(error) = list(person, today).await
        {
            tracing::error!("a deleted account isn't on the list outside the database yet: {error}");
        }
        Ok(())
    })
    .await
}

/// Compare the list with the database: delete again whoever is back, and add who is missing. Says in the log and on
/// the staff page what is wrong. Safe to run from several copies of the app at once.
pub async fn look() -> laravel::Result<()> {
    let mut problems = Vec::new();
    let done = compare(&mut problems).await;
    if let Err(error) = &done {
        problems.push(format!(
            "The list of deleted accounts outside the database couldn’t be read or written, so a restored backup would bring deleted people back: {error}"
        ));
    }
    for problem in &problems {
        tracing::error!("{problem}");
    }
    laravel::resolve::<Trouble>().await?.is(problems);
    Ok(())
}

async fn compare(problems: &mut Vec<String>) -> laravel::Result<()> {
    let place = folder();
    let read = task::spawn_blocking(move || files::read(&folder())).await??;
    let known = in_table().await?;
    if read.is_new {
        // Nobody can tell a lost folder from the first start with certainty.
        tracing::warn!(
            "the list of deleted accounts at {} is new. If a backup was restored and the folder was there before, bring it back: without it, people who were deleted after the backup stay",
            place.display()
        );
    }

    let too_old = now() - LISTED_FOR;
    let mut listed = BTreeMap::new();
    let mut not_ours = 0;
    for (person, text) in read.entries {
        match check(person, &text)? {
            Some(day) if day < too_old => unlist(person).await?,
            Some(day) => {
                listed.insert(person, day);
            }
            // The table knows better, and it's written again below.
            None if known.contains_key(&person) => {}
            None => not_ours += 1,
        }
    }
    if not_ours > 0 {
        problems.push(format!(
            "Files on the list of deleted accounts that aren’t signed with this app’s key, or were changed: {not_ours}. They delete nobody. Was APP_KEY replaced without APP_PREVIOUS_KEYS?"
        ));
    }

    let mut stay = 0;
    for person in are_back(&listed).await? {
        match delete_again(person, listed[&person]).await {
            Ok(true) => tracing::warn!("an account that was deleted came back with a backup, and is deleted again"),
            Ok(false) => stay += 1,
            // One that fails holds nobody else up, and is tried again the next time.
            Err(error) => {
                stay += 1;
                tracing::error!("an account that is back couldn't be deleted again: {error}");
            }
        }
    }
    if stay > 0 {
        problems.push(format!(
            "Deleted accounts that are back, and that the app can’t delete again: {stay}. Either the person is the only owner of an organization, or the log says why."
        ));
    }

    for (person, day) in &listed {
        if !known.contains_key(person) {
            keep_in_table(*person, *day).await?;
        }
    }
    for (person, day) in known {
        if day >= too_old && !listed.contains_key(&person) {
            list(person, day).await?;
        }
    }
    table().filter(col("deleted_on").lt(too_old)).delete().await?;
    Ok(())
}

/// Which of these have an account.
async fn are_back(listed: &BTreeMap<Uuid, Timestamp>) -> laravel::Result<Vec<Uuid>> {
    let mut back = Vec::new();
    let listed: Vec<Uuid> = listed.keys().copied().collect();
    // Databases take only so many values in one question.
    for some in listed.chunks(500) {
        let some: Vec<Uuid> = db::table("people")
            .use_write_connection()
            .filter(col("id").is_in(some.to_vec()))
            .pluck("id")
            .await?;
        back.extend(some);
    }
    Ok(back)
}

/// Says whether the account is gone.
async fn delete_again(person: Uuid, day: Timestamp) -> laravel::Result<bool> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        if people::lock(person).await?.is_none() {
            return Ok(true);
        }
        let made: Option<Timestamp> = db::table("people")
            .filter(col("id").eq(person))
            .value("created_at")
            .await?;
        // An ID is never used twice, so nobody can have been deleted before their account was made.
        if made.is_none_or(|made| made >= day + DAY) || is_missed(person).await? {
            return Ok(false);
        }
        // With the day that it really was deleted.
        keep_in_table(person, day).await?;
        people::delete(person).await?;
        audit::record_by_app(person, Action::DeletedAgain).await?;
        Ok(true)
    })
    .await
}

/// Put an account on the list outside the database.
async fn list(person: Uuid, day: Timestamp) -> laravel::Result<()> {
    let text = entry(person, day)?;
    let folder = folder();
    task::spawn_blocking(move || files::add(&folder, person, &text)).await??;
    Ok(())
}

async fn unlist(person: Uuid) -> laravel::Result<()> {
    let folder = folder();
    task::spawn_blocking(move || files::remove(&folder, person)).await??;
    Ok(())
}

const SIGNED_FOR: &str = "deleted-account";

fn entry(person: Uuid, day: Timestamp) -> laravel::Result<String> {
    let day = day.strftime("%Y-%m-%d").to_string();
    let signature = componentor_accounts::keyed_hash(SIGNED_FOR, &format!("{person} {day}"))?;
    Ok(format!("{day}\n{signature}\n"))
}

/// The day in a file about this account, if we wrote it.
fn check(person: Uuid, text: &str) -> laravel::Result<Option<Timestamp>> {
    let Some((day, signature)) = text.trim_end().split_once('\n') else {
        return Ok(None);
    };
    let ours = componentor_accounts::keyed_hashes(SIGNED_FOR, &format!("{person} {day}"))?;
    if !ours.iter().any(|ours| ours == signature) {
        return Ok(None);
    }
    day.parse::<Date>().ok().map(start_of).transpose()
}

fn day_of(at: Timestamp) -> laravel::Result<Timestamp> {
    start_of(at.to_zoned_datetime(TimeZone::UTC).date())
}

fn start_of(day: Date) -> laravel::Result<Timestamp> {
    Ok(day.to_zoned_datetime(TimeZone::UTC)?.timestamp())
}

async fn in_table() -> laravel::Result<BTreeMap<Uuid, Timestamp>> {
    #[derive(db::FromRow)]
    struct Row {
        person_id: Uuid,
        deleted_on: Timestamp,
    }
    let rows: Vec<Row> = table()
        .use_write_connection()
        .select(["person_id", "deleted_on"])
        .get()
        .await?;
    Ok(rows.into_iter().map(|row| (row.person_id, row.deleted_on)).collect())
}

async fn keep_in_table(person: Uuid, day: Timestamp) -> laravel::Result<()> {
    table()
        .insert_or_ignore(values! { person_id: person, deleted_on: day })
        .await?;
    Ok(())
}

fn table() -> Builder {
    db::table("deleted_accounts")
}
