//! The program that makes one picture, as the server uses it: this one starts itself again. That is why it has a `main` of
//! its own, and is no part of the other tests.

use std::io::{Read as _, Write as _};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use componentor_pictures::{Limits, Made, Refused, make, worker};
use image::{DynamicImage, ImageFormat, RgbImage};

fn main() {
    worker::run_if_asked(VERSION);
    if std::env::args().nth(1).as_deref() == Some("hide") {
        worker::hide();
        println!("hidden");
        let _ = std::io::stdin().read(&mut [0]);
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("files") {
        return have_files();
    }
    if let Some(size) = std::env::args().nth(1).and_then(|size| size.parse().ok()) {
        return hoard(size);
    }
    let tests: [(&str, fn()); 10] = [
        ("it_answers_as_the_library_does", it_answers_as_the_library_does),
        ("it_has_a_place_on_the_disk", it_has_a_place_on_the_disk),
        (
            "one_that_takes_too_much_memory_ends",
            one_that_takes_too_much_memory_ends,
        ),
        (
            "no_size_of_a_piece_gets_past_the_limit",
            no_size_of_a_piece_gets_past_the_limit,
        ),
        ("one_that_nobody_waits_for_ends", one_that_nobody_waits_for_ends),
        ("half_an_answer_is_none", half_an_answer_is_none),
        ("another_version_does_nothing", another_version_does_nothing),
        (
            "an_answer_that_no_picture_has_is_none",
            an_answer_that_no_picture_has_is_none,
        ),
        (
            "nobody_can_look_into_a_program_that_hides",
            nobody_can_look_into_a_program_that_hides,
        ),
        (
            "a_large_file_leaves_no_memory_behind",
            a_large_file_leaves_no_memory_behind,
        ),
    ];
    for (name, test) in tests {
        test();
        println!("test {name} ... ok");
    }
}

const VERSION: &str = "1.2.3";

/// The program was replaced while the server runs, or it was asked for in a way that nobody knows.
fn another_version_does_nothing() {
    for asked in [&["1.2.4"][..], &[], &[VERSION, "more"]] {
        let mut other = Command::new(std::env::current_exe().unwrap());
        let ended = other.arg(worker::ARGUMENT).args(asked).output().unwrap();
        assert_eq!(ended.status.code(), Some(worker::OTHER_VERSION), "{asked:?}");
        assert!(ended.stdout.is_empty());
    }
}

fn start() -> Child {
    Command::new(std::env::current_exe().unwrap())
        .args([worker::ARGUMENT, VERSION])
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap()
}

/// What it wrote until it ended by itself.
fn ask(question: &[u8], file: &[u8]) -> (Vec<u8>, ExitStatus) {
    let mut worker = start();
    let mut input = worker.stdin.take().unwrap();
    input.write_all(question).unwrap();
    // One that ended already doesn't read it.
    let _ = input.write_all(file);
    let mut written = Vec::new();
    worker.stdout.take().unwrap().read_to_end(&mut written).unwrap();
    drop(input);
    (written, worker.wait().unwrap())
}

fn made(file: &[u8], limits: &Limits) -> Result<Made, Refused> {
    let (written, status) = ask(&worker::question(limits, file.len() as u64), file);
    assert!(status.success(), "{status}");
    worker::answer(written).expect("a whole answer")
}

fn photo(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
    let picture = RgbImage::from_fn(width, height, |x, y| {
        image::Rgb([(x / 9) as u8, (y / 7) as u8, (x ^ y) as u8])
    });
    let mut file = std::io::Cursor::new(Vec::new());
    DynamicImage::from(picture).write_to(&mut file, format).unwrap();
    file.into_inner()
}

/// A gray JPEG file of 50 megapixels, of the kind that can only be read as a whole, and which takes the most memory.
fn heavy() -> Vec<u8> {
    let (width, height) = (8_160_u16, 6_120_u16);
    let mut file = vec![0xff, 0xd8];
    let mut part = |kind: u8, bytes: &[u8]| {
        file.extend([0xff, kind]);
        file.extend(u16::try_from(bytes.len() + 2).unwrap().to_be_bytes());
        file.extend(bytes);
    };
    part(0xdb, &[&[0][..], &[1; 64]].concat());
    let [high, wide] = [height, width].map(u16::to_be_bytes);
    let colors = [3, 1, 0x11, 0, 2, 0x11, 0, 3, 0x11, 0];
    part(0xc2, &[&[8][..], &high, &wide, &colors].concat());
    // One code of one bit in each table: no change.
    for table in [0x00, 0x10] {
        part(0xc4, &[&[table, 1][..], &[0; 15], &[0]].concat());
    }
    part(0xda, &[3, 1, 0, 2, 0, 3, 0, 0, 0, 0]);
    let blocks = usize::from(width.div_ceil(8)) * usize::from(height.div_ceil(8)) * 3;
    file.extend(vec![0; blocks.div_ceil(8)]);
    file.extend([0xff, 0xd9]);
    file
}

fn it_answers_as_the_library_does() {
    let limits = Limits::default();
    let photo = photo(1_000, 700, ImageFormat::Png);
    for file in [
        &photo[..],
        &photo[..5_000],
        b"%PDF-1.7",
        b"nothing",
        b"<svg xmlns=\"http://www.w3.org/2000/svg\"><style>@media print{a{fill:red}}</style><rect/></svg>",
        b"<svg xmlns=\"http://www.w3.org/2000/svg\">\n<script/></svg>",
    ] {
        assert_eq!(made(file, &limits), make(file, &limits));
    }
}

/// Only here, because no other program may keep its memory in files. Without the disk, a copy is smaller.
fn it_has_a_place_on_the_disk() {
    let folder = std::env::current_exe().unwrap().parent().map(Into::into);
    let mut limits = Limits::default();
    let file = &heavy();
    let widest = |made: Result<Made, Refused>| made.map(|made| made.copies.last().unwrap().width);
    assert!(matches!(made(file, &limits), Err(Refused::TooHeavy { .. })));
    limits.folder = folder;
    let on_disk = widest(made(file, &limits));
    if cfg!(any(target_os = "linux", target_os = "macos")) {
        assert_eq!(on_disk, Ok(2_560));
    }
    assert!(matches!(make(file, &limits), Err(Refused::TooHeavy { .. })));
}

fn one_that_takes_too_much_memory_ends() {
    let file = photo(3_000, 2_000, ImageFormat::Jpeg);
    let limits = Limits::default();
    let question = worker::question_within(&limits, file.len() as u64, 20_000_000);
    let (written, status) = ask(&question, &file);
    assert!(!status.success());
    assert_eq!(worker::answer(written), None);
}

/// How much memory a program that hoards may take.
const ENOUGH: usize = 200_000_000;

/// Take pieces of this size until there are no more, and fail if that is more than there may be.
fn hoard(size: usize) {
    worker::take_at_most(ENOUGH as u64);
    let mut pieces: Vec<Vec<u8>> = Vec::with_capacity(10_000);
    while pieces.len() * size <= ENOUGH {
        let mut piece = Vec::new();
        if piece.try_reserve_exact(size).is_err() {
            println!("{}", pieces.len() * size);
            return;
        }
        pieces.push(piece);
    }
    panic!("it got more than it may have");
}

/// Small ones, just too small for the file, more of them than the file takes, and one that is larger than the file.
fn no_size_of_a_piece_gets_past_the_limit() {
    for size in [30_000, (1 << 20) - 1, 2_000_000, 3_000_000_000] {
        let mut hoarder = Command::new(std::env::current_exe().unwrap());
        let done = hoarder.arg(size.to_string()).output().unwrap();
        assert!(
            done.status.success(),
            "{size}: {}",
            String::from_utf8_lossy(&done.stderr)
        );
        let taken: usize = String::from_utf8_lossy(&done.stdout).trim().parse().unwrap();
        assert!(size > ENOUGH || taken > ENOUGH / 2, "{size}: {taken}");
    }
}

fn one_that_nobody_waits_for_ends() {
    let file = photo(5_000, 4_000, ImageFormat::Jpeg);
    let question = worker::question(&Limits::default(), file.len() as u64);
    // Before the whole file is there, and while it works.
    for sent in [100, file.len()] {
        let mut worker = start();
        let mut input = worker.stdin.take().unwrap();
        input.write_all(&question).unwrap();
        input.write_all(&file[..sent]).unwrap();
        drop(input);
        let since = Instant::now();
        assert!(!worker.wait().unwrap().success());
        assert!(
            since.elapsed() < Duration::from_secs(5),
            "it went on for {:?}",
            since.elapsed()
        );
    }
}

fn half_an_answer_is_none() {
    let file = photo(500, 400, ImageFormat::Png);
    let (written, _) = ask(&worker::question(&Limits::default(), file.len() as u64), &file);
    assert!(worker::answer(written.clone()).is_some());
    for part in [0, 3, 40, written.len() - 1] {
        assert_eq!(worker::answer(written[..part].to_vec()), None);
    }
    assert_eq!(worker::answer([&written[..], b"a"].concat()), None);
}

/// As if a file had taken over the program that reads it, and that had answered this.
fn an_answer_that_no_picture_has_is_none() {
    let answer = |format: &str, copies: &[(&str, u32, u32, usize)], files: &[&[u8]]| {
        let json = serde_json::json!({ "Ok": {
            "format": format, "width": 9, "height": 9, "copies": copies, "left_out": [], "hidden": [],
        } });
        let json = serde_json::to_vec(&json).unwrap();
        let mut all = u32::try_from(json.len()).unwrap().to_le_bytes().to_vec();
        all.extend(json);
        files.iter().for_each(|file| all.extend(*file));
        worker::answer(all)
    };
    let (picture, drawing) = (&b"RIFF\x04\0\0\0WEBP"[..], &b"<svg />"[..]);
    let still = ("Still", 9, 9, picture.len());
    assert!(answer("Png", &[still], &[picture]).is_some());
    assert!(answer("Svg", &[("Drawing", 9, 9, drawing.len())], &[drawing]).is_some());
    for (format, copies, files) in [
        ("Png", vec![], vec![]),
        ("Png", vec![still, still], vec![picture, picture]),
        ("Svg", vec![still], vec![picture]),
        ("Png", vec![("Drawing", 9, 9, drawing.len())], vec![drawing]),
        ("Png", vec![("Still", 9, 9, drawing.len())], vec![drawing]),
        ("Svg", vec![("Drawing", 9, 9, picture.len())], vec![picture]),
        ("Png", vec![("Still", 0, 9, picture.len())], vec![picture]),
        ("Png", vec![("Still", 9, u32::MAX, picture.len())], vec![picture]),
        (
            "Png",
            vec![("Still", 9, 9, usize::MAX), ("Moving", 9, 9, 13)],
            vec![picture],
        ),
        (
            "Png",
            (1..40).map(|width| ("Still", width, 9, picture.len())).collect(),
            vec![picture; 39],
        ),
    ] {
        assert_eq!(answer(format, &copies, &files), None, "{format} {copies:?}");
    }
}

/// Another program of the same user can read the settings of one that doesn't hide.
fn nobody_can_look_into_a_program_that_hides() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let mut hidden = Command::new(std::env::current_exe().unwrap())
        .arg("hide")
        .env("SECRET", "the key of the site")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    hidden.stdout.take().unwrap().read_exact(&mut [0; 7]).unwrap();
    let settings = std::fs::read(format!("/proc/{}/environ", hidden.id()));
    drop(hidden.stdin.take());
    hidden.wait().unwrap();
    // Whoever is root may still read it, and then this test says nothing.
    let is_root = std::fs::read("/proc/1/environ").is_ok() && std::fs::File::open("/etc/shadow").is_ok();
    assert!(is_root || settings.is_err(), "{settings:?}");
}

/// The server has each file in memory for a moment. What it doesn't give back is missing for the next picture.
fn a_large_file_leaves_no_memory_behind() {
    let mut server = Command::new(std::env::current_exe().unwrap());
    let said = server.arg("files").output().unwrap();
    assert!(said.status.success(), "{}", String::from_utf8_lossy(&said.stderr));
}

/// What a server does that gets large files, in a program that hasn't used its memory yet.
fn have_files() {
    let used = || {
        let status = std::fs::read_to_string("/proc/self/status").ok()?;
        let line = status.lines().find_map(|line| line.strip_prefix("RssAnon:"))?;
        line.trim().trim_end_matches(" kB").parse::<u64>().ok()
    };
    worker::keep_little();
    // Only Linux says it.
    let Some(before) = used() else { return };
    for megabytes in [20, 18, 19] {
        drop(std::hint::black_box(vec![1_u8; megabytes << 20]));
    }
    let kept = used().unwrap().saturating_sub(before);
    assert!(kept < 2_000, "{kept} KB");
}
