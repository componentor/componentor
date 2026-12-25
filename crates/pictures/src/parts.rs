//! The parts that a WebP file is made of, for what Google's library needs too much memory for: pictures that can be
//! seen through, and moving ones.

use image_webp::{ColorType, WebPEncoder};

use crate::webp::NotWritten;

/// The first bytes of a file: `RIFF`, its length, and `WEBP`.
const FILE: usize = 12;
/// A kind of four letters, and a length.
const PART: usize = 8;
/// In front of the pixels of an exact picture: a sign, the size, and whether it's seen through.
const BEFORE_EXACT: usize = 5;

/// The parts of a picture say this about it.
const SEEN_THROUGH: u8 = 16;
const MOVES: u8 = 2;

/// A part for each of three things about a picture in a film.
const OVER_THE_LAST: u8 = 0;
const INSTEAD_OF_THE_LAST: u8 = 2;

/// How solid each pixel is, exactly, as the inside of the part with that name. `pixels` has four bytes for each.
pub fn solid(pixels: &[u8], (width, height): (u32, u32)) -> Result<Vec<u8>, NotWritten> {
    let solid: Vec<u8> = pixels.as_chunks::<4>().0.iter().map(|pixel| pixel[3]).collect();
    let mut file = Vec::new();
    let writer = WebPEncoder::new(&mut file);
    writer
        .encode(&solid, width, height, ColorType::L8)
        .map_err(|_| NotWritten)?;
    // It's written like the green of an exact picture, without what comes before the pixels. The 1 says so.
    let exact = inside(&file, *b"VP8L")?.get(BEFORE_EXACT..).ok_or(NotWritten)?;
    let mut part = Vec::with_capacity(exact.len() + 1);
    part.push(1);
    part.extend_from_slice(exact);
    Ok(part)
}

/// A file from how solid its pixels are, and a file with their colors.
pub fn clear_file(size: (u32, u32), solid: &[u8], colors: &[u8]) -> Result<Vec<u8>, NotWritten> {
    let colors = inside(colors, *b"VP8 ")?;
    let mut file = begin(size, SEEN_THROUGH, solid.len() + colors.len());
    add(&mut file, *b"ALPH", &[solid])?;
    add(&mut file, *b"VP8 ", &[colors])?;
    end(file)
}

/// A file with the pictures of a film. `plays` is how many times, and 0 is for ever.
pub fn moving_file(size: (u32, u32), clear: bool, plays: u16, pictures: &[u8]) -> Result<Vec<u8>, NotWritten> {
    let about = if clear { MOVES | SEEN_THROUGH } else { MOVES };
    let mut file = begin(size, about, pictures.len());
    // The four first are a color to show behind it, which no browser does.
    add(&mut file, *b"ANIM", &[&[0; 4], &plays.to_le_bytes()])?;
    file.extend_from_slice(pictures);
    end(file)
}

/// Where a picture of a film is in the whole, for how long, and what happens to what was there.
#[derive(Debug, Clone, Copy)]
pub struct Shown {
    /// Both are even.
    pub left: u32,
    pub top: u32,
    pub width: u32,
    pub height: u32,
    /// In thousandths of a second.
    pub time: u32,
    /// What was there is seen where this can be seen through. Otherwise, it's gone.
    pub over: bool,
}

/// Add a picture to a film. `file` is that picture as a file of its own.
pub fn add_picture(film: &mut Vec<u8>, shown: Shown, file: &[u8]) -> Result<(), NotWritten> {
    let numbers = [
        shown.left / 2,
        shown.top / 2,
        shown.width - 1,
        shown.height - 1,
        shown.time,
    ];
    let mut about = [0; 16];
    for (number, into) in numbers.into_iter().zip(about.as_chunks_mut::<3>().0) {
        into.copy_from_slice(&number.to_le_bytes()[..3]);
    }
    about[15] = if shown.over { OVER_THE_LAST } else { INSTEAD_OF_THE_LAST };
    let mut pixels = file.get(FILE..).ok_or(NotWritten)?;
    if pixels.starts_with(b"VP8X") {
        pixels = pixels.get(PART + 10..).ok_or(NotWritten)?;
    }
    add(film, *b"ANMF", &[&about, pixels])
}

/// Whether a file that we wrote can be seen through.
pub fn is_clear(file: &[u8]) -> bool {
    match file.get(FILE..FILE + 4) {
        Some(b"VP8X") => true,
        // After the sizes, there is a bit for it.
        Some(b"VP8L") => file.get(FILE + PART + 4).is_some_and(|byte| byte & 16 != 0),
        _ => false,
    }
}

/// What is in the only part of a file.
fn inside(file: &[u8], kind: [u8; 4]) -> Result<&[u8], NotWritten> {
    let part = file
        .get(FILE..)
        .filter(|part| part.starts_with(&kind))
        .ok_or(NotWritten)?;
    let length = part
        .get(4..PART)
        .and_then(|length| length.try_into().ok())
        .ok_or(NotWritten)?;
    part.get(PART..PART + u32::from_le_bytes(length) as usize)
        .ok_or(NotWritten)
}

/// The beginning of a file with more than one part.
fn begin((width, height): (u32, u32), about: u8, bytes: usize) -> Vec<u8> {
    let mut file = Vec::with_capacity(bytes + 100);
    // The length comes in `end`.
    file.extend_from_slice(b"RIFF\0\0\0\0WEBPVP8X");
    file.extend_from_slice(&[10, 0, 0, 0, about, 0, 0, 0]);
    file.extend_from_slice(&(width - 1).to_le_bytes()[..3]);
    file.extend_from_slice(&(height - 1).to_le_bytes()[..3]);
    file
}

fn add(file: &mut Vec<u8>, kind: [u8; 4], inside: &[&[u8]]) -> Result<(), NotWritten> {
    let length: usize = inside.iter().map(|bytes| bytes.len()).sum();
    file.reserve(PART + length + 1);
    file.extend_from_slice(&kind);
    file.extend_from_slice(&u32::try_from(length).map_err(|_| NotWritten)?.to_le_bytes());
    for bytes in inside {
        file.extend_from_slice(bytes);
    }
    if length % 2 == 1 {
        file.push(0);
    }
    Ok(())
}

fn end(mut file: Vec<u8>) -> Result<Vec<u8>, NotWritten> {
    let length = u32::try_from(file.len() - PART).map_err(|_| NotWritten)?;
    file[4..PART].copy_from_slice(&length.to_le_bytes());
    Ok(file)
}
