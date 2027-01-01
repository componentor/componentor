//! Why a file didn't become a picture: with a name and numbers for programs, and as a sentence for people in their own
//! language. Every reason that `componentor-pictures` has is here, with a text of its own.

use componentor_core::Error;
use componentor_core::access::{Caller, Through};
use componentor_fonts as fonts;
use componentor_pictures::{Finding, Format, Found, LeftOut, NotAVideo, Other, Refused};
use fluent_bundle::FluentArgs;
use laravel::http::StatusCode;
use serde_json::{Value as Json, json};

use super::disk::is_full;
use crate::api::describe;
use crate::languages::Language;

/// A line that is longer than this isn't shown: a drawing on one line would fill the screen and explain nothing.
const LONGEST_LINE: usize = 300;
/// When to try again if there are too many uploads.
const LATER: u64 = 5;
/// The same if the disk is full. Somebody has to do something about it, or many files must be done.
const MUCH_LATER: u64 = 10 * 60;

/// Why an upload came to nothing.
#[derive(Debug)]
pub enum Wrong {
    /// What the core says, such as that the person may not. Or the server failed.
    Core(Error),
    /// The file isn't a picture that we take.
    Picture(Rejected),
    /// The same for a video.
    Video(NotAVideo),
    /// The file isn't a font that we take.
    Font(fonts::Refused),
    /// There are as many uploads as there can be at once.
    NoPlace,
    /// The disk of the server has no room for the file, or none that isn't promised to others.
    DiskFull,
    /// Several of their files took so long that they were stopped. They can go on after so many seconds.
    Paused(u64),
    /// The file stopped arriving before all of it was here.
    Broken,
    /// Nothing came from an address on the web. Why is never said, because the address can lead to where nobody
    /// outside should know what there is.
    NotFetched,
}

impl From<Error> for Wrong {
    fn from(error: Error) -> Self {
        Self::Core(error)
    }
}

impl From<Rejected> for Wrong {
    fn from(rejected: Rejected) -> Self {
        Self::Picture(rejected)
    }
}

impl From<NotAVideo> for Wrong {
    fn from(wrong: NotAVideo) -> Self {
        Self::Video(wrong)
    }
}

/// The server's own trouble.
impl From<laravel::Error> for Wrong {
    fn from(error: laravel::Error) -> Self {
        if is_full(&error) {
            return Self::DiskFull;
        }
        Self::Core(Error::Port {
            port: "uploads",
            message: format!("{error:#}"),
        })
    }
}

/// A file that was refused, with the lines of a drawing that it was refused for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejected {
    refused: Refused,
    /// For each finding, the text of its line.
    lines: Vec<Option<String>>,
}

impl From<Refused> for Rejected {
    fn from(refused: Refused) -> Self {
        Self {
            refused,
            lines: Vec::new(),
        }
    }
}

/// A sentence about what is wrong, and one about what to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub message: String,
    pub advice: Option<String>,
}

impl Rejected {
    /// `file` is what was refused.
    #[must_use]
    pub fn new(refused: Refused, file: &[u8]) -> Self {
        let lines = match &refused {
            Refused::Suspicious(found) => found.iter().map(|finding| line(file, finding.line)).collect(),
            _ => Vec::new(),
        };
        Self { refused, lines }
    }

    fn status(&self) -> StatusCode {
        match self.refused {
            Refused::TooLarge { .. } => StatusCode::PAYLOAD_TOO_LARGE,
            Refused::NoMemory | Refused::TooSlow => StatusCode::SERVICE_UNAVAILABLE,
            _ => StatusCode::UNPROCESSABLE_ENTITY,
        }
    }

    /// What is wrong, in `language`.
    ///
    /// # Errors
    ///
    /// When a text is missing, which the tests would have found.
    pub fn say(&self, language: Language) -> Result<Said, String> {
        if let Refused::Suspicious(found) = &self.refused
            && let Some(first) = found.first()
        {
            return Ok(Said {
                message: say_found(first, language)?,
                advice: Some(language.text(advice(first.found), &FluentArgs::new())?),
            });
        }
        let (name, args) = match &self.refused {
            Refused::NotAPicture | Refused::Suspicious(_) => ("picture-not-one", vec![]),
            Refused::NotSupported(other) => (not_supported(*other), vec![]),
            Refused::TooLarge { most, .. } => ("picture-too-large", vec![("most", most >> 20)]),
            Refused::TooManyPixels { width, height, most } => (
                "picture-too-many-pixels",
                vec![
                    ("width", u64::from(*width)),
                    ("height", u64::from(*height)),
                    ("most", most / 1_000_000),
                ],
            ),
            Refused::TooHeavy { width, height, most } => (
                "picture-too-heavy",
                vec![
                    ("width", u64::from(*width)),
                    ("height", u64::from(*height)),
                    ("most", (most / 1_000_000).max(1)),
                ],
            ),
            Refused::TooMuchMotion { frames, .. } => ("picture-too-much-motion", vec![("frames", u64::from(*frames))]),
            Refused::TooNarrow { .. } => ("picture-too-narrow", vec![]),
            Refused::PrintColors => ("picture-print-colors", vec![]),
            Refused::CutOff(_) => ("picture-cut-off", vec![]),
            Refused::Damaged(_) => ("picture-damaged", vec![]),
            Refused::Unusual(_) => ("picture-unusual", vec![]),
            Refused::TooSlow => ("picture-too-slow", vec![]),
            Refused::NoMemory => ("picture-no-memory", vec![]),
        };
        Ok(Said {
            message: language.text(name, &FluentArgs::from_iter(args))?,
            advice: None,
        })
    }

    /// The name of the reason, with its numbers and what was found. The lines of the drawing only `with_lines`.
    fn to_json(&self, language: Language, with_lines: bool) -> Result<Json, String> {
        Ok(match &self.refused {
            Refused::NotAPicture => json!({ "kind": "not_a_picture" }),
            Refused::NotSupported(other) => json!({ "kind": "not_supported", "format": other_name(*other) }),
            Refused::TooLarge { most, .. } => json!({ "kind": "too_large", "most": most }),
            Refused::TooManyPixels { width, height, most } => {
                json!({ "kind": "too_many_pixels", "width": width, "height": height, "most": most })
            }
            Refused::TooHeavy { width, height, most } => {
                json!({ "kind": "too_heavy", "width": width, "height": height, "most": most })
            }
            Refused::TooMuchMotion { frames, pixels, most } => {
                json!({ "kind": "too_much_motion", "frames": frames, "pixels": pixels, "most": most })
            }
            Refused::TooNarrow { width, height } => json!({ "kind": "too_narrow", "width": width, "height": height }),
            Refused::PrintColors => json!({ "kind": "print_colors" }),
            Refused::CutOff(format) => json!({ "kind": "cut_off", "format": format_name(*format) }),
            Refused::Damaged(format) => json!({ "kind": "damaged", "format": format_name(*format) }),
            Refused::Unusual(format) => json!({ "kind": "unusual", "format": format_name(*format) }),
            Refused::TooSlow => json!({ "kind": "too_slow" }),
            Refused::NoMemory => json!({ "kind": "no_memory" }),
            Refused::Suspicious(found) => {
                let lines = self.lines.iter().map(Option::as_deref).chain(std::iter::repeat(None));
                let found = found.iter().zip(lines).map(|(finding, text)| {
                    let mut json = json!({
                        "what": found_name(finding.found),
                        "line": finding.line,
                        "message": say_found(finding, language)?,
                    });
                    if with_lines {
                        json["text"] = text.into();
                    }
                    Ok(json)
                });
                json!({ "kind": "suspicious", "found": found.collect::<Result<Json, String>>()? })
            }
        })
    }
}

impl Wrong {
    /// What is wrong, in `language`. `None` for what the core says, which depends on who asks.
    ///
    /// # Errors
    ///
    /// When a text is missing, which the tests would have found.
    pub fn say(&self, language: Language) -> Result<Option<Said>, String> {
        let mut args = FluentArgs::new();
        let name = match self {
            Self::Picture(rejected) => return rejected.say(language).map(Some),
            Self::Video(wrong) => match wrong {
                NotAVideo::Other => "video-not-one",
                NotAVideo::NotEverywhere => "video-not-everywhere",
                NotAVideo::Broken => "video-broken",
            },
            Self::Paused(wait) => {
                args.set("minutes", wait.div_ceil(60).max(1));
                "upload-paused"
            }
            Self::Font(refused) => font_text(*refused),
            Self::NoPlace => "upload-no-place",
            Self::DiskFull => "upload-disk-full",
            Self::Broken => "upload-broken",
            Self::NotFetched => "upload-not-fetched",
            Self::Core(Error::NoRoom { .. }) => "upload-no-room",
            Self::Core(Error::DiskFull) => "disk-full-text",
            Self::Core(_) => return Ok(None),
        };
        Ok(Some(Said {
            message: language.text(name, &args)?,
            advice: None,
        }))
    }

    /// The answer to an AI tool. It has nothing of what is written in the file, because that could be instructions.
    ///
    /// # Errors
    ///
    /// When a text is missing, which the tests would have found.
    pub fn describe(&self, language: Language) -> laravel::Result<(StatusCode, Json)> {
        self.answer(language, false)
    }

    /// The answer to `caller`. People also see the lines that a drawing was refused for.
    ///
    /// # Errors
    ///
    /// When a text is missing, which the tests would have found.
    pub fn describe_to(&self, caller: &Caller, language: Language) -> laravel::Result<(StatusCode, Json)> {
        self.answer(language, !matches!(caller.through, Through::Ai(_)))
    }

    fn answer(&self, language: Language, with_lines: bool) -> laravel::Result<(StatusCode, Json)> {
        let said = self.say(language).map_err(laravel::Error::msg)?;
        let (status, mut json) = match self {
            Self::Core(error) => describe(error),
            Self::NoPlace => (
                StatusCode::TOO_MANY_REQUESTS,
                json!({ "code": "no_place", "wait": LATER }),
            ),
            Self::DiskFull => {
                tracing::warn!("no room for a picture: the disk is nearly full");
                (
                    StatusCode::INSUFFICIENT_STORAGE,
                    json!({ "code": "disk_full", "wait": MUCH_LATER }),
                )
            }
            Self::Paused(wait) => (StatusCode::TOO_MANY_REQUESTS, json!({ "code": "paused", "wait": wait })),
            Self::Broken => (StatusCode::BAD_REQUEST, json!({ "code": "broken" })),
            Self::NotFetched => (StatusCode::UNPROCESSABLE_ENTITY, json!({ "code": "not_fetched" })),
            Self::Video(wrong) => {
                let kind = match wrong {
                    NotAVideo::Other => "not_a_video",
                    NotAVideo::NotEverywhere => "not_everywhere",
                    NotAVideo::Broken => "broken",
                };
                (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    json!({ "code": "video", "video": kind }),
                )
            }
            Self::Font(refused) => {
                let status = match refused {
                    fonts::Refused::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
                    _ => StatusCode::UNPROCESSABLE_ENTITY,
                };
                (status, json!({ "code": "font", "font": font_name(*refused) }))
            }
            Self::Picture(rejected) => {
                let picture = rejected.to_json(language, with_lines).map_err(laravel::Error::msg)?;
                (rejected.status(), json!({ "code": "picture", "picture": picture }))
            }
        };
        if let Some(said) = said {
            json["message"] = said.message.into();
            if let Some(advice) = said.advice {
                json["advice"] = advice.into();
            }
        }
        Ok((status, json))
    }

    /// For how many seconds to wait before it can be tried again.
    #[must_use]
    pub const fn wait(&self) -> Option<u64> {
        match self {
            Self::NoPlace => Some(LATER),
            Self::DiskFull => Some(MUCH_LATER),
            Self::Paused(wait) | Self::Core(Error::TooMuch { wait }) => Some(*wait),
            _ => None,
        }
    }
}

/// Why a file can't be a font, for programs.
const fn font_name(refused: fonts::Refused) -> &'static str {
    match refused {
        fonts::Refused::NotAFont => "not_a_font",
        fonts::Refused::Collection => "collection",
        fonts::Refused::Old => "old",
        fonts::Refused::Broken => "broken",
        fonts::Refused::Empty => "empty",
        fonts::Refused::TooLarge => "too_large",
    }
}

const fn font_text(refused: fonts::Refused) -> &'static str {
    match refused {
        fonts::Refused::NotAFont => "font-not-one",
        fonts::Refused::Collection => "font-collection",
        fonts::Refused::Old => "font-old",
        fonts::Refused::Broken => "font-broken",
        fonts::Refused::Empty => "font-empty",
        fonts::Refused::TooLarge => "font-too-large",
    }
}

/// The text of a line, counted from 1, if a person can read it.
fn line(file: &[u8], line: Option<u32>) -> Option<String> {
    let index = usize::try_from(line?).ok()?.checked_sub(1)?;
    let bytes = file.split(|byte| *byte == b'\n').nth(index)?;
    if bytes.len() > LONGEST_LINE * 4 {
        return None;
    }
    let text = String::from_utf8_lossy(bytes);
    let text: String = text
        .trim()
        .chars()
        .map(|letter| if letter.is_control() { ' ' } else { letter })
        .collect();
    (!text.is_empty() && text.chars().count() <= LONGEST_LINE).then_some(text)
}

fn say_found(finding: &Finding, language: Language) -> Result<String, String> {
    let line = finding.line.map_or(0, u64::from);
    language.text(found_text(finding.found), &FluentArgs::from_iter([("line", line)]))
}

const fn found_name(found: Found) -> &'static str {
    match found {
        Found::Script => "script",
        Found::EventHandler => "event_handler",
        Found::CodeLink => "code_link",
        Found::WebPage => "web_page",
        Found::External => "external",
        Found::EmbeddedFile => "embedded_file",
        Found::DocumentType => "document_type",
        Found::Definitions => "definitions",
        Found::Loop => "loop",
        Found::TooDeep => "too_deep",
        Found::TooMuch => "too_much",
        Found::HugeEffect => "huge_effect",
    }
}

const fn found_text(found: Found) -> &'static str {
    match found {
        Found::Script => "drawing-script",
        Found::EventHandler => "drawing-event-handler",
        Found::CodeLink => "drawing-code-link",
        Found::WebPage => "drawing-web-page",
        Found::External => "drawing-external",
        Found::EmbeddedFile => "drawing-embedded-file",
        Found::DocumentType => "drawing-document-type",
        Found::Definitions => "drawing-definitions",
        Found::Loop => "drawing-loop",
        Found::TooDeep => "drawing-too-deep",
        Found::TooMuch => "drawing-too-much",
        Found::HugeEffect => "drawing-huge-effect",
    }
}

const fn advice(found: Found) -> &'static str {
    match found {
        Found::Script | Found::EventHandler | Found::CodeLink => "drawing-advice-scripts",
        Found::External => "drawing-advice-external",
        Found::WebPage => "drawing-advice-text",
        Found::EmbeddedFile => "drawing-advice-embedded",
        Found::DocumentType | Found::Definitions => "drawing-advice-plain",
        Found::Loop | Found::TooDeep | Found::TooMuch | Found::HugeEffect => "drawing-advice-simpler",
    }
}

const fn format_name(format: Format) -> &'static str {
    match format {
        Format::Jpeg => "jpeg",
        Format::Png => "png",
        Format::WebP => "webp",
        Format::Gif => "gif",
        Format::Svg => "svg",
    }
}

const fn other_name(other: Other) -> &'static str {
    match other {
        Other::Heic => "heic",
        Other::Avif => "avif",
        Other::JpegXl => "jpeg_xl",
        Other::Jpeg2000 => "jpeg_2000",
        Other::Tiff => "tiff",
        Other::Bmp => "bmp",
        Other::Icon => "ico",
        Other::Photoshop => "photoshop",
        Other::Pdf => "pdf",
        Other::Compressed => "compressed",
    }
}

const fn not_supported(other: Other) -> &'static str {
    match other {
        Other::Heic => "picture-heic",
        Other::Avif | Other::JpegXl | Other::Jpeg2000 | Other::Bmp | Other::Icon => "picture-other-format",
        Other::Tiff => "picture-tiff",
        Other::Photoshop | Other::Pdf => "picture-document",
        Other::Compressed => "picture-compressed",
    }
}

/// The name of what a drawing lost, for programs.
#[must_use]
pub const fn left_out(left_out: LeftOut) -> &'static str {
    match left_out {
        LeftOut::Motion => "motion",
        LeftOut::Fonts => "fonts",
        LeftOut::Links => "links",
        LeftOut::Styles => "styles",
        LeftOut::Parts => "parts",
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use componentor_pictures::{Finding, Format, Found, Other, Refused};

    use super::{Rejected, Wrong, line};
    use crate::languages::Language;

    const FOUND: [Found; 12] = [
        Found::Script,
        Found::EventHandler,
        Found::CodeLink,
        Found::WebPage,
        Found::External,
        Found::EmbeddedFile,
        Found::DocumentType,
        Found::Definitions,
        Found::Loop,
        Found::TooDeep,
        Found::TooMuch,
        Found::HugeEffect,
    ];
    const OTHER: [Other; 10] = [
        Other::Heic,
        Other::Avif,
        Other::JpegXl,
        Other::Jpeg2000,
        Other::Tiff,
        Other::Bmp,
        Other::Icon,
        Other::Photoshop,
        Other::Pdf,
        Other::Compressed,
    ];

    fn every_reason() -> Vec<Refused> {
        let suspicious = |found, line| Refused::Suspicious(vec![Finding { found, line }]);
        let mut all = vec![
            Refused::NotAPicture,
            Refused::TooLarge {
                bytes: 30 << 20,
                most: 25 << 20,
            },
            Refused::TooManyPixels {
                width: 10_000,
                height: 9_000,
                most: 50_000_000,
            },
            Refused::TooHeavy {
                width: 7_000,
                height: 7_000,
                most: 33_000_000,
            },
            Refused::TooMuchMotion {
                frames: 900,
                pixels: 1,
                most: 1,
            },
            Refused::TooNarrow {
                width: 1,
                height: 9_000,
            },
            Refused::PrintColors,
            Refused::CutOff(Format::Png),
            Refused::Damaged(Format::Gif),
            Refused::Unusual(Format::Jpeg),
            Refused::TooSlow,
            Refused::NoMemory,
        ];
        all.extend(OTHER.map(Refused::NotSupported));
        all.extend(FOUND.map(|found| suspicious(found, Some(14))));
        all.extend(FOUND.map(|found| suspicious(found, None)));
        all
    }

    #[test]
    fn every_reason_has_a_sentence_in_every_language() {
        for refused in every_reason() {
            let wrong = Wrong::Picture(Rejected::from(refused.clone()));
            let mut said = BTreeSet::new();
            for language in Language::ALL {
                let (status, json) = wrong.describe(language).unwrap();
                assert!(status.is_client_error() || matches!(refused, Refused::NoMemory | Refused::TooSlow));
                let message = json["message"].as_str().unwrap().to_owned();
                if let Refused::Suspicious(found) = &refused {
                    assert_eq!(message.contains("14"), found[0].line.is_some(), "{message}");
                    assert!(json["advice"].is_string(), "{json}");
                }
                said.insert(message);
            }
            assert_eq!(said.len(), Language::ALL.len(), "{said:?}");
        }
        for wrong in [
            Wrong::NoPlace,
            Wrong::Paused(1),
            Wrong::Paused(3_000),
            Wrong::Broken,
            Wrong::NotFetched,
        ] {
            for language in Language::ALL {
                wrong.describe(language).unwrap();
            }
        }
    }

    #[test]
    fn the_line_is_shown_when_it_can_be_read() {
        let file = b"<svg>\n  <script/>\r\n\n<g a='\x07\xff'/>";
        assert_eq!(line(file, Some(2)).as_deref(), Some("<script/>"));
        assert_eq!(line(file, Some(4)).as_deref(), Some("<g a=' \u{fffd}'/>"));
        for nothing in [None, Some(0), Some(3), Some(5)] {
            assert_eq!(line(file, nothing), None);
        }
        assert_eq!(line(&[b'a'; 301], Some(1)), None);
    }
}
