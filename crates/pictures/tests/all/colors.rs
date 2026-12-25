//! Colors that all screens understand.

use componentor_pictures::{Format, Refused};
use image::{DynamicImage, GrayAlphaImage, GrayImage, Luma, LumaA, Rgb, Rgb32FImage, RgbImage, Rgba, RgbaImage};
use moxcms::ColorProfile;

use crate::support::{Extras, assert_near, jpeg, largest, made, png, refused};

fn with(profile: &ColorProfile) -> Extras {
    Extras {
        exif: None,
        profile: Some(profile.encode().unwrap()),
    }
}

#[test]
fn wide_colors_look_the_same_in_the_usual_ones() {
    // The same colors in both, by the definitions of Display P3 and Adobe RGB.
    for (profile, wide, usual) in [
        (ColorProfile::new_display_p3(), [234, 51, 35], [255, 0, 0]),
        (ColorProfile::new_display_p3(), [128, 128, 128], [128, 128, 128]),
        (ColorProfile::new_adobe_rgb(), [144, 255, 60], [0, 255, 0]),
        (ColorProfile::new_srgb(), [90, 120, 200], [90, 120, 200]),
    ] {
        let picture = DynamicImage::ImageRgb8(RgbImage::from_pixel(40, 40, Rgb(wide)));
        let copy = largest(&made(&png(&picture, with(&profile))));
        assert_near(&copy.get_pixel(20, 20).0, &[usual[0], usual[1], usual[2], 255], 4);
        let copy = largest(&made(&jpeg(&picture, with(&profile))));
        assert_near(&copy.get_pixel(20, 20).0, &[usual[0], usual[1], usual[2], 255], 8);
    }
}

#[test]
fn gray_pictures_and_their_profiles_work() {
    let gray = DynamicImage::ImageLuma8(GrayImage::from_pixel(40, 40, Luma([55])));
    let plain = largest(&made(&png(&gray, Extras::default())));
    assert_near(&plain.get_pixel(20, 20).0, &[55, 55, 55, 255], 2);
    // In a profile where the numbers are the amount of light, 55 is much lighter: 22 % of the light looks half gray.
    let light = ColorProfile::new_gray_with_gamma(1.0);
    let copy = largest(&made(&png(&gray, with(&light))));
    assert_near(&copy.get_pixel(20, 20).0, &[128, 128, 128, 255], 3);
    // Half solid, and a profile for red, green and blue.
    let clear = DynamicImage::ImageLumaA8(GrayAlphaImage::from_pixel(40, 40, LumaA([100, 128])));
    let copy = largest(&made(&png(&clear, with(&ColorProfile::new_display_p3()))));
    assert_near(&copy.get_pixel(20, 20).0, &[100, 100, 100, 128], 3);
}

#[test]
fn a_profile_that_is_broken_or_for_other_colors_is_left_out() {
    let picture = DynamicImage::ImageRgb8(RgbImage::from_pixel(40, 40, Rgb([90, 120, 200])));
    let gray = ColorProfile::new_gray_with_gamma(1.0).encode().unwrap();
    for profile in [gray, b"not a profile".to_vec()] {
        let extras = Extras {
            exif: None,
            profile: Some(profile),
        };
        let copy = largest(&made(&png(&picture, extras)));
        assert_near(&copy.get_pixel(20, 20).0, &[90, 120, 200, 255], 4);
    }
}

#[test]
fn sixteen_bits_and_transparency_work() {
    let fine = Rgb32FImage::from_pixel(700, 40, Rgb([0.25, 0.5, 0.75]));
    let fine = DynamicImage::ImageRgb16(DynamicImage::ImageRgb32F(fine).into_rgb16());
    for copy in made(&png(&fine, Extras::default())).copies {
        assert_near(
            &crate::support::pixels(&copy).get_pixel(20, 9).0,
            &[64, 128, 191, 255],
            4,
        );
    }
    // The color of what can't be seen must not leak into what can.
    let edge = RgbaImage::from_fn(700, 40, |x, _| {
        if x < 350 {
            Rgba([255, 0, 0, 0])
        } else {
            Rgba([0, 0, 255, 255])
        }
    });
    for copy in made(&png(&DynamicImage::ImageRgba8(edge), Extras::default())).copies {
        let pixels = crate::support::pixels(&copy);
        assert_eq!(pixels.get_pixel(10, 9).0[3], 0);
        for pixel in pixels.pixels().filter(|pixel| pixel.0[3] > 200) {
            assert_near(&pixel.0[..3], &[0, 0, 255], 40);
        }
    }
}

#[test]
fn colors_for_printing_are_refused_and_named() {
    let picture = DynamicImage::ImageRgb8(RgbImage::from_pixel(16, 16, Rgb([1, 2, 3])));
    let mut file = jpeg(&picture, Extras::default());
    let size = file.windows(2).position(|two| two == [0xff, 0xc0]).unwrap();
    // Four inks instead of three colors, in the frame and in its scan.
    let mut inks = file.clone();
    let scan = inks.windows(2).position(|two| two == [0xff, 0xda]).unwrap();
    inks.splice(scan + 11..scan + 11, [4, 0x11]);
    inks[scan + 3] += 2;
    inks[scan + 4] = 4;
    inks.splice(size + 19..size + 19, [4, 0x11, 1]);
    inks[size + 3] += 3;
    inks[size + 9] = 4;
    assert_eq!(refused(&inks), Refused::PrintColors);
    // Twelve bits for each color, which few programs can write.
    file[size + 4] = 12;
    assert!(matches!(
        refused(&file),
        Refused::Unusual(Format::Jpeg) | Refused::Damaged(Format::Jpeg)
    ));
}
