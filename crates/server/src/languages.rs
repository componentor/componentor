//! The texts of the dashboard, in Fluent (record 0004, Decisions 24 and 25). `languages/` has one
//! file per language, and `languages/design/` has the texts of the design page.
//!
//! A template asks for a text by name, as in `{{ t("selected", count=3) }}`. A name that doesn't
//! exist is an error and never an empty space, and a test compares the languages with each other.

use std::sync::LazyLock;

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use laravel::view::minijinja::value::{Kwargs, Value};
use laravel::view::minijinja::{Error, ErrorKind};

type Bundle = FluentBundle<FluentResource>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    English,
    Norwegian,
}

static ENGLISH: LazyLock<Bundle> = LazyLock::new(|| {
    bundle(
        Language::English,
        [
            include_str!("../languages/en.ftl"),
            include_str!("../languages/design/en.ftl"),
        ],
    )
});
static NORWEGIAN: LazyLock<Bundle> = LazyLock::new(|| {
    bundle(
        Language::Norwegian,
        [
            include_str!("../languages/nb.ftl"),
            include_str!("../languages/design/nb.ftl"),
        ],
    )
});

fn bundle(language: Language, files: [&str; 2]) -> Bundle {
    let tag = language.tag().parse().expect("our own tags are valid");
    let mut bundle = FluentBundle::new_concurrent(vec![tag]);
    // Fluent can wrap each value in invisible marks for text that mixes reading directions. Both
    // languages read from left to right, and the marks would follow along when text is copied.
    bundle.set_use_isolating(false);
    for file in files {
        // The files are built in, so a mistake in one is found by the first test.
        let texts = FluentResource::try_new(file.to_owned())
            .unwrap_or_else(|(_, errors)| panic!("a language file can't be read: {errors:?}"));
        bundle
            .add_resource(texts)
            .unwrap_or_else(|errors| panic!("a text has two versions: {errors:?}"));
    }
    bundle
}

impl Language {
    pub const ALL: [Self; 2] = [Self::English, Self::Norwegian];

    /// The tag that the web uses (BCP 47).
    pub const fn tag(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Norwegian => "nb",
        }
    }

    /// What it calls itself.
    pub const fn name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Norwegian => "Norsk bokmål",
        }
    }

    pub fn from_tag(tag: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|language| language.tag() == tag)
    }

    /// The one that someone chose, or else the best of what their browser asks for in `Accept-Language`.
    pub fn of(chosen: Option<&str>, accepted: Option<&str>) -> Self {
        chosen
            .and_then(Self::from_tag)
            .unwrap_or_else(|| Self::preferred(accepted.unwrap_or_default()))
    }

    /// The first one we have among those that a browser asks for in `Accept-Language`.
    pub fn preferred(accepted: &str) -> Self {
        let mut wanted: Vec<(f32, Self)> = accepted
            .split(',')
            .filter_map(|part| {
                let mut parts = part.trim().split(";q=");
                let tag = parts.next()?.split('-').next()?.to_ascii_lowercase();
                let language = match tag.as_str() {
                    "nb" | "nn" | "no" => Self::Norwegian,
                    "en" => Self::English,
                    _ => return None,
                };
                let weight = parts.next().map_or(Ok(1.0), str::parse).ok()?;
                (weight > 0.0).then_some((weight, language))
            })
            .collect();
        // It keeps the order of those that are equally welcome.
        wanted.sort_by(|one, other| other.0.total_cmp(&one.0));
        wanted.first().map_or_else(Self::default, |(_, language)| *language)
    }

    /// A day as people write it, from a time that starts like `2026-12-22T`.
    pub fn date(self, time: &str) -> Option<String> {
        const ENGLISH: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        const NORWEGIAN: [&str; 12] = [
            "jan.", "feb.", "mars", "apr.", "mai", "juni", "juli", "aug.", "sep.", "okt.", "nov.", "des.",
        ];
        let mut parts = time.get(..10)?.split('-');
        let (year, month, day) = (parts.next()?, parts.next()?, parts.next()?);
        let month = month.parse::<usize>().ok()?.checked_sub(1)?;
        let day: u8 = day.parse().ok()?;
        Some(match self {
            Self::English => format!("{day} {} {year}", ENGLISH.get(month)?),
            Self::Norwegian => format!("{day}. {} {year}", NORWEGIAN.get(month)?),
        })
    }

    /// A number as people write it.
    pub fn number(self, number: f64) -> String {
        let text = number.to_string();
        match self {
            Self::English => text,
            Self::Norwegian => text.replace('.', ","),
        }
    }

    /// The size of a file as people write it. Two digits are enough to compare by.
    pub fn size(self, bytes: u64) -> String {
        const STEP: u64 = 1024;
        let (kilo, point) = match self {
            Self::English => ("KB", '.'),
            Self::Norwegian => ("kB", ','),
        };
        let mut unit = (STEP, kilo);
        for next in [(STEP.pow(2), "MB"), (STEP.pow(3), "GB"), (STEP.pow(4), "TB")] {
            // So close to the next unit that it would be rounded up to it.
            if bytes + unit.0 / 2 >= next.0 {
                unit = next;
            }
        }
        let (whole, name) = unit;
        let tenths = (bytes * 10 + whole / 2) / whole;
        if tenths < 100 && whole > STEP && !tenths.is_multiple_of(10) {
            return format!("{}{point}{} {name}", tenths / 10, tenths % 10);
        }
        // Nothing but an empty file is no size at all.
        let round = ((bytes + whole / 2) / whole).max(u64::from(bytes > 0));
        format!("{round} {name}")
    }

    fn bundle(self) -> &'static Bundle {
        match self {
            Self::English => &ENGLISH,
            Self::Norwegian => &NORWEGIAN,
        }
    }

    /// A text by its name, or what is wrong.
    pub fn text(self, name: &str, args: &FluentArgs<'_>) -> Result<String, String> {
        let tag = self.tag();
        let pattern = self
            .bundle()
            .get_message(name)
            .and_then(|message| message.value())
            .ok_or_else(|| format!("no text is called {name:?} in {tag}"))?;
        let mut errors = Vec::new();
        let text = self.bundle().format_pattern(pattern, Some(args), &mut errors);
        if errors.is_empty() {
            Ok(text.into_owned())
        } else {
            Err(format!("the text {name:?} in {tag}: {errors:?}"))
        }
    }

    /// A text for a script, which fills in what it knows: `{name}` stands where the name goes.
    pub fn with_gaps(self, name: &str) -> Result<String, String> {
        let gaps = [
            "at",
            "character",
            "count",
            "field",
            "free",
            "host",
            "kind",
            "level",
            "line",
            "most",
            "name",
            "names",
            "number",
            "on",
            "places",
            "plugin",
            "typed",
            "where",
            "why",
            "width",
            "words",
        ]
        .map(|gap| (gap, format!("{{{gap}}}")));
        self.text(name, &FluentArgs::from_iter(gaps))
    }

    /// The function `t` for templates. What it returns is plain text, so the template escapes it.
    pub fn for_templates(self) -> Value {
        Value::from_function(move |name: &str, options: Kwargs| {
            let mut args = FluentArgs::new();
            for key in options.args() {
                let value: Value = options.get(key)?;
                args.set(
                    key.to_owned(),
                    match f64::try_from(value.clone()) {
                        Ok(number) => FluentValue::from(number),
                        Err(_) => FluentValue::from(value.to_string()),
                    },
                );
            }
            self.text(name, &args)
                .map_err(|problem| Error::new(ErrorKind::InvalidOperation, problem))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_browser_chooses_the_language() {
        for (accepted, language) in [
            ("nb-NO,nb;q=0.9,en;q=0.8", Language::Norwegian),
            ("no", Language::Norwegian),
            ("nn;q=0.4, en-GB;q=0.8", Language::English),
            ("de, nb;q=0.2", Language::Norwegian),
            ("en;q=0, nb;q=0.1", Language::Norwegian),
            ("de", Language::English),
            ("", Language::English),
            ("nb;q=nonsense", Language::English),
        ] {
            assert_eq!(Language::preferred(accepted), language, "{accepted:?}");
        }
    }

    #[test]
    fn a_size_is_written_as_in_the_language() {
        for (bytes, english, norwegian) in [
            (0, "0 KB", "0 kB"),
            (1, "1 KB", "1 kB"),
            (1_600, "2 KB", "2 kB"),
            (900 << 10, "900 KB", "900 kB"),
            ((1 << 20) - 1, "1 MB", "1 MB"),
            ((1 << 20) + (1 << 19), "1.5 MB", "1,5 MB"),
            (10 << 20, "10 MB", "10 MB"),
            ((68 << 20) + 700_000, "69 MB", "69 MB"),
            ((1 << 30) - 1, "1 GB", "1 GB"),
            ((12 << 30) / 10, "1.2 GB", "1,2 GB"),
            (3 << 40, "3 TB", "3 TB"),
        ] {
            assert_eq!(Language::English.size(bytes), english);
            assert_eq!(Language::Norwegian.size(bytes), norwegian);
        }
    }

    #[test]
    fn a_day_is_written_as_in_the_language() {
        let date = |language: Language, time| language.date(time);
        assert_eq!(
            date(Language::English, "2026-12-02T08:00:00Z").as_deref(),
            Some("2 Dec 2026")
        );
        assert_eq!(
            date(Language::Norwegian, "2026-12-02T08:00:00Z").as_deref(),
            Some("2. des. 2026")
        );
        for nonsense in ["", "2026-13-01T", "2026-00-01T", "yesterday, or so"] {
            assert_eq!(date(Language::English, nonsense), None, "{nonsense:?}");
        }
    }
}
