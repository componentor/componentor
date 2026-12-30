//! How much plugins ask of the database at once (record 0018, Decision 13). It's the site's own database, and in SQLite, only
//! one writes at a time. So the site must always get its turn.

use std::sync::{Arc, LazyLock, PoisonError};
use std::time::{Duration, Instant};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::plugins::questions::Answers;

/// So many questions of one plugin are answered at the same time. More of them wait.
const AT_ONCE: usize = 4;
/// So long the changes of a plugin may keep others from writing. When that isn't enough, nothing of them happens.
pub(super) const HOLDS: Duration = Duration::from_secs(1);

/// Of all plugins on this copy of the site, one changes something at a time.
static CHANGES: LazyLock<Arc<Semaphore>> = LazyLock::new(|| Arc::new(Semaphore::new(1)));

/// The turns of one plugin.
#[derive(Debug)]
pub struct Turns {
    asking: Arc<Semaphore>,
    /// A plugin with many changes waits behind itself, and not in front of the others.
    changing: Arc<Semaphore>,
}

impl Default for Turns {
    fn default() -> Self {
        Self {
            asking: Arc::new(Semaphore::new(AT_ONCE)),
            changing: Arc::new(Semaphore::new(1)),
        }
    }
}

/// Notes how long a call waits here, also when its time is over before it's its turn.
struct Waits<'a>(&'a Answers, Instant);

impl Drop for Waits<'_> {
    fn drop(&mut self) {
        *self.0.held_up.lock().unwrap_or_else(PoisonError::into_inner) += self.1.elapsed();
    }
}

/// These are never closed, so there's always a turn.
async fn turn(call: &Answers, of: &Arc<Semaphore>) -> Option<OwnedSemaphorePermit> {
    let _waits = Waits(call, Instant::now());
    Arc::clone(of).acquire_owned().await.ok()
}

impl Turns {
    pub(super) async fn to_ask(&self, call: &Answers) -> Option<OwnedSemaphorePermit> {
        turn(call, &self.asking).await
    }

    pub(super) async fn to_change(&self, call: &Answers) -> Changing {
        let own = turn(call, &self.changing).await;
        let of_all = turn(call, &CHANGES).await;
        Changing {
            began: Instant::now(),
            turns: Some((own, of_all)),
        }
    }
}

/// While a plugin changes something. After that, no plugin does for as long again, so that the site can write as much.
pub struct Changing {
    began: Instant,
    turns: Option<(Option<OwnedSemaphorePermit>, Option<OwnedSemaphorePermit>)>,
}

impl Drop for Changing {
    fn drop(&mut self) {
        let (took, turns) = (self.began.elapsed().min(HOLDS), self.turns.take());
        if let Ok(here) = tokio::runtime::Handle::try_current() {
            here.spawn(async move {
                tokio::time::sleep(took).await;
                drop(turns);
            });
        }
    }
}
