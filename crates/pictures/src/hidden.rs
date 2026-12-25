//! What a photo says besides its picture. No copy ever has it. The original does, and the uploader should know.

use image::ImageDecoder;
use serde::{Deserialize, Serialize};

/// Something that a file says and nobody sees.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Hidden {
    /// Where it was taken.
    Place,
    /// With which camera or phone.
    Camera,
}

const MAKE: u16 = 0x010F;
const MODEL: u16 = 0x0110;
/// Where the list about the place is.
const PLACE: u16 = 0x8825;
const LATITUDE: u16 = 2;

/// What `decoder`'s file says about where and with what it was taken.
pub fn hidden(decoder: &mut dyn ImageDecoder) -> Vec<Hidden> {
    let exif = decoder.exif_metadata().ok().flatten().unwrap_or_default();
    let xmp = decoder.xmp_metadata().ok().flatten().unwrap_or_default();
    let (place, camera) = in_exif(&exif).unwrap_or_default();
    let says = |names: [&str; 2]| {
        let is_there = |name: &str| xmp.windows(name.len()).any(|part| part == name.as_bytes());
        names.into_iter().any(is_there)
    };
    let mut found = Vec::new();
    if place || says(["GPSLatitude", "GPSLongitude"]) {
        found.push(Hidden::Place);
    }
    if camera || says(["tiff:Make", "tiff:Model"]) {
        found.push(Hidden::Camera);
    }
    found
}

/// Whether Exif data has a place and a camera. `None` when it can't be read.
fn in_exif(exif: &[u8]) -> Option<(bool, bool)> {
    let little = match exif.get(..4)? {
        [b'I', b'I', 42, 0] => true,
        [b'M', b'M', 0, 42] => false,
        _ => return None,
    };
    let first = number(exif, 4, little)?;
    let (mut place, mut camera) = (false, false);
    for (tag, value) in list(exif, first, little)? {
        match tag {
            MAKE | MODEL => camera = true,
            // Some cameras write an empty list when they don't know where they are.
            PLACE => place = list(exif, value, little).is_some_and(|mut about| about.any(|(tag, _)| tag == LATITUDE)),
            _ => {}
        }
    }
    Some((place, camera))
}

/// The entries of the list that begins at `from`: what each is, and its value or where that is. It ends where the
/// data does, whatever number of entries the file claims.
fn list(exif: &[u8], from: u32, little: bool) -> Option<impl Iterator<Item = (u16, u32)>> {
    let short = move |at: usize| {
        let two = exif.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if little {
            u16::from_le_bytes(two)
        } else {
            u16::from_be_bytes(two)
        })
    };
    let from = usize::try_from(from).ok()?;
    let entries = usize::from(short(from)?);
    Some((0..entries).map_while(move |entry| {
        let at = from.checked_add(2 + entry * 12)?;
        Some((short(at)?, number(exif, at.checked_add(8)?, little)?))
    }))
}

fn number(exif: &[u8], at: usize, little: bool) -> Option<u32> {
    let four = exif.get(at..at.checked_add(4)?)?.try_into().ok()?;
    Some(if little {
        u32::from_le_bytes(four)
    } else {
        u32::from_be_bytes(four)
    })
}

#[cfg(test)]
mod tests {
    use super::in_exif;

    #[test]
    fn broken_exif_data_says_nothing() {
        let big = b"MM\0\x2A\0\0\0\x08\0\x01\x01\x10\0\x02\0\0\0\x01\0\0\0\0";
        assert_eq!(in_exif(big), Some((false, true)));
        for end in 0..big.len() - 1 {
            // Never more than there is, and never a panic.
            assert_ne!(in_exif(&big[..end]), Some((false, true)), "{end}");
        }
        let far_away = b"II\x2A\0\xFF\xFF\xFF\xFF";
        assert_eq!(in_exif(far_away), None);
        // It claims 65,535 entries, and the one about the place leads back to itself.
        let round = b"II\x2A\0\x08\0\0\0\xFF\xFF\x25\x88\x04\0\x01\0\0\0\x08\0\0\0";
        assert_eq!(in_exif(round), Some((false, false)));
    }
}
