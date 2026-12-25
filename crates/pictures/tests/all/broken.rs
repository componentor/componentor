//! Files that end too early, have the wrong name, lie about their size, or unfold into too much.

use componentor_pictures::{Format, Limits, Other, Refused, make};
use gif::DisposalMethod;
use image::{DynamicImage, Rgb, RgbImage};

use crate::support::{Extras, Frame, corners, gif, jpeg, made, one_of_each, png, refused, webp};

#[test]
fn a_file_that_ends_too_early_is_refused_wherever_it_ends() {
    // Different everywhere, so that every byte of the file is needed.
    let picture = DynamicImage::ImageRgb8(RgbImage::from_fn(64, 48, |x, y| {
        let mixed = (x * 73 + y * 151) ^ (x * y);
        Rgb([mixed, mixed >> 2, mixed >> 4].map(|color| color as u8))
    }));
    for (kind, file) in one_of_each(&picture) {
        made(&file);
        for length in 0..file.len() - 2 {
            match refused(&file[..length]) {
                Refused::CutOff(_) | Refused::Damaged(_) => {}
                Refused::NotAPicture if length < 12 => {}
                other => panic!("{kind} with {length} of {} bytes: {other:?}", file.len()),
            }
        }
        // The usual broken download is said to be one.
        assert!(matches!(refused(&file[..file.len() / 2]), Refused::CutOff(_)), "{kind}");
    }
}

#[test]
fn a_kind_that_is_not_taken_is_named() {
    let heic = b"\0\0\0\x18ftypheic\0\0\0\0mif1heic\0\0\0\0";
    assert_eq!(refused(heic), Refused::NotSupported(Other::Heic));
    assert_eq!(refused(b""), Refused::NotAPicture);
    assert_eq!(refused(b"MZ\x90\0holiday.jpg"), Refused::NotAPicture);
}

#[test]
fn a_file_with_too_many_bytes_is_refused_before_anything_else() {
    let limits = Limits {
        bytes: 1_000,
        ..Limits::default()
    };
    let refused = make(&[0; 1_001], &limits).unwrap_err();
    let (bytes, most) = (1_001, 1_000);
    assert_eq!(refused, Refused::TooLarge { bytes, most });
}

/// Files of a few hundred bytes that say they are 60,000 pixels wide and high. If the pixels were decoded first, this
/// test would need 14 GB.
#[test]
fn a_size_that_is_too_large_is_refused_before_it_is_decoded() {
    let picture = DynamicImage::ImageRgb8(corners(16, 16));
    let huge = |file: &[u8]| match refused(file) {
        Refused::TooManyPixels { width, height, most } => assert!(u64::from(width) * u64::from(height) > most),
        other => panic!("{other:?}"),
    };
    let sixty = 60_000_u16.to_be_bytes();

    let mut file = jpeg(&picture, Extras::default());
    let size = file.windows(2).position(|two| two == [0xff, 0xc0]).unwrap();
    file[size + 5..size + 7].copy_from_slice(&sixty);
    file[size + 7..size + 9].copy_from_slice(&sixty);
    huge(&file);

    let mut file = png(&picture, Extras::default());
    file[18..20].copy_from_slice(&sixty);
    file[22..24].copy_from_slice(&sixty);
    huge(&file);

    let mut file = gif((16, 16), None, &[frame([0, 0, 16, 16])]);
    file[6..10].copy_from_slice(&[0x60, 0xea, 0x60, 0xea]);
    huge(&file);

    // A WebP file says it on the outside, and again on the inside.
    let extras = Extras {
        exif: Some(vec![0; 10]),
        profile: None,
    };
    let mut file = webp(&picture, extras);
    assert_eq!(&file[12..16], b"VP8X");
    file[24..30].copy_from_slice(&[0x60, 0xea, 0, 0x60, 0xea, 0]);
    huge(&file);
    // Small on the outside and large on the inside.
    file[24..30].copy_from_slice(&[7, 0, 0, 7, 0, 0]);
    assert_eq!(refused(&file), Refused::Damaged(Format::WebP));
}

#[test]
fn a_moving_picture_is_limited_by_all_of_it() {
    // A few pixels change in each, but the whole must be drawn each time.
    let frames: Vec<_> = (0..13).map(|at| frame([at, 0, 1, 1])).collect();
    let file = gif((4_000, 4_000), None, &frames);
    assert!(file.len() < 1_000);
    let (frames, pixels, most) = (13, 13 * 16_000_000, 100_000_000);
    assert_eq!(refused(&file), Refused::TooMuchMotion { frames, pixels, most });
    // Tiny, but so many that it would take minutes.
    let frames: Vec<_> = (0..20_001).map(|_| frame([0, 0, 1, 1])).collect();
    assert!(matches!(
        refused(&gif((1, 1), None, &frames)),
        Refused::TooMuchMotion { frames: 20_001, .. }
    ));
}

#[test]
fn a_shape_that_no_copy_can_have_is_refused() {
    let line = DynamicImage::ImageRgb8(RgbImage::new(1, 20_000));
    let (width, height) = (1, 20_000);
    let refused = refused(&png(&line, Extras::default()));
    assert_eq!(refused, Refused::TooNarrow { width, height });
    // A long screenshot gets copies that are as tall as they can be.
    let long = DynamicImage::ImageRgb8(corners(400, 20_000));
    let made = made(&png(&long, Extras::default()));
    let sizes: Vec<_> = made.copies.iter().map(|copy| (copy.width, copy.height)).collect();
    assert_eq!(sizes, [(320, 16_000), (327, 16_350)]);
}

/// A color profile of 200 MB that is packed into 200 KB.
#[test]
fn a_profile_that_unfolds_into_too_much_does_no_harm() {
    let extras = Extras {
        exif: None,
        profile: Some(vec![0; 200 << 20]),
    };
    let file = png(&DynamicImage::ImageRgb8(corners(16, 16)), extras);
    assert!(file.len() < 1 << 20, "{}", file.len());
    // Whether it's refused or the profile is left out, it's the memory that counts, and the reader's limit is 64 MB.
    let _ = make(&file, &Limits::default());
}

fn frame(place: [u16; 4]) -> Frame {
    Frame {
        place,
        color: Some(Rgb([200, 0, 0])),
        delay: 10,
        after: DisposalMethod::Keep,
    }
}
