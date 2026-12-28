//! Small things that are written down while somebody only reads, such as when they were last there. Nobody waits for those:
//! while a new version changes the database, SQLite lets nobody else write (record 0012, Decision 30).

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use laravel::time::Timestamp;

use crate::session::now;

/// How exactly we know when something was last used, so that not every page writes it down.
pub const NOTED_WITHIN: Duration = Duration::from_mins(1);

/// What the notes that wait are about, and when that last happened.
static WAITING: LazyLock<Mutex<HashMap<String, Timestamp>>> = LazyLock::new(Mutex::default);

fn waiting() -> MutexGuard<'static, HashMap<String, Timestamp>> {
    WAITING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Takes the note away when it's written, and also when it never is.
struct Waits {
    about: String,
    /// Whether it's taken away already. Another one about the same may wait since then.
    is_over: bool,
}

impl Waits {
    const fn new(about: String) -> Self {
        Self { about, is_over: false }
    }

    /// What happened after `at`, or the note is over. Both in one step, or what happens between the two would be lost.
    fn later_than(&mut self, at: Timestamp) -> Option<Timestamp> {
        let mut waiting = waiting();
        let later = waiting.get(&self.about).copied().filter(|last| *last > at);
        if later.is_none() {
            waiting.remove(&self.about);
            self.is_over = true;
        }
        later
    }
}

impl Drop for Waits {
    fn drop(&mut self) {
        if !self.is_over {
            waiting().remove(&self.about);
        }
    }
}

/// What every note is about that waits and is from after `then`. Whoever decides by what a note will say asks this
/// **before** the database: a note is taken away only after it's written, so it's always in one of the two.
#[must_use]
pub fn waiting_from_after(then: Timestamp) -> Vec<String> {
    let waiting = waiting();
    let later = waiting.iter().filter(|(_, at)| **at > then);
    later.map(|(about, _)| about.clone()).collect()
}

/// The time in the note about this, if one waits.
#[must_use]
pub fn waits_since(about: &str) -> Option<Timestamp> {
    waiting().get(about).copied()
}

/// Write something down after the answer. `about` is what it is about: while a note about that waits, no other one is
/// begun. When it says when something happened, it's one for [`note_time`].
pub fn note(about: String, write: impl Future<Output = laravel::Result<()>> + Send + 'static) {
    match waiting().entry(about.clone()) {
        Entry::Occupied(_) => return,
        Entry::Vacant(place) => place.insert(now()),
    };
    let waits = Waits::new(about);
    begin(async move {
        let _waits = waits;
        write.await
    });
}

/// Write down after the answer that this happened now. The write may wait for minutes. What happens meanwhile is
/// written right after it, so the last time is never forgotten.
pub fn note_time<F>(about: String, write: impl Fn(Timestamp) -> F + Send + 'static)
where
    F: Future<Output = laravel::Result<()>> + Send,
{
    let mut at = now();
    match waiting().entry(about.clone()) {
        Entry::Occupied(mut waits) => {
            let last = at.max(*waits.get());
            waits.insert(last);
            return;
        }
        Entry::Vacant(place) => place.insert(at),
    };
    let mut waits = Waits::new(about);
    begin(async move {
        loop {
            write(at).await?;
            match waits.later_than(at) {
                Some(later) => at = later,
                None => return Ok(()),
            }
        }
    });
}

fn begin(work: impl Future<Output = laravel::Result<()>> + Send + 'static) {
    if let Err(error) = laravel::task::background(work) {
        // The server is stopping. The next page writes it down.
        tracing::debug!(%error, "a note isn't written");
    }
}
