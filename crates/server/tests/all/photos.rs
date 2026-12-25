//! Pictures for the tests: made on the spot, and each one different.

use std::io::Cursor;

use image::{DynamicImage, Frame, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};

/// A photo of `width` × `height`. `color` says which.
pub fn photo(width: u32, height: u32, color: u8) -> Vec<u8> {
    let picture = RgbImage::from_fn(width, height, |x, y| {
        let part = |number: u32| u8::try_from(number % 256).unwrap();
        Rgb([color, part(x), part(y)])
    });
    let mut file = Cursor::new(Vec::new());
    DynamicImage::from(picture)
        .write_to(&mut file, ImageFormat::Png)
        .unwrap();
    file.into_inner()
}

/// A film of three pictures.
pub fn film(color: u8) -> Vec<u8> {
    let mut file = Vec::new();
    let mut encoder = image::codecs::gif::GifEncoder::new(&mut file);
    for number in 0..3 {
        let picture = RgbaImage::from_pixel(64, 48, Rgba([color, number * 80, 0, 255]));
        encoder.encode_frame(Frame::new(picture)).unwrap();
    }
    drop(encoder);
    file
}

pub fn drawing(inside: &str) -> Vec<u8> {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="30">{inside}<rect width="5" height="5"/></svg>"#
    )
    .into_bytes()
}
