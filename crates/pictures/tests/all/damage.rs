//! Random damage to files, for a fixed time. Whatever happens to a file, the answer is copies or a refusal, and never
//! a crash.
//!
//! In the usual tests it runs for a second. Before a release, let it run for an hour:
//!
//! ```text
//! DAMAGE_SECONDS=3600 cargo test --release -p componentor-pictures damage -- --nocapture
//! ```
//!
//! It prints where it began, and `DAMAGE_SEED` begins there again.

use std::cell::RefCell;
use std::panic;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use componentor_pictures::{Limits, make};
use gif::{DisposalMethod, Repeat};
use image::DynamicImage;

use crate::support::{BLUE, Extras, Frame, GREEN, corners, exif, gif, one_of_each, png, webp};

thread_local! {
    static CRASHES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Small steps that never repeat themselves (xorshift).
pub struct Random(pub u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    pub fn below(&mut self, limit: usize) -> usize {
        usize::try_from(self.next() % limit.max(1) as u64).unwrap()
    }

    /// Change a few bytes, take a piece away, or put a piece in another place.
    fn damage(&mut self, file: &[u8]) -> Vec<u8> {
        let mut file = file.to_vec();
        for _ in 0..=self.below(6) {
            if file.is_empty() {
                break;
            }
            let at = self.below(file.len());
            let length = self.below(40).min(file.len() - at);
            match self.below(6) {
                0 => file[at] ^= 1 << self.below(8),
                1 => file[at] = [0, 0xff, 0x7f, 0x80][self.below(4)],
                2 => file.truncate(at),
                3 => drop(file.drain(at..at + length)),
                4 => {
                    let piece = file[at..at + length].to_vec();
                    let to = self.below(file.len());
                    file.splice(to..to, piece);
                }
                _ => file[at] = u8::try_from(self.below(256)).unwrap(),
            }
        }
        file
    }
}

fn files() -> Vec<Vec<u8>> {
    let picture = DynamicImage::ImageRgb8(corners(48, 40));
    let extras = || Extras {
        exif: Some(exif(6, "Camera")),
        profile: Some(moxcms::ColorProfile::new_display_p3().encode().unwrap()),
    };
    let frame = |left, color, after| Frame {
        place: [left, 0, 20, 30],
        color,
        delay: 3,
        after,
    };
    let frames = [
        frame(0, Some(GREEN), DisposalMethod::Keep),
        frame(20, Some(BLUE), DisposalMethod::Previous),
        frame(10, None, DisposalMethod::Background),
    ];
    let moving = gif((40, 30), Some(Repeat::Infinite), &frames);
    let moving_webp = make(&moving, &Limits::default()).unwrap().copies.pop().unwrap().bytes;
    let inside = STANDARD.encode(png(&picture, Extras::default()));
    let mut files = vec![
        crate::support::jpeg(&picture, extras()),
        png(&picture, extras()),
        webp(&picture, extras()),
        moving,
        moving_webp,
        include_bytes!("../drawings/inkscape.svg").to_vec(),
        include_bytes!("../drawings/illustrator.svg").to_vec(),
        include_str!("../drawings/figma.svg")
            .replace("PICTURE", &inside)
            .into_bytes(),
    ];
    files.extend(one_of_each(&picture).map(|(_, file)| file));
    files
}

#[test]
fn random_damage_never_crashes() {
    let setting = |name| std::env::var(name).ok().and_then(|value| value.parse::<u64>().ok());
    let seconds = Duration::from_secs(setting("DAMAGE_SECONDS").unwrap_or(1));
    let since_1970 = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let seed = setting("DAMAGE_SEED")
        .unwrap_or(since_1970.as_micros().try_into().unwrap())
        .max(1);
    println!("DAMAGE_SEED={seed}");

    // A decoder that gives up is caught by `make`, and here we want to know.
    let before = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let place = info.location().map(ToString::to_string).unwrap_or_default();
        CRASHES.with_borrow_mut(|crashes| crashes.push(place));
        before(info);
    }));
    let files = files();
    let limits = Limits {
        bytes: 1 << 20,
        pixels: 1_000_000,
        motion: 4_000_000,
        ..Limits::default()
    };
    let mut random = Random(seed);
    let start = Instant::now();
    let (mut tries, mut copies) = (0_u64, 0_u64);
    // At least once for each file, however slow the computer is.
    while tries < files.len() as u64 || start.elapsed() < seconds {
        let file = random.damage(&files[usize::try_from(tries).unwrap() % files.len()]);
        copies += u64::from(make(&file, &limits).is_ok());
        tries += 1;
    }
    println!("{tries} damaged files, and {copies} of them still gave copies");
    let mut crashes = CRASHES.take();
    crashes.sort();
    crashes.dedup();
    assert!(crashes.is_empty(), "DAMAGE_SEED={seed} crashed at {crashes:#?}");
}
