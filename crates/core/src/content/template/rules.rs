//! Where a template is used, and which of several counts (record 0005, decision 23).
//!
//! A rule says that the template is there, or that it isn't: on the whole site, on the front page, on everything of a type, on
//! one page, or where nothing is found. What says more counts before what says less: one page before a type, and a type before
//! the whole site. Of two that say as much, the one that takes the template away counts. A rule about a language is beside
//! those: with one, the template is only there in that language, or anywhere but in it.
//!
//! Without a rule, a template is everywhere where one of its kind can be.

use serde_json::{Map, Value as Json, json};

use super::{Because, Part};
use crate::{Id, LanguageTag};

/// The field with the rules.
pub const WHERE: &str = "where";

/// What a rule is about.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum On {
    /// Every page there is.
    Site,
    /// The front page: whatever is at the address of the site itself.
    Front,
    /// Every entry of a type.
    Type(String),
    /// One entry, in all of its languages: its translation group.
    Entry(Id),
    /// The page for an address with nothing at it.
    NotFound,
    /// Everything in a language.
    Language(LanguageTag),
}

/// One rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    /// Whether the template is there. Otherwise it isn't.
    pub is_there: bool,
    /// Where.
    pub on: On,
}

/// A page that visitors can see.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Spot {
    /// The front page, with the newest posts.
    Front,
    /// The front page when it's a page that somebody chose (record 0017): its translation group.
    Chosen(Id),
    /// The newest posts at an address of their own, because a page is the front page.
    Posts,
    /// An entry: its type, and its translation group. `None` is one that no rule is about.
    Entry(String, Option<Id>),
    /// Where nothing is found.
    NotFound,
}

/// How much a template says about a page. More is before less.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Rank(u8, bool);

impl Rank {
    /// Why this one counts, and not one that says `less`.
    pub(super) fn over(self, less: Self) -> Because {
        if self.0 > less.0 {
            Because::Exact
        } else if self.1 && !less.1 {
            Because::Language
        } else {
            Because::Later
        }
    }
}

impl On {
    fn names(&self) -> (&'static str, Option<String>) {
        match self {
            Self::Site => ("site", None),
            Self::Front => ("front", None),
            Self::Type(name) => ("type", Some(name.clone())),
            Self::Entry(group) => ("entry", Some(group.to_string())),
            Self::NotFound => ("not_found", None),
            Self::Language(tag) => ("language", Some(tag.to_string())),
        }
    }

    /// Read `what` and `of` of a rule.
    #[must_use]
    pub fn read(what: &str, of: &str) -> Option<Self> {
        Some(match what {
            "site" => Self::Site,
            "front" => Self::Front,
            "type" if !of.is_empty() => Self::Type(of.to_owned()),
            "entry" => Self::Entry(of.parse().ok()?),
            "not_found" => Self::NotFound,
            "language" => Self::Language(of.parse().ok()?),
            _ => return None,
        })
    }

    /// How much it says of a page. `None` when it's about others.
    fn rank(&self, spot: &Spot) -> Option<u8> {
        match (self, spot) {
            (Self::Site, _) => Some(1),
            // It's one page, and no type has only that.
            (Self::Front, Spot::Front | Spot::Chosen(_)) => Some(3),
            (Self::NotFound, Spot::NotFound) => Some(2),
            (Self::Type(ty), Spot::Chosen(_)) if ty == "page" => Some(2),
            (Self::Entry(group), Spot::Chosen(of)) if group == of => Some(3),
            (Self::Type(ty), Spot::Entry(of, _)) if ty == of => Some(2),
            (Self::Entry(group), Spot::Entry(_, Some(of))) if group == of => Some(3),
            _ => None,
        }
    }
}

impl Rule {
    /// The rules in the fields of a template. One that this version can't read isn't among them.
    #[must_use]
    pub fn all(fields: &Map<String, Json>) -> Vec<Self> {
        let rows = fields.get(WHERE).and_then(Json::as_array).into_iter().flatten();
        let text = |row: &Json, name: &str| row[name].as_str().unwrap_or_default().to_owned();
        rows.filter_map(|row| {
            Some(Self {
                is_there: text(row, "does") != "hide",
                on: On::read(&text(row, "what"), &text(row, "of"))?,
            })
        })
        .collect()
    }

    /// It as a row of the field.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let (what, of) = self.on.names();
        let mut json = json!({ "does": if self.is_there { "show" } else { "hide" }, "what": what });
        if let Some(of) = of {
            json["of"] = of.into();
        }
        json
    }
}

impl Part {
    /// Whether one of this kind can be on a page.
    #[must_use]
    pub const fn can_be_on(self, spot: &Spot) -> bool {
        match self {
            Self::Header | Self::Footer => true,
            Self::Single => matches!(spot, Spot::Entry(..) | Spot::Chosen(_)),
            Self::List => matches!(spot, Spot::Front | Spot::Posts),
            Self::NotFound => matches!(spot, Spot::NotFound),
        }
    }
}

/// How much `rules` say about a page in this language. `None` when the template isn't there.
pub(super) fn rank(part: Part, rules: &[Rule], spot: &Spot, tag: &LanguageTag) -> Option<Rank> {
    if !part.can_be_on(spot) {
        return None;
    }
    let languages = |is_there: bool| {
        let of_kind = rules.iter().filter(move |rule| rule.is_there == is_there);
        of_kind.filter_map(|rule| match &rule.on {
            On::Language(tag) => Some(tag),
            _ => None,
        })
    };
    let has_language = languages(true).next().is_some();
    if languages(false).any(|one| one == tag) || (has_language && !languages(true).any(|one| one == tag)) {
        return None;
    }
    let best = |is_there: bool| {
        let of_kind = rules.iter().filter(|rule| rule.is_there == is_there);
        of_kind.filter_map(|rule| rule.on.rank(spot)).max()
    };
    let names_a_place = rules
        .iter()
        .any(|rule| rule.is_there && !matches!(rule.on, On::Language(_)));
    let there = if names_a_place { best(true)? } else { 1 };
    (best(false).is_none_or(|not| not < there)).then_some(Rank(there, has_language))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(all: &[(&str, &str, &str)]) -> Vec<Rule> {
        let row = |(does, what, of): &(&str, &str, &str)| json!({ "does": does, "what": what, "of": of });
        let rows: Json = all.iter().map(row).collect();
        let fields = json!({ WHERE: rows });
        Rule::all(fields.as_object().unwrap())
    }

    const ABOUT: &str = "018f0000-0000-7000-8000-000000000001";

    fn is_on(all: &[(&str, &str, &str)], spot: &Spot, tag: &str) -> bool {
        rank(Part::Header, &rules(all), spot, &tag.parse().unwrap()).is_some()
    }

    #[test]
    fn what_says_more_counts() {
        let about = Spot::Entry("page".into(), Some(ABOUT.parse().unwrap()));
        let other = Spot::Entry("page".into(), None);
        assert!(is_on(&[], &about, "en"), "without a rule it's everywhere");
        let but_about = [("show", "type", "page"), ("hide", "entry", ABOUT)];
        assert!(is_on(&but_about, &other, "en") && !is_on(&but_about, &about, "en"));
        let only_about = [("hide", "type", "page"), ("show", "entry", ABOUT)];
        assert!(!is_on(&only_about, &other, "en") && is_on(&only_about, &about, "en"));
        assert!(!is_on(&only_about, &Spot::Front, "en"));
        // Only what it isn't on.
        assert!(is_on(&[("hide", "front", "")], &other, "en") && !is_on(&[("hide", "front", "")], &Spot::Front, "en"));
        // Of two that say as much, the one that takes it away.
        assert!(!is_on(
            &[("show", "front", ""), ("hide", "front", "")],
            &Spot::Front,
            "en"
        ));
    }

    #[test]
    fn the_front_page_is_whatever_is_there() {
        let chosen = Spot::Chosen(ABOUT.parse().unwrap());
        let front = [("show", "front", "")];
        assert!(is_on(&front, &chosen, "en") && is_on(&front, &Spot::Front, "en"));
        assert!(!is_on(&front, &Spot::Posts, "en") && is_on(&[], &Spot::Posts, "en"));
        // It's a page like the others too, and the rule about the front page says more.
        assert!(is_on(&[("show", "type", "page")], &chosen, "en") && is_on(&[("show", "entry", ABOUT)], &chosen, "en"));
        let not_there = [("show", "type", "page"), ("hide", "front", "")];
        assert!(!is_on(&not_there, &chosen, "en") && is_on(&not_there, &Spot::Entry("page".into(), None), "en"));
        assert!(is_on(&[("hide", "type", "page"), ("show", "front", "")], &chosen, "en"));
        let part = |part: Part, spot: &Spot| rank(part, &[], spot, &"en".parse().unwrap()).is_some();
        assert!(part(Part::Single, &chosen) && !part(Part::List, &chosen) && part(Part::List, &Spot::Posts));
    }

    #[test]
    fn a_language_is_beside_the_rest() {
        let post = Spot::Entry("post".into(), None);
        let not_there = [("show", "type", "post"), ("hide", "language", "nb")];
        assert!(is_on(&not_there, &post, "en") && !is_on(&not_there, &post, "nb"));
        let only_there = [("show", "language", "nb")];
        assert!(!is_on(&only_there, &post, "en") && is_on(&only_there, &Spot::NotFound, "nb"));
    }

    #[test]
    fn a_rule_is_kept_as_it_is_and_one_from_the_future_is_left_alone() {
        let all = rules(&[("show", "type", "post"), ("hide", "entry", ABOUT), ("show", "moon", "")]);
        assert_eq!(all.len(), 2);
        assert_eq!(
            all[1].to_json(),
            json!({ "does": "hide", "what": "entry", "of": ABOUT })
        );
        let part = |part: Part, spot: &Spot| rank(part, &[], spot, &"en".parse().unwrap()).is_some();
        assert!(!part(Part::Single, &Spot::Front) && part(Part::List, &Spot::Front));
        assert!(part(Part::NotFound, &Spot::NotFound) && !part(Part::NotFound, &Spot::Front));
    }
}
