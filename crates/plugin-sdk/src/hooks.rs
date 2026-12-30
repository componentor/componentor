//! The hooks: the moments where the site asks a plugin (record 0018, Decisions 11 to 17).
//!
//! A plugin says in `plugin.json` which hooks it has, and which of its functions each one calls:
//!
//! ```json
//! "hooks": { "the_title": { "function": "titles", "order": 10 } }
//! ```
//!
//! The function is written for one thing. [`the_title`] and the others here make it fit for many at once, because the site
//! sends all the titles of a list in one call:
//!
//! ```
//! use componentor_plugin_sdk::hooks::the_title;
//! use componentor_plugin_sdk::plugin;
//!
//! plugin! {
//!     "titles" => the_title(|title| Ok(title.title.replace("...", "…"))),
//! }
//! ```
//!
//! There are four kinds:
//!
//! - **Filters** change something on its way to a visitor. When one fails, the site uses what it had.
//! - **Checks** come before something is written, and may say no with a [reason](Verdict). When one doesn't answer, that is a no too.
//! - **Actions** hear what has [happened](Happened). When one fails, the site tries again, further and further apart, for
//!   a day. So the same thing can come twice, and later than something newer. It has the same number each time.
//! - **Jobs** are done by one plugin, the first in order. The site keeps what there is to do, and tries again for as long as
//!   the plugin [asks](Sent::Later).
//!
//! Everything here is also in `docs/api/hooks.md`, which is made from it. New fields may come, and the old ones stay.

use std::fmt::Write as _;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Error;

/// What a hook is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Filter,
    Check,
    Action,
    Job,
}

/// Every hook that there is, in the order in which they're shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Hook {
    TheTitle,
    TheExcerpt,
    TheContent,
    DocumentTitle,
    HeadTags,
    PrePublishPost,
    PreTrashPost,
    SavePost,
    PublishPost,
    UnpublishPost,
    TrashedPost,
    DeletedPost,
    SendEmail,
}

/// An entry, as far as everybody may know it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    /// Such as `post` or `page`.
    #[serde(rename = "type")]
    pub ty: String,
    /// Such as `en`.
    pub language: String,
    /// Where visitors find it, such as `/about/history`. Not when they can't.
    pub address: Option<String>,
}

/// The title of an entry, on its page or in a list. The answer is the title to show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Title {
    pub entry: Entry,
    pub title: String,
}

/// The start of an entry in a list, and what search engines show of it. The answer is the text to show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Excerpt {
    pub entry: Entry,
    pub excerpt: String,
}

/// What is on the page of an entry, as its elements. The answer is the page to show, in the same form. It can only show
/// pictures that were on it already.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Content {
    pub entry: Entry,
    pub page: Value,
}

/// One page of the site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page {
    /// The name of the site.
    pub site: String,
    pub language: String,
    /// Its whole address, such as `https://example.com/about`.
    pub address: String,
    /// The entry on it. The front page has none.
    pub entry: Option<Entry>,
    /// When the entry was published, in milliseconds since 1970.
    pub published_at: Option<i64>,
}

/// What a browser shows in the tab. The answer is what it shows instead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentTitle {
    pub page: Page,
    pub title: String,
}

/// What is in the head of a page for search engines and those who show a link to it. The answer is all of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Head {
    pub page: Page,
    /// Those of the site, and what other plugins have made of them.
    pub tags: Vec<Tag>,
}

/// One thing in the head of a page. The site writes the HTML.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tag", rename_all = "kebab-case")]
pub enum Tag {
    /// `<meta name>`, such as `description` or `robots`.
    Meta { name: String, content: String },
    /// `<meta property>`, such as `og:title`.
    Property { property: String, content: String },
    /// `<link>`: `canonical`, `alternate`, `author`, `license`, `me`, `next` or `prev`.
    Link {
        rel: String,
        href: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hreflang: Option<String>,
    },
    /// Structured data, as JSON-LD.
    Data { data: Value },
}

/// An entry that somebody wants to publish or move to the trash, as it will be then.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Asked {
    pub entry: Entry,
    pub title: String,
    /// All of its text, without the elements.
    pub text: String,
}

/// What a check says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Yes,
    /// With the reason, for the person who asked.
    No(String),
}

/// Something that has happened to an entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Happened {
    /// It's the same when this comes again, and newer things have higher ones. 0 when the site only tries the plugin.
    pub number: i64,
    /// When, in milliseconds since 1970.
    pub at: i64,
    /// Of the entry.
    pub id: String,
    /// The entry as it is by now. Nothing when it's gone.
    pub entry: Option<Entry>,
    /// Its title, when everybody can read it.
    pub title: Option<String>,
}

/// An email that the site wants to send to one person. Who it's from is up to the plugin and its settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Email {
    /// The same each time this email is tried, and never used for another: letters, digits, `-` and `_`. Empty when the site
    /// only tries the plugin, and then nothing is sent.
    pub id: String,
    /// The name of the site.
    pub site: String,
    /// The address of the person.
    pub to: String,
    /// The name of the person, if it's known.
    pub name: Option<String>,
    pub subject: String,
    pub text: String,
    pub html: Option<String>,
}

/// What became of an [`Email`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sent {
    /// Whoever sends it has taken it.
    Accepted,
    /// Not now. The site keeps it, and tries again.
    Later {
        /// How many seconds to wait, if the other server said so.
        after: Option<u64>,
        /// Why, without an address or a part of the email. The page of the plugin shows it.
        why: String,
        /// Nothing helps until a person changes something, such as a key.
        needs_a_person: bool,
    },
    /// This one will never be taken, with the reason.
    Refused(String),
}

/// Make a function for one of many into one for all of them. When it fails for one, the call has failed.
pub fn each<One, Answer>(
    function: impl Fn(One) -> Result<Answer, Error>,
) -> impl FnOnce(Vec<One>) -> Result<Vec<Answer>, Error> {
    move |all| all.into_iter().map(function).collect()
}

/// The same for what has happened. When the site only tries the plugin, the function isn't called: nothing has happened.
fn heard(function: impl Fn(Happened) -> Result<(), Error>) -> impl FnOnce(Vec<Happened>) -> Result<Vec<()>, Error> {
    move |all| {
        let real = all.into_iter().filter(|happened| happened.number > 0);
        real.map(function).collect()
    }
}

macro_rules! filters {
    ($($(#[$about:meta])* $name:ident: $one:ty => $answer:ty;)*) => {$(
        $(#[$about])*
        pub fn $name(
            function: impl Fn($one) -> Result<$answer, Error>,
        ) -> impl FnOnce(Vec<$one>) -> Result<Vec<$answer>, Error> {
            each(function)
        }
    )*};
}

filters! {
    /// For the filter `the_title`.
    the_title: Title => String;
    /// For the filter `the_excerpt`.
    the_excerpt: Excerpt => String;
    /// For the filter `the_content`.
    the_content: Content => Value;
    /// For the filter `document_title`.
    document_title: DocumentTitle => String;
    /// For the filter `head_tags`.
    head_tags: Head => Vec<Tag>;
    /// For the check `pre_publish_post`.
    pre_publish_post: Asked => Verdict;
    /// For the check `pre_trash_post`.
    pre_trash_post: Asked => Verdict;
}

/// For the job `send_email`. When the site only tries the plugin, the function isn't called.
pub fn send_email(
    function: impl Fn(Email) -> Result<Sent, Error>,
) -> impl FnOnce(Vec<Email>) -> Result<Vec<Sent>, Error> {
    each(move |email: Email| match email.id.is_empty() {
        true => Ok(Sent::Accepted),
        false => function(email),
    })
}

macro_rules! actions {
    ($($(#[$about:meta])* $name:ident;)*) => {$(
        $(#[$about])*
        pub fn $name(
            function: impl Fn(Happened) -> Result<(), Error>,
        ) -> impl FnOnce(Vec<Happened>) -> Result<Vec<()>, Error> {
            heard(function)
        }
    )*};
}

actions! {
    /// For the action `save_post`.
    save_post;
    /// For the action `publish_post`.
    publish_post;
    /// For the action `unpublish_post`.
    unpublish_post;
    /// For the action `trashed_post`.
    trashed_post;
    /// For the action `deleted_post`.
    deleted_post;
}

/// What the site and the documentation know about a hook.
struct About {
    name: &'static str,
    kind: Kind,
    /// When it's called, and what for.
    text: &'static str,
    /// The type of what comes and of what goes back, for each.
    types: (&'static str, &'static str),
}

const HAPPENED: (&str, &str) = ("Happened", "()");

impl Hook {
    pub const ALL: [Self; 13] = [
        Self::TheTitle,
        Self::TheExcerpt,
        Self::TheContent,
        Self::DocumentTitle,
        Self::HeadTags,
        Self::PrePublishPost,
        Self::PreTrashPost,
        Self::SavePost,
        Self::PublishPost,
        Self::UnpublishPost,
        Self::TrashedPost,
        Self::DeletedPost,
        Self::SendEmail,
    ];

    const fn about(self) -> About {
        let (name, kind, text, types) = match self {
            Self::TheTitle => (
                "the_title",
                Kind::Filter,
                "The title of a published entry, on its page and in lists of entries. Not in menus, and not in `/llms.txt`.",
                ("Title", "String"),
            ),
            Self::TheExcerpt => (
                "the_excerpt",
                Kind::Filter,
                "The start of a published entry in lists, and its description for search engines, unless somebody has written \
                 one.",
                ("Excerpt", "String"),
            ),
            Self::TheContent => (
                "the_content",
                Kind::Filter,
                "What is on the page of a published entry, as its elements. A page of more than 1 MB isn't sent.",
                ("Content", "Value"),
            ),
            Self::DocumentTitle => (
                "document_title",
                Kind::Filter,
                "What a browser shows in the tab, on the front page and the pages of entries.",
                ("DocumentTitle", "String"),
            ),
            Self::HeadTags => (
                "head_tags",
                Kind::Filter,
                "What is in the head of those pages for search engines and for those who show a link. The site writes the \
                 HTML, so nothing in it can run or load anything.",
                ("Head", "Vec<Tag>"),
            ),
            Self::PrePublishPost => (
                "pre_publish_post",
                Kind::Check,
                "Before an entry is published, and before what is published of it changes. Also when that comes from undoing \
                 something.",
                ("Asked", "Verdict"),
            ),
            Self::PreTrashPost => (
                "pre_trash_post",
                Kind::Check,
                "Before an entry is moved to the trash.",
                ("Asked", "Verdict"),
            ),
            Self::SavePost => (
                "save_post",
                Kind::Action,
                "An entry was made or changed, also when only its working copy was. While somebody writes, this comes often.",
                HAPPENED,
            ),
            Self::PublishPost => (
                "publish_post",
                Kind::Action,
                "An entry was published, or what is published of it has changed. It comes after `save_post`.",
                HAPPENED,
            ),
            Self::UnpublishPost => (
                "unpublish_post",
                Kind::Action,
                "An entry was taken off the site, and is a draft again.",
                HAPPENED,
            ),
            Self::TrashedPost => (
                "trashed_post",
                Kind::Action,
                "An entry was moved to the trash.",
                HAPPENED,
            ),
            Self::DeletedPost => ("deleted_post", Kind::Action, "An entry was deleted for good.", HAPPENED),
            Self::SendEmail => (
                "send_email",
                Kind::Job,
                "The site wants to send an email, such as an invitation. The function gets all of it.",
                ("Email", "Sent"),
            ),
        };
        About {
            name,
            kind,
            text,
            types,
        }
    }

    /// As it's written in `plugin.json`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        self.about().name
    }

    #[must_use]
    pub fn find(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|hook| hook.name() == name)
    }

    #[must_use]
    pub const fn kind(self) -> Kind {
        self.about().kind
    }

    /// What the site sends to see whether a plugin can do this, and an example for whoever writes one.
    #[must_use]
    pub fn example(self) -> Value {
        let entry = json!({ "id": "01980000-0000-7000-8000-000000000000", "type": "post", "language": "en",
            "address": "/post/our-bread" });
        let page = json!({ "site": "The bakery", "language": "en", "address": "https://example.com/post/our-bread",
            "entry": entry, "published_at": 1_798_000_000_000_i64 });
        match self {
            Self::TheTitle => json!([{ "entry": entry, "title": "Our bread" }]),
            Self::TheExcerpt => json!([{ "entry": entry, "excerpt": "We bake it every morning." }]),
            Self::TheContent => json!([{ "entry": entry, "page": { "format": 1, "root": [{ "id": "paragraph1",
                "type": "core/paragraph", "version": 1, "props": { "text": "We bake it every morning." } }] } }]),
            Self::DocumentTitle => json!([{ "page": page, "title": "Our bread · The bakery" }]),
            Self::HeadTags => json!([{ "page": page, "tags": [
                { "tag": "meta", "name": "description", "content": "We bake it every morning." },
                { "tag": "link", "rel": "canonical", "href": "https://example.com/post/our-bread" },
                { "tag": "property", "property": "og:title", "content": "Our bread" },
            ] }]),
            Self::PrePublishPost | Self::PreTrashPost => {
                json!([{ "entry": entry, "title": "Our bread", "text": "We bake it every morning." }])
            }
            Self::SendEmail => json!([{ "id": "", "site": "The bakery", "to": "ann@example.com", "name": "Ann Berg",
                "subject": "Our bread", "text": "We bake it every morning.", "html": null }]),
            Self::DeletedPost => json!([{ "number": 0, "at": 1_798_000_000_000_i64, "id": entry["id"], "entry": null,
                "title": null }]),
            Self::SavePost | Self::PublishPost | Self::UnpublishPost | Self::TrashedPost => {
                json!([{ "number": 0, "at": 1_798_000_000_000_i64, "id": entry["id"], "entry": entry,
                    "title": "Our bread" }])
            }
        }
    }

    /// An example of what a plugin answers to [that](Self::example).
    #[must_use]
    pub fn example_answer(self) -> Value {
        let example = self.example();
        match self {
            Self::TheTitle => json!(["Our fresh bread"]),
            Self::TheExcerpt => json!(["We bake it every morning, with rye."]),
            Self::TheContent => json!([example[0]["page"]]),
            Self::DocumentTitle => json!(["Our bread, from The bakery"]),
            Self::HeadTags => json!([[
                { "tag": "meta", "name": "robots", "content": "noindex" },
                { "tag": "data", "data": { "@context": "https://schema.org", "@type": "Bakery" } },
            ]]),
            Self::PrePublishPost => json!([{ "no": "It has no picture." }]),
            Self::PreTrashPost => json!(["yes"]),
            Self::SendEmail => json!([{ "later": { "after": 60, "why": "The mail server is busy.",
                "needs_a_person": false } }]),
            _ => json!([null]),
        }
    }

    /// Whether an answer to the [example](Self::example) is one: a list with one of the right kind.
    ///
    /// # Errors
    ///
    /// Says what is wrong with it.
    pub fn read_answer(self, answer: Value) -> Result<(), Error> {
        fn one<T: DeserializeOwned>(answer: Value) -> Result<(), Error> {
            let all: Vec<T> = serde_json::from_value(answer)?;
            (all.len() == 1)
                .then_some(())
                .ok_or_else(|| Error::new(format!("it got one, and answered with {}", all.len())))
        }
        match self {
            Self::TheTitle | Self::TheExcerpt | Self::DocumentTitle => one::<String>(answer),
            Self::TheContent => one::<Value>(answer),
            Self::HeadTags => one::<Vec<Tag>>(answer),
            Self::PrePublishPost | Self::PreTrashPost => one::<Verdict>(answer),
            Self::SendEmail => one::<Sent>(answer),
            // Nobody reads what comes of an action.
            _ => Ok(()),
        }
    }
}

/// `docs/api/hooks.md`.
#[must_use]
pub fn documentation() -> String {
    let mut text = "# Hooks\n\n\
        This page is made from the code, by the tests of `componentor-plugin-sdk`. Until version 1.0, hooks may change.\n\n\
        A plugin says in `plugin.json` which hooks it has, which of its functions each one calls, and its place among other \
        plugins. The lowest `order` comes first, and among equals the name of the plugin decides. Without one it's 10.\n\n\
        ```json\n\"hooks\": { \"the_title\": { \"function\": \"titles\", \"order\": 10 } }\n```\n\n\
        **Every call has a list,** and the answer has one thing for each in it, in the same order. The SDK makes a function \
        for one fit:\n\n\
        ```rust\nplugin! {\n    \"titles\" => the_title(|title| Ok(title.title.replace(\"...\", \"…\"))),\n}\n```\n\n\
        Before a plugin is used, the site calls each of its hooks once with the example that is here.\n"
        .to_owned();
    for (kind, title, about) in [
        (
            Kind::Filter,
            "Filters",
            "They change something on its way to a visitor. When a plugin fails, takes too long or answers something else, \
             the site uses what it had. Previews in the dashboard show pages without them.",
        ),
        (
            Kind::Check,
            "Checks",
            "They come before something is written, and may say no with a reason. When a plugin doesn't answer or is paused, \
             that is a no too, and the person reads which plugin it was.",
        ),
        (
            Kind::Action,
            "Actions",
            "They hear what has happened, within seconds. When a plugin fails, the site tries again, further and further \
             apart, for a day. So the same thing can come twice, with the same `number`, and later than something newer. A \
             plugin doesn't hear what it did itself. When it's turned on again, it hears what happens from then on. The site \
             only tries it when `number` is 0, and the SDK doesn't call your function then.",
        ),
        (
            Kind::Job,
            "Jobs",
            "One plugin does each, the first in order. The site keeps what there is to do, and tries again for three days when \
             a plugin asks for that, fails or isn't there. Without a plugin for it, the site does without.",
        ),
    ] {
        let _ = write!(text, "\n## {title}\n\n{about}\n");
        for hook in Hook::ALL.into_iter().filter(|hook| hook.kind() == kind) {
            let About {
                name,
                text: when,
                types,
                ..
            } = hook.about();
            // Other packages in the same build decide whether an object keeps its order.
            let pretty = |mut value: Value| {
                value.sort_all_objects();
                serde_json::to_string_pretty(&value).unwrap_or_default()
            };
            let _ = write!(
                text,
                "\n### `{name}`\n\n{when}\n\n`{}` → `{}`\n\nIt gets:\n\n```json\n{}\n```\n",
                types.0,
                types.1,
                pretty(hook.example())
            );
            if kind != Kind::Action {
                let answer = pretty(hook.example_answer());
                let _ = write!(text, "\nIt answers, for example:\n\n```json\n{answer}\n```\n");
            }
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inside;

    /// The declared shape of each: its example goes in and comes out as it is, and so does what is answered.
    #[test]
    fn every_hook_has_a_shape_and_its_examples_fit() {
        fn same<T: Serialize + DeserializeOwned>(value: &Value) {
            let all: Vec<T> = serde_json::from_value(value.clone()).unwrap();
            assert_eq!(&serde_json::to_value(all).unwrap(), value);
        }
        for hook in Hook::ALL {
            assert_eq!(Hook::find(hook.name()), Some(hook));
            let example = hook.example();
            match hook {
                Hook::TheTitle => same::<Title>(&example),
                Hook::TheExcerpt => same::<Excerpt>(&example),
                Hook::TheContent => same::<Content>(&example),
                Hook::DocumentTitle => same::<DocumentTitle>(&example),
                Hook::HeadTags => same::<Head>(&example),
                Hook::PrePublishPost | Hook::PreTrashPost => same::<Asked>(&example),
                Hook::SendEmail => same::<Email>(&example),
                _ => same::<Happened>(&example),
            }
            hook.read_answer(hook.example_answer()).unwrap();
            if hook.kind() != Kind::Action {
                assert!(hook.read_answer(json!([])).is_err(), "{hook:?}");
                assert!(hook.read_answer(json!("text")).is_err(), "{hook:?}");
            }
        }
        assert_eq!(Hook::find("the_price"), None);
    }

    #[test]
    fn a_function_for_one_answers_for_all() {
        let shout = the_title(|title| Ok(title.title.to_uppercase()));
        let entry = &Hook::TheTitle.example()[0]["entry"];
        let two = json!([{ "entry": entry, "title": "a" }, { "entry": entry, "title": "b" }]);
        let said = inside::run(shout, two).unwrap();
        assert_eq!(
            inside::read::<Vec<String>>(&said),
            Ok(Ok(vec!["A".to_owned(), "B".to_owned()]))
        );
        // One that fails is all of them.
        let picky = pre_publish_post(|asked| Err(Error::new(asked.title)));
        assert_eq!(
            inside::run(picky, Hook::PrePublishPost.example()),
            Err(Error::new("Our bread"))
        );
    }

    #[test]
    fn trying_an_action_does_nothing() {
        let fails = || save_post(|happened| Err(Error::new(happened.id)));
        let mut example = Hook::SavePost.example();
        assert!(inside::run(fails(), example.clone()).is_ok());
        example[0]["number"] = json!(7);
        assert!(inside::run(fails(), example).is_err());
        // Nor does trying to send an email send one.
        let sends = || send_email(|email| Err(Error::new(email.to)));
        let mut example = Hook::SendEmail.example();
        assert!(inside::run(sends(), example.clone()).is_ok());
        example[0]["id"] = json!("a1");
        assert!(inside::run(sends(), example).is_err());
    }

    /// To make it again: `UPDATE_API_DOCS=1 cargo test -p componentor-plugin-sdk`.
    #[test]
    fn the_documentation_is_up_to_date() {
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/api/hooks.md");
        if std::env::var_os("UPDATE_API_DOCS").is_some() {
            std::fs::write(file, documentation()).unwrap();
        }
        let written = std::fs::read_to_string(file).unwrap_or_default();
        assert!(
            written == documentation(),
            "docs/api/hooks.md is out of date. Run this test with UPDATE_API_DOCS=1"
        );
    }
}
