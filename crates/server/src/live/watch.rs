//! One reader of the change log for everyone who listens.
//!
//! What this copy of the server writes, it knows at once. What other copies write is only in the database, which is
//! all that copies share (record 0001, decision 76). So as long as someone listens, the log is also looked at once a
//! second: one short query for the whole copy, and none when nobody listens.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::{Arc, Mutex as Lock, PoisonError};
use std::time::Duration;

use componentor_core::ports::{ChangeQuery, Seq, Storage as _, StoredChange};
use componentor_store_laravel::LaravelStore;
use laravel::str::Uuid;
use tokio::sync::{Mutex, broadcast};
use tokio::time::Instant;

/// How often what other copies wrote is looked for.
pub const LOOK_EVERY: Duration = Duration::from_secs(1);
/// How many changes are read at once.
pub const AT_ONCE: u32 = 500;
/// How many streams one person can have open on one copy of the server. Pages in one browser share a stream.
pub const MOST_AT_ONCE: usize = 20;

/// Changes that follow each other in the log.
pub type Batch = Arc<Vec<StoredChange>>;

/// Follows the log. One for each copy of the server.
#[derive(Debug)]
pub struct Watch {
    seen: Mutex<Seen>,
    news: broadcast::Sender<Batch>,
    open: Lock<HashMap<Uuid, usize>>,
}

/// How far the log is read.
#[derive(Debug, Default)]
struct Seen {
    last: Option<Seq>,
    at: Option<Instant>,
}

impl Default for Watch {
    fn default() -> Self {
        Self {
            seen: Mutex::default(),
            // Whoever is further behind than this reads the log for themselves.
            news: broadcast::Sender::new(64),
            open: Lock::default(),
        }
    }
}

/// The end of the log.
pub async fn head() -> laravel::Result<Seq> {
    let query = ChangeQuery {
        newest_first: true,
        limit: 1,
        ..ChangeQuery::default()
    };
    let last = LaravelStore::new().changes(&query).await?.pop();
    Ok(last.map_or(Seq::START, |change| change.seq))
}

impl Watch {
    /// Listen from now on.
    pub(super) async fn listen(&self) -> laravel::Result<broadcast::Receiver<Batch>> {
        let mut seen = self.seen.lock().await;
        if self.news.receiver_count() == 0 {
            // Nobody has listened for a while, so nobody wants to hear what happened meanwhile.
            *seen = Seen {
                last: Some(head().await?),
                at: Some(Instant::now()),
            };
        }
        Ok(self.news.subscribe())
    }

    /// Tell everyone what is new in the log, unless someone has looked since `since`.
    pub(super) async fn look(&self, since: Instant) -> laravel::Result<()> {
        let mut seen = self.seen.lock().await;
        if seen.at.is_some_and(|at| at >= since) {
            return Ok(());
        }
        let now = Instant::now();
        loop {
            let after = seen.last.unwrap_or(Seq::START);
            let batch = LaravelStore::new().changes_after(after, AT_ONCE).await?;
            let whole = batch.len() < AT_ONCE as usize;
            // Nothing is waited for from here on, so everyone hears what counts as seen.
            if let Some(last) = batch.last() {
                seen.last = Some(last.seq);
                // It's no error when nobody listens any more.
                let _ = self.news.send(Arc::new(batch));
            }
            seen.at = Some(now);
            if whole {
                return Ok(());
            }
        }
    }

    /// A place for one more stream of this person, if they don't have too many.
    pub(super) fn place(self: &Arc<Self>, person: Uuid) -> Option<Place> {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        let count = open.entry(person).or_default();
        if *count >= MOST_AT_ONCE {
            return None;
        }
        *count += 1;
        Some(Place {
            watch: Arc::clone(self),
            person,
        })
    }
}

/// One of the streams that a person has open, for as long as it is.
#[derive(Debug)]
pub struct Place {
    watch: Arc<Watch>,
    person: Uuid,
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut open = self.watch.open.lock().unwrap_or_else(PoisonError::into_inner);
        if let Entry::Occupied(mut count) = open.entry(self.person) {
            *count.get_mut() -= 1;
            if *count.get() == 0 {
                count.remove();
            }
        }
    }
}
