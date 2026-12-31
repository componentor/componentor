//! The terms of service and the privacy policy, written as Markdown in `docs/legal` and built into the
//! program. Each is there in English and in Norwegian.
//!
//! There are five editions. The first applies until the day in the setting `COUNTING_WORDS_FROM`. From then on it's the
//! one that says how installations of Componentor are counted (record 0008, Decision 17), and from the day in
//! `UPDATE_WORDS_FROM` the one that also says how they ask GitHub for new versions (record 0012). That one changes only the
//! policy, so the terms keep their date and nobody has accepted old ones. From the day in `APPLE_WORDS_FROM` both also name Apple
//! (record 0003, Decision 34), and nobody can sign in with it before that. From the day in `HOSTING_WORDS_FROM` the terms say
//! that sites we host have terms of their own, and that no name runs out in the alpha (record 0011). The policy stays as it was.
//!
//! When the last one applies, those before it can be read at addresses with their date, such as `/privacy/2026-12-25`.

use laravel::config::Config;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, date};
use laravel::time::tz::TimeZone;
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd, html};
use serde::Serialize;

use crate::config::legal::Legal;
use crate::session::now;
use crate::sign_in::apple;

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

/// The terms for sites that we host (record 0011). They're apart from the others, because only those who make a site accept
/// them, and they're there only while there is hosting.
pub const HOSTING_TERMS: &str = "/terms/hosting";
pub const HOSTING_TERMS_IN_NORWEGIAN: &str = "/terms/hosting/no";

const FOR_HOSTING: [(&str, &str, &str, &str); 2] = [
    (
        "hosting.md",
        HOSTING_TERMS,
        ENGLISH,
        include_str!("../../../docs/legal/hosting.md"),
    ),
    (
        "hosting.no.md",
        HOSTING_TERMS_IN_NORWEGIAN,
        NORWEGIAN,
        include_str!("../../../docs/legal/hosting.no.md"),
    ),
];

/// The day from which they apply, which names them like [`Edition::version`]. Whoever changes what they mean once somebody
/// has accepted them gives them a new day, keeps these, and tells people 30 days before, as the terms promise.
pub const HOSTING_VERSION: Date = date(2026, 12, 31);

/// The terms for sites that we host, at one of their two addresses.
#[must_use]
pub fn for_hosting(address: &str) -> Option<Text> {
    let (_, _, lang, source) = FOR_HOSTING.into_iter().find(|(_, here, ..)| *here == address)?;
    let source = source.replace("{date}", &written(HOSTING_VERSION, lang));
    Some(render(&source, lang, str::to_owned))
}

/// What search engines get to know about the text that applies now. They don't list the earlier ones.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Seo {
    address: &'static str,
    about: &'static str,
    english: &'static str,
    norwegian: &'static str,
}

#[must_use]
pub fn seo(address: &str) -> Option<Seo> {
    let (english, norwegian) = if [TERMS, TERMS_IN_NORWEGIAN].contains(&address) {
        (TERMS, TERMS_IN_NORWEGIAN)
    } else if [HOSTING_TERMS, HOSTING_TERMS_IN_NORWEGIAN].contains(&address) {
        (HOSTING_TERMS, HOSTING_TERMS_IN_NORWEGIAN)
    } else {
        (PRIVACY, PRIVACY_IN_NORWEGIAN)
    };
    let (_, address, _) = files().find(|(_, here, _)| *here == address)?;
    let about = match address {
        TERMS => "The terms for an account, an organization and reserved site names on componentor.com.",
        TERMS_IN_NORWEGIAN => "Vilkårene for en konto, en organisasjon og reserverte nettstedsnavn på componentor.com.",
        HOSTING_TERMS => "The terms for a site at componentor.app that we host for you during the alpha.",
        HOSTING_TERMS_IN_NORWEGIAN => "Vilkårene for et nettsted på componentor.app som vi drifter for deg i alfaen.",
        PRIVACY => {
            "What componentor.com and the Componentor software store about you, why, for how long, and what you can do."
        }
        _ => "Hva componentor.com og programmet Componentor lagrer om deg, hvorfor, hvor lenge, og hva du kan gjøre.",
    };
    Some(Seo {
        address,
        about,
        english,
        norwegian,
    })
}

/// When the first edition was published. It never changes any more, because people accepted it.
const FIRST_DAY: Date = date(2026, 12, 23);

/// In the order of [`FILES`].
const FIRST: [&str; 4] = [
    include_str!("../../../docs/legal/2026-12-23/terms.md"),
    include_str!("../../../docs/legal/2026-12-23/privacy.md"),
    include_str!("../../../docs/legal/2026-12-23/terms.no.md"),
    include_str!("../../../docs/legal/2026-12-23/privacy.no.md"),
];

/// Where these say `{date}`, the page has the day from which they apply. They're published, so they never change either.
const WITH_COUNTING: [&str; 4] = [
    include_str!("../../../docs/legal/2026-12-25/terms.md"),
    include_str!("../../../docs/legal/2026-12-25/privacy.md"),
    include_str!("../../../docs/legal/2026-12-25/terms.no.md"),
    include_str!("../../../docs/legal/2026-12-25/privacy.no.md"),
];

const WITH_UPDATES: [&str; 4] = [
    include_str!("../../../docs/legal/2026-12-28/terms.md"),
    include_str!("../../../docs/legal/2026-12-28/privacy.md"),
    include_str!("../../../docs/legal/2026-12-28/terms.no.md"),
    include_str!("../../../docs/legal/2026-12-28/privacy.no.md"),
];

/// Its terms are in a folder of their own, because the one with only the day was taken.
const WITH_APPLE: [&str; 4] = [
    include_str!("../../../docs/legal/2026-12-28-apple/terms.md"),
    include_str!("../../../docs/legal/privacy.md"),
    include_str!("../../../docs/legal/2026-12-28-apple/terms.no.md"),
    include_str!("../../../docs/legal/privacy.no.md"),
];

const WITH_HOSTING: [&str; 4] = [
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

/// An earlier version of a text, or the one that took its place.
#[derive(Debug, Serialize)]
pub struct Other {
    pub address: String,
    /// The day as people write it.
    pub since: String,
}

/// A version that doesn't apply any more, with the one that came after it.
#[derive(Debug)]
pub struct Old {
    pub text: Text,
    pub next: Other,
}

/// The texts that apply on some day.
#[derive(Debug, Clone, Copy)]
pub struct Edition {
    terms_since: Date,
    policy_since: Date,
    sources: &'static [&'static str; 4],
}

const THE_FIRST: Edition = Edition {
    terms_since: FIRST_DAY,
    policy_since: FIRST_DAY,
    sources: &FIRST,
};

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
        let all = Self::until(day_of(moment), &days(config));
        *all.last().expect("the first one always applies")
    }

    /// Those that applied until this day, the oldest first. A day that isn't after the one of the edition before is a slip of
    /// the pen, such as last year's number in January. Then nothing changes.
    fn until(today: Date, settings: &Legal) -> Vec<Self> {
        let mut all = vec![THE_FIRST];
        if let Some(day) = settings
            .counting_words_from
            .filter(|day| *day > FIRST_DAY && *day <= today)
        {
            all.push(Self {
                terms_since: day,
                policy_since: day,
                sources: &WITH_COUNTING,
            });
            // Its words are about counting too.
            if let Some(next) = settings.update_words_from.filter(|next| *next > day && *next <= today) {
                all.push(Self {
                    terms_since: day,
                    policy_since: next,
                    sources: &WITH_UPDATES,
                });
                if let Some(last) = settings.apple_words_from.filter(|last| *last > next && *last <= today) {
                    all.push(Self {
                        terms_since: last,
                        policy_since: last,
                        sources: &WITH_APPLE,
                    });
                    if let Some(hosting) = settings
                        .hosting_words_from
                        .filter(|hosting| *hosting > last && *hosting <= today)
                    {
                        all.push(Self {
                            terms_since: hosting,
                            policy_since: last,
                            sources: &WITH_HOSTING,
                        });
                    }
                }
            }
        }
        all
    }

    /// Whether it says how installations are counted. Nobody is counted before.
    #[must_use]
    pub fn tells_about_counting(&self) -> bool {
        self.terms_since > FIRST_DAY
    }

    /// Whether it names Apple, which it does once people can sign in with it.
    #[must_use]
    pub fn tells_about_apple(&self) -> bool {
        [&WITH_APPLE, &WITH_HOSTING]
            .into_iter()
            .any(|sources| std::ptr::eq(self.sources, sources))
    }

    /// Names the terms, such as `2026-12-23`. What someone accepted is kept under it (`src/terms.rs`), so both languages
    /// have the same one.
    #[must_use]
    pub fn version(&self) -> String {
        self.terms_since.to_string()
    }

    fn since(&self, address: &str) -> Date {
        if [TERMS, TERMS_IN_NORWEGIAN].contains(&address) {
            self.terms_since
        } else {
            self.policy_since
        }
    }

    /// The text at one of the four addresses.
    #[must_use]
    pub fn text(&self, address: &str) -> Option<Text> {
        self.text_with_links(address, None)
    }

    fn text_with_links(&self, address: &str, old: Option<Date>) -> Option<Text> {
        let at = FILES.iter().position(|(_, here, _)| *here == address)?;
        let lang = FILES[at].2;
        let source = self.sources[at].replace("{date}", &written(self.since(address), lang));
        // The other language of the same text, and not of the other one.
        let is_terms = [TERMS, TERMS_IN_NORWEGIAN].contains(&address);
        let link = |to: &'static str| match old {
            Some(day) if [TERMS, TERMS_IN_NORWEGIAN].contains(&to) == is_terms => format!("{to}/{day}"),
            _ => to.to_owned(),
        };
        Some(render(&source, lang, link))
    }
}

/// The days in the settings. Apple's counts only when everything else that Apple needs is there: the texts name nobody whom
/// we don't use.
fn days(config: &Config) -> Legal {
    let given = config.section::<Legal>();
    Legal {
        counting_words_from: given.counting_words_from,
        update_words_from: given.update_words_from,
        apple_words_from: given.apple_words_from.filter(|_| apple::is_set(config)),
        hosting_words_from: given.hosting_words_from,
    }
}

/// Whether the day from which the texts name Apple has come, whatever else is missing.
#[must_use]
pub fn is_apples_day(config: &Config) -> bool {
    let all = Edition::until(day_of(Timestamp::now()), config.section::<Legal>());
    all.last().is_some_and(Edition::tells_about_apple)
}

fn day_of(moment: Timestamp) -> Date {
    moment.to_zoned_datetime(TimeZone::UTC).date()
}

/// The days from which the versions of a text have applied, the oldest first, each with its edition. Nothing before the third
/// edition: until then the pages are as they were.
fn versions(address: &str, today: Date, settings: &Legal) -> Vec<(Date, Edition)> {
    let all = Edition::until(today, settings);
    if all.len() < 3 {
        return Vec::new();
    }
    let mut versions: Vec<_> = all.iter().map(|edition| (edition.since(address), *edition)).collect();
    versions.dedup_by_key(|(since, _)| *since);
    versions
}

fn other(address: &str, since: Date, is_old: bool) -> Option<Other> {
    let (_, _, lang) = FILES.into_iter().find(|(_, here, _)| *here == address)?;
    Some(Other {
        address: if is_old {
            format!("{address}/{since}")
        } else {
            address.to_owned()
        },
        since: written(since, lang),
    })
}

/// The version before the one that applies now.
#[must_use]
pub fn before(address: &str, config: &Config) -> Option<Other> {
    before_on(address, day_of(now()), &days(config))
}

fn before_on(address: &str, today: Date, settings: &Legal) -> Option<Other> {
    let versions = versions(address, today, settings);
    let (since, _) = versions.iter().rev().nth(1)?;
    other(address, *since, true)
}

/// The version from a day, such as `2026-12-25`, when another one has taken its place.
#[must_use]
pub fn old(address: &str, day: &str, config: &Config) -> Option<Old> {
    old_on(address, day, day_of(now()), &days(config))
}

fn old_on(address: &str, day: &str, today: Date, settings: &Legal) -> Option<Old> {
    let versions = versions(address, today, settings);
    let at = versions.iter().position(|(since, _)| since.to_string() == day)?;
    let (next, _) = versions.get(at + 1)?;
    let (since, edition) = versions[at];
    Some(Old {
        text: edition.text_with_links(address, Some(since))?,
        next: other(address, *next, at + 2 < versions.len())?,
    })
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
fn render(markdown: &str, lang: &'static str, link: impl Fn(&'static str) -> String) -> Text {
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
                    Event::Html(format!(r#"<a href="{}" hreflang="{other}" lang="{other}">"#, link(address)).into())
                }
                here => Event::Start(Tag::Link {
                    link_type,
                    dest_url: here.map_or(dest_url, |(address, _)| link(address).into()),
                    title,
                    id,
                }),
            }),
            // A wide table scrolls by itself, also with a keyboard.
            Event::Start(Tag::Table(columns)) => {
                events.push(Event::Html(
                    format!(r#"<div class="sheet" role="group" aria-label="{table}" tabindex="0">"#).into(),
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
    let (_, address, lang) = files().find(|(name, ..)| *name == file)?;
    Some((address, lang))
}

/// Every file with its address and language.
fn files() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    let for_hosting = FOR_HOSTING
        .into_iter()
        .map(|(file, address, lang, _)| (file, address, lang));
    FILES.into_iter().chain(for_hosting)
}

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};

    use super::*;
    use crate::session::hex;

    const DAY: Date = date(2027, 1, 5);

    fn settings(counting_words_from: Option<Date>, update_words_from: Option<Date>) -> Legal {
        Legal {
            counting_words_from,
            update_words_from,
            apple_words_from: None,
            hosting_words_from: None,
        }
    }

    fn on(today: Date, counting: Option<Date>, updates: Option<Date>) -> Edition {
        *Edition::until(today, &settings(counting, updates)).last().unwrap()
    }

    /// Every edition's day until the last one's.
    fn with_apple() -> Legal {
        Legal {
            apple_words_from: Some(DAY),
            ..settings(Some(date(2027, 1, 2)), Some(date(2027, 1, 3)))
        }
    }

    /// The same with the one about hosting two days later.
    const HOSTING_DAY: Date = date(2027, 1, 7);

    fn with_hosting() -> Legal {
        Legal {
            hosting_words_from: Some(HOSTING_DAY),
            ..with_apple()
        }
    }

    fn editions() -> [Edition; 5] {
        [
            on(DAY, None, None),
            on(DAY, Some(DAY), None),
            on(DAY, Some(date(2027, 1, 2)), Some(DAY)),
            *Edition::until(DAY, &with_apple()).last().unwrap(),
            *Edition::until(HOSTING_DAY, &with_hosting()).last().unwrap(),
        ]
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
            "docs/legal/2026-12-25 has changed"
        );
        // They are the same after that, and have the same date. New ones need an edition whose terms have a day of their own.
        assert_eq!([WITH_UPDATES[0], WITH_UPDATES[2]], [WITH_COUNTING[0], WITH_COUNTING[2]]);
        assert_eq!(
            [WITH_UPDATES[1], WITH_UPDATES[3]].map(|text| hex(&Sha256::digest(text))),
            [
                "6c6b0fc92ae7e3ed0274affd90416c83c8950a22142ac866cecc2c24e58f14d8",
                "b19dc2bd4ca00704b3e6a60b42ebed3819131096b6f1add2ec03475eb3c54f02"
            ],
            "docs/legal/2026-12-28 has changed"
        );
        assert_eq!(
            sums(&WITH_APPLE),
            [
                "ac8b31b0281394cd956022a28dbfd28df4cc4e954ff8ec003f138148475888af",
                "2c2b7f937db737aad93865d196668f674a5d8f9b5fec959e07b95156d35e27b7"
            ],
            "docs/legal/2026-12-28-apple has changed"
        );
        // The policy of that day, which people have read.
        assert_eq!(
            [WITH_COUNTING[1], WITH_COUNTING[3]].map(|text| hex(&Sha256::digest(text))),
            [
                "ccd77a6ea62e38dc556de51b42e8a9c2c703ee80c888805df653cd423f8922c3",
                "bd511b7c19e6d36f3c7ba303619d24506d8cd773ab3329280816c04b0ac6a68b"
            ],
            "docs/legal/2026-12-25 has changed"
        );
    }

    #[test]
    fn the_words_about_counting_come_on_their_day_and_not_before() {
        let first = on(DAY, None, None);
        assert_eq!(
            (first.version().as_str(), first.tells_about_counting()),
            ("2026-12-23", false)
        );
        // Tomorrow, and slips of the pen.
        for day in [date(2027, 1, 6), date(2026, 1, 5), FIRST_DAY] {
            assert_eq!(on(DAY, Some(day), None).version(), "2026-12-23", "{day}");
        }
        for today in [DAY, date(2028, 2, 29)] {
            let next = on(today, Some(DAY), None);
            assert_eq!(
                (next.version().as_str(), next.tells_about_counting()),
                ("2027-01-05", true)
            );
        }

        let [first, next, ..] = editions();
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

    /// Two changes within a few days, as in December 2026.
    #[test]
    fn the_words_about_updates_come_on_their_day_and_the_ones_before_stay_readable() {
        let (counting, updates) = (date(2026, 12, 25), date(2026, 12, 28));
        let set = settings(Some(counting), Some(updates));
        // Until then, and without the setting or with a slip of the pen, everything is as it was.
        let was = on(date(2026, 12, 27), Some(counting), None);
        for (today, next) in [
            (date(2026, 12, 27), Some(updates)),
            (updates, None),
            (updates, Some(counting)),
            (updates, Some(date(2025, 12, 28))),
        ] {
            let set = settings(Some(counting), next);
            let is = on(today, Some(counting), next);
            for (_, address, _) in FILES {
                assert_eq!(text(&is, address).html, text(&was, address).html, "{address}");
                assert!(before_on(address, today, &set).is_none());
                assert!(old_on(address, "2026-12-23", today, &set).is_none());
            }
        }
        // They are about counting too, so they don't come alone.
        assert_eq!(on(updates, None, Some(updates)).policy_since, FIRST_DAY);

        let now = on(updates, Some(counting), Some(updates));
        assert_eq!(
            (now.version().as_str(), now.tells_about_counting()),
            ("2026-12-25", true)
        );
        for (address, valid, asks, before) in [
            (
                PRIVACY,
                "Valid from 28 December 2026",
                "the software asks GitHub",
                "25 December 2026",
            ),
            (
                PRIVACY_IN_NORWEGIAN,
                "Gjelder fra 28. desember 2026",
                "spør programvaren GitHub",
                "25. desember 2026",
            ),
        ] {
            let html = text(&now, address).html;
            assert!(html.contains(valid) && html.contains(asks) && html.contains("COMPONENTOR_CONTACT=off"));
            let one = before_on(address, updates, &set).unwrap();
            assert_eq!(
                (one.address, one.since.as_str()),
                (format!("{address}/2026-12-25"), before)
            );
            let old = old_on(address, "2026-12-25", updates, &set).unwrap();
            assert_eq!(old.next.address, address);
            // Only its link to the other language leads to the same version there.
            assert!(!old.text.html.contains(asks) && old.text.html.contains("/2026-12-25\" hreflang"));
            assert_eq!(
                old.text.html.replace("/2026-12-25\" hreflang", "\" hreflang"),
                text(&was, address).html
            );
            let first = old_on(address, "2026-12-23", updates, &set).unwrap();
            assert_eq!(first.next.address, format!("{address}/2026-12-25"));
            for day in ["2026-12-28", "2026-12-24", "no", ""] {
                assert!(old_on(address, day, updates, &set).is_none(), "{day}");
            }
        }
        // The terms didn't change on that day.
        for address in [TERMS, TERMS_IN_NORWEGIAN] {
            assert_eq!(text(&now, address).html, text(&was, address).html);
            let before = before_on(address, updates, &set).unwrap();
            assert_eq!(before.address, format!("{address}/2026-12-23"));
            assert!(old_on(address, "2026-12-25", updates, &set).is_none());
        }
    }

    #[test]
    fn both_texts_name_apple_from_its_day_and_not_before() {
        let last = |settings: &Legal| *Edition::until(DAY, settings).last().unwrap();
        for (updates, apple) in [
            (Some(date(2027, 1, 3)), Some(date(2027, 1, 6))),
            (Some(date(2027, 1, 3)), Some(date(2027, 1, 3))),
            (Some(date(2027, 1, 3)), None),
            (None, Some(DAY)),
        ] {
            let settings = Legal {
                update_words_from: updates,
                apple_words_from: apple,
                ..with_apple()
            };
            let edition = last(&settings);
            assert!(!edition.tells_about_apple());
            for (_, address, _) in FILES {
                assert!(!text(&edition, address).html.contains("Apple"), "{address}");
            }
        }

        let now = last(&with_apple());
        assert!(now.tells_about_apple() && now.tells_about_counting());
        assert_eq!(now.version(), "2027-01-05");
        for (_, address, lang) in FILES {
            let html = text(&now, address).html;
            assert!(html.contains("Google, GitHub ") && html.contains("Apple"), "{address}");
            assert!(html.contains(if lang == ENGLISH {
                "Valid from 5 January 2027"
            } else {
                "Gjelder fra 5. januar 2027"
            }));
            let before = before_on(address, DAY, &with_apple()).unwrap();
            let day = before.address.rsplit('/').next().unwrap();
            assert_eq!(
                day,
                if address.starts_with(TERMS) {
                    "2027-01-02"
                } else {
                    "2027-01-03"
                }
            );
            let old = old_on(address, day, DAY, &with_apple()).unwrap();
            assert!(
                old.next.address == address && !old.text.html.contains("Apple"),
                "{address}"
            );
        }
    }

    #[test]
    fn the_terms_tell_about_hosting_from_its_day_and_the_policy_stays() {
        let last = |today, settings: &Legal| *Edition::until(today, settings).last().unwrap();
        let was = last(HOSTING_DAY, &with_apple());
        // The day before, a slip of the pen, and without the one before it.
        for (today, hosting, apple) in [
            (date(2027, 1, 6), Some(HOSTING_DAY), Some(DAY)),
            (HOSTING_DAY, Some(DAY), Some(DAY)),
            (HOSTING_DAY, Some(HOSTING_DAY), None),
        ] {
            let edition = last(
                today,
                &Legal {
                    hosting_words_from: hosting,
                    apple_words_from: apple,
                    ..with_apple()
                },
            );
            assert!(!text(&edition, TERMS).html.contains(HOSTING_TERMS));
        }

        let now = last(HOSTING_DAY, &with_hosting());
        assert!(now.tells_about_apple() && now.tells_about_counting());
        assert_eq!(now.version(), "2027-01-07");
        for (address, link, valid) in [
            (TERMS, r#"<a href="/terms/hosting">"#, "Valid from 7 January 2027"),
            (
                TERMS_IN_NORWEGIAN,
                r#"<a href="/terms/hosting/no">"#,
                "Gjelder fra 7. januar 2027",
            ),
        ] {
            let html = text(&now, address).html;
            assert!(html.contains(link) && html.contains(valid), "{address}");
            let before = before_on(address, HOSTING_DAY, &with_hosting()).unwrap();
            assert_eq!(before.address, format!("{address}/2027-01-05"));
            let old = old_on(address, "2027-01-05", HOSTING_DAY, &with_hosting()).unwrap();
            assert!(old.next.address == address && !old.text.html.contains(link));
        }
        for address in [PRIVACY, PRIVACY_IN_NORWEGIAN] {
            assert_eq!(text(&now, address).html, text(&was, address).html);
            let before = before_on(address, HOSTING_DAY, &with_hosting()).unwrap();
            assert_eq!(before.address, format!("{address}/2027-01-03"));
        }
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
                    let works = files().any(|(_, address, _)| address == link)
                        || ["https://", "mailto:"].iter().any(|start| link.starts_with(start));
                    assert!(works, "{title} links to {link}");
                }
            }
        }
    }

    #[test]
    fn the_terms_for_hosting_are_whole_in_both_languages() {
        let both = [HOSTING_TERMS, HOSTING_TERMS_IN_NORWEGIAN].map(|address| for_hosting(address).unwrap());
        assert_eq!([both[0].lang, both[1].lang], [ENGLISH, NORWEGIAN]);
        assert!(both[0].html.contains("Valid from 31 December 2026"));
        assert!(both[1].html.contains("Gjelder fra 31. desember 2026"));
        assert!(
            both[0]
                .html
                .contains(r#"<a href="/terms/hosting/no" hreflang="nb" lang="nb">"#)
        );
        assert!(both[0].html.contains(r#"<a href="/terms">"#) && both[1].html.contains(r#"<a href="/terms/no">"#));
        for text in &both {
            assert!(!text.html.contains('{') && !text.html.contains(".md"));
        }
        for part in ["<h2>", "<p>", "<li>", "<strong>", "<a "] {
            let count = |text: &Text| text.html.matches(part).count();
            assert_eq!(count(&both[0]), count(&both[1]), "{part}");
        }
        assert!(for_hosting(TERMS).is_none());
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
            str::to_owned,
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
