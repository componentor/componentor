//! What becomes of font files, whole and broken.

use componentor_fonts::{Font, Kind, MAX_BYTES, Refused, read};

fn file(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/files/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn font(name: &str) -> Font {
    read(&file(name)).unwrap_or_else(|refused| panic!("{name}: {refused}"))
}

#[test]
fn a_font_says_what_it_is() {
    for (name, family, weight, is_italic) in [
        ("stair-400.ttf", "Test Stair", (400, 400), false),
        // Its old name is "Test Stair Medium".
        ("stair-500.woff", "Test Stair", (500, 500), false),
        ("block-300.ttf", "Test Block", (300, 300), false),
        ("block-400.woff2", "Test Block", (400, 400), false),
        ("block-400-italic.woff2", "Test Block", (400, 400), true),
        ("block-700.otf", "Test Block", (700, 700), false),
        ("vary.woff2", "Test Vary", (300, 700), false),
        ("vary.ttf", "Test Vary", (300, 700), false),
    ] {
        let font = font(name);
        assert_eq!(font.family.as_deref(), Some(family), "{name}");
        assert_eq!((font.weight, font.is_italic), (weight, is_italic), "{name}");
        assert_eq!((font.ascent, font.descent, font.gap), (0.96, 0.24, 0.0), "{name}");
        assert!((0.4..0.6).contains(&font.width), "{name}: {}", font.width);
        assert_eq!(font.covers[0], (0x20, 0x7E), "{name}");
        assert_eq!(font.kind, Kind::Sans);
    }
    assert_eq!(font("block-400-more.woff2").covers, [(0x61, 0x61), (0x100, 0x109)]);
}

#[test]
fn everybody_gets_one_kind_of_file() {
    for name in [
        "stair-400.ttf",
        "stair-500.woff",
        "block-700.otf",
        "vary.ttf",
        "block-400.woff2",
    ] {
        let first = font(name);
        assert!(first.woff2.starts_with(b"wOF2"), "{name}");
        let again = read(&first.woff2).unwrap();
        assert_eq!(again, first, "{name}: it says the same, and isn't packed once more");
        assert!(first.woff2.len() <= file(name).len(), "{name}");
        assert_eq!(font(name).woff2, first.woff2, "the same file gives the same bytes");
    }
}

/// The font with one more table.
fn with_table(font: &[u8], tag: [u8; 4], table: &[u8]) -> Vec<u8> {
    let count = usize::from(u16::from_be_bytes([font[4], font[5]]));
    let (start, body) = font.split_at(12 + count * 16);
    let mut start = start.to_vec();
    start[4..6].copy_from_slice(&u16::try_from(count + 1).unwrap().to_be_bytes());
    for index in 0..count {
        let at = 12 + index * 16 + 8;
        let place = u32::from_be_bytes(start[at..at + 4].try_into().unwrap()) + 16;
        start[at..at + 4].copy_from_slice(&place.to_be_bytes());
    }
    start.extend(tag);
    start.extend([0; 4]);
    start.extend(u32::try_from(font.len() + 16).unwrap().to_be_bytes());
    start.extend(u32::try_from(table.len()).unwrap().to_be_bytes());
    [start, body.to_vec(), table.to_vec()].concat()
}

#[test]
fn what_browsers_do_not_need_is_taken_away() {
    let plain = file("block-300.ttf");
    let drawing = b"<svg xmlns='http://www.w3.org/2000/svg'><script>alert(1)</script></svg>";
    let more = with_table(&plain, *b"SVG ", drawing);
    assert_eq!(read(&more).unwrap().woff2, read(&plain).unwrap().woff2);
    let twice = with_table(&plain, *b"head", &[0; 54]);
    assert_eq!(read(&twice), Err(Refused::Broken));
}

#[test]
fn other_files_are_refused_with_the_reason() {
    for (bytes, refused) in [
        (b"".to_vec(), Refused::NotAFont),
        (b"GIF89a and more".to_vec(), Refused::NotAFont),
        (b"<svg onload=alert(1)>".to_vec(), Refused::NotAFont),
        (b"ttcf\0\x01\0\0\0\0\0\x02".to_vec(), Refused::Collection),
        (b"%!PS-AdobeFont-1.0".to_vec(), Refused::Old),
        (vec![0; MAX_BYTES + 1], Refused::TooLarge),
        (b"wOF2".to_vec(), Refused::Broken),
        (b"wOFF".to_vec(), Refused::Broken),
        (vec![0, 1, 0, 0, 0xFF, 0xFF], Refused::Broken),
    ] {
        assert_eq!(read(&bytes), Err(refused));
    }
    // It says that it unpacks to far more than anybody has memory for.
    let mut bomb = file("stair-500.woff");
    for table in 0..usize::from(bomb[13]) {
        bomb[44 + table * 20 + 12] = 0x7F;
    }
    assert_eq!(read(&bomb), Err(Refused::TooLarge));
    let mut bomb = file("block-400.woff2");
    bomb[16] = 0x7F;
    assert_eq!(read(&bomb), Err(Refused::TooLarge));
}

#[test]
fn a_broken_file_is_refused_and_nothing_else_breaks() {
    std::panic::set_hook(Box::new(|_| {}));
    let mut seed = 5_u64;
    let mut next = |most: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(seed >> 33).unwrap() % most
    };
    let mut refused = 0;
    for name in [
        "stair-400.ttf",
        "stair-500.woff",
        "block-400.woff2",
        "vary.woff2",
        "block-700.otf",
    ] {
        let whole = file(name);
        for _ in 0..60 {
            let mut bytes = whole.clone();
            if next(3) == 0 {
                bytes.truncate(next(whole.len()));
            } else {
                for _ in 0..=next(4) {
                    let at = next(whole.len());
                    bytes[at] = u8::try_from(next(256)).unwrap();
                }
            }
            match read(&bytes) {
                // What is still one is one after it was read, too.
                Ok(font) => assert!(read(&font.woff2).is_ok(), "{name}"),
                Err(_) => refused += 1,
            }
        }
    }
    drop(std::panic::take_hook());
    assert!(refused > 100, "{refused}");
}
