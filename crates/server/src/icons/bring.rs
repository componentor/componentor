//! Everything that came together: SVG files, and ZIP files with SVG files in them.

use std::time::{Duration, Instant};

use componentor_core::content::icon_set::{MOST_ICONS, name_of_file};
use componentor_core::operations::icons::{LeftOut, NewIcon};
use componentor_core::{Error, Result};
use tokio::sync::Semaphore;
use tokio::task::spawn_blocking;

use super::read::{LARGEST, Why, read};
use super::zip::{Broken, is_zip, unpack};

/// How many files can come together. As many as a set has icons.
pub const MOST_FILES: usize = MOST_ICONS;
/// The most bytes of all of them.
pub const MOST_BYTES: usize = 16 << 20;
/// How long reading them may take. What isn't read then can come in the next round.
const IN_TIME: Duration = Duration::from_secs(20);

/// A file with its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    /// Its name, which can have a path.
    pub name: String,
    /// What it has.
    pub bytes: Vec<u8>,
}

/// Why something was left out, whoever found it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Reason {
    /// The file is no icon.
    Not(Why),
    /// It's neither an SVG file nor a ZIP file.
    OtherFile,
    /// It's a ZIP file that can't be read.
    BrokenZip,
    /// There were too many files, or they are too much together.
    TooMany,
    /// Another file that came with it has the same name.
    SameName,
    /// The set has one with this name, which an AI tool can't change.
    IsThere,
    /// The set is full.
    NoRoom,
}

impl From<LeftOut> for Reason {
    fn from(left_out: LeftOut) -> Self {
        match left_out {
            LeftOut::SameName => Self::SameName,
            LeftOut::IsThere => Self::IsThere,
            LeftOut::NoRoom => Self::NoRoom,
        }
    }
}

impl Reason {
    /// Every reason.
    #[must_use]
    pub fn all() -> Vec<Self> {
        let others = [
            Self::OtherFile,
            Self::BrokenZip,
            Self::TooMany,
            Self::SameName,
            Self::IsThere,
            Self::NoRoom,
        ];
        Why::ALL.into_iter().map(Self::Not).chain(others).collect()
    }

    /// Its name in the API and in the texts.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Not(Why::NotAnSvg) => "not_an_svg",
            Self::Not(Why::Unsafe) => "unsafe",
            Self::Not(Why::Picture) => "picture",
            Self::Not(Why::Text) => "text",
            Self::Not(Why::Unknown) => "unknown",
            Self::Not(Why::TooMuch) => "too_much",
            Self::Not(Why::Empty) => "empty",
            Self::OtherFile => "other_file",
            Self::BrokenZip => "broken_zip",
            Self::TooMany => "too_many",
            Self::SameName => "same_name",
            Self::IsThere => "is_there",
            Self::NoRoom => "no_room",
        }
    }
}

/// What came of the files that belong together: those of one ZIP file, or all that came by themselves.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Brought {
    /// What the ZIP file is called, as the name of a set. `None` for files that came by themselves.
    pub zip: Option<String>,
    /// Those that are icons.
    pub icons: Vec<NewIcon>,
    /// The others, by the names of their files, and why.
    pub left_out: Vec<(String, Reason)>,
}

/// The last part of a path.
fn last(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or_default()
}

fn is_svg(path: &str) -> bool {
    let end = path.len().saturating_sub(4);
    path.is_char_boundary(end) && path[end..].eq_ignore_ascii_case(".svg")
}

/// What computers put beside the files of a folder. Nobody knows that they are there, so nobody is told.
fn is_hidden(path: &str) -> bool {
    path.split(['/', '\\'])
        .any(|part| part == "__MACOSX" || (part.starts_with('.') && part != "." && part != ".."))
        || matches!(last(path), "Thumbs.db" | "desktop.ini")
}

/// What a ZIP file is called: `Line Icons` for `Line_Icons.zip`.
fn name_of_zip(path: &str) -> String {
    let name = last(path);
    let end = name.len().saturating_sub(4);
    let is_zip = name.is_char_boundary(end) && name[end..].eq_ignore_ascii_case(".zip");
    name_of_file(if is_zip { &name[..end] } else { name })
}

/// How many people have their files read at the same time. The others wait, because each takes a whole processor.
static READING: Semaphore = Semaphore::const_new(2);

/// The same as [`bring`], when it's this one's turn, and beside everything else that the program does.
///
/// # Errors
///
/// Returns an error when the reading itself broke.
pub async fn bring_in_turn(files: Vec<File>) -> Result<Vec<Brought>> {
    let failed = |message: String| Error::Port { port: "icons", message };
    let _turn = READING.acquire().await.map_err(|error| failed(error.to_string()))?;
    let brought = spawn_blocking(move || bring(files)).await;
    brought.map_err(|error| failed(error.to_string()))
}

/// Read the files. It takes a while for many, so it isn't for a thread that others wait for. The limits are for all of them
/// together. What came by itself is first.
#[must_use]
pub(super) fn bring(files: Vec<File>) -> Vec<Brought> {
    let until = Instant::now() + IN_TIME;
    let mut loose = Brought::default();
    let mut zips = Vec::new();
    let mut count = 0;
    let mut one = |brought: &mut Brought, path: &str, bytes: &[u8]| {
        count += 1;
        let reason = if count > MOST_FILES || Instant::now() > until {
            Reason::TooMany
        } else {
            match read(bytes) {
                Ok(drawing) => {
                    let name = name_of_file(path);
                    // A file can be called `.svg`, or something that is no text at all.
                    let name = if name.is_empty() { "icon".to_owned() } else { name };
                    brought.icons.push(NewIcon { name, drawing });
                    return;
                }
                Err(why) => Reason::Not(why),
            }
        };
        brought.left_out.push((last(path).to_owned(), reason));
    };
    for File { name, bytes } in files {
        if !is_zip(&bytes) {
            if is_svg(&name) {
                one(&mut loose, &name, &bytes);
            } else {
                loose.left_out.push((last(&name).to_owned(), Reason::OtherFile));
            }
            continue;
        }
        let mut brought = Brought {
            zip: Some(name_of_zip(&name)),
            ..Brought::default()
        };
        match unpack(&bytes, LARGEST, |path| is_svg(path) && !is_hidden(path)) {
            Ok(files) => {
                for (path, file) in files.into_iter().filter(|(path, _)| !is_hidden(path)) {
                    match file {
                        Some(file) => one(&mut brought, &path, &file),
                        None if is_svg(&path) => {
                            brought
                                .left_out
                                .push((last(&path).to_owned(), Reason::Not(Why::TooMuch)));
                        }
                        None => brought.left_out.push((last(&path).to_owned(), Reason::OtherFile)),
                    }
                }
            }
            Err(broken) => {
                let reason = match broken {
                    Broken::Damaged => Reason::BrokenZip,
                    Broken::TooMuch => Reason::TooMany,
                };
                brought.left_out.push((last(&name).to_owned(), reason));
            }
        }
        zips.push(brought);
    }
    let is_empty = loose.icons.is_empty() && loose.left_out.is_empty();
    (!is_empty).then_some(loose).into_iter().chain(zips).collect()
}

#[cfg(test)]
mod tests {
    use super::super::zip::tests::zip;
    use super::*;

    const GOOD: &[u8] = b"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'><path d='M1 1h9v9z'/></svg>";
    const BAD: &[u8] = b"<svg xmlns='http://www.w3.org/2000/svg'><script>alert(1)</script></svg>";

    fn file(name: &str, bytes: &[u8]) -> File {
        File {
            name: name.into(),
            bytes: bytes.into(),
        }
    }

    #[test]
    fn what_is_wrong_is_left_out_and_the_rest_comes_in() {
        let inner = zip(&[("inner.svg", GOOD)]);
        let packed = zip(&[
            ("set/arrow-left.svg", GOOD),
            ("../../../etc/up.svg", GOOD),
            ("set/bad.svg", BAD),
            ("set/LICENSE", b"MIT"),
            ("set/inner.zip", &inner),
            ("__MACOSX/set/._arrow-left.svg", b"x"),
            ("set/.DS_Store", b"x"),
        ]);
        let brought = bring(vec![
            file("home.svg", GOOD),
            file("Line_icons-2.ZIP", &packed),
            file("photo.jpg", b"\xff\xd8\xff"),
            file("cut.zip", &packed[..packed.len() - 9]),
        ]);
        let zips: Vec<_> = brought.iter().map(|one| one.zip.as_deref()).collect();
        assert_eq!(zips, [None, Some("Line icons 2"), Some("cut")]);
        let icons = brought.iter().flat_map(|one| &one.icons);
        assert_eq!(
            icons.map(|icon| icon.name.as_str()).collect::<Vec<_>>(),
            ["home", "arrow left", "up"]
        );
        let left_out: Vec<_> = brought
            .iter()
            .flat_map(|one| &one.left_out)
            .map(|(name, why)| (name.as_str(), why.as_str()))
            .collect();
        assert_eq!(
            left_out,
            [
                ("photo.jpg", "other_file"),
                ("bad.svg", "unsafe"),
                ("LICENSE", "other_file"),
                ("inner.zip", "other_file"),
                ("cut.zip", "broken_zip"),
            ]
        );
    }

    #[test]
    fn more_than_a_set_has_room_for_is_left_out() {
        let names: Vec<_> = (0..MOST_FILES + 3).map(|index| format!("{index}.svg")).collect();
        let many: Vec<_> = names.iter().map(|name| (name.as_str(), GOOD)).collect();
        let brought = bring(vec![file("many.zip", &zip(&many))]).remove(0);
        assert!(brought.icons.len() + brought.left_out.len() == MOST_FILES + 3);
        assert!(brought.left_out.iter().all(|(_, why)| *why == Reason::TooMany));
        assert!(brought.left_out.len() >= 3);
    }
}
