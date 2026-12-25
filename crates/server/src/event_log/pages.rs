//! Pages of a list that comes from several places.
//!
//! Each source has an order of its own, and events come and go in one of them at a time. So a page is bounded in each
//! source: it has everything from `low` up to, but not including, `high`. The older page ends where this one begins, and
//! the newer one begins where it ends. That way nothing is left out or shown twice, whatever happens in the meantime.

use std::fmt;
use std::str::FromStr;

use super::{Event, Page};

const SOURCES: usize = 3;

/// A position in each source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Cursor([u128; SOURCES]);

impl fmt::Display for Cursor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [one, two, three] = self.0;
        write!(f, "{one:x}.{two:x}.{three:x}")
    }
}

/// An address that nobody was sent to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoSuchPlace;

impl FromStr for Cursor {
    type Err = NoSuchPlace;

    fn from_str(text: &str) -> Result<Self, NoSuchPlace> {
        let mut parts = text.split('.').map(|part| {
            let is_hex = !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_hexdigit());
            u128::from_str_radix(if is_hex { part } else { "" }, 16).map_err(|_| NoSuchPlace)
        });
        let mut next = || parts.next().ok_or(NoSuchPlace)?;
        let positions = [next()?, next()?, next()?];
        parts.next().is_none().then_some(Self(positions)).ok_or(NoSuchPlace)
    }
}

/// Which page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Place {
    #[default]
    Newest,
    /// What came before these positions.
    Before(Cursor),
    /// What came from these positions on, the nearest first.
    After(Cursor),
}

impl Place {
    pub(super) fn way(&self, source: usize) -> Way {
        match self {
            Self::Newest => Way::Down(None),
            Self::Before(Cursor(at)) => Way::Down(Some(at[source])),
            Self::After(Cursor(at)) => Way::Up(at[source]),
        }
    }
}

/// How one source is read.
#[derive(Debug, Clone, Copy)]
pub(super) enum Way {
    /// From below this position to the oldest.
    Down(Option<u128>),
    /// From this position to the newest.
    Up(u128),
}

impl Way {
    pub(super) const fn below(self) -> Option<u128> {
        match self {
            Self::Down(below) => below,
            Self::Up(_) => None,
        }
    }

    pub(super) const fn from(self) -> Option<u128> {
        match self {
            Self::Down(_) => None,
            Self::Up(from) => Some(from),
        }
    }

    pub(super) const fn is_newest_first(self) -> bool {
        matches!(self, Self::Down(_))
    }
}

/// An event, and the rows that it is.
#[derive(Debug)]
pub(super) struct Found {
    low: u128,
    high: u128,
    pub(super) event: Event,
}

impl Found {
    pub(super) const fn at(position: u128, event: Event) -> Self {
        Self {
            low: position,
            high: position.saturating_add(1),
            event,
        }
    }

    pub(super) fn also_at(&mut self, position: u128) {
        self.low = self.low.min(position);
        self.high = self.high.max(position.saturating_add(1));
    }
}

/// Put a page together from what each source has nearest to `place`. A source that has more than a page gave one more.
pub(super) fn merge(place: &Place, size: usize, sources: [Vec<Found>; SOURCES]) -> Page {
    let down = place.way(0).is_newest_first();
    // Where this page begins in each source. For the newest page that is above everything there is.
    let start = match place {
        Place::Newest => std::array::from_fn(|source| sources[source].first().map_or(0, |found| found.high)),
        Place::Before(Cursor(at)) | Place::After(Cursor(at)) => *at,
    };
    let mut end = start;
    let mut rest = sources.map(|found| found.into_iter().peekable());
    let mut events = Vec::new();
    loop {
        // The nearest in time. Each source keeps its own order, also when a clock went back.
        let mut nearest = None;
        for (source, found) in rest.iter_mut().enumerate() {
            let Some(at) = found.peek().map(|found| found.event.at()) else {
                continue;
            };
            // The second time of two is the other source's, so that both ways give the same order.
            let is_nearer = |(_, best)| if down { at > best } else { at <= best };
            if nearest.is_none_or(is_nearer) {
                nearest = Some((source, at));
            }
        }
        let Some((source, _)) = nearest else { break };
        if events.len() == size {
            break;
        }
        if let Some(found) = rest[source].next() {
            end[source] = if down { found.low } else { found.high };
            events.push(found.event);
        }
    }
    let is_more = rest.iter_mut().any(|found| found.peek().is_some());
    if down {
        Page {
            newer: (*place != Place::Newest).then_some(Cursor(start)),
            older: is_more.then_some(Cursor(end)),
            events,
        }
    } else {
        events.reverse();
        Page {
            newer: is_more.then_some(Cursor(end)),
            older: Some(Cursor(start)),
            events,
        }
    }
}

#[cfg(test)]
mod tests {
    use componentor_accounts::audit::Line;
    use laravel::str::Uuid;
    use laravel::time::Timestamp;

    use super::*;

    /// What a source has, as its positions and times.
    type Rows = Vec<(u128, i64)>;

    fn read(sources: &[Rows; SOURCES], place: &Place, size: usize) -> (Vec<(usize, u128)>, Page) {
        let read = |source: usize| {
            let way = place.way(source);
            let mut rows: Rows = sources[source]
                .iter()
                .copied()
                .filter(|(at, _)| way.below().is_none_or(|below| *at < below))
                .filter(|(at, _)| way.from().is_none_or(|from| *at >= from))
                .collect();
            if way.is_newest_first() {
                rows.reverse();
            }
            rows.truncate(size + 1);
            let found = |(position, at): (u128, i64)| {
                let line = Line {
                    id: Uuid::from_u128(position),
                    person_id: Uuid::nil(),
                    action: source.to_string(),
                    target_id: None,
                    provider: None,
                    happened_at: Timestamp::from_millisecond(at).unwrap(),
                };
                Found::at(position, Event::Audited(line))
            };
            rows.into_iter().map(found).collect()
        };
        let page = merge(place, size, [read(0), read(1), read(2)]);
        let seen = page.events.iter().map(|event| match event {
            Event::Audited(line) => (line.action.parse().unwrap(), line.id.as_u128()),
            _ => unreachable!(),
        });
        (seen.collect(), page)
    }

    /// Every way through the pages shows each event once, in the same order, also when more happens on the way.
    #[test]
    fn nothing_is_left_out_or_shown_twice() {
        // The third source has a clock that went back, and one is empty for a while.
        let mut sources: [Rows; SOURCES] = [
            (1..40).map(|at| (at * 3, i64::try_from(at).unwrap() * 10)).collect(),
            Vec::new(),
            vec![(5, 50), (6, 45), (7, 300), (9, 1_000)],
        ];
        for size in [1, 2, 7, 42] {
            let (all, _) = read(&sources, &Place::Newest, 1_000);
            assert_eq!(all.len(), 43);
            let (mut seen, mut page) = read(&sources, &Place::Newest, size);
            assert_eq!(page.newer, None);
            let mut pages = vec![seen.clone()];
            let before = sources.clone();
            // This happens while someone reads.
            sources[0].push((1_000, 2_000));
            sources[1].push((1, 2_001));
            while let Some(older) = page.older {
                let (more, next) = read(&sources, &Place::Before(older), size);
                assert!(!more.is_empty());
                seen.extend(&more);
                pages.push(more);
                page = next;
            }
            assert_eq!(seen, all, "{size} on a page");
            // And back again. Two more are in front now, so the pages begin elsewhere, with the same in them.
            let mut back = pages.pop().unwrap();
            while let Some(newer) = page.newer {
                let (more, next) = read(&sources, &Place::After(newer), size);
                back.splice(0..0, more);
                page = next;
            }
            let (now, _) = read(&sources, &Place::Newest, 1_000);
            assert_eq!(back, now, "{size} on a page, back");
            sources = before;
        }
    }

    #[test]
    fn a_cursor_is_read_as_it_was_written() {
        let cursor = Cursor([7, u128::MAX, 0]);
        assert_eq!(cursor.to_string().parse(), Ok(cursor));
        for wrong in [
            "",
            "1.2",
            "1.2.3.4",
            "1.+2.3",
            "1..3",
            "x.1.2",
            &format!("1{}.1.1", "0".repeat(32)),
        ] {
            assert_eq!(wrong.parse::<Cursor>(), Err(NoSuchPlace), "{wrong}");
        }
    }
}
