//! Hybrid logical clocks, for per-field last-writer-wins (record 0002, decision 15).
//!
//! An [`Hlc`] is wall time in milliseconds, a counter for events within the same millisecond, and
//! the id of the device that made it. Its order is the order of those three. A device keeps an
//! [`HlcClock`]: it ticks the clock for every local change and observes the clock of every
//! change it receives, so a later change always carries a higher clock, even when device clocks
//! disagree.

use std::fmt;
use std::str::FromStr;

use crate::{Error, Result, Timestamp};

/// The device or server that made a clock value. Ties on wall time and counter break by node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(pub u64);

/// A hybrid logical clock value.
///
/// Field order matters: the derived ordering compares wall time, then the counter, then the node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Hlc {
    wall: i64,
    counter: u32,
    node: NodeId,
}

/// The widths of the text form's three parts. Fixed widths make text order equal clock order.
const WALL_DIGITS: usize = 15;
const COUNTER_DIGITS: usize = 10;
const NODE_DIGITS: usize = 16;
const TEXT_LEN: usize = WALL_DIGITS + 1 + COUNTER_DIGITS + 1 + NODE_DIGITS;
const MAX_WALL: i64 = 999_999_999_999_999;

impl Hlc {
    /// A clock value from its parts.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when `wall` is negative or needs more than 15 digits.
    pub fn new(wall: Timestamp, counter: u32, node: NodeId) -> Result<Self> {
        let wall = wall.unix_millis();
        if !(0..=MAX_WALL).contains(&wall) {
            return Err(Error::Invalid(format!("a clock can't hold the time {wall} ms")));
        }
        Ok(Self { wall, counter, node })
    }

    /// The wall-time part.
    #[must_use]
    pub const fn wall(&self) -> Timestamp {
        Timestamp::from_unix_millis(self.wall)
    }

    /// The counter part.
    #[must_use]
    pub const fn counter(&self) -> u32 {
        self.counter
    }

    /// The node that made this value.
    #[must_use]
    pub const fn node(&self) -> NodeId {
        self.node
    }
}

/// `000001766275200123-0000000000-00000000000000ff`: zero-padded so that comparing the text
/// compares the clocks. This is the form stored in `clocks` columns and the change log.
impl fmt::Display for Hlc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:0w$}-{:0c$}-{:0n$x}",
            self.wall,
            self.counter,
            self.node.0,
            w = WALL_DIGITS,
            c = COUNTER_DIGITS,
            n = NODE_DIGITS
        )
    }
}

impl FromStr for Hlc {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        let invalid = || Error::Invalid(format!("`{text}` is not a clock value"));
        if text.len() != TEXT_LEN || !text.is_ascii() {
            return Err(invalid());
        }
        let wall = &text[..WALL_DIGITS];
        let counter = &text[WALL_DIGITS + 1..WALL_DIGITS + 1 + COUNTER_DIGITS];
        let node = &text[TEXT_LEN - NODE_DIGITS..];
        let separators = [
            text.as_bytes()[WALL_DIGITS],
            text.as_bytes()[WALL_DIGITS + 1 + COUNTER_DIGITS],
        ];
        let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
        let hex = |part: &str| part.bytes().all(|byte| byte.is_ascii_hexdigit());
        if &separators != b"--" || !digits(wall) || !digits(counter) || !hex(node) {
            return Err(invalid());
        }
        Ok(Self {
            wall: wall.parse().map_err(|_| invalid())?,
            counter: counter.parse().map_err(|_| invalid())?,
            node: NodeId(u64::from_str_radix(node, 16).map_err(|_| invalid())?),
        })
    }
}

/// One device's hybrid logical clock.
///
/// It holds the last value it produced, so it needs `&mut self`. A server shares one clock
/// between requests behind its own lock.
#[derive(Debug, Clone)]
pub struct HlcClock {
    node: NodeId,
    last_wall: i64,
    last_counter: u32,
    max_drift_millis: i64,
}

impl HlcClock {
    /// How far ahead of this device's clock a received value may be, by default: one minute.
    pub const DEFAULT_MAX_DRIFT_MILLIS: i64 = 60_000;

    /// A clock for `node` that hasn't produced a value yet.
    #[must_use]
    pub const fn new(node: NodeId) -> Self {
        Self {
            node,
            last_wall: 0,
            last_counter: 0,
            max_drift_millis: Self::DEFAULT_MAX_DRIFT_MILLIS,
        }
    }

    /// Accept received values up to `millis` ahead of this device's clock.
    #[must_use]
    pub const fn with_max_drift(mut self, millis: i64) -> Self {
        self.max_drift_millis = millis;
        self
    }

    /// The value for a local change made at `now`. Always higher than every value this clock has
    /// produced or observed.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when `now` doesn't fit a clock value, or when a burst of more
    /// than four billion changes in one millisecond overflows the counter.
    pub fn tick(&mut self, now: Timestamp) -> Result<Hlc> {
        let wall = now.unix_millis().max(self.last_wall);
        let counter = if wall == self.last_wall {
            self.next_counter(self.last_counter)?
        } else {
            0
        };
        self.advance(wall, counter)
    }

    /// Take in `remote`, a value from another device, received at `now`. Returns the value this
    /// clock now holds, which is higher than both `remote` and everything before.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when `remote` is further ahead of `now` than the maximum drift
    /// (a device with a wrong clock must not drag every other clock forward), or when the counter
    /// overflows.
    pub fn observe(&mut self, remote: Hlc, now: Timestamp) -> Result<Hlc> {
        let now = now.unix_millis();
        if remote.wall.saturating_sub(now) > self.max_drift_millis {
            return Err(Error::Invalid(format!(
                "a received clock is {} ms ahead of this device, more than the {} ms allowed",
                remote.wall - now,
                self.max_drift_millis
            )));
        }

        let wall = now.max(self.last_wall).max(remote.wall);
        let counter = match (wall == self.last_wall, wall == remote.wall) {
            (true, true) => self.next_counter(self.last_counter.max(remote.counter))?,
            (true, false) => self.next_counter(self.last_counter)?,
            (false, true) => self.next_counter(remote.counter)?,
            (false, false) => 0,
        };
        self.advance(wall, counter)
    }

    fn next_counter(&self, counter: u32) -> Result<u32> {
        counter
            .checked_add(1)
            .ok_or_else(|| Error::Invalid("the clock's counter overflowed".into()))
    }

    fn advance(&mut self, wall: i64, counter: u32) -> Result<Hlc> {
        let value = Hlc::new(Timestamp::from_unix_millis(wall), counter, self.node)?;
        self.last_wall = wall;
        self.last_counter = counter;
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::{Hlc, HlcClock, NodeId};
    use crate::Timestamp;

    fn at(millis: i64) -> Timestamp {
        Timestamp::from_unix_millis(millis)
    }

    #[test]
    fn ticks_increase_even_when_the_wall_clock_stands_still_or_goes_back() {
        let mut clock = HlcClock::new(NodeId(1));
        let first = clock.tick(at(1_000)).unwrap();
        let same_millisecond = clock.tick(at(1_000)).unwrap();
        let clock_went_back = clock.tick(at(900)).unwrap();
        let later = clock.tick(at(2_000)).unwrap();

        assert!(first < same_millisecond);
        assert!(same_millisecond < clock_went_back);
        assert_eq!(clock_went_back.wall(), at(1_000), "never moves back");
        assert!(clock_went_back < later);
        assert_eq!(later.counter(), 0);
    }

    #[test]
    fn observing_a_remote_value_moves_past_it() {
        let mut ours = HlcClock::new(NodeId(1));
        let mut theirs = HlcClock::new(NodeId(2));
        ours.tick(at(1_000)).unwrap();
        let remote = theirs.tick(at(5_000)).unwrap();

        let observed = ours.observe(remote, at(1_001)).unwrap();
        let next = ours.tick(at(1_002)).unwrap();

        assert!(observed > remote);
        assert!(
            next > observed,
            "local changes after receiving sort after what was received"
        );
    }

    #[test]
    fn a_remote_value_too_far_ahead_is_refused() {
        let mut clock = HlcClock::new(NodeId(1)).with_max_drift(1_000);
        let remote = Hlc::new(at(10_000), 0, NodeId(2)).unwrap();

        assert!(clock.observe(remote, at(8_000)).is_err());
        assert!(clock.observe(remote, at(9_000)).is_ok());
    }

    #[test]
    fn ties_on_time_and_counter_break_by_node() {
        let low = Hlc::new(at(1_000), 3, NodeId(1)).unwrap();
        let high = Hlc::new(at(1_000), 3, NodeId(2)).unwrap();

        assert!(low < high);
    }

    #[test]
    fn the_text_form_round_trips_and_sorts_like_the_clock() {
        let values = [
            Hlc::new(at(9), 10, NodeId(0xFF)).unwrap(),
            Hlc::new(at(10), 0, NodeId(0)).unwrap(),
            Hlc::new(at(10), 2, NodeId(u64::MAX)).unwrap(),
            Hlc::new(at(1_766_275_200_123), 0, NodeId(1)).unwrap(),
        ];
        for pair in values.windows(2) {
            assert!(pair[0] < pair[1]);
            assert!(pair[0].to_string() < pair[1].to_string());
        }
        for value in values {
            assert_eq!(value.to_string().parse::<Hlc>().unwrap(), value);
        }
        assert!("not-a-clock".parse::<Hlc>().is_err());
        assert!("000000000000010+0000000000-0000000000000000".parse::<Hlc>().is_err());
    }

    #[test]
    fn a_time_outside_the_text_form_is_refused() {
        assert!(Hlc::new(at(-1), 0, NodeId(1)).is_err());
        assert!(Hlc::new(at(999_999_999_999_999), 0, NodeId(1)).is_ok());
        assert!(Hlc::new(at(1_000_000_000_000_000), 0, NodeId(1)).is_err());
    }

    #[test]
    fn an_observed_value_is_passed_whichever_clock_is_ahead() {
        let received = |wall, counter| Hlc::new(at(wall), counter, NodeId(2)).unwrap();
        // This clock's last value is (1000, 1). Each case: what is received, when, and the result.
        for (remote, now, expected) in [
            (received(1_000, 7), 1_000, (1_000, 8)),
            (received(1_000, 0), 900, (1_000, 2)),
            (received(500, 9), 900, (1_000, 2)),
            (received(1_500, 9), 1_200, (1_500, 10)),
            (received(1_500, 9), 2_000, (2_000, 0)),
        ] {
            let mut ours = HlcClock::new(NodeId(1));
            ours.tick(at(1_000)).unwrap();
            let before = ours.tick(at(1_000)).unwrap();

            let observed = ours.observe(remote, at(now)).unwrap();

            assert_eq!(
                (observed.wall().unix_millis(), observed.counter()),
                expected,
                "{remote}"
            );
            assert_eq!(observed.node(), NodeId(1), "the value is this device's own");
            assert!(observed > remote && observed > before, "{remote}");
        }
    }

    #[test]
    fn a_full_counter_is_an_error_and_never_starts_over() {
        let mut clock = HlcClock::new(NodeId(1));
        let full = Hlc::new(at(1_000), u32::MAX, NodeId(2)).unwrap();

        assert!(clock.observe(full, at(1_000)).is_err());
        assert_eq!(
            clock.tick(at(1_000)).unwrap().counter(),
            0,
            "the refused value left no trace"
        );
    }
}
