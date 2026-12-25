//! The terms of service and the privacy policy, written as Markdown in `docs/legal` and built into the
//! program. Each is there in English and in Norwegian.
//!
//! There are two editions. The first applies until the day in the setting `COUNTING_WORDS_FROM`. From then on it's the
//! one that says how installations of Componentor are counted (record 0008, Decision 17).

use laravel::config::Config;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, date};
use laravel::time::tz::TimeZone;
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd, html};
use serde::Serialize;

use crate::config::legal::Legal;
use crate::session::now;

pub const TERMS: &str = "/terms";
pub const PRIVACY: &str = "/privacy";
pub const TERMS_IN_NORWEGIAN: &str = "/terms/no";
pub const PRIVACY_IN_NORWEGIAN: &str = "/privacy/no";

const ENGLISH: &str = "en";
/// Norwegian Bokmål.
const NORWEGIAN: &str = "nb";

/// The files, which link to each other by name so that the links also work in the repository. With the
/// address of each on the site, and its language.
const FILES: [(&str, &str, &str); 4] = [
    ("terms.md", TERMS, ENGLISH),
    ("privacy.md", PRIVACY, ENGLISH),
    ("terms.no.md", TERMS_IN_NORWEGIAN, NORWEGIAN),
    ("privacy.no.md", PRIVACY_IN_NORWEGIAN, NORWEGIAN),
];

/// When the first edition was published. It never changes any more, because people accepted it.
const FIRST_DAY: Date = date(2026, 12, 23);

/// In the order of [`FILES`].
const FIRST: [&str; 4] = [
    include_str!("../../../docs/legal/2026-12-23/terms.md"),
    include_str!("../../../docs/legal/2026-12-23/privacy.md"),
    include_str!("../../../docs/legal/2026-12-23/terms.no.md"),
    include_str!("../../../docs/legal/2026-12-23/privacy.no.md"),
];

/// Where these say `{date}`, the page has the day from which they apply.
const WITH_COUNTING: [&str; 4] = [
    include_str!("../../../docs/legal/terms.md"),
    include_str!("../../../docs/legal/privacy.md"),
    include_str!("../../../docs/legal/terms.no.md"),
    include_str!("../../../docs/legal/privacy.no.md"),
];

#[derive(Debug, Serialize)]
pub struct Text {
    /// For the `lang` attribute, so that a screen reader reads it aloud in the right language.
    pub lang: &'static str,
    pub title: String,
    /// Safe to put in a page as it is.
    pub html: String,
}

/// The texts that apply on some day.
#[derive(Debug, Clone, Copy)]
pub struct Edition {
    since: Date,
    sources: &'static [&'static str; 4],
}

impl Edition {
    /// What applies now. A day changes at midnight in UTC.
    #[must_use]
    pub fn now(config: &Config) -> Self {
        Self::at(now(), config)
    }

    /// The same for the start of the app, when it has no clock of its own yet.
    #[must_use]
    pub fn at_the_start(config: &Config) -> Self {
        Self::at(Timestamp::now(), config)
    }

    fn at(moment: Timestamp, config: &Config) -> Self {
        Self::on(
            moment.to_zoned_datetime(TimeZone::UTC).date(),
            config.section::<Legal>().counting_words_from,
        )
    }

    /// A day before the first edition is a slip of the pen, such as last year's number in January. Then nothing changes.
    fn on(today: Date, counting_words_from: Option<Date>) -> Self {
        match counting_words_from {
            Some(day) if day > FIRST_DAY && day <= today => Self {
                since: day,
                sources: &WITH_COUNTING,
            },
            _ => Self {
                since: FIRST_DAY,
                sources: &FIRST,
            },
        }
    }

    /// Whether it says how installations are counted. Nobody is counted before.
    #[must_use]
    pub fn tells_about_counting(&self) -> bool {
        self.since > FIRST_DAY
    }

    /// Names the terms, such as `2026-12-23`. What someone accepted is kept under it (`src/terms.rs`), so both languages
    /// have the same one.
    #[must_use]
    pub fn version(&self) -> String {
        self.since.to_string()
    }

    /// The text at one of the four addresses.
    #[must_use]
    pub fn text(&self, address: &str) -> Option<Text> {
        let at = FILES.iter().position(|(_, here, _)| *here == address)?;
        let lang = FILES[at].2;
        Some(render(
            &self.sources[at].replace("{date}", &written(self.since, lang)),
            lang,
        ))
    }
}

/// The day as people write it.
fn written(day: Date, lang: &str) -> String {
    const MONTHS: [&str; 12] = [
        "januar",
        "februar",
        "mars",
        "april",
        "mai",
        "juni",
        "juli",
        "august",
        "september",
        "oktober",
        "november",
        "desember",
    ];
    if lang == NORWEGIAN {
        let month = MONTHS[usize::from(day.month().unsigned_abs()) - 1];
        format!("{}. {month} {}", day.day(), day.year())
    } else {
        day.strftime("%-d %B %Y").to_string()
    }
}

/// The first heading becomes the title, and the rest the page.
fn render(markdown: &str, lang: &'static str) -> Text {
    let table = if lang == NORWEGIAN { "Tabell" } else { "Table" };
    let mut title = String::new();
    let mut in_title = false;
    let mut events = Vec::new();
    for event in Parser::new_ext(markdown, Options::ENABLE_TABLES) {
        match event {
            Event::Start(Tag::Heading {
                level: HeadingLevel::H1,
                ..
            }) => in_title = true,
            Event::End(TagEnd::Heading(HeadingLevel::H1)) => in_title = false,
            Event::Text(text) | Event::Code(text) if in_title => title.push_str(&text),
            _ if in_title => {}
            // HTML in the file is shown, and never becomes part of the page.
            Event::Html(text) | Event::InlineHtml(text) => events.push(Event::Text(text)),
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            }) => events.push(match page(&dest_url) {
                // Its words are in the other language too. Links are never inside each other, and all of them
                // end with the same tag.
                Some((address, other)) if other != lang => {
                    Event::Html(format!(r#"<a href="{address}" hreflang="{other}" lang="{other}">"#).into())
                }
                here => Event::Start(Tag::Link {
                    link_type,
                    dest_url: here.map_or(dest_url, |(address, _)| address.into()),
                    title,
                    id,
                }),
            }),
            // A wide table scrolls by itself, also with a keyboard.
            Event::Start(Tag::Table(columns)) => {
                events.push(Event::Html(
                    format!(r#"<div class="table" role="group" aria-label="{table}" tabindex="0">"#).into(),
                ));
                events.push(Event::Start(Tag::Table(columns)));
            }
            Event::End(TagEnd::Table) => {
                events.push(Event::End(TagEnd::Table));
                events.push(Event::Html("</div>".into()));
            }
            other => events.push(other),
        }
    }
    let mut page = String::new();
    html::push_html(&mut page, events.into_iter());
    Text {
        lang,
        title,
        html: page,
    }
}

/// The address and the language of the text in this file, if it's one of ours.
fn page(file: &str) -> Option<(&'static str, &'static str)> {
    let (_, address, lang) = FILES.into_iter().find(|(name, ..)| *name == file)?;
    Some((address, lang))
}

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};

    use super::*;
    use crate::session::hex;

    const DAY: Date = date(2027, 1, 5);

    fn editions() -> [Edition; 2] {
        [Edition::on(DAY, None), Edition::on(DAY, Some(DAY))]
    }

    fn text(edition: &Edition, address: &str) -> Text {
        edition.text(address).unwrap()
    }

    /// The first edition is what people accepted, so it stays as it is. The next one has the words that the founder
    /// approved. Once people have accepted that too, a change of what it means needs an edition of its own.
    #[test]
    fn nobody_changes_the_terms_without_noticing() {
        let sums = |sources: &[&str; 4]| [sources[0], sources[2]].map(|text| hex(&Sha256::digest(text)));
        assert_eq!(
            sums(&FIRST),
            [
                "5cde5b6cc36d0fe8ac4fa852a8f3147bc025409fb74e10b424f0acdac484d621",
                "0974b53162875a02d41a97dabcc7cf53b296a6800a31e98b23df1f9eefbd1b3d",
            ],
            "docs/legal/2026-12-23 has changed"
        );
        assert_eq!(
            sums(&WITH_COUNTING),
            [
                "2eb6db0afb64a755a76e9b713d0fa0beb65553fa0f8be6ca5020db4f92907c5d",
                "a50b2c0dc4382bc6b5b5f625f7ee80e4f732e03c32c9e8b688e49b170ac3774b"
            ],
            "docs/legal/terms.md or terms.no.md has changed. Has the founder approved it, and the other language too?"
        );
    }

    #[test]
    fn the_words_about_counting_come_on_their_day_and_not_before() {
        let first = Edition::on(DAY, None);
        assert_eq!(
            (first.version().as_str(), first.tells_about_counting()),
            ("2026-12-23", false)
        );
        // Tomorrow, and slips of the pen.
        for day in [date(2027, 1, 6), date(2026, 1, 5), FIRST_DAY] {
            assert_eq!(Edition::on(DAY, Some(day)).version(), "2026-12-23", "{day}");
        }
        for today in [DAY, date(2028, 2, 29)] {
            let next = Edition::on(today, Some(DAY));
            assert_eq!(
                (next.version().as_str(), next.tells_about_counting()),
                ("2027-01-05", true)
            );
        }

        let [first, next] = editions();
        for (address, was, is, counts) in [
            (
                TERMS,
                "Valid from 23 December 2026",
                "Valid from 5 January 2027",
                "Once a day, the software tells us",
            ),
            (
                PRIVACY,
                "Valid from 23 December 2026",
                "Valid from 5 January 2027",
                "Once a day, the software tells us",
            ),
            (
                TERMS_IN_NORWEGIAN,
                "Gjelder fra 23. desember 2026",
                "Gjelder fra 5. januar 2027",
                "Én gang om dagen forteller",
            ),
            (
                PRIVACY_IN_NORWEGIAN,
                "Gjelder fra 23. desember 2026",
                "Gjelder fra 5. januar 2027",
                "Én gang om dagen forteller",
            ),
        ] {
            let (before, after) = (text(&first, address).html, text(&next, address).html);
            assert!(before.contains(was) && !before.contains(counts), "{address}");
            assert!(after.contains(is) && after.contains(counts), "{address}");
        }
        assert!(first.text("/nothing").is_none());
    }

    #[test]
    fn the_texts_can_be_read_as_pages() {
        for edition in editions() {
            for (address, title, lang, other) in [
                (
                    TERMS,
                    "Terms of service",
                    "en",
                    r#"<a href="/terms/no" hreflang="nb" lang="nb">Norsk versjon</a>"#,
                ),
                (
                    PRIVACY,
                    "Privacy policy",
                    "en",
                    r#"<a href="/privacy/no" hreflang="nb" lang="nb">Norsk versjon</a>"#,
                ),
                (
                    TERMS_IN_NORWEGIAN,
                    "Vilkår for bruk",
                    "nb",
                    r#"<a href="/terms" hreflang="en" lang="en">English version</a>"#,
                ),
                (
                    PRIVACY_IN_NORWEGIAN,
                    "Personvernerklæring",
                    "nb",
                    r#"<a href="/privacy" hreflang="en" lang="en">English version</a>"#,
                ),
            ] {
                let text = text(&edition, address);
                assert_eq!((text.title.as_str(), text.lang), (title, lang));
                assert!(text.html.contains(other), "{title} doesn't link to the other language");
                assert!(
                    !text.html.contains("<h1") && text.html.contains("<h2>"),
                    "{}",
                    text.html
                );
                // What people read is finished: nothing in it is still open.
                for mark in [
                    "{",
                    "[TO DECIDE",
                    "[AVKLARES",
                    "[NOT YET IN PLACE",
                    "[IKKE PÅ PLASS ENNÅ",
                ] {
                    assert!(!text.html.contains(mark), "{mark} in {title}");
                }
                // A link to another file of the repository leads nowhere on the site.
                for link in text.html.split("href=\"").skip(1) {
                    let link = link.split('"').next().unwrap();
                    let works = FILES.iter().any(|(_, address, _)| *address == link)
                        || ["https://", "mailto:"].iter().any(|start| link.starts_with(start));
                    assert!(works, "{title} links to {link}");
                }
            }
        }
    }

    /// Whoever changes one language must change the other.
    #[test]
    fn both_languages_have_the_same_parts() {
        for edition in editions() {
            for (english, norwegian) in [(TERMS, TERMS_IN_NORWEGIAN), (PRIVACY, PRIVACY_IN_NORWEGIAN)] {
                let (english, norwegian) = (text(&edition, english), text(&edition, norwegian));
                for part in [
                    "<h2>", "<h3>", "<p>", "<li>", "<tr>", "<td>", "<strong>", "<code>", "<a ",
                ] {
                    let count = |text: &Text| text.html.matches(part).count();
                    assert_eq!(count(&english), count(&norwegian), "{part} in {}", english.title);
                }
            }
        }
    }

    #[test]
    fn nothing_in_a_file_becomes_code_in_the_page() {
        let text = render(
            "# A *b* `c`\n\n<script>alert(1)</script>\n\na <b onclick=\"x\">b</b>\n\n|a|\n|-|\n|b|\n",
            ENGLISH,
        );
        assert_eq!(text.title, "A b c");
        assert!(
            !text.html.contains("<script") && !text.html.contains("<b "),
            "{}",
            text.html
        );
        assert!(text.html.contains("&lt;script&gt;alert(1)"), "{}", text.html);
        assert!(text.html.contains("tabindex=\"0\"><table>"), "{}", text.html);
    }
}
