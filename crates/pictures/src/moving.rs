//! Writing a moving copy, one picture after the other, so they are never all in memory. Only the part that changed is
//! written, and what didn't change inside of it is seen through.
//!
//! Google's library has something for this too. It took 76 bytes of memory for each pixel, so a copy as wide as others
//! had no room on a small server.

use std::collections::HashSet;

use image::RgbaImage;

use crate::clock::Clock;
use crate::parts::{self, Shown};
use crate::webp::{NotWritten, Quality, write_pixels};

/// Measured: half the time of the usual work, for files that are 1 % larger.
const GOOD: Quality = Quality::Good(75.0, 2);
const EXACT: Quality = Quality::Exact(75.0, 2);
/// With more colors than this, a picture is a photo, and exact ones of those are always larger.
const MOST_COLORS: usize = 256;
/// With fewer than this, an exact one is always smaller.
const FEW_COLORS: usize = 32;
/// The longest that one picture can be shown, in thousandths of a second.
const LONGEST_SHOWN: u32 = 0xff_ffff;
/// Pictures that aren't exact are written in squares of so many pixels.
const SQUARE: usize = 8;

pub struct Moving {
    size: (u32, u32),
    plays: u16,
    /// How many pixels a picture may have for which writing it exactly is tried.
    most_exact: u64,
    clock: Clock,
    /// What is seen now.
    now: Option<RgbaImage>,
    /// The last picture and since when it's shown. It's written when it's known for how long.
    waiting: Option<(Written, u32)>,
    film: Vec<u8>,
    clear: bool,
}

struct Written {
    shown: Shown,
    file: Vec<u8>,
}

impl Moving {
    /// `plays` is how many times it plays, and 0 is for ever.
    pub const fn new(size: (u32, u32), plays: u16, most_exact: u64, clock: Clock) -> Self {
        Self {
            size,
            plays,
            most_exact,
            clock,
            now: None,
            waiting: None,
            film: Vec::new(),
            clear: false,
        }
    }

    /// The next picture, and when it's shown, in thousandths of a second from the beginning.
    pub fn add(&mut self, picture: &RgbaImage, at: u32) -> Result<(), NotWritten> {
        if picture.dimensions() != self.size {
            return Err(NotWritten);
        }
        let changed = match &self.now {
            None => Some(Part::all(self.size)),
            Some(now) => Part::changed(now, picture),
        };
        // The same picture is just shown longer, unless that is longer than one can be.
        let too_long = |since: u32| at - since > LONGEST_SHOWN / 2;
        let changed = changed.or_else(|| {
            self.waiting
                .as_ref()
                .is_some_and(|last| too_long(last.1))
                .then_some(Part::ONE)
        });
        let Some(part) = changed else {
            return Ok(());
        };
        self.end_last(at)?;
        let written = self.write(picture, part)?;
        self.clear |= parts::is_clear(&written.file);
        self.waiting = Some((written, at));
        match &mut self.now {
            Some(now) => now.copy_from_slice(picture),
            None => self.now = Some(picture.clone()),
        }
        Ok(())
    }

    /// The whole file. The last picture is shown until `end`.
    pub fn finish(mut self, end: u32) -> Result<Vec<u8>, NotWritten> {
        self.end_last(end)?;
        drop(self.now);
        parts::moving_file(self.size, self.clear, self.plays, &self.film)
    }

    fn end_last(&mut self, at: u32) -> Result<(), NotWritten> {
        if let Some((mut last, since)) = self.waiting.take() {
            last.shown.time = (at - since).min(LONGEST_SHOWN);
            parts::add_picture(&mut self.film, last.shown, &last.file)?;
        }
        Ok(())
    }

    fn write(&self, picture: &RgbaImage, part: Part) -> Result<Written, NotWritten> {
        let size = (part.width, part.height);
        let new = part.of(picture);
        // Only what is solid can be put over what was there. Anything else would be mixed with it.
        let before = self.now.as_ref().map(|now| part.of(now));
        let over = before.filter(|before| {
            let mut both = pixels(&new).iter().zip(pixels(before));
            both.all(|(new, before)| new[3] == 255 || (new[3] == 0 && before[3] == 0))
        });
        let write = |bytes: &[u8], quality| write_pixels(bytes, size, 4, quality, self.clock);
        let is_over = over.is_some();
        // Exact or not, whichever is smaller for each picture: a recording of a screen would become larger than the GIF
        // file that it was. How many colors there are often says which it will be.
        let colors = colors(&new);
        let has_room = u64::from(size.0) * u64::from(size.1) <= self.most_exact;
        let exact = (has_room && colors <= MOST_COLORS)
            .then(|| match &over {
                None => write(&new, EXACT),
                Some(before) => {
                    let mut new = new.clone();
                    for (new, before) in new.as_chunks_mut::<4>().0.iter_mut().zip(pixels(before)) {
                        if new == before {
                            *new = [0; 4];
                        }
                    }
                    write(&new, EXACT)
                }
            })
            .transpose()?;
        let good = (exact.is_none() || colors >= FEW_COLORS)
            .then(|| {
                let mut new = new;
                if let Some(before) = over {
                    leave_out_squares(&mut new, &before, part.width as usize);
                }
                write(&new, GOOD)
            })
            .transpose()?;
        let file = match (good, exact) {
            (Some(good), Some(exact)) => {
                if exact.len() <= good.len() {
                    exact
                } else {
                    good
                }
            }
            (good, exact) => good.or(exact).ok_or(NotWritten)?,
        };
        let shown = Shown {
            left: part.left,
            top: part.top,
            width: part.width,
            height: part.height,
            time: 0,
            over: is_over,
        };
        Ok(Written { shown, file })
    }
}

fn pixels(bytes: &[u8]) -> &[[u8; 4]] {
    bytes.as_chunks::<4>().0
}

/// Whether two pixels look the same. The color of what can't be seen doesn't matter.
fn same(one: [u8; 4], other: [u8; 4]) -> bool {
    one == other || (one[3] == 0 && other[3] == 0)
}

/// How many colors there are, up to one more than [`MOST_COLORS`].
fn colors(bytes: &[u8]) -> usize {
    let mut seen = HashSet::new();
    let mut last = None;
    for pixel in pixels(bytes) {
        // The next pixel often has the same.
        if last.replace(pixel) != Some(pixel) && seen.insert(*pixel) && seen.len() > MOST_COLORS {
            break;
        }
    }
    seen.len()
}

/// Make squares seen through where nothing in them changed. A single pixel would take more room than it saves.
fn leave_out_squares(new: &mut [u8], before: &[u8], width: usize) {
    let row = width * 4;
    for (new, before) in new.chunks_mut(row * SQUARE).zip(before.chunks(row * SQUARE)) {
        for from in (0..row).step_by(SQUARE * 4) {
            let square = from..(from + SQUARE * 4).min(row);
            let mut rows = new.chunks_exact(row).zip(before.chunks_exact(row));
            if rows.all(|(new, before)| new[square.clone()] == before[square.clone()]) {
                for row in new.chunks_exact_mut(row) {
                    row[square.clone()].fill(0);
                }
            }
        }
    }
}

/// A part of a picture. It begins at even numbers, because the format has no others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Part {
    left: u32,
    top: u32,
    width: u32,
    height: u32,
}

impl Part {
    const ONE: Self = Self::all((1, 1));

    const fn all((width, height): (u32, u32)) -> Self {
        Self {
            left: 0,
            top: 0,
            width,
            height,
        }
    }

    /// The smallest part with everything that is different.
    fn changed(before: &RgbaImage, now: &RgbaImage) -> Option<Self> {
        let row = now.width() as usize * 4;
        let mut found: Option<[usize; 4]> = None;
        for (y, (before, now)) in before.chunks_exact(row).zip(now.chunks_exact(row)).enumerate() {
            if before == now {
                continue;
            }
            let mut different = pixels(before)
                .iter()
                .zip(pixels(now))
                .map(|(one, other)| !same(*one, *other));
            if let Some(first) = different.position(|different| different) {
                let mut both = pixels(before).iter().zip(pixels(now));
                let last = both.rposition(|(one, other)| !same(*one, *other)).unwrap_or(first);
                let [left, top, right, _] = found.unwrap_or([first, y, last, y]);
                found = Some([left.min(first), top, right.max(last), y]);
            }
        }
        let [left, top, right, bottom] = found?.map(|side| u32::try_from(side).unwrap_or(0));
        let (left, top) = (left & !1, top & !1);
        Some(Self {
            left,
            top,
            width: right + 1 - left,
            height: bottom + 1 - top,
        })
    }

    /// The bytes of this part of a picture.
    fn of(self, picture: &RgbaImage) -> Vec<u8> {
        let row = picture.width() as usize * 4;
        let (from, to) = (self.left as usize * 4, (self.left + self.width) as usize * 4);
        let rows = picture
            .chunks_exact(row)
            .skip(self.top as usize)
            .take(self.height as usize);
        let mut part = Vec::with_capacity((to - from) * self.height as usize);
        rows.for_each(|row| part.extend_from_slice(&row[from..to]));
        part
    }
}
