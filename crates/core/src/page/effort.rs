//! How much work one request may put into comparing texts, for all of them together.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll};

/// How many steps all comparing for one request takes at most. A step is a pair of words, or reading about 16 signs once
/// more. A page of a hundred paragraphs of 200 words, all written anew, takes 16 million.
const MOST: usize = 25_000_000;
/// After this many steps, others get their turn.
const AT_ONCE: usize = 1_000_000;
/// How many bytes are read in the time of one step.
const BYTES: usize = 16;

/// What is left for one request of the work of comparing texts word by word. When too little is left for a text, that
/// text is shown as changed as a whole, which is right too and takes no work.
#[derive(Debug, Default)]
pub struct Effort {
    spent: AtomicUsize,
    /// What was read besides, which always has to be done, also when nothing is left. In steps.
    besides: AtomicUsize,
    /// How much of both was done when others last got their turn.
    rested: AtomicUsize,
}

impl Effort {
    /// With only this many steps left, to see what is done with little.
    #[must_use]
    pub fn with_only(steps: usize) -> Self {
        Self {
            spent: AtomicUsize::new(MOST.saturating_sub(steps)),
            ..Self::default()
        }
    }

    /// How many steps were taken. Never more than [`most`](Self::most).
    #[must_use]
    pub fn spent(&self) -> usize {
        self.spent.load(Ordering::Relaxed)
    }

    /// How many steps there are.
    #[must_use]
    pub const fn most() -> usize {
        MOST
    }

    /// Take this many steps. `false`, and none are taken, when there are fewer left.
    pub(super) fn spend(&self, steps: usize) -> bool {
        let more = |spent: usize| spent.checked_add(steps).filter(|spent| *spent <= MOST);
        self.spent
            .try_update(Ordering::Relaxed, Ordering::Relaxed, more)
            .is_ok()
    }

    /// The same for reading `bytes` this many `times`.
    pub(super) fn read(&self, bytes: usize, times: usize) -> bool {
        self.spend(bytes.saturating_mul(times) / BYTES)
    }

    /// Texts of so many bytes are read whatever is left. That isn't taken from it, but others get their turn after it too.
    pub(super) fn reads_anyway(&self, bytes: usize) {
        /// Finding the words, cutting the text at them and putting it together again.
        const STEPS: usize = 8;
        self.besides.fetch_add(bytes.saturating_mul(STEPS), Ordering::Relaxed);
    }

    /// So many small things are looked at, whatever is left. That isn't taken from it either.
    pub(crate) fn looks(&self, times: usize) {
        self.besides.fetch_add(times, Ordering::Relaxed);
    }

    /// All that was done, also what isn't taken from it. This is for tests of how the work grows.
    #[must_use]
    pub fn done(&self) -> usize {
        self.spent().saturating_add(self.besides.load(Ordering::Relaxed))
    }

    /// Let others go on when this has worked for a while, so that a long comparison doesn't hold up the thread that it's
    /// on.
    pub(crate) async fn rest(&self) {
        let done = self.spent().wrapping_add(self.besides.load(Ordering::Relaxed));
        if done.wrapping_sub(self.rested.load(Ordering::Relaxed)) >= AT_ONCE {
            self.rested.store(done, Ordering::Relaxed);
            turn().await;
        }
    }
}

/// Let everything else that waits on this thread go first. It needs nothing from the program that this runs in.
pub(crate) fn turn() -> impl Future<Output = ()> + Send {
    Turn(false)
}

struct Turn(bool);

impl Future for Turn {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<()> {
        if self.0 {
            return Poll::Ready(());
        }
        self.0 = true;
        context.waker().wake_by_ref();
        Poll::Pending
    }
}

#[cfg(test)]
mod tests {
    use super::{AT_ONCE, Effort, MOST};

    #[test]
    fn no_more_is_spent_than_there_is() {
        let effort = Effort::default();
        assert!(effort.spend(MOST - 1) && !effort.spend(2) && !effort.spend(usize::MAX));
        assert!(!effort.read(usize::MAX, 2));
        assert_eq!(effort.spent(), MOST - 1);
        assert!(effort.spend(1) && !effort.spend(1) && effort.spend(0));
    }

    #[test]
    fn others_get_their_turn_after_a_while() {
        let effort = Effort::default();
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        let mut goes_on = || std::pin::pin!(effort.rest()).poll(&mut context).is_ready();
        assert!(goes_on());
        assert!(effort.spend(AT_ONCE) && !goes_on() && goes_on());
        // Also when there is nothing left to spend.
        assert!(effort.spend(MOST - AT_ONCE) && !goes_on() && goes_on());
        effort.reads_anyway(AT_ONCE);
        assert!(!effort.spend(1) && !goes_on() && goes_on());
    }
}
