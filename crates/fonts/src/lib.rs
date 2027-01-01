//! Font files from people in, checked files for visitors out (record 0005, decision 42).
//!
//! [`read`] takes a file as somebody has it: WOFF2, WOFF, TTF or OTF. It gives one WOFF2 file, which every browser reads, and what
//! the file says about itself: the name of the family, how bold and how slanted it is, which axes can be moved, and how large its
//! letters are, so that another font can hold its place until it's there.
//!
//! Only the tables that browsers draw text with are kept. Nobody gets the rest, such as drawings with scripts in them.
#![forbid(unsafe_code)]

mod facts;
mod pack;
mod sfnt;

use std::fmt;
use std::panic::catch_unwind;

/// The most bytes that a file has. The largest variable fonts for all of Latin, Greek and Cyrillic are about one tenth of it. Those
/// with every Chinese character are larger than any page should be.
pub const MAX_BYTES: usize = 10 * 1024 * 1024;
/// The most bytes that is unpacked from it.
const MAX_UNPACKED: usize = 40 * 1024 * 1024;

/// Why a file can't be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// It's something else.
    NotAFont,
    /// It has several fonts in it.
    Collection,
    /// It's an old kind of file that browsers no longer read.
    Old,
    /// A part of it is missing, or says something that can't be.
    Broken,
    /// It has no letters.
    Empty,
    /// It's larger than [`MAX_BYTES`].
    TooLarge,
}

impl Refused {
    /// What to say, in English, as a sentence without a full stop.
    #[must_use]
    pub const fn says(self) -> &'static str {
        match self {
            Self::NotAFont => "this isn't a font. A font for a website is a WOFF2, WOFF, TTF or OTF file",
            Self::Collection => "this file has several fonts in it. Add each of them as a file of its own",
            Self::Old => "browsers no longer read this kind of font. Look for a WOFF2, TTF or OTF file of it",
            Self::Broken => "this font can't be read. A part of the file is missing or broken",
            Self::Empty => "there are no letters in this font",
            Self::TooLarge => "a font can be at most 10 MB. Look for one with fewer characters, or as WOFF2",
        }
    }
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.says())
    }
}

impl std::error::Error for Refused {}

/// What the letters of a font are like, for the one that is seen when it isn't there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Letters without feet.
    Sans,
    /// Letters with feet.
    Serif,
    /// Every letter is as wide as the others.
    Mono,
}

/// A font that has been read.
#[derive(Debug, Clone, PartialEq)]
pub struct Font {
    /// The file for visitors.
    pub woff2: Vec<u8>,
    /// What the family is called. `None` when the file doesn't say it.
    pub family: Option<String>,
    /// How bold it is: from and to. The two are the same when it can't be changed.
    pub weight: (u16, u16),
    pub is_italic: bool,
    /// How far it can lean, in degrees as CSS counts them, when that can be changed.
    pub slant: Option<(f32, f32)>,
    /// How wide it can be, in percent, when that can be changed.
    pub stretch: Option<(f32, f32)>,
    /// The other axes that can be moved, such as `opsz`, with the least and the most.
    pub axes: Vec<(String, f32, f32)>,
    pub kind: Kind,
    /// How far letters go above and below the line, and the room between lines, as parts of the size.
    pub ascent: f32,
    pub descent: f32,
    pub gap: f32,
    /// How wide letters are on average in an ordinary text, as a part of the size.
    pub width: f32,
    /// The characters that it has: from and to, in order.
    pub covers: Vec<(u32, u32)>,
}

/// Read a font.
///
/// # Errors
///
/// Returns why it can't be used.
pub fn read(file: &[u8]) -> Result<Font, Refused> {
    if file.len() > MAX_BYTES {
        return Err(Refused::TooLarge);
    }
    // What reads the parts of a file is written by others and gives an error for what is broken. Should it ever break down over one
    // instead, then only that file is refused.
    catch_unwind(|| {
        let unpacked = pack::unpack(file)?;
        let sfnt = sfnt::cleaned(&unpacked)?;
        let facts = facts::of(&sfnt.bytes)?;
        let woff2 = if sfnt.is_whole && file.starts_with(b"wOF2") {
            // It's as small as it gets, and has nothing that would be taken away.
            file.to_vec()
        } else {
            pack::pack(&sfnt.bytes)?
        };
        Ok(Font { woff2, ..facts })
    })
    .unwrap_or(Err(Refused::Broken))
}
