//! What a file says besides its picture never gets to visitors.

use componentor_pictures::{Hidden, Limits};
use image::DynamicImage;
use moxcms::ColorProfile;

use crate::support::{Extras, corners, exif, jpeg, made, parts, png, webp};

const SECRET: &str = "the camera of Ann";

fn contains(file: &[u8], text: &[u8]) -> bool {
    file.windows(text.len()).any(|part| part == text)
}

#[test]
fn no_copy_says_where_or_by_whom_a_photo_was_taken() {
    let photo = DynamicImage::ImageRgb8(corners(700, 400));
    let extras = || Extras {
        exif: Some(exif(1, SECRET)),
        profile: Some(ColorProfile::new_display_p3().encode().unwrap()),
    };
    // The place, as the photo has it.
    let place: Vec<u8> = [59_u32, 1, 54, 1, 50, 1]
        .iter()
        .flat_map(|number| number.to_le_bytes())
        .collect();
    for file in [jpeg(&photo, extras()), png(&photo, extras()), webp(&photo, extras())] {
        assert!(contains(&file, SECRET.as_bytes()), "the test's own photo has it");
        assert!(contains(&file, &place));
        let made = made(&file);
        assert_eq!(made.copies.len(), 3);
        assert_eq!(made.hidden, [Hidden::Place, Hidden::Camera]);
        for copy in made.copies {
            assert!(!contains(&copy.bytes, SECRET.as_bytes()));
            assert!(!contains(&copy.bytes, &place));
            // Nothing but pixels: a place for hidden data would be a part of its own.
            for (kind, _) in parts(&copy.bytes) {
                assert!(matches!(kind.as_str(), "VP8 " | "VP8L" | "VP8X" | "ALPH"), "{kind}");
            }
        }
    }
}

#[test]
fn a_file_without_hidden_data_says_so() {
    let photo = DynamicImage::ImageRgb8(corners(64, 48));
    for file in [jpeg(&photo, Extras::default()), png(&photo, Extras::default())] {
        assert_eq!(made(&file).hidden, []);
    }
}

#[test]
fn texts_and_whatever_stands_after_the_picture_are_gone() {
    let photo = DynamicImage::ImageRgb8(corners(64, 48));
    let page = b"<html><script>alert(1)</script></html>";
    for mut file in [
        jpeg(&photo, Extras::default()),
        png(&photo, Extras::default()),
        webp(&photo, Extras::default()),
    ] {
        file.extend(page);
        for copy in made(&file).copies {
            assert!(!contains(&copy.bytes, b"<script"));
        }
    }
}

#[test]
fn a_file_that_is_a_picture_and_a_page_becomes_only_a_picture() {
    // The size of a GIF file's screen can be read as the beginning of a comment, and its own comment can hold a script.
    let mut encoder_file = Vec::new();
    let mut encoder = gif::Encoder::new(&mut encoder_file, 47, 42, &[1, 2, 3, 4, 5, 6]).unwrap();
    let comment = [&b"*/=1;alert(1)/*<script>alert(1)</script>"[..]];
    encoder
        .write_raw_extension(gif::AnyExtension(gif::Extension::Comment as u8), &comment)
        .unwrap();
    encoder
        .write_frame(&gif::Frame {
            width: 47,
            height: 42,
            buffer: vec![0; 47 * 42].into(),
            ..gif::Frame::default()
        })
        .unwrap();
    drop(encoder);
    assert!(contains(&encoder_file, b"<script>"));
    for copy in made(&encoder_file).copies {
        assert!(copy.bytes.starts_with(b"RIFF"));
        assert!(!contains(&copy.bytes, b"script"));
    }

    // The other way around: a page that has a picture later in the file.
    let photo = jpeg(&DynamicImage::ImageRgb8(corners(64, 48)), Extras::default());
    let page = [&b"<!doctype html><!--"[..], &photo].concat();
    let refused = componentor_pictures::make(&page, &Limits::default()).unwrap_err();
    assert_eq!(refused, componentor_pictures::Refused::NotAPicture);
}
