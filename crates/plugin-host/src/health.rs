//! When a plugin fails too often, it's paused (record 0018, Decision 9).

use std::time::{Duration, Instant};

/// So many failures in a row pause a plugin.
pub const IN_A_ROW: u32 = 20;
/// More than half of the calls in the last ten minutes do too, when there were at least so many. Otherwise one failure
/// would be all of them.
pub const AT_LEAST: u32 = 20;

const MINUTE: Duration = Duration::from_secs(60);
const MINUTES: usize = 10;

/// Why a plugin is paused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paused {
    /// So many calls in a row failed.
    InARow(u32),
    /// So many failed of so many in ten minutes.
    MoreThanHalf { failed: u32, of: u32 },
}

/// How the last calls of a plugin went.
#[derive(Debug, Clone)]
pub struct Health {
    since: Instant,
    in_a_row: u32,
    /// Failures and all calls in each of the last minutes, at the number of the minute.
    minutes: [(u32, u32); MINUTES],
    /// The number of the minute that was written to last.
    last: u64,
    paused: Option<Paused>,
}

impl Health {
    #[must_use]
    pub const fn new(now: Instant) -> Self {
        Self {
            since: now,
            in_a_row: 0,
            minutes: [(0, 0); MINUTES],
            last: 0,
            paused: None,
        }
    }

    #[must_use]
    pub const fn paused(&self) -> Option<Paused> {
        self.paused
    }

    /// Count a call. Says why the plugin is paused, if this one was the last straw.
    pub fn count(&mut self, now: Instant, went_well: bool) -> Option<Paused> {
        let minute = now.saturating_duration_since(self.since).as_secs() / MINUTE.as_secs();
        // The minutes since the last call had none.
        for empty in (self.last + 1..=minute).take(MINUTES) {
            self.minutes[Self::place(empty)] = (0, 0);
        }
        self.last = self.last.max(minute);
        let (failed, of) = &mut self.minutes[Self::place(self.last)];
        *of += 1;
        if went_well {
            self.in_a_row = 0;
            return None;
        }
        *failed += 1;
        self.in_a_row += 1;
        if self.paused.is_some() {
            return None;
        }
        let failed: u32 = self.minutes.iter().map(|(failed, _)| failed).sum();
        let of: u32 = self.minutes.iter().map(|(_, of)| of).sum();
        self.paused = if self.in_a_row >= IN_A_ROW {
            Some(Paused::InARow(self.in_a_row))
        } else if of >= AT_LEAST && failed * 2 > of {
            Some(Paused::MoreThanHalf { failed, of })
        } else {
            None
        };
        self.paused
    }

    /// A person lets it go on. What was before doesn't count any more.
    pub fn resume(&mut self, now: Instant) {
        *self = Self::new(now);
    }

    #[allow(clippy::cast_possible_truncation)] // Smaller than ten.
    const fn place(minute: u64) -> usize {
        (minute % MINUTES as u64) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twenty_failures_in_a_row_pause_it() {
        let now = Instant::now();
        let mut health = Health::new(now);
        // Enough good ones that it isn't more than half.
        for _ in 0..100 {
            assert_eq!(health.count(now, true), None);
        }
        for _ in 1..IN_A_ROW {
            assert_eq!(health.count(now, false), None);
        }
        assert_eq!(health.count(now, false), Some(Paused::InARow(20)));
        assert_eq!(health.paused(), Some(Paused::InARow(20)));
        // It's told once.
        assert_eq!(health.count(now, false), None);
        health.resume(now);
        assert_eq!(health.paused(), None);
        assert_eq!(health.count(now, false), None);
    }

    #[test]
    fn one_that_works_in_between_begins_again() {
        let now = Instant::now();
        let mut health = Health::new(now);
        for call in 0..200 {
            assert_eq!(health.count(now, call % 2 == 0), None, "{call}");
        }
    }

    #[test]
    fn more_than_half_in_ten_minutes_pause_it() {
        let now = Instant::now();
        let mut health = Health::new(now);
        let went = |call: u32| call.is_multiple_of(3);
        for call in 0..18 {
            assert_eq!(health.count(now, went(call)), None, "{call}: too few to say");
        }
        assert_eq!(health.count(now, went(18)), None);
        assert_eq!(
            health.count(now, went(19)),
            Some(Paused::MoreThanHalf { failed: 13, of: 20 })
        );
    }

    #[test]
    fn what_is_older_than_ten_minutes_is_forgotten() {
        let start = Instant::now();
        let at = |minutes: u32| start + MINUTE * minutes;
        let mut health = Health::new(start);
        for _ in 0..19 {
            health.count(start, false);
        }
        health.count(start, true);
        // Nine minutes later, those are still counted.
        assert!(health.clone().count(at(9), false).is_some());
        assert_eq!(health.count(at(10), false), None);
        // A long time without calls, and a clock that went back.
        assert_eq!(health.count(at(100_000), false), None);
        assert_eq!(health.count(start, false), None);
    }
}
