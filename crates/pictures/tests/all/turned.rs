//! Cameras write down how they were held instead of turning the photo.

use image::{DynamicImage, RgbImage};

use crate::support::{Extras, assert_corners, corners, exif, jpeg, largest, made, png, webp};

/// Where a pixel of the file belongs in the photo, as the Exif standard says: which side of the photo the first row
/// and the first column of the file are.
fn place(orientation: u16, (x, y): (u32, u32), (width, height): (u32, u32)) -> (u32, u32) {
    match orientation {
        1 => (x, y),
        2 => (width - 1 - x, y),
        3 => (width - 1 - x, height - 1 - y),
        4 => (x, height - 1 - y),
        5 => (y, x),
        6 => (width - 1 - y, x),
        7 => (width - 1 - y, height - 1 - x),
        8 => (y, height - 1 - x),
        _ => unreachable!(),
    }
}

#[test]
fn all_eight_ways_to_hold_a_camera_come_out_right() {
    // Once smaller than the first step, and once so large that it's made smaller on the way.
    for size in [(96, 64), (400, 240)] {
        let photo = corners(size.0, size.1);
        for orientation in 1..=8 {
            let sideways = orientation >= 5;
            let (width, height) = if sideways { (size.1, size.0) } else { size };
            let file = RgbImage::from_fn(width, height, |x, y| {
                let (x, y) = place(orientation, (x, y), size);
                *photo.get_pixel(x, y)
            });
            let file = DynamicImage::ImageRgb8(file);
            let extras = || Extras {
                exif: Some(exif(orientation, "Camera")),
                profile: None,
            };
            for file in [jpeg(&file, extras()), png(&file, extras()), webp(&file, extras())] {
                let made = made(&file);
                assert_eq!((made.width, made.height), size, "way {orientation}");
                for copy in &made.copies {
                    let pixels = crate::support::pixels(copy);
                    assert_eq!(pixels.dimensions(), (copy.width, copy.height));
                    assert_corners(&pixels);
                }
                assert_eq!(largest(&made).dimensions(), size);
            }
        }
    }
}

#[test]
fn a_way_that_does_not_exist_changes_nothing() {
    let photo = DynamicImage::ImageRgb8(corners(96, 64));
    for orientation in [0, 9, 65_535] {
        let extras = Extras {
            exif: Some(exif(orientation, "Camera")),
            profile: None,
        };
        assert_corners(&largest(&made(&jpeg(&photo, extras))));
    }
}
