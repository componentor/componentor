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

/// A video as small as one can be: it says where it was made, and what is in it is `inside`.
pub fn video(codec: &str, inside: &[u8]) -> Vec<u8> {
    let of = |name: &str, inside: &[u8]| {
        let size = u32::try_from(inside.len() + 8).unwrap();
        [&size.to_be_bytes(), name.as_bytes(), inside].concat()
    };
    let numbers = |all: &[u32]| all.iter().flat_map(|number| number.to_be_bytes()).collect::<Vec<_>>();
    let mut entry = vec![0; 78];
    entry[24..28].copy_from_slice(&[2, 128, 1, 104]);
    let entries = [numbers(&[0, 1]), of(codec, &entry)].concat();
    let handler = [&numbers(&[0, 0])[..], b"vide", &[0; 12]].concat();
    let table = of("minf", &of("stbl", &of("stsd", &entries)));
    let track = of("trak", &of("mdia", &[of("hdlr", &handler), table].concat()));
    let header = of("mvhd", &numbers(&[0, 0, 0, 1000, 9000, 0]));
    let place = of("udta", b"+59.9139+010.7522/");
    [
        of("ftyp", b"isom\0\0\0\0"),
        of("moov", &[header, track, place].concat()),
        of("mdat", inside),
    ]
    .concat()
}
