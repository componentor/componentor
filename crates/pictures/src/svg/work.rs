//! How much work a drawing may be. A small file can ask for work without end, such as many rules that each could be for
//! every part. Whoever goes through something in a loop says so here, and stops when it's too much.
//!
//! There are two limits. The number of steps is the same on every computer. The time is for a computer that is busy,
//! and for what nobody thought of: a thread that works can't be stopped from the outside, so it has to look itself.

use crate::clock::Clock;

/// What a few seconds are enough for. Real drawings take less than a hundredth of it.
const MOST_STEPS: u64 = 40_000_000;
/// Looking at the clock takes longer than a step.
const LOOK_AT_THE_CLOCK_EVERY: u64 = 1_000;

/// Why the work ended before it was done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// The drawing asks for more than any real one.
    TooMuch,
    /// The time is over.
    TooSlow,
}

#[derive(Debug)]
pub struct Work {
    steps: u64,
    clock: Clock,
    since: u64,
}

impl Work {
    pub fn new(clock: Clock) -> Self {
        Self {
            steps: MOST_STEPS,
            clock,
            since: 0,
        }
    }

    /// Say that this many steps come now. A step is about as much as comparing two short words.
    pub fn spend(&mut self, steps: u64) -> Result<(), Stop> {
        self.steps = self.steps.checked_sub(steps).ok_or(Stop::TooMuch)?;
        self.since += steps;
        if self.since >= LOOK_AT_THE_CLOCK_EVERY {
            self.since = 0;
            self.in_time()?;
        }
        Ok(())
    }

    /// Before and after something that takes long by itself.
    pub fn in_time(&self) -> Result<(), Stop> {
        if self.clock.is_over() {
            return Err(Stop::TooSlow);
        }
        Ok(())
    }
}

/// More than `most` of something is too much.
pub const fn at_most(count: usize, most: usize) -> Result<(), Stop> {
    if count > most { Err(Stop::TooMuch) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{LOOK_AT_THE_CLOCK_EVERY, MOST_STEPS, Stop, Work};
    use crate::clock::Clock;

    #[test]
    fn it_stops_after_so_many_steps_or_so_much_time() {
        let mut work = Work::new(Clock::new(Duration::MAX));
        assert_eq!(work.spend(MOST_STEPS), Ok(()));
        assert_eq!(work.spend(1), Err(Stop::TooMuch));
        let mut work = Work::new(Clock::new(Duration::ZERO));
        assert_eq!(work.spend(LOOK_AT_THE_CLOCK_EVERY - 1), Ok(()));
        assert_eq!(work.spend(1), Err(Stop::TooSlow));
    }
}
