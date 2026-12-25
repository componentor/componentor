//! Changes to the site's records on this server: the time, the randomness and the clock that a changeset needs,
//! and one more try when someone else was first.

use std::sync::{LazyLock, Mutex, PoisonError};

use componentor_core::ports::{Clock, Rng};
use componentor_core::{Actor, ChangeSet, ChangeSetBuilder, Error, HlcClock, Id, NodeId, Result, Timestamp};
use laravel::str::Uuid;

/// The time on this server.
#[derive(Debug, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Timestamp {
        Timestamp::from_unix_millis(laravel::now().timestamp().as_millisecond())
    }
}

/// The operating system's random numbers.
#[derive(Debug, Clone, Copy)]
pub struct SystemRandom;

impl Rng for SystemRandom {
    fn fill_bytes(&self, buffer: &mut [u8]) -> Result<()> {
        getrandom::fill(buffer).map_err(|error| Error::Port {
            port: "rng",
            message: error.to_string(),
        })
    }
}

/// One clock for everything this process writes. Each process has a random node, so that no two make the same
/// value.
static HYBRID: LazyLock<Mutex<HlcClock>> = LazyLock::new(|| {
    let mut node = [0; 8];
    SystemRandom
        .fill_bytes(&mut node)
        .expect("the operating system has random numbers");
    Mutex::new(HlcClock::new(NodeId(u64::from_be_bytes(node))))
});

pub type Changes = ChangeSetBuilder<'static, SystemClock, SystemRandom>;

/// Start a changeset by `actor`.
pub fn by(actor: Actor) -> Result<Changes> {
    let hlc = HYBRID
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .tick(SystemClock.now())?;
    ChangeSet::builder(&SystemClock, &SystemRandom, hlc, actor, "server")
}

/// A new ID, for a record that has to be named before it's written.
pub fn new_id() -> Result<Id> {
    Id::generate(&SystemClock, &SystemRandom)
}

/// The same ID, as the database layer knows it.
#[must_use]
pub fn uuid(id: Id) -> Uuid {
    Uuid::from_bytes(*id.as_bytes())
}

/// The same ID, as the core knows it.
#[must_use]
pub fn id(uuid: Uuid) -> Id {
    Id::from_bytes(*uuid.as_bytes())
}

/// How often a change starts over because something it read has changed since.
const TRIES: usize = 5;

/// Run a change that reads, decides and writes. When something it read changed before it could write, it reads
/// and decides again.
pub async fn retry<T, F>(change: impl Fn() -> F + Send + Sync) -> laravel::Result<T>
where
    F: Future<Output = laravel::Result<T>> + Send,
{
    for _ in 1..TRIES {
        match change().await {
            Err(error) if matches!(error.downcast_ref(), Some(Error::Conflict { .. })) => {}
            done => return done,
        }
    }
    change().await
}
