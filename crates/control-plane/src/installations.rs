//! Counting the installations of Componentor (record 0008, Decision 17).
//!
//! Each tells us once a day a random number that it made for this only, and its version. We keep the number with the
//! first and the last day we heard it, and delete it 90 days after the last. How many there were each day stays.
//!
//! Anybody can call, so the numbers are only as true as the callers. The limits keep one connection from adding many,
//! and everybody together from filling the disk. An address is never stored: the limits count a keyed hash of it for a
//! day, as for signing in (record 0003, Decisions 29 and 31).
//!
//! **A limit only ends the counting.** Whoever is over one still hears the newest version. Otherwise a stranger could use
//! up a limit, and keep sites from hearing about security updates. So that this costs the database nothing in a flood,
//! [`Uncounted`] remembers who is over a limit.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use componentor_migrations::Release;
use laravel::config::Config;
use laravel::db::{self, Builder, Row, col, values};
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::config::installations::Installations;
use crate::legal::Edition;
use crate::people::TRIES;
use crate::rate_limits::{self, Limit};
use crate::session::now;

const DAY: Duration = Duration::from_hours(24);
/// How long a number is kept after its last call.
pub const KEPT_FOR_DAYS: u64 = 90;

/// Calls from one address. A whole company, or a hosting company, can share one.
pub const CALLS: Limit = Limit::new("installation-calls", 300, Duration::from_hours(1));
/// Numbers from one address that we haven't heard before.
pub const NEW: Limit = Limit::new("installation-new", 50, DAY);
/// New numbers in a day from everybody together. More than this isn't people installing something.
pub const MOST_NEW_IN_A_DAY: i64 = 20_000;

/// The most a call can have, in bytes. The longest that is right has about 100.
pub const LONGEST: usize = 256;

/// Whether installations may call. It's decided when the app starts.
#[derive(Debug, Clone, Copy)]
pub struct Counted(pub bool);

impl Counted {
    /// Nobody is counted before the policy says so, whatever the settings are.
    #[must_use]
    pub fn at_the_start(config: &Config) -> Self {
        let is_wanted = config.section::<Installations>().is_open;
        Self(is_wanted && Edition::at_the_start(config).tells_about_counting())
    }
}

/// What an installation says. Anything else in it is refused, so that nobody ever sends us more by mistake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    number: String,
    version: Release,
}

impl Report {
    pub fn read(body: &[u8]) -> Option<Self> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Sent {
            number: String,
            version: String,
        }
        if body.len() > LONGEST {
            return None;
        }
        let sent: Sent = serde_json::from_slice(body).ok()?;
        let is_number = sent.number.len() == 32
            && sent
                .number
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
        let version = sent.version.parse().ok()?;
        is_number.then_some(Self {
            number: sent.number,
            version,
        })
    }
}

/// Who isn't counted for now, in the memory of this copy of the app. Asking it costs the database nothing.
///
/// An address is only a keyed hash here too.
#[derive(Debug, Default)]
pub struct Uncounted(Mutex<Known>);

#[derive(Debug, Default)]
struct Known {
    /// Who is over a limit, as [`rate_limits::counted_for`] has it, and until when.
    over: HashMap<String, Timestamp>,
    /// The last day that had [`MOST_NEW_IN_A_DAY`].
    full: Option<String>,
}

/// How many connections [`Uncounted`] knows, or a flood from many could fill the memory. The rest
/// ask the database.
const MOST_REMEMBERED: usize = 10_000;

impl Uncounted {
    fn known(&self) -> std::sync::MutexGuard<'_, Known> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn is_over(&self, who: &str) -> bool {
        self.known().over.get(who).is_some_and(|until| *until > now())
    }

    fn remember(&self, who: String, wait: Duration) {
        let mut known = self.known();
        if known.over.len() >= MOST_REMEMBERED {
            known.over.retain(|_, until| *until > now());
        }
        if known.over.len() < MOST_REMEMBERED {
            known.over.insert(who, now() + wait);
        }
    }

    fn is_full(&self, day: &str) -> bool {
        self.known().full.as_deref() == Some(day)
    }

    fn remember_full(&self, day: &str) {
        self.known().full = Some(day.to_owned());
    }

    /// Forget those whose time is over.
    fn clean_up(&self) {
        self.known().over.retain(|_, until| *until > now());
    }
}

/// Count a call, unless a limit is reached. It counts once a day, however often it comes. Says whether it was let
/// through.
pub async fn count(report: &Report, ip: IpAddr) -> laravel::Result<bool> {
    let uncounted = laravel::resolve::<Uncounted>().await?;
    let caller = rate_limits::counted_for(CALLS, ip)?;
    if uncounted.is_over(&caller) {
        return Ok(false);
    }
    if let Err(too_many) = rate_limits::attempt(CALLS, ip).await? {
        uncounted.remember(caller, too_many.wait);
        return Ok(false);
    }
    let today = day(now());
    let is_known = one(report).use_write_connection().exists().await?;
    if !is_known && !may_be_new(&uncounted, ip, &today).await? {
        return Ok(false);
    }
    let version = report.version.to_string();
    db::transaction_with_attempts(TRIES, async |_| {
        let added = installations()
            .insert_or_ignore(values! {
                number: report.number.clone(), version: version.clone(), first_day: today.clone(), last_day: today.clone(),
            })
            .await?;
        let heard = if added == 1 {
            1
        } else {
            // Of several calls at the same moment, only one changes the day.
            let heard = one(report)
                .filter(col("last_day").lt(&today))
                .update(values! { last_day: today.clone(), version: version.clone() })
                .await?;
            if heard == 0 {
                one(report)
                    .filter(col("version").ne(&version))
                    .update(values! { version: version.clone() })
                    .await?;
            }
            heard
        };
        if heard == 0 {
            return Ok(());
        }
        days()
            .insert_or_ignore(values! { day: today.clone(), heard: 0, first_heard: 0 })
            .await?;
        let first = i64::from(added == 1);
        days()
            .filter(col("day").eq(&today))
            .update(values! { heard: col("heard") + 1, first_heard: col("first_heard") + first })
            .await?;
        Ok(())
    })
    .await?;
    Ok(true)
}

/// Whether a number that we haven't heard before may be added.
async fn may_be_new(uncounted: &Uncounted, ip: IpAddr, today: &str) -> laravel::Result<bool> {
    let caller = rate_limits::counted_for(NEW, ip)?;
    if uncounted.is_full(today) || uncounted.is_over(&caller) {
        return Ok(false);
    }
    let new: Option<i64> = days().filter(col("day").eq(today)).value("first_heard").await?;
    if new.is_some_and(|new| new >= MOST_NEW_IN_A_DAY) {
        uncounted.remember_full(today);
        tracing::warn!("{MOST_NEW_IN_A_DAY} new installations called today, so no more of them are counted");
        return Ok(false);
    }
    if let Err(too_many) = rate_limits::attempt(NEW, ip).await? {
        uncounted.remember(caller, too_many.wait);
        return Ok(false);
    }
    Ok(true)
}

/// What staff see.
#[derive(Debug, Default, Serialize)]
pub struct Numbers {
    /// Those that called in the last 7 days. The best number for how many are in use.
    pub week: u64,
    pub month: u64,
    /// All that we still know of.
    pub known: u64,
    /// Every number that was ever heard.
    pub ever: i64,
    /// Of those that called in the last 7 days, the most common first.
    pub versions: Vec<Version>,
    /// The last 30 days that somebody called on, the newest first.
    pub days: Vec<Day>,
}

#[derive(Debug, Serialize)]
pub struct Version {
    pub version: String,
    pub count: i64,
}

#[derive(Debug, Serialize, db::FromRow)]
pub struct Day {
    pub day: String,
    pub heard: i64,
    pub first_heard: i64,
}

/// How many versions are listed. Anybody can make one up.
const VERSIONS: u64 = 20;

pub async fn numbers() -> laravel::Result<Numbers> {
    let since = |days: u64| col("last_day").gt(day(now() - DAY * u32::try_from(days).unwrap_or(u32::MAX)));
    let versions = installations()
        .filter(since(7))
        .select((col("version"), db::raw!("COUNT(*)").alias("found")))
        .group_by([col("version")])
        .order_by(db::raw!("COUNT(*)").desc())
        .order_by(col("version").desc())
        .limit(VERSIONS)
        .into_query()
        .select()
        .await?;
    let read = |row: &Row| {
        Ok(Version {
            version: row.try_get("version")?,
            count: row.try_get("found")?,
        })
    };
    let all: Vec<i64> = days().pluck("first_heard").await?;
    Ok(Numbers {
        week: installations().filter(since(7)).count().await?,
        month: installations().filter(since(30)).count().await?,
        known: installations().count().await?,
        ever: all.iter().sum(),
        versions: versions.iter().map(read).collect::<laravel::Result<_>>()?,
        days: days().order_by(col("day").desc()).limit(30).get().await?,
    })
}

/// Safe to run from several copies of the app at once.
pub async fn clean_up() -> laravel::Result<()> {
    let last = day(now() - Duration::from_hours(24 * KEPT_FOR_DAYS));
    installations().filter(col("last_day").le(last)).delete().await?;
    laravel::resolve::<Uncounted>().await?.clean_up();
    Ok(())
}

/// The day of a moment, in UTC, such as `2026-12-23`. In this form later days are also larger texts.
fn day(at: Timestamp) -> String {
    at.to_string().chars().take(10).collect()
}

fn one(report: &Report) -> Builder {
    installations().filter(col("number").eq(report.number.clone()))
}

fn installations() -> Builder {
    db::table("installations")
}

fn days() -> Builder {
    db::table("installation_days")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_has_a_number_and_a_version_and_nothing_else() {
        let number = "0123456789abcdef0123456789abcdef";
        let good = format!(r#"{{"number":"{number}","version":"0.1.0"}}"#);
        assert!(Report::read(good.as_bytes()).is_some());
        let long = format!("{good}{}", " ".repeat(LONGEST));
        for wrong in [
            String::new(),
            "[]".into(),
            good.replace("0123", "012"),
            good.replace("abcdef", "ABCDEF"),
            good.replace("abcdef", "abcdeg"),
            good.replace("0.1.0", "0.1"),
            good.replace("0.1.0", "0.1.0-beta"),
            good.replace("0.1.0", "<b>"),
            good.replace('}', r#","address":"https://a.example"}"#),
            good.replace('"', "'"),
            long,
        ] {
            assert_eq!(Report::read(wrong.as_bytes()), None, "{wrong}");
        }
    }
}
