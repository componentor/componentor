//! The two ways that fonts are packed for the web.

use ttf2woff2::{BrotliQuality, EncodeOptions, encode_with_options};

use crate::{MAX_UNPACKED, Refused};

/// From this size on it's packed a little less.
const LARGE: usize = 1_500_000;

fn number(bytes: &[u8], at: usize) -> Option<usize> {
    let four = bytes.get(at..at + 4)?.try_into().ok()?;
    usize::try_from(u32::from_be_bytes(four)).ok()
}

/// The font as it is when nothing is packed.
pub(crate) fn unpack(file: &[u8]) -> Result<Vec<u8>, Refused> {
    let unpacked = match file.get(..4).ok_or(Refused::NotAFont)? {
        b"wOF2" => {
            // The header says how large it gets. It's not to be trusted, and whoever unpacks it looks again.
            if number(file, 16).ok_or(Refused::Broken)? > MAX_UNPACKED {
                return Err(Refused::TooLarge);
            }
            wuff::decompress_woff2(file).map_err(|_| Refused::Broken)?
        }
        b"wOFF" => {
            check_size_of_woff(file)?;
            wuff::decompress_woff1(file).map_err(|_| Refused::Broken)?
        }
        [0, 1, 0, 0] | b"true" | b"OTTO" => file.to_vec(),
        b"ttcf" => return Err(Refused::Collection),
        b"typ1" | b"%!PS" => return Err(Refused::Old),
        _ if file.get(34..36) == Some(b"LP") => return Err(Refused::Old),
        _ => return Err(Refused::NotAFont),
    };
    if unpacked.len() > MAX_UNPACKED {
        return Err(Refused::TooLarge);
    }
    if unpacked.starts_with(b"ttcf") {
        return Err(Refused::Collection);
    }
    Ok(unpacked)
}

/// Each table of a WOFF file says how large it is unpacked. The room for it is made before anything is unpacked, so they are added up
/// first.
fn check_size_of_woff(file: &[u8]) -> Result<(), Refused> {
    let count = file.get(12..14).ok_or(Refused::Broken)?;
    let count = usize::from(u16::from_be_bytes([count[0], count[1]]));
    let mut whole = 0_usize;
    for table in 0..count {
        let size = number(file, 44 + table * 20 + 12).ok_or(Refused::Broken)?;
        whole = whole.saturating_add(size);
    }
    if whole > MAX_UNPACKED {
        return Err(Refused::TooLarge);
    }
    Ok(())
}

/// As WOFF2.
pub(crate) fn pack(font: &[u8]) -> Result<Vec<u8>, Refused> {
    let with = |transform_glyf_loca| {
        let options = EncodeOptions {
            // The last bit takes minutes for the largest ones.
            quality: BrotliQuality::from(if font.len() > LARGE { 9 } else { 11 }),
            transform_glyf_loca,
            threads: None,
        };
        let packed = encode_with_options(font, options).ok()?;
        // What visitors get is read once more before anybody gets it.
        let again = wuff::decompress_woff2(&packed).ok()?;
        crate::facts::of(&again).ok()?;
        Some(packed)
    };
    with(true).or_else(|| with(false)).ok_or(Refused::Broken)
}
