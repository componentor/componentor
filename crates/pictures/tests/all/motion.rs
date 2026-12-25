//! Moving pictures: each picture at its time, in its order, with what is transparent.

use std::io::Cursor;

use componentor_pictures::{CopyKind, Format, Made, Refused};
use gif::{DisposalMethod, Repeat};
use image::codecs::webp::WebPDecoder;
use image::{AnimationDecoder, Rgb, RgbaImage};

use crate::support::{BLUE, Frame, GREEN, RED, WHITE, assert_near, gif, made, parts, pixels, refused};

/// Each picture of the largest moving copy, and for how long it's shown.
fn film(made: &Made) -> Vec<(RgbaImage, u32)> {
    let copy = made.copies.last().unwrap();
    assert_eq!(copy.kind, CopyKind::Moving);
    let decoder = WebPDecoder::new(Cursor::new(&copy.bytes)).unwrap();
    let frames = decoder.into_frames().collect_frames().unwrap();
    let read = |frame: image::Frame| {
        let (over, under) = frame.delay().numer_denom_ms();
        (frame.into_buffer(), over / under)
    };
    frames.into_iter().map(read).collect()
}

fn plays(made: &Made) -> u16 {
    let copy = &made.copies.last().unwrap().bytes;
    let (_, part) = parts(copy).into_iter().find(|(kind, _)| kind == "ANIM").unwrap();
    u16::from_le_bytes([part[4], part[5]])
}

fn frame(place: [u16; 4], color: Option<Rgb<u8>>, delay: u16, after: DisposalMethod) -> Frame {
    Frame {
        place,
        color,
        delay,
        after,
    }
}

const WHOLE: [u16; 4] = [0, 0, 80, 60];
const LEFT: [u16; 4] = [0, 0, 40, 60];
const RIGHT: [u16; 4] = [40, 0, 40, 60];

#[test]
fn every_picture_comes_at_its_time_and_shows_what_it_should() {
    let file = gif(
        (80, 60),
        Some(Repeat::Infinite),
        &[
            frame(WHOLE, Some(RED), 5, DisposalMethod::Keep),
            // The left half, over what was there.
            frame(LEFT, Some(GREEN), 20, DisposalMethod::Previous),
            // The green is gone again. This one leaves a hole when it's over.
            frame(RIGHT, Some(BLUE), 0, DisposalMethod::Background),
            frame([0, 0, 1, 1], Some(RED), 1, DisposalMethod::Keep),
            frame(RIGHT, Some(WHITE), 300, DisposalMethod::Keep),
            // Nothing new, but it takes its time.
            frame(WHOLE, None, 7, DisposalMethod::Keep),
        ],
    );
    let made = made(&file);
    assert_eq!((made.format, made.width, made.height), (Format::Gif, 80, 60));
    assert_eq!(plays(&made), 0, "for ever");
    let film = film(&made);
    let delays: Vec<_> = film.iter().map(|(_, delay)| *delay).collect();
    // No time at all, or a hundredth of a second, is what browsers show as a tenth. Two pictures that are the same
    // become one that is shown for as long as both.
    assert_eq!(delays, [50, 200, 100, 100, 3_070]);
    let solid = |color: Rgb<u8>| [color.0[0], color.0[1], color.0[2], 255];
    let clear = [0; 4];
    for (at, left, right) in [
        (0, solid(RED), solid(RED)),
        (1, solid(GREEN), solid(RED)),
        (2, solid(RED), solid(BLUE)),
        (3, solid(RED), clear),
        (4, solid(RED), solid(WHITE)),
    ] {
        for (x, color) in [(20, left), (60, right)] {
            let seen = film[at].0.get_pixel(x, 30).0;
            if color == clear {
                assert_eq!(seen[3], 0, "picture {at}");
            } else {
                assert_near(&seen, &color, 14);
            }
        }
    }
}

#[test]
fn it_plays_as_often_as_it_did() {
    let frames = [
        frame(WHOLE, Some(RED), 10, DisposalMethod::Keep),
        frame(WHOLE, Some(BLUE), 10, DisposalMethod::Keep),
    ];
    // A GIF file without a number plays once, and one with a number that many times more.
    for (repeat, times) in [
        (None, 1),
        (Some(Repeat::Infinite), 0),
        (Some(Repeat::Finite(1)), 2),
        (Some(Repeat::Finite(65_535)), 65_535),
    ] {
        assert_eq!(plays(&made(&gif((80, 60), repeat, &frames))), times, "{repeat:?}");
    }
}

#[test]
fn the_first_picture_is_there_to_stand_still() {
    let frames = [
        frame([0, 0, 700, 300], Some(GREEN), 10, DisposalMethod::Keep),
        frame([0, 0, 700, 300], Some(BLUE), 10, DisposalMethod::Keep),
    ];
    let made = made(&gif((700, 300), None, &frames));
    let copies: Vec<_> = made.copies.iter().map(|copy| (copy.kind, copy.name())).collect();
    let moving = |name: &str| (CopyKind::Moving, name.to_owned());
    assert_eq!(
        copies,
        [
            (CopyKind::FirstFrame, "still.webp".into()),
            moving("320.webp"),
            moving("640.webp"),
            moving("700.webp"),
        ]
    );
    let still = pixels(&made.copies[0]);
    assert_eq!(still.dimensions(), (700, 300));
    assert_near(&still.get_pixel(300, 100).0, &[30, 160, 50, 255], 4);
}

#[test]
fn a_gif_with_one_picture_is_a_still_one() {
    let made = made(&gif(
        (80, 60),
        Some(Repeat::Infinite),
        &[frame(WHOLE, Some(RED), 10, DisposalMethod::Keep)],
    ));
    assert_eq!(made.copies.len(), 1);
    assert_eq!(made.copies[0].kind, CopyKind::Still);
}

/// WebP and PNG files can move too, and nobody should find out by losing it.
#[test]
fn other_kinds_that_move_keep_moving() {
    let frames = [
        frame(WHOLE, Some(RED), 10, DisposalMethod::Keep),
        frame(RIGHT, Some(BLUE), 25, DisposalMethod::Keep),
    ];
    let webp = made(&gif((80, 60), Some(Repeat::Finite(2)), &frames))
        .copies
        .pop()
        .unwrap()
        .bytes;
    let png = moving_png();
    for (file, format, times) in [(webp, Format::WebP, 3), (png, Format::Png, 3)] {
        let made = made(&file);
        assert_eq!(made.format, format);
        assert_eq!(plays(&made), times);
        let film = film(&made);
        let delays: Vec<_> = film.iter().map(|(_, delay)| *delay).collect();
        assert_eq!(delays, [100, 250], "{format:?}");
        assert_near(&film[0].0.get_pixel(60, 30).0, &[200, 30, 30, 255], 20);
        assert_near(&film[1].0.get_pixel(60, 30).0, &[40, 60, 200, 255], 20);
        assert_near(&film[1].0.get_pixel(20, 30).0, &[200, 30, 30, 255], 20);
    }
}

#[test]
fn a_moving_picture_that_lacks_some_of_its_pictures_is_refused() {
    let mut file = moving_png();
    // It says that there are three, and it has two.
    let at = file.windows(4).position(|four| four == b"acTL").unwrap();
    file[at + 7] = 3;
    assert!(matches!(
        refused(&file),
        Refused::Damaged(Format::Png) | Refused::CutOff(Format::Png)
    ));
}

fn moving_png() -> Vec<u8> {
    let part = |kind: &[u8; 4], content: &[u8]| {
        let length = u32::try_from(content.len()).unwrap().to_be_bytes();
        let body = [&kind[..], content].concat();
        [&length[..], &body, &checksum(&body).to_be_bytes()].concat()
    };
    // The same picture as in the GIF file, taken from still PNG files.
    let pixels = |color: Rgb<u8>, width: u32| {
        let picture = image::RgbImage::from_pixel(width, 60, color);
        let file = crate::support::png(&picture.into(), crate::support::Extras::default());
        let at = file.windows(4).position(|four| four == b"IDAT").unwrap();
        let length = u32::from_be_bytes(file[at - 4..at].try_into().unwrap()) as usize;
        file[at + 4..at + 4 + length].to_vec()
    };
    let numbers = |numbers: &[u32]| {
        numbers
            .iter()
            .flat_map(|number| number.to_be_bytes())
            .collect::<Vec<_>>()
    };
    let control = |turn: u32, width: u32, left: u32, delay: u16| {
        let mut content = numbers(&[turn, width, 60, left, 0]);
        content.extend(delay.to_be_bytes());
        content.extend([0, 100, 0, 0]);
        content
    };
    [
        b"\x89PNG\r\n\x1a\n".to_vec(),
        part(b"IHDR", &[numbers(&[80, 60]), vec![8, 2, 0, 0, 0]].concat()),
        part(b"acTL", &numbers(&[2, 3])),
        part(b"fcTL", &control(0, 80, 0, 10)),
        part(b"IDAT", &pixels(RED, 80)),
        part(b"fcTL", &control(1, 40, 40, 25)),
        part(b"fdAT", &[numbers(&[2]), pixels(BLUE, 40)].concat()),
        part(b"IEND", &[]),
    ]
    .concat()
}

/// The checksum of PNG files (CRC-32).
fn checksum(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |sum, byte| {
        (0..8).fold(sum ^ u32::from(*byte), |sum, _| {
            if sum & 1 == 1 { sum >> 1 ^ 0xedb8_8320 } else { sum >> 1 }
        })
    })
}
