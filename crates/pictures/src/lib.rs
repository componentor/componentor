//! Pictures from strangers in, safe copies out (record 0009, Decisions 10 to 15).
//!
//! [`make`] takes the bytes of a file and gives the copies that visitors get. It has no network and no threads of its
//! own: the server decides when it runs, and keeps the original. The only files are those for what doesn't fit in
//! memory, and only a [`worker`] has them.
//!
//! | Module | What it does |
//! |---|---|
//! | `format` | what a file is, by its content |
//! | `look` | the size, how many pictures there are, and whether the file is whole, before anything is decoded |
//! | `hidden` | what a file says besides its picture, only to tell whoever uploads it |
//! | `budget` | how much memory it may take, also before anything is decoded |
//! | `place` | room on the disk, for what is too large for the memory |
//! | `worker` | a program of its own for each picture, which can break down without the server |
//! | `alone` | what that program does to itself first |
//! | `returned` | memory goes back to the computer when a picture is done |
//! | `clock` | when the time is over, for everything that can take long |
//! | `rows` | reads a picture a few rows at a time |
//! | `film` | the pictures of a moving PNG file |
//! | `raster` | JPEG, PNG, WebP and GIF, still and moving |
//! | `shape` | smaller, turned the right way, and in sRGB |
//! | `webp` | writes a copy |
//! | `parts` | what a WebP file is made of |
//! | `moving` | writes a moving copy |
//! | `video` | looks through a video, and takes away what it says besides its picture and sound |
//! | `svg` | checks drawings against a list of what is allowed, and writes them anew |
//!
//! Nothing written in C ever reads a stranger's file. The copies have only what was drawn: no place, no time, no
//! names, no color profile and no preview.
//!
//! **What it doesn't do with colors:** profiles in the file (ICC) are followed, also wide and gray ones. Colors for
//! printing (CMYK) are refused. Other ways to describe colors are not read: the older ones of PNG (`gAMA`, `cHRM`), the
//! newest one (`cICP`), and the extra brightness that some phones add (HDR). Such a picture is shown as if it were
//! sRGB.
#![deny(unsafe_code)]

mod alone;
mod budget;
mod clock;
mod film;
mod format;
mod hidden;
mod look;
#[cfg(test)]
mod memory;
#[cfg(test)]
mod memory_tests;
mod moving;
mod parts;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod place;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
#[path = "no_place.rs"]
mod place;
mod raster;
mod refused;
mod returned;
mod rows;
mod shape;
pub mod svg;
mod video;
mod webp;
pub mod worker;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::time::Duration;

use clock::Clock;
pub use format::{Format, Other};
pub use hidden::Hidden;
pub use refused::{Finding, Found, Refused};
use serde::{Deserialize, Serialize};
pub use svg::LeftOut;
pub use video::{NotAVideo, Video, video};

/// How wide the copies are, in pixels.
pub const WIDTHS: [u32; 6] = [320, 640, 960, 1280, 1920, 2560];

/// Enough memory for every picture, in bytes. A server with 512 MB has that much besides everything else.
pub const LEAST_MEMORY: u64 = budget::LEAST;

/// What a file may have. More is refused before it's decoded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    /// The size of the file.
    pub bytes: u64,
    /// Of one picture, and of all those inside a drawing together.
    pub pixels: u64,
    /// Of all the pictures of a moving one together. Small ones count as 10,000 each.
    pub motion: u64,
    /// For everything that is done to one file, whatever it is.
    pub time: Duration,
    /// How many bytes of memory a picture may take. [`LEAST_MEMORY`] is enough for every one. With less, only smaller ones
    /// work. With more, large pictures are read faster, and more of their copies are tried exactly.
    pub memory: u64,
    /// Where files can be written for what doesn't fit in memory. They have no name, and they're gone when the picture
    /// is done. Without it, some kinds of files can have fewer pixels.
    pub folder: Option<PathBuf>,
}

impl Limits {
    fn room(&self) -> budget::Room<'_> {
        budget::Room {
            memory: self.memory,
            folder: self.folder.as_deref(),
        }
    }
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            bytes: 25 << 20,
            pixels: 50_000_000,
            motion: 100_000_000,
            time: Duration::from_mins(1),
            memory: LEAST_MEMORY,
            folder: None,
        }
    }
}

/// What came of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    /// What the file was.
    pub format: Format,
    /// The size of the picture, turned the right way. For a drawing, it's the size that it asks for.
    pub width: u32,
    pub height: u32,
    /// From small to large. A moving picture has its first picture before them, and a drawing has one copy.
    pub copies: Vec<PictureCopy>,
    /// What a drawing lost that can change how it looks. The uploader should be told.
    pub left_out: Vec<LeftOut>,
    /// What the file says besides its picture. No copy has it.
    pub hidden: Vec<Hidden>,
}

/// A file that visitors get.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PictureCopy {
    pub kind: CopyKind,
    pub width: u32,
    pub height: u32,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CopyKind {
    /// A WebP file.
    Still,
    /// The first picture of a moving one, as a WebP file: for those who want less motion, and for when it's paused.
    FirstFrame,
    /// A moving WebP file.
    Moving,
    /// An SVG file. It must be sent with [`svg::HEADERS`].
    Drawing,
}

impl PictureCopy {
    fn new(kind: CopyKind, (width, height): (u32, u32), bytes: Vec<u8>) -> Self {
        Self {
            kind,
            width,
            height,
            bytes,
        }
    }

    /// The name of its file, which is different for each copy of one picture.
    #[must_use]
    pub fn name(&self) -> String {
        match self.kind {
            CopyKind::Still | CopyKind::Moving => format!("{}.webp", self.width),
            CopyKind::FirstFrame => "still.webp".into(),
            CopyKind::Drawing => "drawing.svg".into(),
        }
    }

    #[must_use]
    pub const fn content_type(&self) -> &'static str {
        match self.kind {
            CopyKind::Drawing => "image/svg+xml",
            _ => "image/webp",
        }
    }
}

/// Make the copies of a file. It takes seconds and much memory for a large picture, and nobody knows what a stranger's
/// file does to a reader. So a server lets a [`worker`] do it, one at a time.
///
/// # Errors
///
/// [`Refused`] says what is wrong with the file.
pub fn make(file: &[u8], limits: &Limits) -> Result<Made, Refused> {
    let bytes = file.len() as u64;
    if bytes > limits.bytes {
        let most = limits.bytes;
        return Err(Refused::TooLarge { bytes, most });
    }
    let format = Format::of(file)?;
    returned::give_back_large_pieces();
    let clock = Clock::new(limits.time);
    let made = catch_unwind(AssertUnwindSafe(|| match format {
        Format::Svg => svg::make(file, limits, clock),
        format => raster::make(file, format, limits, clock),
    }));
    // A decoder that gives up in the middle of a broken file says nothing about the next one.
    made.unwrap_or(Err(Refused::Damaged(format)))
}
