//! What plugins do by themselves at a set time (record 0019, Decision 29). Each has a row that says when it's next. The copy of
//! the site that takes the row does it, and the others don't meanwhile. A site that was away does it once, and not once for each
//! time that it missed.

use std::sync::Arc;
use std::time::Duration;

use componentor_plugin_host::limits::Purpose;
use componentor_plugin_package::Time;
use componentor_plugin_sdk::times::Due;
use laravel::db::{self, Builder, FromRow, col, values};
use laravel::now;
use laravel::str::Uuid;
use laravel::time::Timestamp;

use super::Plugins;
use super::set::Ready;
use super::store::Content;

/// Longer than a call in the background can take, so nobody else begins while it's still being done.
const HELD_FOR: Duration = Duration::from_mins(12);
const MINUTE: i64 = 60_000;
const DAY: i64 = 24 * 60;

fn times() -> Builder {
    db::table("package_times")
}

#[derive(Debug, FromRow)]
struct Row {
    slug: String,
    name: String,
    next_at: Timestamp,
}

/// The first time after `now`. With a time of day, it's at that time.
fn next(time: &Time, now: i64) -> i64 {
    let every = i64::from(time.every) * MINUTE;
    match time.at {
        Some(at) => {
            let at = i64::from(at) * MINUTE;
            at + ((now - at).div_euclid(DAY * MINUTE) + 1) * DAY * MINUTE + (every - DAY * MINUTE)
        }
        None => now + every,
    }
}

/// Whether it's at the time of day that it should be, if it has one.
fn is_at(time: &Time, when: Timestamp) -> bool {
    let of_the_day = when.as_millisecond().rem_euclid(DAY * MINUTE);
    time.at.is_none_or(|at| i64::from(at) * MINUTE == of_the_day)
}

/// Write down when each of these plugins is next, and forget the others. In the transaction that makes the set the current one.
pub(super) async fn keep(content: &Content) -> laravel::Result<()> {
    let wanted = content.plugins.iter().flat_map(|entry| {
        entry
            .times
            .iter()
            .map(|(name, time)| (entry.slug.as_str(), name.as_str(), time))
    });
    let wanted: Vec<_> = wanted.collect();
    let have = times().use_write_connection().select(["slug", "name", "next_at"]);
    let have: Vec<Row> = have.get().await?;
    let row = |slug: &str, name: &str| times().filter(col("slug").eq(slug) & col("name").eq(name));
    for gone in have.iter().filter(|row| {
        !wanted
            .iter()
            .any(|(slug, name, _)| row.slug == *slug && row.name == *name)
    }) {
        row(&gone.slug, &gone.name).delete().await?;
    }
    let at = now().timestamp().as_millisecond();
    for (slug, name, time) in wanted {
        // The first time comes soon enough to see that it works, unless it has a time of day.
        let first = Timestamp::from_millisecond(next(time, at))?;
        match have.iter().find(|row| row.slug == slug && row.name == name) {
            None => {
                times()
                    .insert(values! { slug: slug, name: name, next_at: first })
                    .await?;
            }
            // It's more often now, or at another time.
            Some(old) if old.next_at > first || !is_at(time, old.next_at) => {
                row(slug, name).update(values! { next_at: first }).await?;
            }
            Some(_) => {}
        }
    }
    Ok(())
}

impl Plugins {
    /// Do what is due, each by itself. Without plugins that have something to do, it asks the database nothing.
    ///
    /// # Errors
    ///
    /// Fails when the database does.
    pub async fn do_due(self: &Arc<Self>) -> laravel::Result<()> {
        for (plugin, row) in self.due().await? {
            let plugins = Arc::clone(self);
            laravel::task::background(async move { plugins.do_one(&plugin, &row).await.map(drop) })?;
        }
        Ok(())
    }

    /// The same, and wait for all of it.
    ///
    /// # Errors
    ///
    /// Fails when the database does.
    pub async fn do_due_now(&self) -> laravel::Result<usize> {
        let mut done = 0;
        for (plugin, row) in self.due().await? {
            done += usize::from(self.do_one(&plugin, &row).await?);
        }
        Ok(done)
    }

    async fn due(&self) -> laravel::Result<Vec<(Arc<Ready>, Row)>> {
        let set = self.here().set;
        let can = |ready: &Arc<Ready>| {
            let runs = ready.running().is_some_and(|program| program.paused().is_none());
            runs && !ready.entry.times.is_empty()
        };
        if !set.plugins().any(can) {
            return Ok(Vec::new());
        }
        let is_free = col("held_until").is_null() | col("held_until").lt(now());
        let due = times().filter(col("next_at").le(now()) & is_free);
        let due: Vec<Row> = due.select(["slug", "name", "next_at"]).get().await?;
        let of = |row: Row| Some((set.plugin(&row.slug).filter(|ready| can(ready)).cloned()?, row));
        Ok(due.into_iter().filter_map(of).collect())
    }

    /// False when another copy of the site does it.
    async fn do_one(&self, plugin: &Ready, row: &Row) -> laravel::Result<bool> {
        let slug = &plugin.entry.slug;
        let Some(time) = plugin.entry.times.get(&row.name) else {
            return Ok(false);
        };
        let this = || times().filter(col("slug").eq(slug) & col("name").eq(&row.name));
        let is_free = col("held_until").is_null() | col("held_until").lt(now());
        let hold = values! { held_by: self.copy, held_until: now() + HELD_FOR };
        let still = this().filter(col("next_at").eq(row.next_at) & is_free);
        if still.update(hold).await? == 0 {
            return Ok(false);
        }
        let due = Due {
            name: row.name.clone(),
            at: row.next_at.as_millisecond(),
        };
        let input = serde_json::to_value(due)?;
        let did = plugin.call(None, Purpose::Background, &time.function, &input).await;
        if let Err(why) = did {
            tracing::warn!(plugin = slug, name = row.name, %why, "a plugin failed at what it does at a set time");
        }
        let next = Timestamp::from_millisecond(next(time, now().timestamp().as_millisecond()))?;
        this()
            .filter(col("held_by").eq(self.copy))
            .update(values! { next_at: next, held_by: None::<Uuid>, held_until: None::<Timestamp> })
            .await?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn time(every: u32, at: Option<u32>) -> Time {
        Time {
            function: "a".to_owned(),
            every,
            at,
        }
    }

    #[test]
    fn a_time_of_day_is_kept() {
        let hour = 60 * MINUTE;
        assert_eq!(next(&time(15, None), 7), 7 + 15 * MINUTE);
        let at_three = time(1440, Some(180));
        assert_eq!(next(&at_three, 0), 3 * hour);
        // Exactly then, it's the next day.
        assert_eq!(next(&at_three, 3 * hour), 27 * hour);
        assert_eq!(next(&at_three, 4 * hour), 27 * hour);
        assert_eq!(next(&time(7 * 1440, Some(180)), 4 * hour), (27 + 6 * 24) * hour);
    }
}
