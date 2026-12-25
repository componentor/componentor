//! Each picture is made in a program of its own: the server starts itself again, with only this to do.
//!
//! Reading a stranger's file can take all of the memory, never end, or bring down the whole program, whatever we check
//! before. In a program of its own, that costs this one picture, and the site goes on:
//!
//! - It says to the system that it's the first one to be stopped when memory runs out (Linux).
//! - It can't take more memory than it was told. Linux watches over all of it. Elsewhere, only our own allocator does
//!   (see `place`), and what the writer of copies takes isn't counted.
//! - The server stops it when its time is over. It also stops by itself when the server is gone.
//! - It gets nothing but the file: no settings and no connections. It's still a program of the same user on the same
//!   computer, so it can open the files that this user can. It can't read the memory or the settings of the server
//!   (Linux, see [`hide`]).
//!
//! The server writes a question to it ([`question`] and the file), and reads the answer ([`answer`]). It never answers
//! more than one.

use std::io::{self, Read, Write};
use std::process;
use std::thread;

use serde::{Deserialize, Serialize};

pub use crate::alone::{hide, keep_little};
use crate::hidden::Hidden;
use crate::svg::LeftOut;
use crate::{CopyKind, Format, Limits, Made, PictureCopy, Refused, alone, make};

/// The server's own program does this work when it's asked for this, with the version of the server after it.
pub const ARGUMENT: &str = "picture-worker";
/// How a program ends that isn't of the version it was asked for.
pub const OTHER_VERSION: i32 = 3;

/// What a program takes besides the picture: itself, and what a copy needs that nobody counted before.
pub const BESIDES: u64 = 60_000_000;
/// More copies than any picture has, and more pixels than any side of one has.
const MOST_COPIES: usize = 16;
const LONGEST_SIDE: u32 = 100_000;
/// The most bytes of a question or an answer without the files in it.
const LONGEST: u32 = 1 << 20;

#[derive(Debug, Serialize, Deserialize)]
struct Question {
    limits: Limits,
    /// How long the file is, which comes right after this.
    bytes: u64,
    /// The most memory that the program may take.
    memory: u64,
}

#[derive(Debug, Serialize, Deserialize)]
struct Answer {
    format: Format,
    width: u32,
    height: u32,
    /// What each copy is, and how many bytes it has. They come after this, one after the other.
    copies: Vec<(CopyKind, u32, u32, usize)>,
    left_out: Vec<LeftOut>,
    hidden: Vec<Hidden>,
}

/// What to write to the worker before a file of so many bytes. Then leave it open: when it's closed, the worker stops.
#[must_use]
pub fn question(limits: &Limits, bytes: u64) -> Vec<u8> {
    question_within(limits, bytes, limits.memory.saturating_add(BESIDES))
}

/// The same with this much memory for the whole program.
#[must_use]
pub fn question_within(limits: &Limits, bytes: u64, memory: u64) -> Vec<u8> {
    let question = Question {
        limits: limits.clone(),
        bytes,
        memory,
    };
    with_length(&question)
}

/// What the worker wrote. `None` when that isn't a whole answer, because it didn't live to give one, or when it isn't one
/// that we would give: a stranger's file could have taken over the program that reads it.
#[must_use]
pub fn answer(mut all: Vec<u8>) -> Option<Result<Made, Refused>> {
    let mut written = &all[..];
    let answer: Result<Answer, Refused> = read(&mut written).ok()?;
    let answer = match answer {
        Ok(answer) => answer,
        Err(refused) => return written.is_empty().then_some(Err(refused)),
    };
    if !answer.is_plausible(written.len()) {
        return None;
    }
    // From the last to the first, so that there are never two of more than one.
    let mut copies = Vec::with_capacity(answer.copies.len());
    for (kind, width, height, bytes) in answer.copies.into_iter().rev() {
        let copy = all.split_off(all.len().checked_sub(bytes)?);
        all.shrink_to_fit();
        let is_right = match kind {
            CopyKind::Drawing => copy.starts_with(b"<svg "),
            _ => copy.starts_with(b"RIFF") && copy.get(8..12) == Some(b"WEBP"),
        };
        if !is_right {
            return None;
        }
        copies.push(PictureCopy::new(kind, (width, height), copy));
    }
    copies.reverse();
    Some(Ok(Made {
        format: answer.format,
        width: answer.width,
        height: answer.height,
        copies,
        left_out: answer.left_out,
        hidden: answer.hidden,
    }))
}

impl Answer {
    /// Whether these can be the copies of a picture, with so many bytes together.
    fn is_plausible(&self, bytes: usize) -> bool {
        let is_drawing = self.format == Format::Svg;
        let all = self
            .copies
            .iter()
            .try_fold(0_usize, |all, (.., bytes)| all.checked_add(*bytes));
        let mut names: Vec<_> = self.copies.iter().map(|(kind, width, ..)| (*kind, *width)).collect();
        names.sort_unstable_by_key(|(kind, width)| (*kind as u8, *width));
        names.dedup();
        (1..=MOST_COPIES).contains(&self.copies.len())
            && names.len() == self.copies.len()
            && all == Some(bytes)
            && self.copies.iter().all(|(kind, width, height, _)| {
                (*kind == CopyKind::Drawing) == is_drawing
                    && (1..=LONGEST_SIDE).contains(width)
                    && (1..=LONGEST_SIDE).contains(height)
            })
    }
}

/// Do the work and end the program, if that is what this program was started for. It must be the first thing that a
/// program does, before it reads any settings.
///
/// `version` is the program's own. A server says its version too: when the program on the disk is another one by now,
/// after an upgrade while the server runs, it does nothing and ends with [`OTHER_VERSION`].
pub fn run_if_asked(version: &str) {
    let mut arguments = std::env::args_os().skip(1);
    if arguments.next().is_none_or(|first| first != ARGUMENT) {
        return;
    }
    if arguments.next().is_none_or(|asked| asked != version) || arguments.next().is_some() {
        process::exit(OTHER_VERSION);
    }
    process::exit(i32::from(run().is_err()));
}

/// Take no more memory than this, as a worker does. Only for the tests of that limit.
#[doc(hidden)]
pub fn take_at_most(memory: u64) {
    alone::limit(memory, std::time::Duration::from_secs(60));
}

fn run() -> io::Result<()> {
    alone::begin();
    let mut input = io::stdin().lock();
    let Question { limits, bytes, memory } = read(&mut input)?;
    alone::limit(memory, limits.time);
    let mut file = Vec::with_capacity(usize::try_from(bytes.min(limits.bytes)).unwrap_or_default());
    input.by_ref().take(bytes).read_to_end(&mut file)?;
    if file.len() as u64 != bytes {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    drop(input);
    // The server says nothing more. When it's gone, nobody waits for the answer.
    thread::Builder::new().stack_size(128 * 1024).spawn(|| {
        let _ = io::stdin().read(&mut [0]);
        process::exit(1);
    })?;

    let made = make(&file, &limits);
    drop(file);
    let mut output = io::stdout().lock();
    let answer = made.as_ref().map(|made| Answer {
        format: made.format,
        width: made.width,
        height: made.height,
        copies: made
            .copies
            .iter()
            .map(|copy| (copy.kind, copy.width, copy.height, copy.bytes.len()))
            .collect(),
        left_out: made.left_out.clone(),
        hidden: made.hidden.clone(),
    });
    output.write_all(&with_length(&answer))?;
    for copy in made.iter().flat_map(|made| &made.copies) {
        output.write_all(&copy.bytes)?;
    }
    output.flush()
}

/// As JSON, after its length in four bytes.
fn with_length(value: &impl Serialize) -> Vec<u8> {
    let json = serde_json::to_vec(value).unwrap_or_default();
    let mut all = u32::try_from(json.len()).unwrap_or_default().to_le_bytes().to_vec();
    all.extend(json);
    all
}

fn read<T: for<'a> Deserialize<'a>>(from: &mut impl Read) -> io::Result<T> {
    let mut length = [0; 4];
    from.read_exact(&mut length)?;
    let length = u32::from_le_bytes(length);
    if length > LONGEST {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut json = vec![0; length as usize];
    from.read_exact(&mut json)?;
    Ok(serde_json::from_slice(&json)?)
}
