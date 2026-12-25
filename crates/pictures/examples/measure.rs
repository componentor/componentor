//! What it costs to make the copies: time, memory and sizes, for every file in a folder.
//!
//! ```text
//! cargo run --release -p componentor-pictures --example measure -- ~/some/photos
//! cargo run --release -p componentor-pictures --example measure -- --make-samples /tmp/samples
//! ```
//!
//! The second makes a photo, a screenshot and moving pictures to measure, from numbers and not from anybody's life.
//! Each file is done several times, each time in a program of its own, because a program's memory never shrinks. The
//! times are the middle one, and the shortest and the longest: on a busy computer the shortest says most.

use std::path::Path;
use std::process::Command;
use std::time::Instant;
use std::{env, fs};

use componentor_pictures::{CopyKind, Limits, make};
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, Rgb, RgbImage, RgbaImage};

const RUNS: usize = 7;

fn main() {
    let arguments: Vec<_> = env::args().skip(1).collect();
    match &arguments[..] {
        [one, file] if one == "--one" => measure_one(Path::new(file)),
        [make, folder] if make == "--make-samples" => make_samples(Path::new(folder)),
        [folder] => measure_all(Path::new(folder)),
        _ => eprintln!("Say which folder, or --make-samples and a folder."),
    }
}

fn measure_all(folder: &Path) {
    let mut files: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    files.sort();
    for file in files.iter().filter(|file| file.is_file()) {
        let mut runs = Vec::new();
        let mut copies = String::new();
        for _ in 0..RUNS {
            let run = Command::new(env::current_exe().unwrap())
                .arg("--one")
                .arg(file)
                .output()
                .unwrap();
            let answer = String::from_utf8(run.stdout).unwrap();
            let Some((numbers, rest)) = answer.split_once('\n') else {
                continue;
            };
            let (time, memory) = numbers.split_once(' ').unwrap();
            runs.push((time.parse::<f64>().unwrap(), memory.parse::<f64>().unwrap()));
            rest.clone_into(&mut copies);
        }
        let name = file.file_name().unwrap().display();
        if runs.is_empty() {
            println!("{name}: it crashed");
            continue;
        }
        runs.sort_by(|a, b| a.0.total_cmp(&b.0));
        let memory = runs.iter().map(|run| run.1).fold(0.0, f64::max);
        let (shortest, middle, longest) = (runs[0].0, runs[runs.len() / 2].0, runs[runs.len() - 1].0);
        println!("{name}: {middle:.2} s ({shortest:.2} to {longest:.2}), {memory:.0} MB of memory\n{copies}");
    }
}

fn measure_one(file: &Path) {
    let bytes = fs::read(file).unwrap();
    let start = Instant::now();
    // For what a server has: how much memory in MB, and a folder for the rest.
    let mut limits = Limits::default();
    if let Some(memory) = env::var("PICTURE_MEMORY")
        .ok()
        .and_then(|memory| memory.parse::<u64>().ok())
    {
        limits.memory = memory * 1_000_000;
    }
    limits.folder = env::var_os("PICTURE_FOLDER").map(Into::into);
    let made = make(&bytes, &limits);
    println!("{} {}", start.elapsed().as_secs_f64(), peak_memory());
    match made {
        Err(refused) => println!("  refused: {refused:?}"),
        Ok(made) => {
            println!("  {} x {}, {}", made.width, made.height, kilobytes(bytes.len()));
            let mut moving = made.copies.iter().filter(|copy| copy.kind == CopyKind::Moving);
            if let Some(copy) = moving.next_back().filter(|copy| copy.width == made.width) {
                let percent = copy.bytes.len() * 100 / bytes.len();
                println!("  the moving copy of the same size is {percent} % of the file");
            }
            for copy in &made.copies {
                println!("  {:>12}  {}", copy.name(), kilobytes(copy.bytes.len()));
            }
            let all = made.copies.iter().map(|copy| copy.bytes.len()).sum();
            println!("  all copies    {}", kilobytes(all));
            if !made.left_out.is_empty() {
                println!("  left out: {:?}", made.left_out);
            }
        }
    }
}

fn kilobytes(bytes: usize) -> String {
    format!("{} KB", bytes.div_ceil(1_000))
}

/// The most memory that this program has had, in MB.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn peak_memory() -> i64 {
    let mut usage = std::mem::MaybeUninit::<libc::rusage>::zeroed();
    // SAFETY: the system fills it in, and zeros are a valid value too.
    let usage = unsafe {
        libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr());
        usage.assume_init()
    };
    // In bytes on a Mac, and in kilobytes elsewhere.
    usage.ru_maxrss / if cfg!(target_os = "macos") { 1_000_000 } else { 1_000 }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn peak_memory() -> i64 {
    0
}

fn make_samples(folder: &Path) {
    fs::create_dir_all(folder).unwrap();
    let save = |name: &str, bytes: &[u8]| fs::write(folder.join(name), bytes).unwrap();

    let photo = RgbImage::from_fn(4_032, 3_024, |x, y| landscape(f64::from(x), f64::from(y), 6.0));
    let mut bytes = Vec::new();
    photo
        .write_with_encoder(JpegEncoder::new_with_quality(&mut bytes, 88))
        .unwrap();
    save("photo-12-megapixels.jpg", &bytes);

    let mut bytes = std::io::Cursor::new(Vec::new());
    let screenshot = RgbImage::from_fn(1_179, 2_556, screen);
    screenshot.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    save("screenshot-of-a-phone.png", bytes.get_ref());

    // A film with a moving camera, as people share them, and a recording of a screen where little changes.
    let film = |at: u32| {
        RgbImage::from_fn(480, 270, |x, y| {
            let (x, y) = (f64::from(x + at * 3), f64::from(y + at));
            landscape(x * 3.0, y * 3.0 + 1_100.0, 3.0)
        })
    };
    save("film.gif", &gif(60, 8, film));
    let recording = |at: u32| {
        RgbImage::from_fn(640, 480, |x, y| {
            let pointer = x.abs_diff(80 + at * 7) < 6 && y.abs_diff(100 + at * 5) < 6;
            let typed = y / 20 == 20 && x > 40 && x < 40 + at * 9;
            match (pointer, typed && x % 9 < 6 && y % 20 > 5) {
                (true, _) => Rgb([20, 20, 20]),
                (_, true) => Rgb([60, 60, 60]),
                _ => screen(x * 2, y * 2 + 700),
            }
        })
    };
    save("recording-of-a-screen.gif", &gif(60, 10, recording));
}

fn gif(frames: u32, delay: u16, picture: impl Fn(u32) -> RgbImage) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder: Option<gif::Encoder<&mut Vec<u8>>> = None;
    let mut before: Option<RgbaImage> = None;
    let mut target = Some(&mut bytes);
    for at in 0..frames {
        let picture = DynamicImage::ImageRgb8(picture(at)).into_rgba8();
        let (width, height) = picture.dimensions();
        let (wide, high) = (u16::try_from(width).unwrap(), u16::try_from(height).unwrap());
        // What didn't change is transparent, as programs that make small GIF files do.
        let mut changed = picture.clone();
        if let Some(before) = &before {
            for (pixel, before) in changed.pixels_mut().zip(before.pixels()) {
                if pixel == before {
                    pixel.0 = [0; 4];
                }
            }
        }
        let mut frame = gif::Frame::from_rgba_speed(wide, high, changed.as_mut(), 10);
        frame.delay = delay;
        let encoder = encoder.get_or_insert_with(|| {
            let mut encoder = gif::Encoder::new(target.take().unwrap(), wide, high, &[]).unwrap();
            encoder.set_repeat(gif::Repeat::Infinite).unwrap();
            encoder
        });
        encoder.write_frame(&frame).unwrap();
        before = Some(picture);
    }
    drop(encoder);
    bytes
}

/// A sky, hills and grass, with details of every size and the grain of a camera.
fn landscape(x: f64, y: f64, grain: f64) -> Rgb<u8> {
    let mut detail = 0.0;
    let mut size = 1_024.0;
    let mut strength = 0.5;
    while size > 1.5 {
        detail += smooth(x / size, y / size, size) * strength;
        size /= 2.0;
        strength *= 0.62;
    }
    let hill = 1_300.0 + smooth(x / 700.0, 0.0, 5.0) * 500.0 + smooth(x / 90.0, 0.0, 6.0) * 60.0;
    let base = if y < hill {
        let up = y / 2_000.0;
        let cloud = (detail - 0.1).max(0.0) * 220.0;
        [
            90.0 + up * 90.0 + cloud,
            140.0 + up * 60.0 + cloud * 0.8,
            215.0 + cloud * 0.3,
        ]
    } else {
        // Leaves: small, sharp and lit from one side, which is what makes real photos heavy.
        let leaf = smooth(x / 9.0, y / 5.0, 7.0) + smooth(x / 4.0, y / 7.0, 8.0) * 0.7;
        let light = 85.0 + detail * 110.0 + if leaf > 0.15 { 45.0 } else { leaf * 60.0 };
        [light * 0.8, light * 1.05, light * 0.45]
    };
    let noise = (chance(x, y, 9.0) + chance(x, y, 10.0)) * grain;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // It's between 0 and 255.
    Rgb(base.map(|color| (color + noise).clamp(0.0, 255.0) as u8))
}

/// A number from -1 to 1 that is always the same for the same place.
fn chance(x: f64, y: f64, layer: f64) -> f64 {
    let mixed = (x.floor() * 12.989_8 + y.floor() * 78.233 + layer * 37.719).sin() * 43_758.545_3;
    (mixed - mixed.floor()) * 2.0 - 1.0
}

/// The same with no edges between the places.
fn smooth(x: f64, y: f64, layer: f64) -> f64 {
    let ease = |part: f64| part * part * (3.0 - 2.0 * part);
    let (right, down) = (ease(x - x.floor()), ease(y - y.floor()));
    let row = |y: f64| chance(x, y, layer) * (1.0 - right) + chance(x + 1.0, y, layer) * right;
    row(y) * (1.0 - down) + row(y + 1.0) * down
}

/// An app with a bar, a photo, and lines of something like text.
fn screen(x: u32, y: u32) -> Rgb<u8> {
    match y {
        0..170 => Rgb([28, 90, 200]),
        170..700 if (40..1_139).contains(&x) => landscape(f64::from(x) * 3.0, f64::from(y) * 4.0, 3.0),
        _ if y > 720 && (60..1_100).contains(&x) => {
            let (line, letter) = (y / 48, x / 18);
            let (across, down) = (x % 18, y % 48);
            let length = 30 + (line * 7_919) % 28;
            let space = (letter * 31 + line * 17) % 7 == 0 || line % 6 == 5;
            let shape = (letter * 2_654_435 + line * 97_531) >> (across / 4 + down / 7 * 3) & 1 == 1;
            if letter < length && !space && across < 14 && (10..38).contains(&down) && shape {
                Rgb([34, 34, 38])
            } else {
                Rgb([250, 250, 252])
            }
        }
        _ => Rgb([250, 250, 252]),
    }
}
