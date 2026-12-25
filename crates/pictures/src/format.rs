//! What a file is, by its content. Its name is never asked for.

use serde::{Deserialize, Serialize};

use crate::refused::Refused;

/// The kinds of files that are taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Format {
    Jpeg,
    Png,
    WebP,
    Gif,
    Svg,
}

/// Kinds that are known only so that a refusal can say what the file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Other {
    /// Photos from iPhones.
    Heic,
    Avif,
    JpegXl,
    Jpeg2000,
    /// Also the raw files of many cameras, which begin in the same way.
    Tiff,
    Bmp,
    Icon,
    Photoshop,
    Pdf,
    /// A drawing in a compressed file (`.svgz`), or anything else compressed with gzip.
    Compressed,
}

/// Beginnings that say what a file is.
const SIGNATURES: [(&[u8], Result<Format, Other>); 15] = [
    (b"\xff\xd8\xff", Ok(Format::Jpeg)),
    (b"\x89PNG\r\n\x1a\n", Ok(Format::Png)),
    (b"GIF87a", Ok(Format::Gif)),
    (b"GIF89a", Ok(Format::Gif)),
    (b"\xff\x0a", Err(Other::JpegXl)),
    (b"\0\0\0\x0cJXL \r\n\x87\n", Err(Other::JpegXl)),
    (b"\0\0\0\x0cjP  \r\n\x87\n", Err(Other::Jpeg2000)),
    (b"\xff\x4f\xff\x51", Err(Other::Jpeg2000)),
    (b"II*\0", Err(Other::Tiff)),
    (b"MM\0*", Err(Other::Tiff)),
    (b"BM", Err(Other::Bmp)),
    (b"\0\0\x01\0", Err(Other::Icon)),
    (b"8BPS", Err(Other::Photoshop)),
    (b"%PDF-", Err(Other::Pdf)),
    (b"\x1f\x8b", Err(Other::Compressed)),
];

impl Format {
    /// # Errors
    ///
    /// [`Refused::NotSupported`] for a kind that we know but don't take, and else [`Refused::NotAPicture`].
    pub fn of(file: &[u8]) -> Result<Self, Refused> {
        if file.starts_with(b"RIFF") && file.get(8..12) == Some(b"WEBP") {
            return Ok(Self::WebP);
        }
        if let Some((_, known)) = SIGNATURES.iter().find(|(start, _)| file.starts_with(start)) {
            return known.map_err(Refused::NotSupported);
        }
        if file.get(4..8) == Some(b"ftyp") {
            return Err(iso(file).map_or(Refused::NotAPicture, Refused::NotSupported));
        }
        if crate::svg::is_drawing(file) {
            return Ok(Self::Svg);
        }
        Err(Refused::NotAPicture)
    }
}

/// HEIC and AVIF are in the same kind of file as MP4 films. Its brands tell them apart: one main brand, and then those
/// that it also follows.
fn iso(file: &[u8]) -> Option<Other> {
    let length = u32::from_be_bytes(file.get(..4)?.try_into().ok()?) as usize;
    let brands = file.get(8..length.min(file.len()).min(256))?;
    let brands = || brands.as_chunks::<4>().0.iter();
    if brands().any(|brand| matches!(brand, b"avif" | b"avis")) {
        return Some(Other::Avif);
    }
    let heic: [&[u8; 4]; 9] = [
        b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx", b"hevm", b"mif1", b"msf1",
    ];
    brands().any(|brand| heic.contains(&brand)).then_some(Other::Heic)
}

#[cfg(test)]
mod tests {
    use super::{Format, Other};
    use crate::refused::Refused;

    #[test]
    fn a_file_is_what_its_content_says() {
        for (file, format) in [
            (&b"\xff\xd8\xff\xe0"[..], Format::Jpeg),
            (b"\x89PNG\r\n\x1a\n", Format::Png),
            (b"RIFF\0\0\0\0WEBPVP8 ", Format::WebP),
            (b"GIF87a", Format::Gif),
            (b"GIF89a", Format::Gif),
            (b"<svg xmlns='http://www.w3.org/2000/svg'/>", Format::Svg),
        ] {
            assert_eq!(Format::of(file), Ok(format));
        }
    }

    #[test]
    fn known_kinds_that_are_not_taken_are_named() {
        for (file, other) in [
            (&b"\0\0\0\x18ftypheic\0\0\0\0mif1heic"[..], Other::Heic),
            (b"\0\0\0\x18ftypmif1\0\0\0\0mif1heic", Other::Heic),
            (b"\0\0\0\x1cftypavif\0\0\0\0avifmif1miaf", Other::Avif),
            (b"\0\0\0\x1cftypmif1\0\0\0\0avifmif1miaf", Other::Avif),
            (b"II*\0", Other::Tiff),
            (b"%PDF-1.7", Other::Pdf),
            (b"\x1f\x8b\x08", Other::Compressed),
        ] {
            assert_eq!(Format::of(file), Err(Refused::NotSupported(other)));
        }
    }

    #[test]
    fn everything_else_is_not_a_picture() {
        for file in [
            &b""[..],
            b"\xff",
            b"RIFF",
            b"\0\0\0\x18ftypisom\0\0\0\0isomiso2",
            b"\xff\xff\xff\xffftyp",
            b"\0\0\0\0ftyp",
            b"<!doctype html><svg></svg>",
            b"<html><svg xmlns='http://www.w3.org/2000/svg'/></html>",
            b"holiday.jpg",
            b"PK\x03\x04",
        ] {
            assert_eq!(Format::of(file), Err(Refused::NotAPicture), "{file:?}");
        }
    }
}
