//! How much memory a picture may take, worked out from what its file says about itself and before anything is decoded.
//! A server with 512 MB must live through every picture that it accepts.
//!
//! Three things need room: the file, what its reader holds, and what is between the reader and the copies. When there
//! isn't room for them, a JPEG file is read smaller, but never smaller than its largest copy. What still doesn't fit is
//! kept on the disk (`place`). Only when there is no room there either, the copies are smaller, and only a picture that
//! has no room even then is refused.
//!
//! The copies themselves need as much for every picture, because there is a limit to how many pixels each may have.

use std::path::Path;

use crate::look::Look;
use crate::place::Place;
use crate::refused::Refused;
use crate::shape::Shape;

/// For one picture with its file, on a server with 512 MB of memory. Nothing works with less.
pub const LEAST: u64 = 252_000_000;

/// The most pixels of a copy. A photo that is taller than wide has this many when it's 2,560 wide.
pub const MOST_PIXELS: u64 = 12_000_000;
/// What writing a copy exactly takes for each pixel, which is only tried when there is room for it.
const WRITING_EXACTLY: u64 = 50;
/// Of the memory, for the copy itself and those before it.
const BESIDES_WRITING: u64 = 42_000_000;
/// The most pixels for which writing exactly is tried, however much memory there is. It takes seconds for each million.
const MOST_EXACT: u64 = MOST_PIXELS;
/// What writing a moving copy takes for each pixel: what was seen before, the part that changed as it is and as it's
/// written, and the library's own.
const WRITING_MOVING: u64 = 24;
/// When there isn't room for a moving copy of this many pixels, there is none for the picture.
const LEAST_MOVING: u64 = 500_000;

/// The smallest that a JPEG file is read, in eighths of its width and height.
const SMALLEST: u32 = 3;
/// What isn't counted: tables, a few rows, and what a reader has besides the pixels.
const BESIDES: u64 = 16_000_000;

/// What there is for one picture.
#[derive(Debug, Clone, Copy)]
pub struct Room<'a> {
    /// In bytes, with the file.
    pub memory: u64,
    /// Where files can be written for what doesn't fit in it.
    pub folder: Option<&'a Path>,
}

/// Where the reader of a picture works.
pub struct Desk {
    place: Option<Place>,
    memory: u64,
}

impl Desk {
    /// Read the picture here.
    pub fn work<T>(self, work: impl FnOnce() -> T) -> T {
        match self.place {
            Some(place) => place.work(self.memory, work),
            None => work(),
        }
    }
}

impl Room<'_> {
    /// How many pixels a copy may have for which writing it exactly is tried.
    pub fn most_exact(self) -> u64 {
        (self.memory.saturating_sub(BESIDES_WRITING) / WRITING_EXACTLY).min(MOST_EXACT)
    }

    /// Somewhere to work with `memory` bytes in memory, and room for `needed` bytes on the disk.
    fn on_disk(self, needed: u64, memory: u64) -> Option<Desk> {
        // Each piece is a bit longer there, and there can be small gaps between them.
        let place = Place::new(self.folder?, needed + needed / 16 + BESIDES)?;
        Some(Desk {
            place: Some(place),
            memory,
        })
    }

    /// The same without the disk. Only a file that lied about itself, and whose reader takes more than was found out,
    /// has something there after all.
    fn in_memory(self, memory: u64) -> Desk {
        let place = self.folder.and_then(|folder| Place::new(folder, 0));
        Desk {
            place,
            memory: memory + BESIDES,
        }
    }

    /// Find room for a picture that stands still, and say in `look` how it's read.
    pub fn for_still(self, file: &[u8], look: &mut Look, shape: &mut Shape) -> Result<Desk, Refused> {
        let to_read = self.memory.saturating_sub(file.len() as u64);
        let whole = (look.width, look.height);
        let largest = shape.largest_of(whole);
        let needed = |look: &Look| {
            let size = look.read_size();
            let largest = (largest.0.min(size.0), largest.1.min(size.1));
            look.held.max(look.kept + shape.between(size, largest, look.clear))
        };
        let sizes = if look.can_be_smaller() { SMALLEST..=8 } else { 8..=8 };
        let read_at = |look: &mut Look, eighths| {
            if look.can_be_smaller() {
                look.read_at(eighths);
            }
        };
        let is_enough = |look: &Look| {
            let size = look.read_size();
            size.0 >= largest.0 && size.1 >= largest.1
        };
        for eighths in sizes.clone().rev() {
            read_at(look, eighths);
            if is_enough(look) && needed(look) <= to_read {
                return Ok(self.in_memory(to_read));
            }
        }
        // As small as the largest copy allows, because it's slow.
        if let Some(eighths) = sizes.clone().find(|eighths| {
            read_at(look, *eighths);
            is_enough(look)
        }) {
            read_at(look, eighths);
            if let Some(desk) = self.on_disk(needed(look), to_read.saturating_sub(BESIDES)) {
                return Ok(desk);
            }
        }
        // With little memory at the moment, it's better to wait than to have a small picture for ever.
        for eighths in sizes.rev().filter(|_| self.memory >= LEAST) {
            read_at(look, eighths);
            if needed(look) <= to_read {
                shape.at_most(look.read_size());
                return Ok(self.in_memory(to_read));
            }
        }
        // It's the last size that was tried, so it's the smallest.
        Err(too_heavy(look, |smaller| needed(smaller) <= to_read))
    }

    /// Find room for a moving picture, and say for how many pixels writing exactly is tried. The reader still has the
    /// picture while the copies are written, so both need room at once.
    pub fn for_moving(self, file: &[u8], look: &Look, shape: &mut Shape) -> Result<(Desk, u64), Refused> {
        let mut most = MOST_PIXELS;
        loop {
            shape.limit(most)?;
            let (width, height) = shape.sizes.last().copied().unwrap_or((1, 1));
            let pixels = u64::from(width) * u64::from(height);
            let written = file.len() as u64 + pixels * WRITING_MOVING + BESIDES;
            if let Some(left) = self.memory.checked_sub(written) {
                let exact = |left: u64| (left / WRITING_EXACTLY).min(MOST_EXACT);
                if let Some(left) = left.checked_sub(look.held) {
                    return Ok((self.in_memory(look.held + pixels * WRITING_MOVING), exact(left)));
                }
                // The pieces that the writer has are counted with those of the reader.
                let in_memory = left / 2 + pixels * WRITING_MOVING / 2;
                if let Some(desk) = self.on_disk(look.held + pixels * WRITING_MOVING, in_memory) {
                    return Ok((desk, exact(left / 2)));
                }
            }
            if most <= LEAST_MOVING || self.memory < LEAST {
                let to_read = self.memory.saturating_sub(written);
                return Err(too_heavy(look, |smaller| smaller.held <= to_read));
            }
            most /= 2;
        }
    }
}

/// It says how many pixels the same picture could have, in steps of a hundredth.
fn too_heavy(look: &Look, has_room: impl Fn(&Look) -> bool) -> Refused {
    let smaller = (1..100).rev().map(|percent| look.smaller(percent));
    let most = smaller.into_iter().find(has_room).map_or(0, |look| look.shown());
    Refused::TooHeavy {
        width: look.width,
        height: look.height,
        most,
    }
}
