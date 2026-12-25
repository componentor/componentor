//! What a file says about itself, read before anything is decoded. A tiny file can unfold into billions of pixels, so
//! the size is known before any memory is used for it. It also finds files that end too early, because some decoders
//! fill in the rest with gray and say nothing.

use std::io::ErrorKind;

use gif::{DecodeOptions, DecodingError, Repeat};
use image_webp::WebPDecoder;

use crate::clock::Clock;
use crate::format::Format;
use crate::refused::Refused;
use crate::rows;

/// A moving picture counts at least this many pixels for each of its pictures. Without it, a million pictures of one
/// pixel each would be a small one.
const LEAST_IN_A_FRAME: u64 = 10_000;

// How many tenths of a byte reading takes at most for each pixel.
const GIF: u64 = 80;
const MOVING_GIF: u64 = 120;
const MOVING_PNG: u64 = 120;
const MOVING_DEEP_PNG: u64 = 160;
const MOVING_WEBP: u64 = 180;
/// One whose pixels are all as they were, and one of those that can be seen through.
const EXACT_WEBP: u64 = 71;
const CLEAR_EXACT_WEBP: u64 = 41;
/// Other ones, and those of them that can be seen through.
const GOOD_WEBP: u64 = 52;
const CLEAR_GOOD_WEBP: u64 = 106;

/// What a file says about itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    pub width: u32,
    pub height: u32,
    /// More than one for a moving picture.
    pub frames: u32,
    /// Those of all frames together.
    pub pixels: u64,
    /// How many times a moving picture plays. 0 is for ever.
    pub plays: u16,
    /// Its pixels may be seen through.
    pub clear: bool,
    /// The most bytes that its reader needs at once, besides a few rows and the file. Measured for each kind of file by
    /// `memory_tests`.
    pub held: u64,
    /// What is left of them while the rows are used.
    pub kept: u64,
    /// What the reader keeps of a JPEG file that can't be read by its rows, besides the pixels.
    pub coefficients: u64,
    /// How large such a picture is read, in eighths of its width and height.
    pub eighths: u32,
    /// The pixels of the largest frame, which a GIF file can have outside of the picture too.
    largest: u64,
}

impl Look {
    /// Reading takes so many tenths of a byte for each pixel of the picture, or of a larger one inside it. Only the
    /// pixels themselves are kept.
    fn holds(mut self, tenths: u64) -> Self {
        let largest = self.largest.max(u64::from(self.width) * u64::from(self.height));
        self.held = largest.saturating_mul(tenths) / 10;
        self.kept = largest.saturating_mul(if self.clear { 4 } else { 3 }).min(self.held);
        self
    }

    /// How many pixels it has.
    pub fn shown(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    /// What it would be like with a hundredth less in width and height, or several.
    pub fn smaller(&self, percent: u32) -> Self {
        let side = |side: u32| (side * percent / 100).max(1);
        let bytes = |bytes: u64| bytes * u64::from(percent) * u64::from(percent) / 10_000;
        Self {
            width: side(self.width),
            height: side(self.height),
            held: bytes(self.held),
            kept: bytes(self.kept),
            coefficients: bytes(self.coefficients),
            ..*self
        }
    }

    /// Whether it can be read smaller than it is.
    pub const fn can_be_smaller(&self) -> bool {
        self.coefficients > 0
    }

    /// Read a JPEG file so large, in eighths. When it's made smaller, the reader has the three colors apart before it
    /// puts them together, with two bytes for each.
    pub fn read_at(&mut self, eighths: u32) {
        self.eighths = eighths;
        let (width, height) = self.read_size();
        self.kept = u64::from(width) * u64::from(height) * 3;
        self.held = self.coefficients + self.kept * if eighths == 8 { 1 } else { 3 };
    }

    /// The size that comes from the reader.
    pub const fn read_size(&self) -> (u32, u32) {
        (
            (self.width * self.eighths).div_ceil(8),
            (self.height * self.eighths).div_ceil(8),
        )
    }

    fn new((width, height): (u32, u32), format: Format) -> Result<Self, Refused> {
        if width == 0 || height == 0 {
            return Err(Refused::Damaged(format));
        }
        Ok(Self {
            width,
            height,
            frames: 0,
            pixels: 0,
            plays: 0,
            clear: false,
            held: 0,
            kept: 0,
            coefficients: 0,
            eighths: 8,
            largest: 0,
        })
    }

    fn add_frame(&mut self, width: u32, height: u32) {
        let pixels = u64::from(width.max(self.width)) * u64::from(height.max(self.height));
        self.largest = self.largest.max(u64::from(width) * u64::from(height));
        self.frames = self.frames.saturating_add(1);
        self.pixels = self.pixels.saturating_add(pixels.max(LEAST_IN_A_FRAME));
    }
}

pub fn look(file: &[u8], format: Format, clock: Clock) -> Result<Look, Refused> {
    match format {
        Format::Jpeg => jpeg(file, clock),
        Format::Png => png(file),
        Format::WebP => webp(file, clock),
        Format::Gif => gif(file),
        Format::Svg => unreachable!("a drawing has no pixels"),
    }
}

/// The reader itself says what it's about to read. Whoever goes through the file a second time with rules of their own
/// can be told something else by it: a small picture for us, and a large one for the reader.
fn jpeg(file: &[u8], clock: Clock) -> Result<Look, Refused> {
    let damaged = Refused::Damaged(Format::Jpeg);
    let mut decoder = rows::jpeg_reader(file, clock)?;
    let info = decoder.info().ok_or(damaged.clone())?;
    if info.components == 4 {
        return Err(Refused::PrintColors);
    }
    if info.sof.is_lossless() {
        return Err(Refused::Unusual(Format::Jpeg));
    }
    // What comes next is the first scan. Inside of one, 255 is always followed by 0 or by a marker, so this can only be
    // the end.
    let at = decoder.inner_reader().position().map_err(|_| damaged.clone())?;
    let (before, scans) = file
        .split_at_checked(usize::try_from(at).unwrap_or(usize::MAX))
        .ok_or(damaged.clone())?;
    if !scans.windows(2).any(|two| two == [0xff, 0xd9]) {
        return Err(Refused::CutOff(Format::Jpeg));
    }
    let mut look = one((info.width.into(), info.height.into()), Format::Jpeg)?;
    let colors = usize::from(info.components);
    let planes = decoder.raw_output().layout().ok_or(damaged)?;
    let frame = Frame {
        size: (look.width, look.height),
        in_rows: info.sof.is_sequential_dct() && has_only(before, colors),
        kept: if info.sof.is_sequential_dct() { 4 } else { 2 },
        colors: planes[..colors.min(planes.len())]
            .iter()
            .map(|plane| {
                (
                    plane.horizontal_sampling_factor as u64,
                    plane.vertical_sampling_factor as u64,
                )
            })
            .collect(),
    };
    look.coefficients = frame.held();
    if look.coefficients > 0 {
        look.read_at(8);
    }
    Ok(look)
}

/// Whether the scan whose description is at the end of `before` can only be one with all `colors`. What it says stands
/// behind its length, so it's looked for from the end. If it could be another one as well, the answer is no.
fn has_only(before: &[u8], colors: usize) -> bool {
    let is_with = |count: usize| {
        let start = before.len().checked_sub(count * 2 + 8);
        let part = start.and_then(|start| before.get(start..start + 5));
        let length = u8::try_from(count * 2 + 6).unwrap_or(0);
        part.is_some_and(|part| part[..2] == [0xff, 0xda] && part[2..4] == [0, length] && usize::from(part[4]) == count)
    };
    is_with(colors) && !(1..=4).any(|count| count != colors && is_with(count))
}

/// What a JPEG file says about its picture.
struct Frame {
    size: (u32, u32),
    /// The first scan has all colors, one row of blocks after the other.
    in_rows: bool,
    /// The bytes for each sample that are kept until the last scan has been read, when it can't be read in rows.
    kept: u64,
    /// For each color, how many samples there are across and down for each block of the picture.
    colors: Vec<(u64, u64)>,
}

impl Frame {
    fn held(&self) -> u64 {
        if self.in_rows {
            return 0;
        }
        let across = self.colors.iter().map(|color| color.0).max().unwrap_or(1).max(1);
        let down = self.colors.iter().map(|color| color.1).max().unwrap_or(1).max(1);
        let blocks = u64::from(self.size.0).div_ceil(across * 8) * u64::from(self.size.1).div_ceil(down * 8);
        blocks * self.colors.iter().map(|color| color.0 * color.1 * 64).sum::<u64>() * self.kept
    }
}

fn one(size: (u32, u32), format: Format) -> Result<Look, Refused> {
    let mut look = Look::new(size, format)?;
    look.frames = 1;
    look.pixels = u64::from(look.width) * u64::from(look.height);
    Ok(look)
}

fn png(file: &[u8]) -> Result<Look, Refused> {
    let cut = Refused::CutOff(Format::Png);
    let mut rest = file.get(8..).ok_or(cut.clone())?;
    if rest.len() < 24 {
        return Err(cut);
    }
    if &rest[4..8] != b"IHDR" {
        return Err(Refused::Damaged(Format::Png));
    }
    let size = (big32(rest, 8).unwrap_or(0), big32(rest, 12).unwrap_or(0));
    let mut look = Look::new(size, Format::Png)?;
    // How many bits each color has, how many colors, and whether the first rows are spread over the whole picture.
    let (depth, colors, spread) = (rest[16], rest[17], rest[20] != 0);
    let mut channels = match colors {
        0 => 1,
        4 => 2,
        6 => 4,
        _ => 3,
    };
    let mut moves = false;
    loop {
        let length = big32(rest, 0).ok_or(cut.clone())? as usize;
        // The length, the kind, and a checksum.
        let next = length.checked_add(12).and_then(|end| rest.get(end..));
        let next = next.ok_or(cut.clone())?;
        match &rest[4..8] {
            b"acTL" => {
                moves = true;
                // How many times comes after how many pictures there are.
                look.plays = big32(rest, 12).unwrap_or(0).try_into().unwrap_or(0);
            }
            b"fcTL" => look.add_frame(0, 0),
            // Which colors are seen through. The two kinds with a number of their own for it don't have this.
            b"tRNS" if colors < 4 => channels += 1,
            b"IEND" => break,
            _ => {}
        }
        rest = next;
    }
    let wide = if depth == 16 { 2 } else { 1 };
    // With 1 or 3 colors, there is none for how solid a pixel is.
    let clear = channels % 2 == 0;
    look.clear = clear;
    if moves && look.frames > 1 {
        Ok(look.holds(if depth == 16 { MOVING_DEEP_PNG } else { MOVING_PNG }))
    } else {
        let mut look = one(size, Format::Png)?;
        look.clear = clear;
        if spread {
            look.held = look.pixels * channels * wide;
            look.kept = look.held;
        }
        Ok(look)
    }
}

/// The parts are gone through here, because the reader says nothing about how large they are inside. What both know must
/// be the same.
fn webp(file: &[u8], clock: Clock) -> Result<Look, Refused> {
    let look = webp_parts(file)?;
    let reader = WebPDecoder::new(clock.watch(file)).map_err(|error| rows::webp_refused(&error, clock))?;
    let frames = if reader.is_animated() { reader.num_frames() } else { 1 };
    let same = reader.dimensions() == (look.width, look.height)
        && reader.has_alpha() == look.clear
        && frames.max(1) == look.frames;
    if same {
        Ok(look)
    } else {
        Err(Refused::Damaged(Format::WebP))
    }
}

fn webp_parts(file: &[u8]) -> Result<Look, Refused> {
    let cut = || Refused::CutOff(Format::WebP);
    let damaged = || Refused::Damaged(Format::WebP);
    let length = little32(file, 4).ok_or_else(cut)?;
    if length as usize > file.len() - 8 {
        return Err(cut());
    }
    let mut parts = Parts(&file[12..]);
    let (kind, part) = parts.next().ok_or_else(cut)??;
    if kind != *b"VP8X" {
        let mut look = one(webp_size(kind, part).ok_or_else(damaged)?, Format::WebP)?;
        // After the sizes, there is a bit for whether it can be seen through.
        look.clear = kind == *b"VP8L" && little32(part, 1).unwrap_or(0) >> 28 & 1 == 1;
        return Ok(look.holds(webp_bytes(kind == *b"VP8L", look.clear)));
    }
    let size = (|| Some((little24(part, 4)? + 1, little24(part, 7)? + 1)))().ok_or_else(damaged)?;
    let mut look = Look::new(size, Format::WebP)?;
    let (moves, clear) = (part[0] & 2 != 0, part[0] & 16 != 0);
    look.clear = clear;
    let mut exact = false;
    // What is inside has sizes of its own. If they could be larger, the size on the outside would say nothing.
    let fits = |(width, height)| width <= size.0 && height <= size.1;
    for part in parts {
        let (kind, part) = part?;
        match &kind {
            b"ANIM" => look.plays = little16(part, 4).ok_or_else(damaged)?,
            b"ANMF" => {
                let frame = (|| Some((little24(part, 6)? + 1, little24(part, 9)? + 1)))().ok_or_else(damaged)?;
                let inside = Parts(part.get(16..).ok_or_else(damaged)?).filter_map(Result::ok);
                let sizes_match = inside
                    .filter_map(|(kind, part)| webp_size(kind, part))
                    .all(|size| size == frame);
                if !fits(frame) || !sizes_match {
                    return Err(damaged());
                }
                look.add_frame(0, 0);
            }
            b"VP8L" if webp_size(kind, part).is_some_and(fits) => exact = true,
            _ if webp_size(kind, part).is_some_and(|inside| !fits(inside)) => return Err(damaged()),
            _ => {}
        }
    }
    if !moves || look.frames < 2 {
        look = one(size, Format::WebP)?;
        look.clear = clear;
    }
    Ok(look.holds(if moves { MOVING_WEBP } else { webp_bytes(exact, clear) }))
}

const fn webp_bytes(exact: bool, clear: bool) -> u64 {
    match (exact, clear) {
        (true, true) => CLEAR_EXACT_WEBP,
        (true, false) => EXACT_WEBP,
        (false, true) => CLEAR_GOOD_WEBP,
        (false, false) => GOOD_WEBP,
    }
}

/// The size of the picture in a part, for the two kinds of parts that hold one.
fn webp_size(kind: [u8; 4], part: &[u8]) -> Option<(u32, u32)> {
    match &kind {
        b"VP8 " => Some((
            (little16(part, 6)? & 0x3fff).into(),
            (little16(part, 8)? & 0x3fff).into(),
        )),
        b"VP8L" => {
            let bits = little32(part, 1)?;
            Some(((bits & 0x3fff) + 1, (bits >> 14 & 0x3fff) + 1))
        }
        _ => None,
    }
}

/// The parts of a WebP file, each with a kind.
struct Parts<'a>(&'a [u8]);

impl<'a> Iterator for Parts<'a> {
    type Item = Result<([u8; 4], &'a [u8]), Refused>;

    fn next(&mut self) -> Option<Self::Item> {
        // Some programs leave a few bytes at the end.
        let kind = self.0.get(..4)?.try_into().ok()?;
        let length = little32(self.0, 4)? as usize;
        let Some(part) = self.0.get(8..).and_then(|rest| rest.get(..length)) else {
            self.0 = &[];
            return Some(Err(Refused::CutOff(Format::WebP)));
        };
        // Each part has an even length, with an empty byte when it needs one.
        self.0 = self.0.get(8 + length + length % 2..).unwrap_or(&[]);
        Some(Ok((kind, part)))
    }
}

fn gif(file: &[u8]) -> Result<Look, Refused> {
    let refused = |error| match error {
        DecodingError::UnexpectedEof => Refused::CutOff(Format::Gif),
        DecodingError::Io(error) if error.kind() == ErrorKind::UnexpectedEof => Refused::CutOff(Format::Gif),
        _ => Refused::Damaged(Format::Gif),
    };
    let mut options = DecodeOptions::new();
    options.skip_frame_decoding(true);
    let mut reader = options.read_info(file).map_err(refused)?;
    let mut look = Look::new((reader.width().into(), reader.height().into()), Format::Gif)?;
    while let Some(frame) = reader.next_frame_info().map_err(refused)? {
        look.add_frame(frame.width.into(), frame.height.into());
    }
    if look.frames == 0 {
        return Err(Refused::Damaged(Format::Gif));
    }
    look.plays = match reader.repeat() {
        Repeat::Infinite => 0,
        // A GIF file says how many times more, and a WebP file how many times. Without it, a GIF plays once.
        Repeat::Finite(more) => more.saturating_add(1),
    };
    look.clear = true;
    Ok(look.holds(if look.frames > 1 { MOVING_GIF } else { GIF }))
}

fn big32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn little16(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn little24(bytes: &[u8], at: usize) -> Option<u32> {
    let three = bytes.get(at..at + 3)?;
    Some(u32::from_le_bytes([three[0], three[1], three[2], 0]))
}

fn little32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}
