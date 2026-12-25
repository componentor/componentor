//! From a picture as it's read to the copies: smaller, turned the right way, and in colors that all screens
//! understand.
//!
//! The picture itself is never in memory here. A few rows at a time are made narrower, and only when all of them are
//! there, they are made less high.

use std::sync::Arc;

use fast_image_resize::images::{Image, ImageRef};
use fast_image_resize::{MulDiv, PixelType, ResizeOptions, Resizer};
use image::metadata::Orientation;
use image::{DynamicImage, RgbImage, RgbaImage};
use moxcms::{ColorProfile, DataColorSpace, Layout, Transform8BitExecutor, TransformOptions};

use crate::WIDTHS;
use crate::clock::Clock;
use crate::hidden::Hidden;
use crate::refused::Refused;
use crate::rows::Rows;
use crate::webp::LONGEST;

/// How many rows are read at a time. Most JPEG files give 16 at once.
const ROWS: usize = 64;

/// How to turn a picture into its copies. A moving one uses it for each of its pictures.
pub struct Shape {
    /// As it was read, before it's turned.
    size: (u32, u32),
    orientation: Orientation,
    profile: Option<ColorProfile>,
    /// The sizes of the copies, turned, from small to large. Never empty.
    pub sizes: Vec<(u32, u32)>,
    /// How many pixels a copy may have.
    most: u64,
    /// What the file says besides the picture.
    pub hidden: Vec<Hidden>,
    resizer: Resizer,
    clock: Clock,
}

impl Shape {
    /// No copy has more than `most` pixels.
    pub fn new(
        size: (u32, u32),
        orientation: Orientation,
        profile: Option<&[u8]>,
        most: u64,
        clock: Clock,
    ) -> Result<Self, Refused> {
        let mut shape = Self {
            size,
            orientation,
            // A profile that can't be read is left out, as browsers do.
            profile: profile.and_then(|profile| ColorProfile::new_from_slice(profile).ok()),
            sizes: Vec::new(),
            most,
            hidden: Vec::new(),
            resizer: Resizer::new(),
            clock,
        };
        shape.limit(most)?;
        Ok(shape)
    }

    /// No copy has more than `most` pixels from now on.
    pub fn limit(&mut self, most: u64) -> Result<(), Refused> {
        let (width, height) = self.turned();
        self.most = most;
        self.sizes = sizes((width, height), most);
        if self.sizes.is_empty() {
            return Err(Refused::TooNarrow { width, height });
        }
        Ok(())
    }

    /// The size of the picture when it's turned the right way.
    pub fn turned(&self) -> (u32, u32) {
        self.turn(self.size)
    }

    fn turn(&self, (width, height): (u32, u32)) -> (u32, u32) {
        match self.orientation {
            Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH => (height, width),
            _ => (width, height),
        }
    }

    /// The largest copy, before it's turned.
    fn largest(&self) -> Result<(u32, u32), Refused> {
        Ok(self.turn(*self.sizes.last().ok_or(Refused::NoMemory)?))
    }

    /// What it would be for the same picture in another size.
    pub fn largest_of(&self, size: (u32, u32)) -> (u32, u32) {
        self.turn(sizes(self.turn(size), self.most).last().copied().unwrap_or((1, 1)))
    }

    /// No copy is larger than what comes from the reader.
    pub fn at_most(&mut self, read: (u32, u32)) {
        let most = self.turn(read).0;
        if self.sizes.last().is_some_and(|largest| largest.0 > most) {
            let (width, height) = self.turned();
            self.sizes.retain(|size| size.0 < most);
            self.sizes.push((most, other_side(width, height, most)));
        }
    }

    /// How many bytes [`Self::read`] has at most while a reader gives the rows of a picture of this size.
    pub fn between(&self, (width, height): (u32, u32), largest: (u32, u32), clear: bool) -> u64 {
        let narrow = u64::from(largest.0) * u64::from(height);
        let strips = u64::from(width) * ROWS as u64 * 2;
        (narrow + strips) * if clear { 4 } else { 3 }
    }

    /// Read a picture, and make the largest copy of it. Turning and colors come last, because they cost less the fewer
    /// pixels there are.
    pub fn read(&mut self, rows: Rows) -> Result<DynamicImage, Refused> {
        let (clear, gray) = (rows.clear, rows.gray);
        let (width, height) = self.largest()?;
        let mut bytes = self.shrink(rows, (width, height))?;
        self.color(&mut bytes, width, clear, gray)?;
        let mut picture = picture(bytes, (width, height), clear)?;
        picture.apply_orientation(self.orientation);
        Ok(picture)
    }

    /// The largest copy of a picture that stands still. Many files could be seen through and never are.
    pub fn read_still(&mut self, rows: Rows) -> Result<DynamicImage, Refused> {
        let picture = self.read(rows)?;
        Ok(match picture {
            DynamicImage::ImageRgba8(pixels)
                if pixels.as_raw().as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255) =>
            {
                let size = pixels.dimensions();
                let mut bytes = pixels.into_raw();
                solid(&mut bytes);
                self::picture(bytes, size, false)?
            }
            picture => picture,
        })
    }

    /// The pixels in this size, as they are otherwise.
    fn shrink(&mut self, mut rows: Rows, (width, height): (u32, u32)) -> Result<Vec<u8>, Refused> {
        let wrong = |_| Refused::NoMemory;
        let channels = rows.channels();
        let (from_row, row) = (rows.width as usize * channels, width as usize * channels);
        let all = rows.height as usize;
        let same = (rows.width, rows.height) == (width, height);
        // Colors that nobody sees would shine through when pixels are mixed, so they count for as much as is seen.
        let mix = rows.clear && !same;
        let kind = if rows.clear { PixelType::U8x4 } else { PixelType::U8x3 };
        let options = ResizeOptions::new().use_alpha(false);
        let alpha = MulDiv::new();

        let mut narrow = vec![0; row * all];
        let mut strip = vec![0; if same { 0 } else { from_row * ROWS.min(all) }];
        for (index, into) in narrow.chunks_mut(row * ROWS).enumerate() {
            self.clock.check()?;
            if same {
                rows.read(into)?;
                continue;
            }
            let count = ROWS.min(all - index * ROWS);
            let strip = &mut strip[..from_row * count];
            rows.read(strip)?;
            #[allow(clippy::cast_possible_truncation)] // It's at most `ROWS`.
            let count = count as u32;
            let mut from = Image::from_slice_u8(rows.width, count, strip, kind).map_err(|_| Refused::NoMemory)?;
            if mix {
                alpha.multiply_alpha_inplace(&mut from).map_err(|_| Refused::NoMemory)?;
            }
            let mut into = Image::from_slice_u8(width, count, into, kind).map_err(|_| Refused::NoMemory)?;
            self.resizer.resize(&from, &mut into, &options).map_err(wrong)?;
        }
        drop((rows, strip));
        if same {
            return Ok(narrow);
        }
        self.clock.check()?;
        #[allow(clippy::cast_possible_truncation)] // It was one.
        let from = ImageRef::new(width, all as u32, &narrow, kind).map_err(|_| Refused::NoMemory)?;
        let mut small = Image::new(width, height, kind);
        self.resizer.resize(&from, &mut small, &options).map_err(wrong)?;
        drop(narrow);
        self.resizer.reset_internal_buffers();
        if mix {
            alpha.divide_alpha_inplace(&mut small).map_err(|_| Refused::NoMemory)?;
        }
        Ok(small.into_vec())
    }

    /// A smaller copy of a copy.
    pub fn smaller(&mut self, picture: &DynamicImage, (width, height): (u32, u32)) -> Result<DynamicImage, Refused> {
        self.clock.check()?;
        let mut smaller = DynamicImage::new(width, height, picture.color());
        self.resizer
            .resize(picture, &mut smaller, &ResizeOptions::new())
            .map_err(|_| Refused::NoMemory)?;
        self.resizer.reset_internal_buffers();
        Ok(smaller)
    }

    /// Change the colors to sRGB, row by row.
    fn color(&self, bytes: &mut [u8], width: u32, clear: bool, gray: bool) -> Result<(), Refused> {
        let Some((from_gray, transform)) = self.transform(clear, gray) else {
            return Ok(());
        };
        let channels = if clear { 4 } else { 3 };
        let mut from = Vec::new();
        for row in bytes.chunks_exact_mut(width as usize * channels) {
            from.clear();
            if from_gray {
                // The three are the same, and the profile is about one.
                for pixel in row.chunks_exact(channels) {
                    from.push(pixel[0]);
                    from.extend(pixel.get(3));
                }
            } else {
                from.extend_from_slice(row);
            }
            transform.transform(&from, row).map_err(|_| Refused::NoMemory)?;
        }
        Ok(())
    }

    /// What changes the colors, and whether it's from a profile for gray. `None` when they are fine as they are.
    fn transform(&self, clear: bool, gray: bool) -> Option<(bool, Arc<Transform8BitExecutor>)> {
        let profile = self.profile.as_ref()?;
        let from_gray = profile.color_space == DataColorSpace::Gray;
        // A profile for other colors than the picture has says nothing about it. One for red, green and blue can be
        // used for a gray picture.
        if (from_gray && !gray) || !(from_gray || profile.color_space == DataColorSpace::Rgb) {
            return None;
        }
        let layout = |gray| match (gray, clear) {
            (true, true) => Layout::GrayAlpha,
            (true, false) => Layout::Gray,
            (false, true) => Layout::Rgba,
            (false, false) => Layout::Rgb,
        };
        let to = ColorProfile::new_srgb();
        let transform =
            profile.create_transform_8bit(layout(from_gray), &to, layout(false), TransformOptions::default());
        Some((from_gray, transform.ok()?))
    }
}

/// Leave out how solid each pixel is.
fn solid(bytes: &mut Vec<u8>) {
    let pixels = bytes.len() / 4;
    for pixel in 1..pixels {
        bytes.copy_within(pixel * 4..pixel * 4 + 3, pixel * 3);
    }
    bytes.truncate(pixels * 3);
    bytes.shrink_to_fit();
}

fn picture(bytes: Vec<u8>, (width, height): (u32, u32), clear: bool) -> Result<DynamicImage, Refused> {
    let picture = if clear {
        RgbaImage::from_raw(width, height, bytes).map(DynamicImage::ImageRgba8)
    } else {
        RgbImage::from_raw(width, height, bytes).map(DynamicImage::ImageRgb8)
    };
    picture.ok_or(Refused::NoMemory)
}

/// The sizes of the copies, from small to large, with at most `most` pixels each.
fn sizes((width, height): (u32, u32), most: u64) -> Vec<(u32, u32)> {
    widths(width, height, most)
        .map(|copy| (copy, other_side(width, height, copy)))
        .collect()
}

/// The widths of the copies: every one of [`WIDTHS`] that is smaller than the picture, and the picture's own when it's
/// smaller than the largest. A long picture has narrower ones, so that none has more than `most` pixels. None when it's
/// too narrow for the format.
fn widths(width: u32, height: u32, most: u64) -> impl Iterator<Item = u32> {
    // So that the height fits in the format too.
    let tallest = u64::from(LONGEST) * u64::from(width) / u64::from(height.max(1));
    let few = (most * u64::from(width) / u64::from(height.max(1))).isqrt().max(1);
    let own = u64::from(width.min(WIDTHS[WIDTHS.len() - 1])).min(tallest).min(few);
    let own = u32::try_from(own).unwrap_or(0);
    let steps = WIDTHS.into_iter().filter(move |step| *step < own);
    steps.chain((own > 0).then_some(own))
}

fn other_side(width: u32, height: u32, copy: u32) -> u32 {
    let exact = u64::from(height) * u64::from(copy);
    let rounded = (exact + u64::from(width) / 2) / u64::from(width);
    u32::try_from(rounded).unwrap_or(LONGEST).clamp(1, LONGEST)
}

#[cfg(test)]
mod tests {
    use super::{other_side, sizes, solid, widths};
    use crate::budget::MOST_PIXELS;

    #[test]
    fn copies_are_never_larger_than_the_picture() {
        let of = |width, height| widths(width, height, MOST_PIXELS).collect::<Vec<_>>();
        assert_eq!(of(4032, 3024), [320, 640, 960, 1280, 1920, 2560]);
        assert_eq!(of(2560, 100), [320, 640, 960, 1280, 1920, 2560]);
        assert_eq!(of(1000, 1000), [320, 640, 960, 1000]);
        assert_eq!(of(320, 200), [320]);
        assert_eq!(of(1, 1), [1]);
        // A WebP file can't be taller than 16,383.
        assert_eq!(of(1000, 40_000), [320, 409]);
        assert_eq!(of(1, 20_000), [0_u32; 0]);
        assert_eq!(other_side(4032, 3024, 320), 240);
        assert_eq!(other_side(1000, 1, 320), 1);
        assert_eq!(other_side(1000, 40_000, 409), 16_360);
    }

    #[test]
    fn no_copy_has_too_many_pixels() {
        for (width, height) in [
            (3051, 16_383),
            (1080, 20_000),
            (2560, 16_000),
            (6124, 8165),
            (50_000, 1000),
            (1, 1),
        ] {
            for most in [MOST_PIXELS, 1_000_000] {
                let sizes = sizes((width, height), most);
                let (widest, highest) = *sizes.last().unwrap();
                let pixels = u64::from(widest) * u64::from(highest);
                // The height is rounded.
                assert!(
                    pixels <= most + u64::from(widest),
                    "{width} x {height}: {widest} x {highest}"
                );
                assert!(sizes.is_sorted());
            }
        }
        // A photo from a phone that was held upright is as wide as any other.
        assert_eq!(sizes((6124, 8165), MOST_PIXELS).last(), Some(&(2560, 3413)));
        assert_eq!(sizes((2160, 3840), MOST_PIXELS).last(), Some(&(2160, 3840)));
    }

    #[test]
    fn a_solid_picture_needs_no_fourth_number() {
        let mut bytes = vec![1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255];
        solid(&mut bytes);
        assert_eq!(bytes, [1, 2, 3, 4, 5, 6, 7, 8, 9]);
    }
}
