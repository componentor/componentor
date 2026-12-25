//! The pictures of a moving PNG file, one after the other. What `image` has for it takes ten times the memory of a
//! picture when a part of it is cleared, and doesn't know 16 bits for each color.

use image::{Delay, Frame, RgbaImage};
use png::{BlendOp, DisposeOp};

use crate::clock::{Clock, Watched};
use crate::format::Format;
use crate::look::Look;
use crate::refused::Refused;
use crate::rows::{Native, png_reader, png_refused};

pub struct Film<'a> {
    reader: png::Reader<Watched<'a>>,
    native: Native,
    width: usize,
    height: usize,
    canvas: Vec<u8>,
    left: u32,
    /// What the last picture leaves behind for the next one.
    leaves: Leaves,
}

enum Leaves {
    Itself,
    /// This part is cleared.
    Nothing(Part),
    /// Everything as it was before.
    Before(Vec<u8>),
}

#[derive(Debug, Clone, Copy)]
struct Part {
    left: usize,
    top: usize,
    width: usize,
    height: usize,
}

impl<'a> Film<'a> {
    pub fn new(file: &'a [u8], look: &Look, clock: Clock) -> Result<Self, Refused> {
        let damaged = Refused::Damaged(Format::Png);
        let (mut reader, native) = png_reader(file, look, clock)?;
        let moves = reader.info().animation_control().ok_or(damaged)?.num_frames;
        if reader.info().frame_control().is_none() {
            // A picture for programs that don't know moving ones.
            read(&mut reader)?;
        }
        Ok(Self {
            reader,
            native,
            width: look.width as usize,
            height: look.height as usize,
            canvas: vec![0; look.width as usize * look.height as usize * 4],
            left: moves,
            leaves: Leaves::Itself,
        })
    }

    fn picture(&mut self) -> Result<Frame, Refused> {
        let damaged = || Refused::Damaged(Format::Png);
        match std::mem::replace(&mut self.leaves, Leaves::Itself) {
            Leaves::Itself => {}
            Leaves::Nothing(part) => rows_of(&mut self.canvas, self.width, part).for_each(|row| row.fill(0)),
            Leaves::Before(canvas) => self.canvas = canvas,
        }
        let pixels = read(&mut self.reader)?;
        let about = *self.reader.info().frame_control().ok_or_else(damaged)?;
        let part = Part {
            left: about.x_offset as usize,
            top: about.y_offset as usize,
            width: about.width as usize,
            height: about.height as usize,
        };
        // A part whose rows are spread is written as if it were as wide as the whole.
        let spread = self.reader.info().interlaced;
        let row = if spread { self.width } else { part.width } * self.native.bytes();
        if part.left + part.width > self.width
            || part.top + part.height > self.height
            || pixels.len() < row * part.height
        {
            return Err(damaged());
        }
        self.leaves = match about.dispose_op {
            DisposeOp::None => Leaves::Itself,
            DisposeOp::Background => Leaves::Nothing(part),
            DisposeOp::Previous => Leaves::Before(self.canvas.clone()),
        };
        let mut new = vec![0; part.width * 4];
        for (from, into) in pixels
            .chunks_exact(row)
            .zip(rows_of(&mut self.canvas, self.width, part))
        {
            self.native
                .write_clear(&from[..part.width * self.native.bytes()], &mut new);
            match about.blend_op {
                BlendOp::Source => into.copy_from_slice(&new),
                BlendOp::Over => over(&new, into),
            }
        }
        drop(pixels);
        let (width, height) = (self.width, self.height);
        #[allow(clippy::cast_possible_truncation)] // They were that.
        let picture = RgbaImage::from_raw(width as u32, height as u32, self.canvas.clone());
        // No number under it means hundredths of a second.
        let under = if about.delay_den == 0 { 100 } else { about.delay_den };
        let delay = Delay::from_numer_denom_ms(u32::from(about.delay_num) * 1_000, under.into());
        Ok(Frame::from_parts(picture.ok_or(Refused::NoMemory)?, 0, 0, delay))
    }
}

impl Iterator for Film<'_> {
    type Item = Result<Frame, Refused>;

    fn next(&mut self) -> Option<Self::Item> {
        self.left = self.left.checked_sub(1)?;
        let picture = self.picture();
        if picture.is_err() {
            self.left = 0;
        }
        Some(picture)
    }
}

/// The pixels of the next picture, as they come.
fn read(reader: &mut png::Reader<Watched<'_>>) -> Result<Vec<u8>, Refused> {
    let mut pixels = vec![0; reader.output_buffer_size().ok_or(Refused::NoMemory)?];
    reader.next_frame(&mut pixels).map_err(png_refused)?;
    Ok(pixels)
}

fn rows_of(canvas: &mut [u8], width: usize, part: Part) -> impl Iterator<Item = &mut [u8]> {
    let rows = canvas.chunks_exact_mut(width * 4).skip(part.top).take(part.height);
    rows.map(move |row| &mut row[part.left * 4..(part.left + part.width) * 4])
}

/// Put pixels over those that are there.
fn over(new: &[u8], below: &mut [u8]) {
    for (new, below) in new.as_chunks::<4>().0.iter().zip(below.as_chunks_mut::<4>().0) {
        match new[3] {
            0 => {}
            255 => below.copy_from_slice(new),
            solid => {
                // In parts of 255 times 255.
                let new_part = u32::from(solid) * 255;
                let below_part = u32::from(below[3]) * (255 - u32::from(solid));
                let both = new_part + below_part;
                #[allow(clippy::cast_possible_truncation)] // An average of bytes is one.
                for color in 0..3 {
                    let mixed = u32::from(new[color]) * new_part + u32::from(below[color]) * below_part;
                    below[color] = ((mixed + both / 2) / both) as u8;
                }
                #[allow(clippy::cast_possible_truncation)] // It's at most 255.
                let solid = ((both + 127) / 255) as u8;
                below[3] = solid;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::time::Duration;

    use image::codecs::png::PngDecoder;
    use image::{AnimationDecoder as _, RgbaImage};
    use png::{BlendOp, DisposeOp};

    use super::{Film, over};
    use crate::clock::Clock;
    use crate::format::Format;
    use crate::look::look;

    /// `image` puts them together the same way, but it goes back to the wrong picture after one that was cleared, so
    /// these two never follow each other here.
    #[test]
    fn each_picture_is_what_the_file_says() {
        let leaves = [DisposeOp::None, DisposeOp::Previous, DisposeOp::Background];
        let blends = [BlendOp::Source, BlendOp::Over];
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, 9, 7);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_animated(19, 0).unwrap();
        let mut writer = encoder.write_header().unwrap();
        let mut byte = 1_u8;
        let mut pixels = |count: u32| {
            let mut next = || {
                byte = byte.wrapping_mul(181).wrapping_add(59);
                byte
            };
            (0..count * 4).map(|_| next()).collect::<Vec<_>>()
        };
        writer.write_image_data(&pixels(63)).unwrap();
        for at in 0..18_u32 {
            let (width, height) = (1 + at % 5, 1 + at % 4);
            // The place comes first, because the size has to fit.
            writer.reset_frame_position().unwrap();
            writer.set_frame_dimension(width, height).unwrap();
            writer.set_frame_position(at % 4, at % 3).unwrap();
            writer.set_dispose_op(leaves[at as usize % 3]).unwrap();
            writer.set_blend_op(blends[at as usize / 3 % 2]).unwrap();
            writer.set_frame_delay(u16::try_from(at).unwrap(), 50).unwrap();
            writer.write_image_data(&pixels(width * height)).unwrap();
        }
        writer.finish().unwrap();

        let decoder = PngDecoder::new(Cursor::new(&file)).unwrap().apng().unwrap();
        let theirs = decoder.into_frames().collect_frames().unwrap();
        let looked = look(&file, Format::Png, Clock::new(Duration::MAX)).unwrap();
        let ours = Film::new(&file, &looked, Clock::new(Duration::MAX)).unwrap();
        let ours: Vec<_> = ours.map(Result::unwrap).collect();
        assert_eq!((ours.len(), theirs.len()), (19, 19));
        for (at, (ours, theirs)) in ours.iter().zip(&theirs).enumerate() {
            assert_eq!(ours.delay(), theirs.delay(), "{at}");
            // What can't be seen has no color.
            let seen = |picture: &RgbaImage| {
                let premultiplied = |pixel: &image::Rgba<u8>| {
                    let solid = i32::from(pixel[3]);
                    [0, 1, 2]
                        .map(|color| i32::from(pixel[color]) * solid / 255)
                        .into_iter()
                        .chain([solid])
                };
                picture.pixels().flat_map(premultiplied).collect::<Vec<_>>()
            };
            let (ours, theirs) = (seen(ours.buffer()), seen(theirs.buffer()));
            let apart = ours.iter().zip(&theirs).map(|(one, other)| (one - other).abs()).max();
            assert!(apart <= Some(3), "{at}: {apart:?}");
        }
    }

    /// What was there before a picture is what the one before left behind, also when that was nothing.
    #[test]
    fn a_picture_can_be_taken_back_after_one_that_was_cleared() {
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, 1, 1);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Sixteen);
        encoder.set_animated(3, 0).unwrap();
        let mut writer = encoder.write_header().unwrap();
        for (color, leaves) in [
            (200, DisposeOp::Background),
            (100, DisposeOp::Previous),
            (0, DisposeOp::None),
        ] {
            writer.set_dispose_op(leaves).unwrap();
            writer.set_blend_op(BlendOp::Over).unwrap();
            writer.write_image_data(&[color; 8]).unwrap();
        }
        writer.finish().unwrap();
        let looked = look(&file, Format::Png, Clock::new(Duration::MAX)).unwrap();
        let film = Film::new(&file, &looked, Clock::new(Duration::MAX)).unwrap();
        let seen: Vec<_> = film.map(|frame| frame.unwrap().buffer().get_pixel(0, 0).0).collect();
        assert_eq!(seen, [[200; 4], [100; 4], [0; 4]]);
    }

    #[test]
    fn pixels_are_mixed_by_how_solid_they_are() {
        let mix = |new: [u8; 4], mut below: [u8; 4]| {
            over(&new, &mut below);
            below
        };
        assert_eq!(mix([9, 9, 9, 0], [1, 2, 3, 4]), [1, 2, 3, 4]);
        assert_eq!(mix([9, 9, 9, 255], [1, 2, 3, 4]), [9, 9, 9, 255]);
        assert_eq!(mix([200, 0, 0, 128], [0, 0, 100, 255]), [100, 0, 50, 255]);
        // Nothing below has no color.
        assert_eq!(mix([200, 10, 0, 128], [77, 77, 77, 0]), [200, 10, 0, 128]);
    }
}
