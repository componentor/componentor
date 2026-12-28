//! How many calls of one person run at the same time. The others wait for their turn, for a while.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::Duration;

use componentor_accounts::rate_limits::TooMany;
use laravel::str::Uuid;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// How long a call waits for its turn. Well within the time that browsers and AI tools wait for an answer.
const PATIENCE: Duration = Duration::from_secs(10);
/// When to try again after that.
const LATER: TooMany = TooMany {
    wait: Duration::from_secs(5),
};
/// How many lines can be empty before they are forgotten.
const MOST_EMPTY: usize = 1_000;

/// Whose calls stand in the same line.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum Key {
    /// What a person changes in the dashboard.
    Person(Uuid),
    /// What they read there. A change can wait for another one, and nobody who reads waits with it.
    Reader(Uuid),
    Tools(Uuid),
    Connection(String),
    Passwords,
}

/// How many run at once, and how many can wait.
#[derive(Debug, Clone, Copy)]
pub(super) struct Line {
    at_once: usize,
    waiting: usize,
}

impl Line {
    pub const fn new(at_once: usize, waiting: usize) -> Self {
        Self { at_once, waiting }
    }
}

/// Until it's dropped, one of a person's turns is taken.
#[derive(Debug)]
pub struct Turn(#[allow(dead_code)] OwnedSemaphorePermit);

#[derive(Debug)]
struct Queue {
    turns: Arc<Semaphore>,
    waiting: AtomicUsize,
}

static QUEUES: LazyLock<Mutex<HashMap<Key, Arc<Queue>>>> = LazyLock::new(Mutex::default);

fn queue(key: Key, line: Line) -> Arc<Queue> {
    let mut queues = QUEUES.lock().unwrap_or_else(PoisonError::into_inner);
    if queues.len() > MOST_EMPTY && !queues.contains_key(&key) {
        queues.retain(|_, queue| Arc::strong_count(queue) > 1 || queue.turns.available_permits() < line.at_once);
    }
    let new = || {
        Arc::new(Queue {
            turns: Arc::new(Semaphore::new(line.at_once)),
            waiting: AtomicUsize::new(0),
        })
    };
    Arc::clone(queues.entry(key).or_insert_with(new))
}

pub(super) fn waiting(key: &Key) -> usize {
    let queues = QUEUES.lock().unwrap_or_else(PoisonError::into_inner);
    queues.get(key).map_or(0, |queue| queue.waiting.load(Ordering::Relaxed))
}

/// Counts someone who waits, also when they give up.
struct Waiting<'a>(&'a AtomicUsize);

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

pub(super) async fn take(key: Key, line: Line) -> Result<Turn, TooMany> {
    let queue = queue(key, line);
    if let Ok(turn) = Arc::clone(&queue.turns).try_acquire_owned() {
        return Ok(Turn(turn));
    }
    let before = queue.waiting.fetch_add(1, Ordering::Relaxed);
    let _waiting = Waiting(&queue.waiting);
    if before >= line.waiting {
        return Err(LATER);
    }
    match tokio::time::timeout(PATIENCE, Arc::clone(&queue.turns).acquire_owned()).await {
        Ok(Ok(turn)) => Ok(Turn(turn)),
        _ => Err(LATER),
    }
}

#[cfg(test)]
mod tests {
    use super::{Key, LATER, Line, take};

    #[tokio::test(start_paused = true)]
    async fn a_few_run_at_once_and_the_rest_wait() {
        let line = Line::new(2, 1);
        let key = || Key::Connection("a_few_run_at_once".into());
        let first = take(key(), line).await.unwrap();
        let _second = take(key(), line).await.unwrap();
        // Someone else isn't in this line.
        drop(take(Key::Connection("someone else".into()), line).await.unwrap());
        let third = tokio::spawn(take(key(), line));
        tokio::task::yield_now().await;
        // No more than one can wait.
        assert_eq!(take(key(), line).await.err(), Some(LATER));
        drop(first);
        let third = third.await.unwrap().unwrap();
        // Nobody waits for ever, and whoever gave up isn't in the line any more.
        assert_eq!(take(key(), line).await.err(), Some(LATER));
        drop(third);
        take(key(), line).await.unwrap();
    }
}
