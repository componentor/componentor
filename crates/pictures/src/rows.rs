//! Reading a picture a few rows at a time. The picture as a whole is often the largest thing there is, and only its
//! rows are needed to make it smaller. The kinds that can't be read that way are held whole.
//!
//! Every row comes out the same: 8 bits for each of red, green and blue, and for how solid it is when `clear`.

use std::io::ErrorKind;

use image::codecs::gif::GifDecoder;
use image::codecs::webp::WebPDecoder;
use image::{ImageDecoder, ImageError};
use png::{ColorType, Transformations};
use zune_core::bytestream::ZCursor;
use zune_core::colorspace::ColorSpace;
use zune_core::options::DecoderOptions;
use zune_jpeg::errors::DecodeErrors;
use zune_jpeg::{JpegDecoder, JpegScale, ScanlineReadStatus};

use crate::clock::{Clock, Watched};
use crate::format::Format;
use crate::look::Look;
use crate::refused::Refused;

/// What readers may use besides the picture, such as for texts in the file.
const BESIDES: usize = 16 << 20;

/// A picture that is being read.
pub struct Rows<'a> {
    pub width: u32,
    pub height: u32,
    /// Whether it can have parts that are seen through.
    pub clear: bool,
    /// Red, green and blue are the same everywhere.
    pub gray: bool,
    source: Source<'a>,
}

enum Source<'a> {
    /// Boxed, because these two are large.
    Jpeg(Box<JpegRows<'a>>),
    Png {
        reader: Box<png::Reader<Watched<'a>>>,
        native: Native,
    },
    Whole {
        bytes: Vec<u8>,
        at: usize,
        native: Native,
    },
}

/// How the pixels come from a reader.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Native {
    gray: bool,
    pub clear: bool,
    /// 16 bits for each color, the high ones first.
    wide: bool,
}

impl Native {
    /// How many a pixel has.
    pub const fn bytes(self) -> usize {
        let colors = if self.gray { 1 } else { 3 };
        (colors + self.clear as usize) * if self.wide { 2 } else { 1 }
    }

    /// The same as [`Self::write`], and always with how solid each pixel is.
    pub fn write_clear(self, from: &[u8], into: &mut [u8]) {
        if self.clear {
            return self.write(from, into);
        }
        let pixels = into.len() / 4;
        self.write(from, &mut into[..pixels * 3]);
        for pixel in (0..pixels).rev() {
            into.copy_within(pixel * 3..pixel * 3 + 3, pixel * 4);
            into[pixel * 4 + 3] = 255;
        }
    }

    /// Write pixels as they came as those that everything else uses.
    fn write(self, from: &[u8], into: &mut [u8]) {
        let Self { gray, clear, wide } = self;
        let step = if wide { 2 } else { 1 };
        let one = |pixel: &[u8], at: usize| {
            if wide {
                // To the nearest, as (value * 255 + 32,767) / 65,535.
                let value = u32::from(u16::from_be_bytes([pixel[at * 2], pixel[at * 2 + 1]]));
                #[allow(clippy::cast_possible_truncation)] // It's at most 255.
                let small = ((value * 255 + 32_895) >> 16) as u8;
                small
            } else {
                pixel[at]
            }
        };
        if !gray && !wide {
            into.copy_from_slice(from);
            return;
        }
        let colors = if gray { 1 } else { 3 };
        let into = into.chunks_exact_mut(3 + usize::from(clear));
        for (from, into) in from.chunks_exact((colors + usize::from(clear)) * step).zip(into) {
            for (color, into) in into[..3].iter_mut().enumerate() {
                *into = one(from, if gray { 0 } else { color });
            }
            if clear {
                into[3] = one(from, colors);
            }
        }
    }
}

impl<'a> Rows<'a> {
    /// Begin to read the only picture of `file`, or the first of several.
    pub fn open(file: &'a [u8], format: Format, look: &Look, clock: Clock) -> Result<Self, Refused> {
        let rows = match format {
            Format::Jpeg => jpeg(file, look, clock),
            Format::Png => png(file, look, clock),
            Format::WebP => {
                let decoder = WebPDecoder::new(clock.watch(file));
                whole(decoder.map_err(|error| refused(error, format, clock))?, format, clock)
            }
            Format::Gif => {
                let decoder = GifDecoder::new(clock.watch(file));
                whole(decoder.map_err(|error| refused(error, format, clock))?, format, clock)
            }
            Format::Svg => unreachable!("a drawing isn't read by its rows"),
        }?;
        if (rows.width, rows.height) != look.read_size() {
            return Err(Refused::Damaged(format));
        }
        Ok(rows)
    }

    /// A picture that is in memory already, with red, green, blue and how solid each pixel is.
    pub fn of_frame(size: (u32, u32), bytes: Vec<u8>) -> Self {
        Self {
            width: size.0,
            height: size.1,
            clear: true,
            gray: false,
            source: Source::Whole {
                bytes,
                at: 0,
                native: Native {
                    gray: false,
                    clear: true,
                    wide: false,
                },
            },
        }
    }

    /// How many bytes a pixel has.
    pub const fn channels(&self) -> usize {
        if self.clear { 4 } else { 3 }
    }

    /// The next rows, as many as fit in `into`.
    pub fn read(&mut self, into: &mut [u8]) -> Result<(), Refused> {
        let channels = self.channels();
        let row = self.width as usize * channels;
        match &mut self.source {
            Source::Jpeg(rows) => rows.read(into),
            Source::Png { reader, native } => {
                for into in into.chunks_exact_mut(row) {
                    let from = reader.next_row().map_err(png_refused)?;
                    let from = from.ok_or(Refused::CutOff(Format::Png))?;
                    native.write(from.data(), into);
                }
                Ok(())
            }
            Source::Whole { bytes, at, native } => {
                let end = *at + into.len() / channels * native.bytes();
                native.write(bytes.get(*at..end).ok_or(Refused::NoMemory)?, into);
                *at = end;
                Ok(())
            }
        }
    }
}

struct JpegRows<'a> {
    decoder: JpegDecoder<ZCursor<&'a [u8]>>,
    /// Bytes in a row, as they come.
    row: usize,
    native: Native,
    buffer: Vec<u8>,
}

/// A reader that knows what comes, and hasn't taken memory for it yet.
pub fn jpeg_reader(file: &[u8], clock: Clock) -> Result<JpegDecoder<ZCursor<&[u8]>>, Refused> {
    // The same choices that `image` makes, so that the same files can be read.
    let options = DecoderOptions::default()
        .set_strict_mode(false)
        .set_max_width(usize::MAX)
        .set_max_height(usize::MAX);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(file), options);
    decoder.set_cancel(move || clock.is_over());
    decoder.decode_headers().map_err(jpeg_refused)?;
    Ok(decoder)
}

fn jpeg<'a>(file: &'a [u8], look: &Look, clock: Clock) -> Result<Rows<'a>, Refused> {
    let mut decoder = jpeg_reader(file, clock)?;
    let gray = decoder.input_colorspace() == Some(ColorSpace::Luma);
    let out = if gray { ColorSpace::Luma } else { ColorSpace::RGB };
    decoder.set_options(decoder.options().jpeg_set_out_colorspace(out));
    let native = Native {
        gray,
        clear: false,
        wide: false,
    };
    let (width, height) = look.read_size();
    let source = if look.can_be_smaller() {
        // Asking it for rows would make it keep everything twice, in case that the file isn't complete yet.
        let mut bytes = vec![0; width as usize * height as usize * native.bytes()];
        match scale(look.eighths) {
            Some(scale) => decoder.decode_scaled_into(scale, &mut bytes),
            None => decoder.decode_into(&mut bytes),
        }
        .map_err(jpeg_refused)?;
        Source::Whole { bytes, at: 0, native }
    } else {
        Source::Jpeg(Box::new(JpegRows {
            decoder,
            row: width as usize * native.bytes(),
            native,
            buffer: Vec::new(),
        }))
    };
    Ok(Rows {
        width,
        height,
        clear: false,
        gray,
        source,
    })
}

const fn scale(eighths: u32) -> Option<JpegScale> {
    match eighths {
        1 => Some(JpegScale::Eighth),
        2 => Some(JpegScale::Quarter),
        3 => Some(JpegScale::ThreeEighths),
        4 => Some(JpegScale::Half),
        5 => Some(JpegScale::FiveEighths),
        6 => Some(JpegScale::ThreeQuarters),
        7 => Some(JpegScale::SevenEighths),
        _ => None,
    }
}

impl JpegRows<'_> {
    fn read(&mut self, into: &mut [u8]) -> Result<(), Refused> {
        let bytes = into.len() / 3 * self.native.bytes();
        self.buffer.resize(bytes, 0);
        let mut output = self.decoder.scanline_output();
        let mut read = 0;
        while read < bytes {
            match output
                .read_scanlines(&mut self.buffer[read..], self.row)
                .map_err(jpeg_refused)?
            {
                ScanlineReadStatus::RowsProcessed { rows } if rows > 0 => read += rows * self.row,
                _ => return Err(Refused::CutOff(Format::Jpeg)),
            }
        }
        self.native.write(&self.buffer, into);
        Ok(())
    }
}

pub fn png_reader<'a>(
    file: &'a [u8],
    look: &Look,
    clock: Clock,
) -> Result<(png::Reader<Watched<'a>>, Native), Refused> {
    let limits = png::Limits {
        bytes: BESIDES + look.width as usize * 32,
    };
    let mut decoder = png::Decoder::new_with_limits(clock.watch(file), limits);
    decoder.set_transformations(Transformations::EXPAND);
    decoder.set_ignore_text_chunk(true);
    let reader = decoder.read_info().map_err(png_refused)?;
    if (reader.info().width, reader.info().height) != (look.width, look.height) {
        return Err(Refused::Damaged(Format::Png));
    }
    let (color, depth) = reader.output_color_type();
    let native = Native {
        gray: matches!(color, ColorType::Grayscale | ColorType::GrayscaleAlpha),
        clear: matches!(color, ColorType::Rgba | ColorType::GrayscaleAlpha),
        wide: depth == png::BitDepth::Sixteen,
    };
    Ok((reader, native))
}

fn png<'a>(file: &'a [u8], look: &Look, clock: Clock) -> Result<Rows<'a>, Refused> {
    let (mut reader, native) = png_reader(file, look, clock)?;
    let (width, height, interlaced) = (look.width, look.height, reader.info().interlaced);
    let source = if interlaced {
        // Its first rows are spread over the whole picture.
        let size = reader.output_buffer_size().ok_or(Refused::NoMemory)?;
        if size as u64 != u64::from(width) * u64::from(height) * native.bytes() as u64 || size as u64 > look.held {
            return Err(Refused::Damaged(Format::Png));
        }
        let mut bytes = vec![0; size];
        reader.next_frame(&mut bytes).map_err(png_refused)?;
        Source::Whole { bytes, at: 0, native }
    } else {
        Source::Png {
            reader: Box::new(reader),
            native,
        }
    };
    Ok(Rows {
        width,
        height,
        clear: native.clear,
        gray: native.gray,
        source,
    })
}

fn whole<'a>(decoder: impl ImageDecoder, format: Format, clock: Clock) -> Result<Rows<'a>, Refused> {
    let (width, height) = decoder.dimensions();
    let native = Native {
        gray: false,
        clear: decoder.color_type().has_alpha(),
        wide: false,
    };
    let size = u64::from(width) * u64::from(height) * native.bytes() as u64;
    if decoder.total_bytes() != size {
        return Err(Refused::Unusual(format));
    }
    let mut bytes = vec![0; usize::try_from(size).map_err(|_| Refused::NoMemory)?];
    decoder
        .read_image(&mut bytes)
        .map_err(|error| refused(error, format, clock))?;
    Ok(Rows {
        width,
        height,
        clear: native.clear,
        gray: false,
        source: Source::Whole { bytes, at: 0, native },
    })
}

fn jpeg_refused(error: DecodeErrors) -> Refused {
    match error {
        DecodeErrors::Cancelled => Refused::TooSlow,
        DecodeErrors::Unsupported(_) => Refused::Unusual(Format::Jpeg),
        error if error.is_recoverable_eof() => Refused::CutOff(Format::Jpeg),
        _ => Refused::Damaged(Format::Jpeg),
    }
}

pub fn png_refused(error: png::DecodingError) -> Refused {
    match error {
        png::DecodingError::IoError(error) => match error.kind() {
            ErrorKind::TimedOut => Refused::TooSlow,
            ErrorKind::UnexpectedEof => Refused::CutOff(Format::Png),
            _ => Refused::Damaged(Format::Png),
        },
        _ => Refused::Damaged(Format::Png),
    }
}

pub fn webp_refused(error: &image_webp::DecodingError, clock: Clock) -> Refused {
    clock.or_slow(match error {
        image_webp::DecodingError::IoError(error) if error.kind() == ErrorKind::UnexpectedEof => {
            Refused::CutOff(Format::WebP)
        }
        _ => Refused::Damaged(Format::WebP),
    })
}

pub fn refused(error: ImageError, format: Format, clock: Clock) -> Refused {
    clock.or_slow(match error {
        ImageError::Unsupported(_) => Refused::Unusual(format),
        ImageError::IoError(error) if error.kind() == ErrorKind::UnexpectedEof => Refused::CutOff(format),
        _ => Refused::Damaged(format),
    })
}

#[cfg(test)]
mod tests {
    use super::Native;

    #[test]
    fn sixteen_bits_become_the_nearest_eight() {
        let native = Native {
            gray: true,
            clear: true,
            wide: true,
        };
        let mut into = [0; 4];
        for value in 0..=u16::MAX {
            let [high, low] = value.to_be_bytes();
            native.write(&[high, low, 255, 255], &mut into);
            let nearest = (f64::from(value) / 257.0).round();
            assert_eq!(into.map(f64::from), [nearest, nearest, nearest, 255.0], "{value}");
        }
    }
}
