//! Why a file was refused. These are types with the numbers in them and no sentences, because the screens say it in
//! the reader's own language.

use serde::{Deserialize, Serialize};

use crate::format::{Format, Other};

/// Why no copies were made. Nothing is kept of the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Refused {
    /// The file has no known picture in it, whatever its name says.
    NotAPicture,
    /// A kind of picture that we don't take.
    NotSupported(Other),
    /// More bytes than allowed.
    TooLarge { bytes: u64, most: u64 },
    /// More pixels than allowed.
    TooManyPixels { width: u32, height: u32, most: u64 },
    /// Reading it would take more memory than there is for one picture. Some kinds of files take much more than others,
    /// so `most` is how many pixels one of this kind may have.
    TooHeavy { width: u32, height: u32, most: u64 },
    /// All the pictures of a moving picture have more pixels together than allowed.
    TooMuchMotion { frames: u32, pixels: u64, most: u64 },
    /// So much longer than wide, or the other way, that no copy can have its shape.
    TooNarrow { width: u32, height: u32 },
    /// Colors for a printing press (CMYK), which screens can't show as they were meant. Saving it as RGB helps.
    PrintColors,
    /// The file ends before the picture does, such as after a broken download.
    CutOff(Format),
    /// The file breaks the rules of its own kind.
    Damaged(Format),
    /// A rare variant that we can't read, such as a JPEG file with 12 bits for each color.
    Unusual(Format),
    /// A drawing with something in it that isn't drawing. Never empty, and in the order of the file.
    Suspicious(Vec<Finding>),
    /// It wasn't done in time. The file asks for much, or the computer is busy.
    TooSlow,
    /// There was no memory to write a copy. This isn't the file's fault, and it can be tried again.
    NoMemory,
}

/// Something in a drawing that isn't allowed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub found: Found,
    /// Counted from 1. When the whole drawing is too much, there is no line to point at.
    pub line: Option<u32>,
}

/// What was found in a drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Found {
    /// A script.
    Script,
    /// Something that runs when a person points at or opens the drawing, such as `onload`.
    EventHandler,
    /// A link that runs code instead of leading somewhere.
    CodeLink,
    /// A web page, or a part of one, inside the drawing. Some programs put text there.
    WebPage,
    /// Something fetched from another address: a picture, a font, a style or a part of a drawing.
    External,
    /// A file inside the drawing that isn't a picture we take. A drawing within the drawing is one of these.
    EmbeddedFile,
    /// A document type that isn't the usual one line at the beginning, or a second one.
    DocumentType,
    /// A document type that defines something, such as entities: names that unfold into something else. Old versions of
    /// Illustrator write these for their own notes.
    Definitions,
    /// Parts that contain themselves.
    Loop,
    /// Parts within parts, deeper than any real drawing.
    TooDeep,
    /// It has something that browsers can need any time to draw, such as text, effects and pictures, or more than they
    /// draw quickly. The person's own browser can make it into a picture.
    TooMuch,
    /// An effect or a pattern that would use up the memory.
    HugeEffect,
}
