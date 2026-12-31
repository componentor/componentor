//! What the program that makes sites asks for, and what it tells (record 0011, Decision 7).
//!
//! An answer waits until something changes, for at most [`HOLDS_FOR`]. The copy of the app that made the change says so
//! at once ([`announce`]). Any other finds it within [`LOOKS_AGAIN`].

use std::sync::LazyLock;
use std::time::Duration;

use componentor_hosting_wire::{About, HOLDS_FOR, Report, Seen, State, Wish, Wished, Wishes};
use laravel::db::{self, col, values};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use tokio::sync::watch;
use tokio::time::{Instant, timeout};

use super::{GONE, HostedSite, from_all, sign_ins, state_from, stored_state, table};
use crate::people;

/// How often a waiting answer looks at the database, for changes that another copy of the app made.
const LOOKS_AGAIN: Duration = Duration::from_secs(2);

/// As the column has room for.
const LONGEST_VERSION: usize = 64;

static CHANGES: LazyLock<watch::Sender<()>> = LazyLock::new(|| watch::Sender::new(()));

/// Something has changed, in this copy of the app.
pub fn announce() {
    CHANGES.send_replace(());
}

/// Somebody who looks again and again until there's something to say.
#[derive(Debug)]
pub struct Waiting {
    changes: watch::Receiver<()>,
    end: Instant,
}

impl Waiting {
    /// Begin before the first look, so that no change after it is missed.
    #[must_use]
    pub fn begin() -> Self {
        Self {
            changes: CHANGES.subscribe(),
            end: Instant::now() + HOLDS_FOR,
        }
    }

    /// Wait until it's worth looking again. No when it has been long enough.
    pub async fn more(&mut self) -> bool {
        let left = self.end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return false;
        }
        let _ = timeout(left.min(LOOKS_AGAIN), self.changes.changed()).await;
        true
    }
}

/// How every site should be, for whoever knows the wishes with the mark `knows` already.
pub async fn after(knows: Option<&str>) -> laravel::Result<Wishes> {
    let mut waiting = Waiting::begin();
    loop {
        let wishes = all().await?;
        if Some(wishes.mark().as_str()) != knows || !waiting.more().await {
            return Ok(wishes);
        }
    }
}

async fn all() -> laravel::Result<Wishes> {
    let sites: Vec<HostedSite> = from_all().order_by(col("id")).get().await?;
    // Nobody can use a name for a site that staff have taken or frozen. Everything on the site stays. A name that isn't
    // there any more can be somebody else's by now.
    let can_be_used: Vec<Uuid> = db::table("site_names")
        .use_write_connection()
        .filter(col("id").is_in(sites.iter().map(|site| site.site_name_id).collect::<Vec<_>>()))
        .filter(col("frozen_in").is_null() & col("released_at").is_null())
        .pluck("id")
        .await?;
    let sites = sites.into_iter().map(|site| Wished {
        id: site.id,
        wish: match site.wish() {
            Wish::Runs if !can_be_used.contains(&site.site_name_id) => Wish::Stopped,
            wish => wish,
        },
        round: site.round,
        name: site.name,
    });
    Ok(Wishes { sites: sites.collect() })
}

/// Write down how the sites are. What it says about a site that isn't ours, or about a wish that nobody has made yet,
/// counts for nothing.
pub async fn hear(report: &Report) -> laravel::Result<()> {
    if report.sites.is_empty() {
        return Ok(());
    }
    let sites: Vec<HostedSite> = from_all().get().await?;
    let mut has_changed = false;
    for seen in &report.sites {
        let site = sites.iter().find(|site| site.id == seen.id && seen.round <= site.round);
        let Some(site) = site else { continue };
        let port = seen.port.map(i32::from).or(site.port);
        let is_new = seen.round > site.state_round
            || (seen.round == site.state_round && state_from(site.state.as_deref()) != Some(seen.state))
            || port != site.port;
        if is_new && seen.round >= site.state_round {
            has_changed |= note(site, seen, port).await?;
        }
        if let Some(about) = &seen.about {
            note_about(site, about).await?;
        }
        if site.wish() == Wish::Gone && seen.round == site.round && seen.state == State::Nothing {
            has_changed |= forget(site.id, site.round).await?;
        }
    }
    if has_changed {
        announce();
    }
    Ok(())
}

/// Only staff see this, so nobody waits for it.
async fn note_about(site: &HostedSite, about: &About) -> laravel::Result<()> {
    let version = about
        .version
        .as_deref()
        .filter(|version| version.len() <= LONGEST_VERSION);
    let copied_at = about.copied_at.and_then(|at| Timestamp::from_second(at).ok());
    let copy_bytes = about.copy_bytes.and_then(|bytes| i64::try_from(bytes).ok());
    if (version, copied_at, copy_bytes) == (site.version.as_deref(), site.copied_at, site.copy_bytes) {
        return Ok(());
    }
    table()
        .filter(col("id").eq(site.id))
        .update(values! { version: version, copied_at: copied_at, copy_bytes: copy_bytes })
        .await?;
    Ok(())
}

async fn note(site: &HostedSite, seen: &Seen, port: Option<i32>) -> laravel::Result<bool> {
    let changed = table()
        .filter(col("id").eq(site.id) & col("round").ge(seen.round) & col("state_round").le(seen.round))
        .update(values! { state: stored_state(seen.state), state_round: seen.round, port: port })
        .await?;
    Ok(changed > 0)
}

/// Even the backup is gone, so there is nothing left to know about the site.
async fn forget(site: Uuid, round: i64) -> laravel::Result<bool> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        sign_ins::of_sites(&[site]).delete().await?;
        let deleted = table()
            .filter(col("id").eq(site) & col("round").eq(round) & col("wish").eq(GONE))
            .delete()
            .await?;
        Ok(deleted > 0)
    })
    .await
}
