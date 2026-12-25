//! Pictures of pixels: JPEG, PNG, WebP and GIF, still and moving.
//!
//! Copies are made and written one after the other, and whatever is larger than a copy is gone before the first one is
//! written.

use image::codecs::gif::GifDecoder;
use image::codecs::jpeg::JpegDecoder;
use image::codecs::png::PngDecoder;
use image::codecs::webp::WebPDecoder;
use image::metadata::Orientation;
use image::{AnimationDecoder, DynamicImage, Frame, ImageDecoder, ImageResult};

use crate::budget::{self, Room};
use crate::clock::Clock;
use crate::film::Film;
use crate::format::Format;
use crate::hidden::hidden;
use crate::look::{Look, look};
use crate::moving::Moving;
use crate::refused::Refused;
use crate::rows::{Rows, refused};
use crate::shape::Shape;
use crate::webp::{LONGEST, NotWritten, Quality, write};
use crate::{CopyKind, Limits, Made, PictureCopy};

/// Good for photos, and what most programs use. More makes much larger files that look the same.
const PHOTO: Quality = Quality::Good(80.0, 4);
/// For screenshots and drawings, where sharp edges show every flaw.
const SHARP: Quality = Quality::Good(90.0, 4);
/// Many of those become smaller when no pixel changes at all. More work than this takes long and saves little.
const EXACT: Quality = Quality::Exact(30.0, 3);

/// Browsers show a picture for this long when the file says a hundredth of a second or less, which old programs wrote
/// without meaning it. In thousandths of a second.
const USUAL_DELAY: u32 = 100;
const SHORTEST_DELAY: u32 = 10;
/// Half of the longest that a WebP file can say, which is two hours.
const LONGEST_DELAY: u32 = 0x7f_ffff;

/// What the readers of `image` may use besides the picture.
const BESIDES: u64 = 16 << 20;

impl From<NotWritten> for Refused {
    fn from(_: NotWritten) -> Self {
        Self::NoMemory
    }
}

pub fn make(file: &[u8], format: Format, limits: &Limits, clock: Clock) -> Result<Made, Refused> {
    let mut look = look(file, format, clock)?;
    check(&look, limits)?;
    let made = if look.frames > 1 {
        moving(file, format, &look, limits.room(), clock)
    } else {
        still(file, format, &mut look, limits.room(), clock)
    };
    // What works for the clock stops with whatever error it has.
    made.map_err(|refused| clock.or_slow(refused))
}

fn check(look: &Look, limits: &Limits) -> Result<(), Refused> {
    let (width, height) = (look.width, look.height);
    if u64::from(width) * u64::from(height) > limits.pixels {
        let most = limits.pixels;
        return Err(Refused::TooManyPixels { width, height, most });
    }
    if look.frames > 1 && look.pixels > limits.motion {
        return Err(Refused::TooMuchMotion {
            frames: look.frames,
            pixels: look.pixels,
            most: limits.motion,
        });
    }
    // A single GIF picture can be larger than the whole that it's in.
    if look.frames == 1 && look.pixels > limits.pixels.max(10_000) {
        return Err(Refused::Damaged(Format::Gif));
    }
    Ok(())
}

fn still(file: &[u8], format: Format, look: &mut Look, room: Room, clock: Clock) -> Result<Made, Refused> {
    let mut shape = shape(file, format, look, budget::MOST_PIXELS, clock)?;
    let (width, height) = shape.turned();
    let desk = room.for_still(file, look, &mut shape)?;
    let largest = desk.work(|| shape.read_still(Rows::open(file, format, look, clock)?))?;
    let sizes = shape.sizes.clone();
    let (_, smaller) = sizes.split_last().ok_or(Refused::NoMemory)?;
    let mut copies = Vec::new();
    for size in smaller {
        let copy = shape.smaller(&largest, *size)?;
        copies.push(still_copy(CopyKind::Still, &copy, format, room, clock)?);
    }
    copies.push(still_copy(CopyKind::Still, &largest, format, room, clock)?);
    Ok(Made {
        format,
        width,
        height,
        copies,
        left_out: Vec::new(),
        hidden: shape.hidden,
    })
}

fn still_copy(
    kind: CopyKind,
    picture: &DynamicImage,
    format: Format,
    room: Room,
    clock: Clock,
) -> Result<PictureCopy, Refused> {
    let size = (picture.width(), picture.height());
    Ok(PictureCopy::new(kind, size, written(picture, format, room, clock)?))
}

/// The file of a copy. PNG files are photos, screenshots and drawings, and trying is the only way to know which of the
/// two is smaller. It isn't tried for a large one on a small server, because it takes ten times the memory.
fn written(picture: &DynamicImage, format: Format, room: Room, clock: Clock) -> Result<Vec<u8>, NotWritten> {
    if format == Format::Jpeg {
        return write(picture, PHOTO, clock);
    }
    let good = write(picture, SHARP, clock)?;
    if u64::from(picture.width()) * u64::from(picture.height()) > room.most_exact() {
        return Ok(good);
    }
    let exact = write(picture, EXACT, clock)?;
    Ok(if exact.len() <= good.len() { exact } else { good })
}

/// What a file says about its picture besides the size. The reader is gone afterwards.
pub fn shape(file: &[u8], format: Format, look: &Look, most: u64, clock: Clock) -> Result<Shape, Refused> {
    let decoder = || -> ImageResult<Box<dyn ImageDecoder + '_>> {
        let file = clock.watch(file);
        Ok(match format {
            Format::Jpeg => Box::new(JpegDecoder::new(file)?),
            Format::Png => Box::new(PngDecoder::with_limits(file, memory(look, 0))?),
            Format::WebP => Box::new(WebPDecoder::new(file)?),
            Format::Gif => Box::new(GifDecoder::new(file)?),
            Format::Svg => unreachable!("a drawing isn't decoded"),
        })
    };
    let mut decoder = decoder().map_err(|error| refused(error, format, clock))?;
    if decoder.dimensions() != (look.width, look.height) {
        return Err(Refused::Damaged(format));
    }
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    // Browsers don't look at a profile in a GIF file either.
    let profile = match format {
        Format::Gif => None,
        _ => decoder.icc_profile().unwrap_or_default(),
    };
    let mut shape = Shape::new(decoder.dimensions(), orientation, profile.as_deref(), most, clock)?;
    shape.hidden = hidden(&mut *decoder);
    Ok(shape)
}

/// What a reader may use: `held`, and some for the rest. A second wall, for what the file didn't say about itself.
fn memory(look: &Look, held: u64) -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(look.width);
    limits.max_image_height = Some(look.height);
    limits.max_alloc = Some(held + u64::from(look.width) * 32 + BESIDES);
    limits
}

fn moving(file: &[u8], format: Format, look: &Look, room: Room, clock: Clock) -> Result<Made, Refused> {
    let mut shape = shape(file, format, look, budget::MOST_PIXELS, clock)?;
    let (width, height) = shape.turned();
    let (desk, most_exact) = room.for_moving(file, look, &mut shape)?;
    let (made, first) = desk.work(|| film(file, format, look, &mut shape, most_exact, clock))?;
    let mut copies = vec![still_copy(CopyKind::FirstFrame, &first, format, room, clock)?];
    copies.extend(made);
    Ok(Made {
        format,
        width,
        height,
        copies,
        left_out: Vec::new(),
        hidden: shape.hidden,
    })
}

/// Read a moving picture once, and write all of its copies meanwhile. It also gives the first picture.
fn film(
    file: &[u8],
    format: Format,
    look: &Look,
    shape: &mut Shape,
    most_exact: u64,
    clock: Clock,
) -> Result<(Vec<PictureCopy>, DynamicImage), Refused> {
    let sizes = shape.sizes.clone();
    let begin = |size: &(u32, u32)| Moving::new(*size, look.plays, most_exact, clock);
    let mut films: Vec<_> = sizes.iter().map(begin).collect();
    let mut first = None;
    let mut at: u32 = 0;
    let mut seen = 0;
    for frame in frames(file, format, look, clock)? {
        let frame = frame?;
        let delay = delay(frame.delay());
        let pixels = frame.into_buffer();
        let largest = shape.read(Rows::of_frame(pixels.dimensions(), pixels.into_raw()))?;
        for (film, size) in films.iter_mut().zip(&sizes) {
            let smaller = if *size == (largest.width(), largest.height()) {
                None
            } else {
                Some(shape.smaller(&largest, *size)?)
            };
            let copy = smaller.as_ref().unwrap_or(&largest);
            film.add(copy.as_rgba8().ok_or(Refused::NoMemory)?, at)?;
        }
        first.get_or_insert(largest);
        // A file that plays for more than seven weeks.
        at = at.checked_add(delay).ok_or(Refused::Damaged(format))?;
        seen += 1;
    }
    // A picture that is lost silently would be a different film.
    if seen != look.frames {
        return Err(Refused::Damaged(format));
    }
    let mut copies = Vec::new();
    for (film, size) in films.into_iter().zip(sizes) {
        copies.push(PictureCopy::new(CopyKind::Moving, size, film.finish(at)?));
    }
    Ok((copies, first.ok_or(Refused::Damaged(format))?))
}

type Pictures<'a> = Box<dyn Iterator<Item = Result<Frame, Refused>> + 'a>;

pub fn frames<'a>(file: &'a [u8], format: Format, look: &Look, clock: Clock) -> Result<Pictures<'a>, Refused> {
    let refused = move |error| refused(error, format, clock);
    let limits = memory(look, look.held);
    let frames = match format {
        Format::Gif => {
            let mut decoder = GifDecoder::new(clock.watch(file)).map_err(refused)?;
            decoder.set_limits(limits).map_err(refused)?;
            decoder.into_frames()
        }
        Format::WebP => {
            let mut decoder = WebPDecoder::new(clock.watch(file)).map_err(refused)?;
            decoder.set_limits(limits).map_err(refused)?;
            decoder.into_frames()
        }
        Format::Png => return Ok(Box::new(Film::new(file, look, clock)?)),
        Format::Jpeg | Format::Svg => unreachable!("this kind never moves"),
    };
    Ok(Box::new(frames.map(move |frame| frame.map_err(refused))))
}

/// How long a picture is shown, in thousandths of a second.
fn delay(delay: image::Delay) -> u32 {
    let (over, under) = delay.numer_denom_ms();
    let delay = (over / under.max(1)).min(LONGEST_DELAY);
    if delay <= SHORTEST_DELAY { USUAL_DELAY } else { delay }
}

const _: () = assert!(LONGEST >= crate::WIDTHS[crate::WIDTHS.len() - 1]);
