//! Every kind of file takes as much memory as `look` says, and never more than the budget. If a new version of a
//! reader takes more, this fails, and not somebody's server.

use std::io::Write as _;
use std::time::Duration;

use image::{DynamicImage, ImageFormat, RgbImage, RgbaImage};

use crate::budget::{LEAST, Room};
use crate::clock::Clock;
use crate::format::Format;
use crate::look::{Look, look};
use crate::memory::most;
use crate::parts::{self, Shown};
use crate::raster;
use crate::refused::Refused;
use crate::rows::Rows;
use crate::webp::{Quality, write};
use crate::{Limits, make};

/// Large enough that whatever doesn't grow with the picture is little.
const SIZE: (u32, u32) = (2_800, 2_100);
/// For tables, a few rows, and what a reader needs whatever the size is.
const SMALL_THINGS: u64 = 6_000_000;

/// What there is on the smallest server, without a disk.
const IN_MEMORY: Room = Room {
    memory: LEAST,
    folder: None,
};

fn clock() -> Clock {
    Clock::new(Duration::MAX)
}

fn clear() -> RgbaImage {
    RgbaImage::from_fn(SIZE.0, SIZE.1, |x, y| {
        image::Rgba([(x / 9) as u8, (y / 7) as u8, (x ^ y) as u8, (x / 3 + y) as u8])
    })
}

fn solid() -> RgbImage {
    DynamicImage::ImageRgba8(clear()).into_rgb8()
}

fn saved(picture: &DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut bytes, format).unwrap();
    bytes.into_inner()
}

/// A gray JPEG file of any size, all of it in one scan that only says that nothing changes. `sampling` is that of the
/// three colors. With `progressive`, it's of the kind that comes in several scans.
fn jpeg((width, height): (u32, u32), sampling: [u8; 3], progressive: bool) -> Vec<u8> {
    let mut file = vec![0xff, 0xd8];
    let mut part = |kind: u8, bytes: &[u8]| {
        file.extend([0xff, kind]);
        file.extend(u16::try_from(bytes.len() + 2).unwrap().to_be_bytes());
        file.extend(bytes);
    };
    part(0xdb, &[&[0][..], &[1; 64]].concat());
    let size = [height, width].map(|side| u16::try_from(side).unwrap().to_be_bytes());
    let colors = (1..).zip(sampling).flat_map(|(number, sampling)| [number, sampling, 0]);
    let frame: Vec<u8> = [8].into_iter().chain(size.concat()).chain([3]).chain(colors).collect();
    part(if progressive { 0xc2 } else { 0xc0 }, &frame);
    // One code of one bit in each table: no change, and the end of a block.
    for table in [0x00, 0x10] {
        part(0xc4, &[&[table, 1][..], &[0; 15], &[0]].concat());
    }
    let end = if progressive { 0 } else { 63 };
    part(0xda, &[3, 1, 0, 2, 0, 3, 0, 0, end, 0]);
    let across = u32::from(sampling[0] >> 4) * 8;
    let down = u32::from(sampling[0] & 15) * 8;
    let blocks: u32 = sampling
        .iter()
        .map(|sampling| u32::from((sampling >> 4) * (sampling & 15)))
        .sum();
    let bits = width.div_ceil(across) * height.div_ceil(down) * blocks * if progressive { 1 } else { 2 };
    file.extend(vec![0; bits.div_ceil(8) as usize]);
    file.extend([0xff, 0xd9]);
    file
}

/// A PNG file whose first rows are spread over the whole picture, with 16 bits for each of four colors.
fn spread_png((width, height): (u32, u32)) -> Vec<u8> {
    let mut rows = Vec::new();
    for (left, top, across, down) in [
        (0, 0, 8, 8),
        (4, 0, 8, 8),
        (0, 4, 4, 8),
        (2, 0, 4, 4),
        (0, 2, 2, 4),
        (1, 0, 2, 2),
        (0, 1, 1, 2),
    ] {
        let row = (width - left).div_ceil(across) as usize * 8;
        for _ in 0..(height - top).div_ceil(down) {
            rows.push(0);
            rows.extend(std::iter::repeat_n(7, row));
        }
    }
    let mut data = vec![0x78, 0x01];
    let mut parts = rows.chunks(65_535).peekable();
    while let Some(part) = parts.next() {
        data.push(u8::from(parts.peek().is_none()));
        let length = u16::try_from(part.len()).unwrap();
        data.extend(length.to_le_bytes());
        data.extend((!length).to_le_bytes());
        data.extend(part);
    }
    let (a, b) = rows.iter().fold((1_u32, 0), |(a, b), byte| {
        let a = (a + u32::from(*byte)) % 65_521;
        (a, (b + a) % 65_521)
    });
    data.extend((b << 16 | a).to_be_bytes());
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut part = |kind: &[u8; 4], bytes: &[u8]| {
        file.extend(u32::try_from(bytes.len()).unwrap().to_be_bytes());
        let from = file.len();
        file.extend(kind);
        file.extend(bytes);
        let mut check = u32::MAX;
        for byte in &file[from..] {
            check ^= u32::from(*byte);
            for _ in 0..8 {
                check = check >> 1 ^ if check & 1 == 1 { 0xedb8_8320 } else { 0 };
            }
        }
        file.extend((!check).to_be_bytes());
    };
    let size = [width, height].map(u32::to_be_bytes).concat();
    part(b"IHDR", &[&size[..], &[16, 6, 0, 0, 1]].concat());
    part(b"IDAT", &data);
    part(b"IEND", &[]);
    file
}

fn gif(frames: u16) -> Vec<u8> {
    let (width, height) = (u16::try_from(SIZE.0).unwrap(), u16::try_from(SIZE.1).unwrap());
    let mut file = Vec::new();
    let mut encoder = gif::Encoder::new(&mut file, width, height, &[0, 0, 0, 255, 255, 255]).unwrap();
    for _ in 0..frames {
        // Not as wide as the picture, which makes the reader put it together.
        let frame = gif::Frame {
            width: width - 1,
            height,
            buffer: vec![1; usize::from(width - 1) * usize::from(height)].into(),
            ..gif::Frame::default()
        };
        encoder.write_frame(&frame).unwrap();
    }
    drop(encoder);
    file
}

fn moving_png(leaves: png::DisposeOp) -> Vec<u8> {
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, SIZE.0, SIZE.1);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_animated(3, 0).unwrap();
    encoder.set_dispose_op(leaves).unwrap();
    let mut writer = encoder.write_header().unwrap();
    for _ in 0..3 {
        writer.write_image_data(clear().as_raw()).unwrap();
    }
    writer.finish().unwrap();
    file
}

/// Every picture in it is a whole one, which takes the most to read.
fn moving_webp(quality: Quality) -> Vec<u8> {
    let picture = write(&DynamicImage::ImageRgba8(clear()), quality, clock()).unwrap();
    let mut film = Vec::new();
    for _ in 0..3 {
        let shown = Shown {
            left: 0,
            top: 0,
            width: SIZE.0,
            height: SIZE.1,
            time: 100,
            over: false,
        };
        parts::add_picture(&mut film, shown, &picture).unwrap();
    }
    parts::moving_file(SIZE, true, 0, &film).unwrap()
}

fn looked(file: &[u8]) -> (Format, Look) {
    let format = Format::of(file).unwrap();
    (format, look(file, format, clock()).unwrap())
}

#[test]
fn a_reader_takes_no_more_than_the_file_said() {
    let (clear, solid) = (DynamicImage::ImageRgba8(clear()), DynamicImage::ImageRgb8(solid()));
    let written = |picture: &DynamicImage, quality| write(picture, quality, clock()).unwrap();
    let files = [
        ("jpeg", saved(&solid, ImageFormat::Jpeg)),
        ("jpeg in rows", jpeg(SIZE, [0x22, 0x11, 0x11], false)),
        ("jpeg in scans", jpeg(SIZE, [0x22, 0x11, 0x11], true)),
        ("jpeg in scans with all colors", jpeg(SIZE, [0x11, 0x11, 0x11], true)),
        ("png", saved(&solid, ImageFormat::Png)),
        ("clear png", saved(&clear, ImageFormat::Png)),
        (
            "deep png",
            saved(&DynamicImage::ImageRgba16(clear.to_rgba16()), ImageFormat::Png),
        ),
        ("spread png", spread_png(SIZE)),
        ("webp", written(&solid, Quality::Good(80.0, 0))),
        ("clear webp", written(&clear, Quality::Good(80.0, 0))),
        ("exact webp", written(&solid, Quality::Exact(0.0, 0))),
        ("clear exact webp", written(&clear, Quality::Exact(0.0, 0))),
        ("gif", gif(1)),
    ];
    for (name, file) in files {
        let (format, look) = looked(&file);
        let ((), taken) = most(|| {
            let mut rows = Rows::open(&file, format, &look, clock()).unwrap();
            let mut row = vec![0; look.width as usize * rows.channels()];
            for _ in 0..look.height {
                rows.read(&mut row).unwrap();
            }
        });
        let said = look.held + file.len() as u64 + SMALL_THINGS;
        assert!(taken <= said, "{name} took {taken}, and it said {}", look.held);
    }
}

#[test]
fn a_photo_that_is_read_smaller_takes_no_more_than_that() {
    let file = jpeg(SIZE, [0x22, 0x11, 0x11], true);
    let (format, mut look) = looked(&file);
    for eighths in 1..=8 {
        look.read_at(eighths);
        let (rows, taken) = most(|| Rows::open(&file, format, &look, clock()).unwrap());
        assert_eq!((rows.width, rows.height), look.read_size());
        let said = look.held + SMALL_THINGS;
        assert!(
            taken <= said,
            "{eighths} eighths took {taken}, and it said {}",
            look.held
        );
    }
}

#[test]
fn a_reader_of_a_moving_picture_takes_no_more_than_the_file_said() {
    let files = [
        ("gif", gif(3)),
        ("png", moving_png(png::DisposeOp::None)),
        ("png that is cleared", moving_png(png::DisposeOp::Background)),
        ("png that goes back", moving_png(png::DisposeOp::Previous)),
        ("webp", moving_webp(Quality::Good(75.0, 0))),
        ("exact webp", moving_webp(Quality::Exact(0.0, 0))),
    ];
    for (name, file) in files {
        let (format, look) = looked(&file);
        assert_eq!(look.frames, 3, "{name}");
        let (seen, taken) = most(|| {
            raster::frames(&file, format, &look, clock())
                .unwrap()
                .filter(Result::is_ok)
                .count()
        });
        assert_eq!(seen, 3, "{name}");
        let said = look.held + file.len() as u64 + SMALL_THINGS;
        assert!(taken <= said, "{name} took {taken}, and it said {}", look.held);
    }
}

#[test]
fn a_photo_that_is_read_smaller_looks_the_same() {
    let photo = DynamicImage::ImageRgb8(solid());
    let file = saved(&photo, ImageFormat::Jpeg);
    let (format, mut look) = looked(&file);
    let mut shape = raster::shape(&file, format, &look, 1_000_000, clock()).unwrap();
    let mut copy = |look: &Look| {
        shape
            .read(Rows::open(&file, format, look, clock()).unwrap())
            .unwrap()
            .into_rgb8()
    };
    let usual = copy(&look);
    // As if it were one that can only be read as a whole.
    look.coefficients = 1;
    for eighths in [8, 7, 6, 5, 4] {
        look.read_at(eighths);
        let smaller = copy(&look);
        assert_eq!(smaller.dimensions(), usual.dimensions());
        let apart = usual
            .as_raw()
            .iter()
            .zip(smaller.as_raw())
            .map(|(one, other)| f64::from(one.abs_diff(*other)));
        let apart = apart.sum::<f64>() / usual.as_raw().len() as f64;
        assert!(apart < 3.0, "{eighths} eighths are {apart} apart");
    }
}

/// Whether there is room, at which size it's read, and how wide the largest copy is.
fn room(file: &[u8], room: Room) -> Result<(u32, u32), Refused> {
    let (format, mut look) = looked(file);
    let mut shape = raster::shape(file, format, &look, crate::budget::MOST_PIXELS, clock())?;
    room.for_still(file, &mut look, &mut shape)?;
    Ok((look.eighths, shape.sizes.last().unwrap().0))
}

/// The same with a folder on a disk: where the tests are built.
fn with_a_disk(work: impl FnOnce(Room)) {
    let folder = std::env::current_exe().unwrap();
    work(Room {
        folder: folder.parent(),
        ..IN_MEMORY
    });
}

#[test]
fn every_photo_of_50_megapixels_has_room_on_the_smallest_server_with_a_disk() {
    let sides = (8_160, 6_120);
    let upright = (sides.1, sides.0);
    with_a_disk(|with_a_disk| {
        let room = |file: &[u8]| room(file, with_a_disk);
        for sampling in [[0x22, 0x11, 0x11], [0x21, 0x11, 0x11], [0x11, 0x11, 0x11]] {
            assert_eq!(room(&jpeg(sides, sampling, false)), Ok((8, 2_560)));
            // It's kept as a whole while it's read, so it's read smaller, which is still larger than the largest copy.
            assert_eq!(room(&jpeg(sides, sampling, true)), Ok((3, 2_560)));
            // One that was held upright has fewer pixels across, so it's read larger.
            assert_eq!(room(&jpeg(upright, sampling, true)), Ok((4, 2_560)));
        }
        assert_eq!(room(&spread_png(sides)), Ok((8, 2_560)));
    });
}

#[test]
fn without_a_disk_the_largest_photos_have_smaller_copies_or_no_room() {
    let phone = (8_160, 6_120);
    let room = |file: &[u8]| room(file, IN_MEMORY);
    assert_eq!(room(&jpeg(phone, [0x22, 0x11, 0x11], false)), Ok((8, 2_560)));
    assert_eq!(room(&jpeg(phone, [0x22, 0x11, 0x11], true)), Ok((3, 2_560)));
    assert_eq!(
        room(&jpeg((phone.1, phone.0), [0x22, 0x11, 0x11], true)),
        Ok((3, 2_295))
    );
    assert_eq!(room(&jpeg((4_032, 3_024), [0x11, 0x11, 0x11], true)), Ok((8, 2_560)));
    let refused = room(&jpeg(phone, [0x11, 0x11, 0x11], true)).unwrap_err();
    let Refused::TooHeavy { width, height, most } = refused else {
        panic!("{refused:?}");
    };
    assert_eq!((width, height), phone);
    // One with as many pixels as it says has room.
    assert!(most > 25_000_000, "{most}");
    let height = u32::try_from((most * 3 / 4).isqrt()).unwrap();
    assert!(room(&jpeg((height * 4 / 3, height), [0x11, 0x11, 0x11], true)).is_ok());
}

/// A file that every program sees another picture in, depending on what it does with a marker that has no length. What
/// counts is what our reader sees.
#[test]
fn a_photo_can_not_hide_a_larger_one_behind_its_beginning() {
    let size = (4_000, 3_000);
    let heavy = jpeg(size, [0x11, 0x11, 0x11], true);
    let easy = jpeg((16, 16), [0x11, 0x11, 0x11], false);
    for marker in [0x01, 0x00, 0xd0, 0xd7, 0xd8] {
        // With a length, the easy one is inside of a part that is skipped. Without, it's the picture.
        let mut file = vec![0xff, 0xd8, 0xff, marker];
        file.extend(u16::try_from(easy.len() - 2 + 2).unwrap().to_be_bytes());
        file.extend(&easy[2..]);
        file.extend(&heavy[2..]);
        let format = Format::of(&file).unwrap();
        let Ok(look) = look(&file, format, clock()) else {
            continue;
        };
        let (made, taken) = most(|| raster::make(&file, format, &Limits::default(), clock()));
        let said = look.held.max(look.kept) + file.len() as u64;
        assert!(
            taken < said + 70_000_000,
            "{marker:x}: {taken}, and it said {said}, {:?}",
            made.err()
        );
    }
}

/// Whatever a file lies about, what its reader takes is on the disk when it's more than there is.
#[test]
fn a_reader_that_takes_more_than_was_found_out_does_not_take_memory() {
    let file = jpeg((4_032, 3_024), [0x11, 0x11, 0x11], true);
    with_a_disk(|room| {
        let (format, mut look) = looked(&file);
        let mut shape = raster::shape(&file, format, &look, 1_000_000, clock()).unwrap();
        let mut said = look;
        said.coefficients = 0;
        said.held = 0;
        let small = Room {
            memory: 30_000_000,
            ..room
        };
        let desk = small.for_still(&file, &mut said, &mut shape).unwrap();
        look.read_at(8);
        let (picture, taken) = most(|| desk.work(|| shape.read_still(Rows::open(&file, format, &look, clock())?)));
        assert_eq!(picture.unwrap().width(), 1_154);
        assert!(
            taken < 60_000_000 && look.held > 100_000_000,
            "{taken}, and it holds {}",
            look.held
        );
    });
}

#[test]
fn the_picture_itself_is_never_in_memory() {
    let (width, height) = (6_000, 4_000);
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Sixteen);
    let mut writer = encoder.write_header().unwrap();
    let mut rows = writer.stream_writer().unwrap();
    let row: Vec<u8> = (0..width * 8).map(|at| (at / 90) as u8).collect();
    for _ in 0..height {
        rows.write_all(&row).unwrap();
    }
    rows.finish().unwrap();
    writer.finish().unwrap();

    let (made, taken) = most(|| make(&file, &Limits::default()).unwrap());
    let largest = made.copies.last().unwrap();
    // It can be seen through, and its copies are as wide as those of any other.
    assert_eq!((largest.width, largest.height), (2_560, 1_707));
    let whole = u64::from(width) * u64::from(height) * 8;
    assert!(taken < whole / 2, "{taken}, and the picture has {whole}");
}
