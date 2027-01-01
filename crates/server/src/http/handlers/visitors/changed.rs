//! What plugins change of what visitors get (record 0018, Decision 11). Without a plugin at a hook, nothing is made for it.

use componentor_core::LanguageTag;
use componentor_core::content::Post;
use componentor_core::page::{About, Elements, FromPlugins, Given, Page, Value as Shows, Values, Wanted};
use componentor_core::visitors::Shown;
use componentor_plugin_sdk::hooks::{self, Content, DocumentTitle, Excerpt, Head, Hook, Tag, Title};
use laravel::http::{HeaderMap, Request};
use serde_json::Value;

use super::{MadeFor, tags};
#[cfg(unix)]
use crate::plugins::hooks::Filters;
#[cfg(not(unix))]
use nobody::Filters;

/// In characters.
const LONGEST: usize = 2_000;

/// The plugins that change this page.
pub struct Changed(Filters);

/// `text` as somebody answered it, if it's one that can be shown.
fn fits(text: String) -> Result<String, String> {
    if text.chars().count() > LONGEST {
        return Err(format!("a text here has at most {LONGEST} characters"));
    }
    Ok(text)
}

/// An entry, as plugins get it.
pub fn entry(post: &Post, address: Option<String>) -> hooks::Entry {
    hooks::Entry {
        id: post.id.to_string(),
        ty: post.post_type.clone(),
        language: post.language.as_str().to_owned(),
        address,
    }
}

/// One of the entries that a list shows. An example is none.
fn in_list(values: &Values, language: &LanguageTag) -> Option<hooks::Entry> {
    let text = |name: &str| match values.0.get(name) {
        Some(Shows::Text(text)) => Some(text.clone()),
        _ => None,
    };
    let address = match values.0.get("entry.link") {
        Some(Shows::Link(link)) => Some(as_written(link)),
        _ => None,
    };
    Some(hooks::Entry {
        id: text("entry.id")?,
        ty: text("entry.type")?,
        language: language.as_str().to_owned(),
        address,
    })
}

/// An address from a link, without its `%C3%A6`.
pub fn as_written(link: &str) -> String {
    percent_encoding::percent_decode_str(link)
        .decode_utf8_lossy()
        .into_owned()
}

fn with_title(one: &Title, title: String) -> Result<Title, String> {
    Ok(Title {
        title: fits(title)?,
        ..one.clone()
    })
}

fn with_excerpt(one: &Excerpt, excerpt: String) -> Result<Excerpt, String> {
    Ok(Excerpt {
        excerpt: fits(excerpt)?,
        ..one.clone()
    })
}

/// Who asks for a page, as far as plugins may know.
#[derive(Debug, Clone, Default)]
pub struct Asks<'a> {
    /// What the page is about, if it's about an entry.
    pub entry: Option<hooks::Entry>,
    /// What stands after the `?`.
    pub query: Option<&'a str>,
    /// Whether everybody gets this page. What is made for a draft isn't kept.
    pub is_public: bool,
    /// What the browser sent, for the plugins that know this visitor.
    pub headers: Option<&'a HeaderMap>,
}

impl<'a> Asks<'a> {
    /// Whoever sent this, for a page about this entry.
    pub fn of(request: &'a Request, entry: Option<hooks::Entry>) -> Self {
        Self {
            entry,
            query: request.uri().query(),
            is_public: true,
            headers: Some(request.headers()),
        }
    }

    /// Somebody who works on this entry. Its draft has no address.
    pub fn draft(post: &Post) -> Self {
        Self {
            entry: Some(entry(post, None)),
            ..Self::default()
        }
    }

    /// The entry that an element is about.
    pub fn entry_for(&self, about: &About, language: &str) -> Option<hooks::Entry> {
        match about {
            About::Page => self.entry.clone(),
            About::Site => None,
            About::Listed(listed) => Some(hooks::Entry {
                id: listed.id.to_string(),
                ty: listed.ty.clone(),
                language: language.to_owned(),
                address: Some(as_written(&listed.link)).filter(|address| !address.is_empty()),
            }),
        }
    }
}

fn of(shown: &Shown) -> hooks::Entry {
    entry(&shown.post, Some(shown.address.clone()))
}

impl Changed {
    pub fn on(request: &Request) -> Self {
        Self(Filters::of(request))
    }

    /// Whether plugins may change the page of an entry. No plugin gets a draft, so a preview only says that.
    pub fn may_change_entries(&self) -> bool {
        use Hook::{DocumentTitle, HeadTags, TheContent, TheExcerpt, TheTitle};
        [TheTitle, TheExcerpt, TheContent, DocumentTitle, HeadTags]
            .into_iter()
            .any(|hook| self.0.has(hook))
    }

    /// The same outside of what a visitor asks for.
    pub async fn here() -> laravel::Result<Self> {
        Ok(Self(Filters::here().await?))
    }

    /// What elements get from their plugins, and who gets the same.
    pub async fn given(
        &self,
        wanted: Vec<Wanted>,
        elements: &Elements,
        language: &str,
        asks: Asks<'_>,
    ) -> laravel::Result<(FromPlugins, MadeFor)> {
        self.0.given(wanted, elements, language, asks).await
    }

    /// The titles of the entries in lists, and the starts of their texts, as they are where the entries themselves are.
    /// `about` is the entry of the page: whoever read it has changed its title already.
    pub async fn values(&self, given: &mut Given, about: Option<hooks::Entry>, language: &LanguageTag) {
        if !self.0.has(Hook::TheTitle) && !self.0.has(Hook::TheExcerpt) {
            return;
        }
        let about = given
            .entry
            .as_mut()
            .zip(about)
            .map(|(values, entry)| (values, entry, true));
        let listed = given.lists.values_mut().flat_map(|listed| &mut listed.entries);
        let listed = listed.filter_map(|values| {
            let entry = in_list(values, language)?;
            Some((values, entry, false))
        });
        let mut all: Vec<_> = about.into_iter().chain(listed).collect();
        let text = |values: &Values, name: &str| match values.0.get(name) {
            Some(Shows::Text(text)) => Some(text.clone()),
            _ => None,
        };
        let titles = all.iter().filter(|(_, _, is_done)| !is_done);
        let titles = titles.filter_map(|(values, entry, _)| Some((entry.clone(), text(values, "entry.title")?)));
        let titles = titles.map(|(entry, title)| Title { entry, title });
        let titles = self.0.pass(Hook::TheTitle, titles.collect(), with_title).await;
        let starts = all
            .iter()
            .filter_map(|(values, entry, _)| Some((entry.clone(), text(values, "entry.start")?)));
        let starts = starts.map(|(entry, excerpt)| Excerpt { entry, excerpt });
        let starts = self.0.pass(Hook::TheExcerpt, starts.collect(), with_excerpt).await;
        let titles = titles.into_iter().map(|one| ("entry.title", one.entry.id, one.title));
        let starts = starts.into_iter().map(|one| ("entry.start", one.entry.id, one.excerpt));
        for (name, id, text) in titles.chain(starts) {
            // The same entry can be in two lists.
            for (values, _, is_done) in all.iter_mut().filter(|(_, entry, _)| entry.id == id) {
                if !(*is_done && name == "entry.title") {
                    values.0.insert(name.to_owned(), Shows::Text(text.clone()));
                }
            }
        }
    }

    pub async fn content(&self, shown: &mut Shown, elements: &Elements) {
        if !self.0.has(Hook::TheContent) {
            return;
        }
        let one = Content {
            entry: of(shown),
            page: shown.page.to_json(),
        };
        let had = one.page.clone();
        let put = |one: &Content, page: Value| {
            Page::from_json(&page, elements).map_err(|error| error.to_string())?;
            Ok(Content { page, ..one.clone() })
        };
        let page = self.0.pass(Hook::TheContent, vec![one], put).await.pop();
        if let Some(Content { page, .. }) = page.filter(|one| one.page != had)
            && let Ok(page) = Page::from_json(&page, elements)
        {
            shown.page = page;
        }
    }

    pub async fn titles(&self, all: &mut [Shown]) {
        if !self.0.has(Hook::TheTitle) {
            return;
        }
        let titles = all.iter().map(|shown| Title {
            entry: of(shown),
            title: shown.post.title.clone(),
        });
        let titles = self.0.pass(Hook::TheTitle, titles.collect(), with_title).await;
        for (shown, Title { title, .. }) in all.iter_mut().zip(titles) {
            shown.post.title = title;
        }
    }

    /// The start of the text of each.
    pub async fn excerpts(&self, all: &[Shown]) -> Vec<String> {
        let excerpts = all.iter().map(Shown::description);
        if !self.0.has(Hook::TheExcerpt) {
            return excerpts.collect();
        }
        let excerpts = all.iter().zip(excerpts).map(|(shown, excerpt)| Excerpt {
            entry: of(shown),
            excerpt,
        });
        let excerpts = self.0.pass(Hook::TheExcerpt, excerpts.collect(), with_excerpt).await;
        excerpts.into_iter().map(|one| one.excerpt).collect()
    }

    /// The title and the head of a page. `address` is the whole one.
    pub async fn head(
        &self,
        site: &str,
        language: &str,
        address: &str,
        shown: Option<&Shown>,
        (title, list): (String, Vec<Tag>),
    ) -> (String, String) {
        if !self.0.has(Hook::DocumentTitle) && !self.0.has(Hook::HeadTags) {
            return (title, tags::to_html(&list));
        }
        let page = hooks::Page {
            site: site.to_owned(),
            language: language.to_owned(),
            address: address.to_owned(),
            entry: shown.map(of),
            published_at: shown.and_then(|shown| Some(shown.post.published_at?.unix_millis())),
        };
        let one = DocumentTitle {
            page: page.clone(),
            title: title.clone(),
        };
        let put = |one: &DocumentTitle, title| {
            Ok(DocumentTitle {
                title: fits(title)?,
                ..one.clone()
            })
        };
        let changed = self.0.pass(Hook::DocumentTitle, vec![one], put).await.pop();
        let title = changed.map_or(title, |one| one.title);
        let one = Head {
            page,
            tags: list.clone(),
        };
        let put = |one: &Head, list: Vec<Tag>| {
            tags::check(&list, &one.tags)?;
            Ok(Head {
                tags: list,
                ..one.clone()
            })
        };
        let changed = self.0.pass(Hook::HeadTags, vec![one], put).await.pop();
        (title, tags::to_html(&changed.map_or(list, |one| one.tags)))
    }
}

/// On systems that can't run plugins.
#[cfg(not(unix))]
mod nobody {
    use componentor_core::page::{Elements, FromPlugins, Wanted};
    use componentor_plugin_sdk::hooks::Hook;
    use laravel::http::Request;

    use super::Asks;

    pub struct Filters;

    impl Filters {
        pub async fn here() -> laravel::Result<Self> {
            Ok(Self)
        }

        pub async fn given(
            &self,
            _: Vec<Wanted>,
            _: &Elements,
            _: &str,
            _: Asks<'_>,
        ) -> laravel::Result<(FromPlugins, bool)> {
            Ok((FromPlugins::default(), false))
        }

        pub fn of(_: &Request) -> Self {
            Self
        }

        pub fn has(&self, _: Hook) -> bool {
            false
        }

        pub async fn pass<One, Answer>(
            &self,
            _: Hook,
            all: Vec<One>,
            _: impl Fn(&One, Answer) -> Result<One, String> + Sync,
        ) -> Vec<One> {
            all
        }
    }
}
