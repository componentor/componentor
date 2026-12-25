//! Files that the tests make themselves. None of them is somebody's photo.

use std::io::Cursor;

use componentor_pictures::{CopyKind, Limits, Made, PictureCopy, Refused, make};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::codecs::webp::WebPEncoder;
use image::{DynamicImage, ImageEncoder, Rgb, RgbImage, RgbaImage};

pub fn made(file: &[u8]) -> Made {
    make(file, &Limits::default()).unwrap()
}

pub fn refused(file: &[u8]) -> Refused {
    make(file, &Limits::default()).unwrap_err()
}

/// The pixels of a copy, read by another decoder than the library that wrote it.
pub fn pixels(copy: &PictureCopy) -> RgbaImage {
    image::load_from_memory_with_format(&copy.bytes, image::ImageFormat::WebP)
        .unwrap()
        .into_rgba8()
}

pub fn largest(made: &Made) -> RgbaImage {
    let copy = made.copies.last().unwrap();
    assert_eq!(copy.kind, CopyKind::Still);
    pixels(copy)
}

/// Whether two colors look the same. Smaller files don't keep each pixel exactly.
#[track_caller]
pub fn assert_near(seen: &[u8], expected: &[u8], by: u8) {
    let near = seen.iter().zip(expected).all(|(a, b)| a.abs_diff(*b) <= by);
    assert!(near, "{seen:?} is not {expected:?}");
}

pub const RED: Rgb<u8> = Rgb([200, 30, 30]);
pub const GREEN: Rgb<u8> = Rgb([30, 160, 50]);
pub const BLUE: Rgb<u8> = Rgb([40, 60, 200]);
pub const WHITE: Rgb<u8> = Rgb([240, 240, 240]);

/// A color in each corner, so it's seen which way it's turned.
pub fn corners(width: u32, height: u32) -> RgbImage {
    RgbImage::from_fn(width, height, |x, y| match (x < width / 2, y < height / 2) {
        (true, true) => RED,
        (false, true) => GREEN,
        (true, false) => BLUE,
        (false, false) => WHITE,
    })
}

#[track_caller]
pub fn assert_corners(picture: &RgbaImage) {
    let (width, height) = picture.dimensions();
    for (x, y, color) in [(1, 1, RED), (3, 1, GREEN), (1, 3, BLUE), (3, 3, WHITE)] {
        let seen = picture.get_pixel(width * x / 4, height * y / 4);
        assert_near(&seen.0[..3], &color.0, 12);
    }
}

/// What a file can have besides its pixels.
#[derive(Default)]
pub struct Extras {
    pub exif: Option<Vec<u8>>,
    pub profile: Option<Vec<u8>>,
}

pub fn jpeg(picture: &DynamicImage, extras: Extras) -> Vec<u8> {
    let mut file = Vec::new();
    write(JpegEncoder::new_with_quality(&mut file, 95), picture, extras);
    file
}

pub fn png(picture: &DynamicImage, extras: Extras) -> Vec<u8> {
    let mut file = Vec::new();
    write(PngEncoder::new(&mut file), picture, extras);
    file
}

pub fn webp(picture: &DynamicImage, extras: Extras) -> Vec<u8> {
    let mut file = Vec::new();
    write(WebPEncoder::new_lossless(&mut file), picture, extras);
    file
}

fn write(mut encoder: impl ImageEncoder, picture: &DynamicImage, extras: Extras) {
    if let Some(exif) = extras.exif {
        encoder.set_exif_metadata(exif).unwrap();
    }
    if let Some(profile) = extras.profile {
        encoder.set_icc_profile(profile).unwrap();
    }
    picture.write_with_encoder(encoder).unwrap();
}

/// What a camera writes in a photo: which way it was held, its name, and where it was.
pub fn exif(orientation: u16, camera: &str) -> Vec<u8> {
    let mut exif = b"II*\0\x08\0\0\0".to_vec();
    let entry = |tag: u16, kind: u16, count: u32, value: u32| {
        [
            &tag.to_le_bytes()[..],
            &kind.to_le_bytes(),
            &count.to_le_bytes(),
            &value.to_le_bytes(),
        ]
        .concat()
    };
    let camera = [camera.as_bytes(), b"\0"].concat();
    let length = u32::try_from(camera.len()).unwrap();
    // Three entries of 12 bytes, with their number before them and the place of the next list after them.
    let after = 8 + 2 + 3 * 12 + 4;
    exif.extend(3_u16.to_le_bytes());
    exif.extend(entry(0x0110, 2, length, after));
    exif.extend(entry(0x0112, 3, 1, orientation.into()));
    exif.extend(entry(0x8825, 4, 1, after + length));
    exif.extend(0_u32.to_le_bytes());
    exif.extend(&camera);
    // 59 degrees, 54 minutes and 50 seconds to the north.
    exif.extend(2_u16.to_le_bytes());
    exif.extend(entry(1, 2, 2, u32::from(b'N')));
    exif.extend(entry(2, 5, 3, after + length + 2 + 2 * 12 + 4));
    exif.extend(0_u32.to_le_bytes());
    for number in [59_u32, 1, 54, 1, 50, 1] {
        exif.extend(number.to_le_bytes());
    }
    exif
}

/// A picture of a moving one.
pub struct Frame {
    /// Left, top, width and height.
    pub place: [u16; 4],
    /// None is transparent.
    pub color: Option<Rgb<u8>>,
    /// In hundredths of a second.
    pub delay: u16,
    pub after: gif::DisposalMethod,
}

pub fn gif(size: (u16, u16), repeat: Option<gif::Repeat>, frames: &[Frame]) -> Vec<u8> {
    let mut file = Vec::new();
    let mut encoder = gif::Encoder::new(&mut file, size.0, size.1, &[]).unwrap();
    if let Some(repeat) = repeat {
        encoder.set_repeat(repeat).unwrap();
    }
    for frame in frames {
        let [left, top, width, height] = frame.place;
        let color = frame.color.unwrap_or(Rgb([0, 0, 0])).0;
        encoder
            .write_frame(&gif::Frame {
                delay: frame.delay,
                dispose: frame.after,
                transparent: frame.color.is_none().then_some(0),
                left,
                top,
                width,
                height,
                palette: Some([color, [0, 0, 0]].concat()),
                buffer: vec![0; usize::from(width) * usize::from(height)].into(),
                ..gif::Frame::default()
            })
            .unwrap();
    }
    drop(encoder);
    file
}

/// One of each kind that has pixels, all with the same picture.
pub fn one_of_each(picture: &DynamicImage) -> [(&'static str, Vec<u8>); 4] {
    let mut gif = Cursor::new(Vec::new());
    picture.write_to(&mut gif, image::ImageFormat::Gif).unwrap();
    [
        ("jpeg", jpeg(picture, Extras::default())),
        ("png", png(picture, Extras::default())),
        ("webp", webp(picture, Extras::default())),
        ("gif", gif.into_inner()),
    ]
}

/// The kinds of the parts of a WebP file, also those inside each picture of a moving one.
pub fn parts(file: &[u8]) -> Vec<(String, Vec<u8>)> {
    fn read(mut rest: &[u8], parts: &mut Vec<(String, Vec<u8>)>) {
        while rest.len() >= 8 {
            let kind = String::from_utf8(rest[..4].to_vec()).unwrap();
            let length = u32::from_le_bytes(rest[4..8].try_into().unwrap()) as usize;
            let part = &rest[8..8 + length];
            if kind == "ANMF" {
                parts.push((kind, part[..16].to_vec()));
                read(&part[16..], parts);
            } else {
                parts.push((kind, part.to_vec()));
            }
            rest = &rest[8 + length + length % 2..];
        }
    }
    let mut parts = Vec::new();
    read(&file[12..], &mut parts);
    parts
}
