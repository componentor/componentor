//! Templates: what is around the content of every page, made in the builder (record 0005, decisions 22 and 23).
//!
//! A template is an entry of a type that only the program has. So it has drafts, history, languages and rights as every other
//! entry has, and nothing here repeats any of that. It has no address, and visitors only see it around something else.

mod rules;

use std::collections::BTreeMap;

pub use rules::{On, Rule, Spot, WHERE};

use super::post_type::{Editor, PostType};
use super::{Post, PostStatus};
use crate::query::{MAX_LIMIT, Query};
use crate::record::{Kind, Scalar};
use crate::schema::{Choice, Field, FieldType};
use crate::{Id, LanguageTag};

/// The type that templates have. No site can have made one with this name, because those begin with a letter.
pub const TYPE: &str = "_template";
/// The field that says which part of a page it is.
pub const PART: &str = "part";

/// The field of a header that says whether it stays at the top of the window.
pub const STAYS: &str = "stays";

/// What a template can be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Part {
    /// What is above the content of every page.
    Header,
    /// What is below it.
    Footer,
    /// What is around the content of a post, a page or another entry.
    Single,
    /// The newest posts, at the front page or at an address of their own.
    List,
    /// The page for an address with nothing at it.
    NotFound,
}

impl Part {
    /// All of them, in the order that people see them.
    pub const ALL: [Self; 5] = [Self::Header, Self::Footer, Self::Single, Self::List, Self::NotFound];

    /// Its name in the database and the API.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Header => "header",
            Self::Footer => "footer",
            Self::Single => "single",
            Self::List => "list",
            Self::NotFound => "not_found",
        }
    }

    /// The part with this name.
    #[must_use]
    pub fn find(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|part| part.as_str() == name)
    }

    /// Whether it's between the header and the footer.
    #[must_use]
    pub const fn is_main(self) -> bool {
        !matches!(self, Self::Header | Self::Footer)
    }

    /// What a template is, by its fields.
    #[must_use]
    pub fn of(fields: &serde_json::Map<String, serde_json::Value>) -> Option<Self> {
        Self::find(fields.get(PART)?.as_str()?)
    }
}

/// Whether a header with these fields stays at the top of the window while somebody reads on.
#[must_use]
pub fn stays(fields: &serde_json::Map<String, serde_json::Value>) -> bool {
    Part::of(fields) == Some(Part::Header) && fields.get(STAYS).and_then(serde_json::Value::as_bool) == Some(true)
}

/// The type, for the lists of types. It's hidden: it has a page of its own in the dashboard, and no address.
#[must_use]
pub fn post_type() -> PostType {
    PostType {
        name: TYPE.to_owned(),
        label: String::new(),
        hierarchical: false,
        only_inside: false,
        hidden: true,
        editor: Editor::Builds,
    }
}

/// Its fields besides the page.
pub(super) fn fields() -> Vec<Field> {
    let choice = |part: Part| Choice {
        value: part.as_str().into(),
        label: part.as_str().into(),
    };
    let ty = FieldType::Select {
        choices: Part::ALL.map(choice).into(),
        multiple: false,
    };
    let named = |names: &[&str]| FieldType::Select {
        choices: names
            .iter()
            .map(|name| Choice {
                value: (*name).into(),
                label: (*name).into(),
            })
            .collect(),
        multiple: false,
    };
    let text = FieldType::Text {
        multiline: false,
        max_length: Some(100),
    };
    let rows = FieldType::Repeater {
        fields: vec![
            Field::new("does", named(&["show", "hide"])),
            Field::new(
                "what",
                named(&["site", "front", "type", "entry", "not_found", "language"]),
            ),
            Field::new("of", text),
        ],
        min: None,
        max: Some(50),
    };
    vec![
        Field {
            required: true,
            same_in_every_language: true,
            ..Field::new(PART, ty)
        },
        Field {
            same_in_every_language: true,
            ..Field::new(STAYS, FieldType::TrueFalse)
        },
        Field {
            same_in_every_language: true,
            ..Field::new(WHERE, rows)
        },
    ]
}

/// Every template that visitors see something of.
pub(crate) fn published() -> Query {
    Query::new(Kind::Post)
        .column_eq("type", Scalar::Text(TYPE.into()))
        .column_eq("status", Scalar::Text(PostStatus::Publish.as_str().into()))
        .limit(MAX_LIMIT)
}

/// Which of the published templates of a part counts on each of these pages, each in a language.
#[must_use]
pub fn seen(
    posts: &[Post],
    part: Part,
    pages: &[(Spot, LanguageTag)],
    main: &LanguageTag,
) -> BTreeMap<(Spot, LanguageTag), Id> {
    let mut there: BTreeMap<&LanguageTag, Vec<Post>> = BTreeMap::new();
    let mut seen = BTreeMap::new();
    for (spot, tag) in pages.iter().filter(|(spot, _)| part.can_be_on(spot)) {
        let posts = there
            .entry(tag)
            .or_insert_with(|| in_language(posts.to_vec(), tag, main));
        if let Some(id) = choose(posts, part, spot, tag) {
            seen.insert((spot.clone(), tag.clone()), id);
        }
    }
    seen
}

/// Why one template is on a page and not another whose rules are about it too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Because {
    /// Its rules say more exactly where it is.
    Exact,
    /// It's only for this language.
    Language,
    /// It was published later.
    Later,
}

/// What is on a page in the place of the template `id`, and why. `None` when that one is there itself, and when its rules
/// aren't about this page.
#[must_use]
pub fn instead_of(posts: &[Post], id: Id, spot: &Spot, tag: &LanguageTag, main: &LanguageTag) -> Option<(Id, Because)> {
    let posts = in_language(posts.to_vec(), tag, main);
    let this = posts.iter().find(|post| post.id == id)?;
    let part = Part::of(&this.fields)?;
    let rank = |post: &Post| rules::rank(part, &Rule::all(&post.fields), spot, tag);
    let own = rank(this)?;
    let there = choose(&posts, part, spot, tag).filter(|there| *there != id)?;
    let there = posts.iter().find(|post| post.id == there)?;
    Some((there.id, rank(there)?.over(own)))
}

/// Whether a template with these fields would be on a page, if it were the only one.
#[must_use]
pub fn is_on(fields: &serde_json::Map<String, serde_json::Value>, spot: &Spot, tag: &LanguageTag) -> bool {
    Part::of(fields).is_some_and(|part| rules::rank(part, &Rule::all(fields), spot, tag).is_some())
}

/// The version of each template for a page in the language `tag`. One that nobody has translated is there in the main
/// language, because a page without a header is worse than one in another language (record 0005, decision 12).
pub(crate) fn in_language(posts: Vec<Post>, tag: &LanguageTag, main: &LanguageTag) -> Vec<Post> {
    let rank = |post: &Post| (post.language != *tag, post.language != *main, post.id);
    let mut posts = posts;
    posts.sort_by_key(|post| (post.translation_group, rank(post)));
    posts.dedup_by_key(|post| post.translation_group);
    posts
}

/// The template of a part on a page. Of several, the one whose rules say most about it, and of two that say as much, the one
/// that was published last.
pub(crate) fn choose(posts: &[Post], part: Part, spot: &Spot, tag: &LanguageTag) -> Option<Id> {
    let of_part = posts.iter().filter(|post| Part::of(&post.fields) == Some(part));
    let ranked = of_part.filter_map(|post| Some((rules::rank(part, &Rule::all(&post.fields), spot, tag)?, post)));
    ranked
        .max_by_key(|(rank, post)| (*rank, post.published_at, post.id))
        .map(|(_, post)| post.id)
}
